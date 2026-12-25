//! Discord Rich Presence — optional, behind `--features discord`.

use std::time::{Duration, SystemTime};

use discord_rpc_client::Client;

use crate::protocol::DaemonSnapshot;

pub struct DiscordRpc {
    client: Option<Client>,
    last_key: String,
}

impl DiscordRpc {
    pub fn init() {
        let client_id = std::env::var("DEEZER_DISCORD_CLIENT_ID")
            .ok()
            .and_then(|s| s.parse::<u64>().ok());
        let Some(client) = client_id.map(Client::new) else {
            eprintln!(
                "deezer-tui: DEEZER_DISCORD_CLIENT_ID not set — Discord Rich Presence disabled"
            );
            return;
        };
        tokio::spawn(async move {
            let mut rpc = Self {
                client: Some(client),
                last_key: String::new(),
            };
            loop {
                if let Some(snap) = crate::protocol::fetch_snapshot().await {
                    rpc.update(&snap);
                }
                tokio::time::sleep(Duration::from_secs(10)).await;
            }
        });
    }

    fn update(&mut self, snap: &DaemonSnapshot) {
        let Some(client) = &mut self.client else {
            return;
        };
        let Some(track) = &snap.current_track else {
            let _ = client.clear_activity();
            self.last_key.clear();
            return;
        };
        let key = format!(
            "{}|{}|{}",
            track.track_id,
            snap.sleep_timer_remaining_secs.unwrap_or(0) / 30,
            snap.position_secs / 30
        );
        if key == self.last_key {
            return;
        }
        self.last_key = key;
        let now_ms = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let start_ms = now_ms.saturating_sub(snap.position_secs * 1000);
        let _ = client.set_activity(move |mut a| {
            a = a
                .state("Deezer")
                .details(track.title.as_str())
                .instance(true);
            a = a.timestamps(|ts| {
                let ts = ts.start(start_ms);
                match snap.sleep_timer_remaining_secs {
                    Some(rem) => ts.end(now_ms + rem * 1000),
                    None => ts,
                }
            });
            a = a.assets(|assets| {
                let assets = assets.large_image(track.album_picture.as_str());
                let assets = assets.large_text(track.album.as_str());
                let assets = assets.small_text(track.artist.as_str());
                assets
            });
            a
        });
    }
}
