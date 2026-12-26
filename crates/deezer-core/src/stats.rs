use std::fs;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::api::models::TrackData;
use crate::Config;

/// One row of the local listening log (JSON Lines file).
#[derive(Debug, Clone, Serialize, Deserialize)]
struct StatsEntry {
    ts: u64,
    artist: String,
    title: String,
    duration_secs: u64,
}

/// Summary of the local listening statistics ("Mini Wrapped").
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatsSummary {
    pub top_artists: Vec<(String, u64)>,
    pub top_songs_month: Vec<(String, u64)>,
    pub total_secs: u64,
}

/// Local listening log ("Mini Wrapped"). Strictly local: JSON Lines in the
/// data directory, no network.
#[derive(Debug, Default)]
pub struct StatsLog {
    path: Option<PathBuf>,
}

impl StatsLog {
    /// Path of the stats file, or `None` when the data dir is unavailable.
    pub fn new() -> Self {
        let dir = Config::data_dir();
        let path = dir.map(|d| d.join("stats.jsonl"));
        Self { path }
    }

    /// Append one listening session. Called once per track after 30 s or 50 %
    /// of its duration (whichever comes first).
    pub fn record_play(&self, track: &TrackData, listened_secs: u64) {
        let Some(path) = &self.path else { return };
        let entry = StatsEntry {
            ts: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
            artist: track.artist.clone(),
            title: track.title.clone(),
            duration_secs: listened_secs,
        };
        let Some(line) = serde_json::to_string(&entry).map(|s| s + "\n").ok() else {
            return;
        };
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = file.write_all(line.as_bytes());
        }
    }

    /// Current summary, computed from the log on disk.
    pub fn summary(&self) -> StatsSummary {
        let mut summary = StatsSummary::default();
        let Some(path) = &self.path else {
            return summary;
        };

        let mut artist_counts: std::collections::HashMap<String, u64> =
            std::collections::HashMap::new();
        let mut month_counts: std::collections::HashMap<(u32, u32, String), u64> =
            std::collections::HashMap::new();
        let mut total = 0u64;

        let Ok(content) = fs::read_to_string(path) else {
            return summary;
        };
        for line in content.lines() {
            let Ok(entry) = serde_json::from_str::<StatsEntry>(line) else {
                continue;
            };
            if !entry.artist.is_empty() {
                *artist_counts.entry(entry.artist.clone()).or_insert(0) += 1;
            }
            total += entry.duration_secs;
            if let Some((y, mo)) = month_of(entry.ts) {
                *month_counts
                    .entry((y, mo, entry.title.clone()))
                    .or_insert(0) += 1;
            }
        }

        let mut artists: Vec<(String, u64)> = artist_counts.into_iter().collect();
        artists.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        summary.top_artists = artists;

        let now_ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let now_month = month_of(now_ts);
        let mut songs: Vec<(String, u64)> = month_counts
            .into_iter()
            .filter(|((y, mo, _), _)| now_month.is_some_and(|(ny, nm)| *y == ny && *mo == nm))
            .map(|((_y, _mo, title), count)| (title, count))
            .collect();
        songs.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        summary.top_songs_month = songs;
        summary.total_secs = total;
        summary
    }
}

/// Month key (year, month) of a unix timestamp.
fn month_of(ts: u64) -> Option<(u32, u32)> {
    let days = ts / 86_400;
    let (y, m, _) = civil_from_days(days as i64)?;
    Some((y as u32, m))
}

/// Days since 1970-01-01 to civil date (Howard Hinnant's algorithm).
fn civil_from_days(z: i64) -> Option<(i64, u32, u32)> {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day = z - era * 146_097;
    let yoe = (day - 1) / 365;
    let doy = day - yoe * 365;
    let mp = (5 * doy + 2) / 153;
    let d = day - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { yoe + era } else { yoe + era + 1 };
    Some((y, m as u32, d as u32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_and_summarize() {
        let dir =
            std::env::temp_dir().join(format!("deezer-tui-stats-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("stats.jsonl");
        let entries = [
            StatsEntry {
                ts: 1_700_000_000,
                artist: "Daft Punk".into(),
                title: "Alive".into(),
                duration_secs: 200,
            },
            StatsEntry {
                ts: 1_700_000_100,
                artist: "Daft Punk".into(),
                title: "Alive".into(),
                duration_secs: 150,
            },
            StatsEntry {
                ts: 1_700_000_200,
                artist: "Kraftwerk".into(),
                title: "Autobahn".into(),
                duration_secs: 300,
            },
        ];
        let mut content = String::new();
        for e in &entries {
            content.push_str(&serde_json::to_string(e).unwrap());
            content.push('\n');
        }
        let _ = fs::write(&path, content);
        let log = StatsLog { path: Some(path) };
        let summary = log.summary();
        assert_eq!(summary.total_secs, 650);
        assert_eq!(
            summary.top_artists,
            vec![("Daft Punk".to_string(), 2), ("Kraftwerk".to_string(), 1)]
        );
    }

    #[test]
    fn record_play_appends_multiple_sessions() {
        let dir = std::env::temp_dir().join(format!(
            "deezer-tui-stats-append-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("stats.jsonl");
        let log = StatsLog {
            path: Some(path.clone()),
        };
        let track = TrackData {
            track_id: "1".into(),
            title: "Alive".into(),
            artist: "Daft Punk".into(),
            artist_id: None,
            album: "Homework".into(),
            duration: "300".into(),
            album_picture: String::new(),
            album_id: None,
            track_token: None,
            md5_origin: String::new(),
            fallback: None,
            direct_stream_url: None,
            date_add: 0,
        };
        log.record_play(&track, 100);
        log.record_play(&track, 150);
        let other = TrackData {
            title: "Autobahn".into(),
            artist: "Kraftwerk".into(),
            ..track
        };
        log.record_play(&other, 200);

        let summary = log.summary();
        assert_eq!(summary.total_secs, 450);
        assert_eq!(
            summary.top_artists,
            vec![("Daft Punk".to_string(), 2), ("Kraftwerk".to_string(), 1)]
        );
        assert_eq!(summary.top_songs_month.len(), 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn month_filtering_uses_current_month() {
        let dir = std::env::temp_dir().join(format!(
            "deezer-tui-stats-test-month-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let old = StatsEntry {
            ts: 1_000_000_000,
            artist: "Old".into(),
            title: "Old song".into(),
            duration_secs: 10,
        };
        let path = dir.join("stats.jsonl");
        let _ = fs::write(&path, serde_json::to_string(&old).unwrap() + "\n");
        let log = StatsLog { path: Some(path) };
        let summary = log.summary();
        assert!(summary.top_songs_month.is_empty());
    }
}
