mod catalog;
mod library;
mod radio;
mod search;
#[cfg(test)]
use search::build_all_results;
mod tracks;

use serde_json::json;
use tracing::debug;

use super::models;
use super::models::{
    AlbumDetail, ArtistAlbumEntry, ArtistData, ArtistDetail, DeezerError, DisplayItem, EpisodeData,
    ItemKind, MoodItem, PlaylistData, PlaylistDetail, PodcastData, ProfileData, SearchResults,
    SimilarArtistEntry, TrackData,
};
use super::DeezerClient;
use crate::config::SortOrder;
use crate::sort;

const GW_LIGHT_URL: &str = "https://www.deezer.com/ajax/gw-light.php";
const AUTH_JWT_URL: &str = "https://auth.deezer.com/login/arl?jo=p&rto=c&i=c";
const PIPE_GRAPHQL_URL: &str = "https://pipe.deezer.com/api";

impl DeezerClient {
    fn api_token(&self) -> Result<&str, DeezerError> {
        self.session
            .as_ref()
            .map(|s| s.api_token.as_str())
            .ok_or_else(|| DeezerError::Auth("Not authenticated".into()))
    }

    /// Call a gateway API method.
    pub(crate) async fn gw_call(
        &self,
        method: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, DeezerError> {
        let api_token = self.api_token()?;
        let url =
            format!("{GW_LIGHT_URL}?method={method}&input=3&api_version=1.0&api_token={api_token}");

        debug!(method, "Gateway API call");

        let resp = self
            .http
            .post(&url)
            .json(&params)
            .send()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?;

        let body: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?;

        // Check for API-level errors
        if let Some(error) = body.get("error") {
            if !error.as_object().map_or(true, |o| o.is_empty()) {
                return Err(DeezerError::Api(error.to_string()));
            }
        }

        body.get("results")
            .cloned()
            .ok_or_else(|| DeezerError::Api("Missing 'results' in response".into()))
    }

    /// Gateway call for write operations that don't return a meaningful `results` field.
    async fn gw_call_void(
        &self,
        method: &str,
        params: serde_json::Value,
    ) -> Result<(), DeezerError> {
        let api_token = self.api_token()?;
        let url =
            format!("{GW_LIGHT_URL}?method={method}&input=3&api_version=1.0&api_token={api_token}");

        debug!(method, "Gateway API call (void)");

        let resp = self
            .http
            .post(&url)
            .json(&params)
            .send()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?;

        let body: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?;

        if let Some(error) = body.get("error") {
            if !error.as_object().map_or(true, |o| o.is_empty()) {
                return Err(DeezerError::Api(error.to_string()));
            }
        }

        Ok(())
    }

    /// Acquire a JWT for pipe.deezer.com GraphQL API.
    /// Exchanges the ARL cookie (already set on the cookie jar by `login_arl`)
    /// for a JWT via `auth.deezer.com/login/arl`. Cached on the client.
    ///
    /// `force` drops the cached token first, to replace one the server has
    /// rejected. The ARL cookie outlives the JWT, so this re-exchange needs no
    /// user interaction.
    async fn ensure_jwt(&self, force: bool) -> Result<String, DeezerError> {
        if force {
            if let Ok(mut cache) = self.jwt_cache.lock() {
                *cache = None;
            }
        } else if let Ok(cache) = self.jwt_cache.lock() {
            if let Some(ref jwt) = *cache {
                return Ok(jwt.clone());
            }
        }

        debug!("Fetching JWT from auth.deezer.com");
        let resp = self
            .http
            .post(AUTH_JWT_URL)
            .header("Content-Length", "0")
            .send()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?;

        let status = resp.status();
        let raw = resp
            .text()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?;
        let _ = std::fs::write(
            "/tmp/deezer-jwt-debug.txt",
            format!("status={status}\n{raw}"),
        );
        let body: serde_json::Value = serde_json::from_str(&raw)
            .map_err(|e| DeezerError::Http(format!("JWT response not JSON: {e}")))?;

        let jwt = body
            .get("jwt")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                DeezerError::Auth(format!("Missing 'jwt' in auth response (status={status})"))
            })?
            .to_string();

        if let Ok(mut cache) = self.jwt_cache.lock() {
            *cache = Some(jwt.clone());
        }
        Ok(jwt)
    }

    /// Call the pipe.deezer.com GraphQL endpoint with a Bearer JWT.
    ///
    /// The JWT is cached for the whole session but Deezer expires it
    /// server-side, so a rejected token is refreshed and the call retried once
    /// instead of surfacing "JWT token has expired, please reauthenticate" to
    /// the user (#14). The retry is bounded to one attempt: if the fresh token
    /// is rejected too, the ARL itself is dead and only a real re-login helps.
    async fn graphql_call(&self, query: &str) -> Result<serde_json::Value, DeezerError> {
        match self.graphql_attempt(query, false).await {
            Err(e) if is_stale_jwt(&e) => {
                debug!("GraphQL rejected the JWT ({e}); refreshing and retrying once");
                self.graphql_attempt(query, true).await
            }
            other => other,
        }
    }

    /// One GraphQL round-trip. `force_new_jwt` bypasses the cached token.
    async fn graphql_attempt(
        &self,
        query: &str,
        force_new_jwt: bool,
    ) -> Result<serde_json::Value, DeezerError> {
        let jwt = self.ensure_jwt(force_new_jwt).await?;
        let body = json!({ "query": query });

        let resp = self
            .http
            .post(PIPE_GRAPHQL_URL)
            .bearer_auth(&jwt)
            .json(&body)
            .send()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?;

        let status = resp.status();
        let raw_text = resp
            .text()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?;
        let _ = std::fs::write(
            "/tmp/deezer-graphql-debug.txt",
            format!("status={status}\n{raw_text}"),
        );
        // A rejected token can come back as a bare 401/403 with no GraphQL
        // error envelope, so check the status before parsing.
        if status.as_u16() == 401 || status.as_u16() == 403 {
            return Err(DeezerError::Auth(format!(
                "GraphQL rejected the JWT (status={status})"
            )));
        }

        let body: serde_json::Value = serde_json::from_str(&raw_text)
            .map_err(|e| DeezerError::Http(format!("Non-JSON response: {e} body={raw_text}")))?;

        if let Some(errors) = body.get("errors").and_then(|e| e.as_array()) {
            if !errors.is_empty() {
                let msg = errors
                    .iter()
                    .filter_map(|e| e.get("message").and_then(|v| v.as_str()))
                    .collect::<Vec<_>>()
                    .join("; ");
                return Err(DeezerError::Api(format!("GraphQL error: {msg}")));
            }
        }

        body.get("data")
            .cloned()
            .ok_or_else(|| DeezerError::Api("Missing 'data' in GraphQL response".into()))
    }
}

/// Parse a search section's "data" array into a typed vec.
/// Pull the listening-history track list out of a gw-light response chunk,
/// sorted most-recent first when a timestamp field is present.
///
/// Accepts three shapes seen in the wild:
///   { "data": [ TrackData, ... ] }
///   { "data": [ { "DATE": "...", "data": [ TrackData, ... ] }, ... ] }   (day-grouped)
///   [ TrackData, ... ]
fn extract_history_tracks(node: &serde_json::Value) -> Option<Vec<TrackData>> {
    let array = node
        .get("data")
        .and_then(|d| d.as_array())
        .or_else(|| node.as_array())?;

    // Day-grouped: outer entries have their own "data" array of tracks. Flatten.
    if array
        .iter()
        .any(|e| e.get("data").and_then(|d| d.as_array()).is_some())
    {
        let mut out: Vec<(Option<i64>, TrackData)> = Vec::new();
        for group in array {
            let group_ts = extract_ts(group);
            if let Some(inner) = group.get("data").and_then(|d| d.as_array()) {
                for item in inner {
                    if let Ok(t) = serde_json::from_value::<TrackData>(item.clone()) {
                        out.push((extract_ts(item).or(group_ts), t));
                    }
                }
            }
        }
        if out.is_empty() {
            return None;
        }
        out.sort_by(|a, b| b.0.cmp(&a.0));
        return Some(out.into_iter().map(|(_, t)| t).collect());
    }

    // Flat: each entry is itself a track (possibly carrying TS/DATE).
    let mut out: Vec<(Option<i64>, TrackData)> = Vec::new();
    for item in array {
        if let Ok(t) = serde_json::from_value::<TrackData>(item.clone()) {
            out.push((extract_ts(item), t));
        }
    }
    if out.is_empty() {
        return None;
    }
    if out.iter().any(|(ts, _)| ts.is_some()) {
        out.sort_by(|a, b| b.0.cmp(&a.0));
    }
    Some(out.into_iter().map(|(_, t)| t).collect())
}

fn extract_ts(v: &serde_json::Value) -> Option<i64> {
    for key in ["TS", "DATE", "DATE_ADD", "TIMESTAMP"] {
        if let Some(val) = v.get(key) {
            if let Some(n) = val.as_i64() {
                return Some(n);
            }
            if let Some(s) = val.as_str() {
                if let Ok(n) = s.parse::<i64>() {
                    return Some(n);
                }
            }
        }
    }
    None
}

/// Parse a string ID as a JSON integer if possible, otherwise keep it as a string.
/// Deezer's private gateway requires numeric IDs as integers, not strings.
fn parse_id(id: &str) -> serde_json::Value {
    if let Ok(n) = id.parse::<u64>() {
        serde_json::Value::Number(n.into())
    } else {
        serde_json::Value::String(id.to_string())
    }
}

fn format_fans(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M fans", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}K fans", n as f64 / 1_000.0)
    } else {
        format!("{n} fans")
    }
}

fn parse_chart_album(v: &serde_json::Value) -> Option<super::models::AlbumData> {
    let id = v.get("id")?.as_u64()?;
    let title = v.get("title").and_then(|x| x.as_str()).unwrap_or("");
    let artist = v
        .get("artist")
        .and_then(|a| a.get("name"))
        .and_then(|x| x.as_str())
        .unwrap_or("");
    Some(super::models::AlbumData {
        album_id: id.to_string(),
        title: title.to_string(),
        artist: artist.to_string(),
        nb_tracks: v.get("nb_tracks").and_then(|n| n.as_u64()).unwrap_or(0),
        release_date: String::new(),
        nb_fan: 0,
    })
}

fn parse_chart_playlist(v: &serde_json::Value) -> Option<super::models::PlaylistData> {
    let id = v.get("id")?.as_u64()?;
    let title = v.get("title").and_then(|x| x.as_str()).unwrap_or("");
    let nb_songs = v.get("nb_tracks").and_then(|n| n.as_u64()).unwrap_or(0);
    let author = v
        .get("user")
        .and_then(|u| u.get("name"))
        .and_then(|x| x.as_str())
        .unwrap_or("");
    Some(super::models::PlaylistData {
        playlist_id: id.to_string(),
        title: title.to_string(),
        nb_songs,
        author: author.to_string(),
        collaborative: false,
    })
}

/// True for the errors a fresh JWT can plausibly resolve.
///
/// Deezer reports an expired pipe.deezer.com token as a GraphQL error message
/// ("JWT token has expired, please reauthenticate") rather than a status code,
/// so the message has to be matched. Kept narrow on purpose: a retry must not
/// be triggered by unrelated GraphQL failures.
fn is_stale_jwt(err: &DeezerError) -> bool {
    match err {
        // Raised by graphql_attempt itself for a 401/403.
        DeezerError::Auth(msg) => msg.to_ascii_lowercase().contains("jwt"),
        DeezerError::Api(msg) => {
            let msg = msg.to_ascii_lowercase();
            msg.contains("jwt")
                && (msg.contains("expired")
                    || msg.contains("reauthenticate")
                    || msg.contains("invalid"))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{build_all_results, is_stale_jwt};
    use crate::api::models::{AlbumData, DeezerError, DisplayItem, ItemKind};
    use crate::api::DeezerClient;

    /// Live tests read the ARL from the environment so no token is committed.
    fn arl() -> String {
        std::env::var("DEEZER_ARL").expect("set DEEZER_ARL to run live tests")
    }

    #[test]
    fn all_results_put_top_result_first_without_duplicate() {
        let results = serde_json::json!({
            "TOP_RESULT": [{ "__TYPE__": "artist", "ART_ID": "27", "ART_NAME": "Daft Punk", "NB_FAN": 100 }],
            "TRACK": { "data": [{ "SNG_ID": "3135556", "SNG_TITLE": "Harder", "ART_NAME": "Daft Punk", "ALB_TITLE": "Discovery", "DURATION": "224" }] },
            "ARTIST": { "data": [
                { "ART_ID": "27", "ART_NAME": "Daft Punk", "NB_FAN": 100 },
                { "ART_ID": "28", "ART_NAME": "Thomas Bangalter", "NB_FAN": 5 }
            ] },
            "PLAYLIST": { "data": [{ "PLAYLIST_ID": "9", "TITLE": "Best of", "NB_SONG": 3 }] },
        });
        let items = build_all_results(&results, Vec::new());
        let kinds: Vec<ItemKind> = items.iter().map(|i| i.kind()).collect();
        assert_eq!(
            kinds,
            [
                ItemKind::Artist,
                ItemKind::Track,
                ItemKind::Artist,
                ItemKind::Playlist
            ]
        );
        assert_eq!(items[0].col1, "Daft Punk");
        assert_eq!(items[1].col1, "Harder");
        // Detail column carries the artist; the type column is left to the UI.
        assert_eq!(items[1].col3, "Daft Punk");
        assert!(items[1].col2.is_empty());
        assert_eq!(items[2].col1, "Thomas Bangalter");
    }

    #[test]
    fn stale_jwt_is_detected_from_the_graphql_message() {
        // The message Deezer actually returns, as reported in #14.
        assert!(is_stale_jwt(&DeezerError::Api(
            "GraphQL error: JWT token has expired, please reauthenticate".into()
        )));
        // The 401/403 path raises Auth instead.
        assert!(is_stale_jwt(&DeezerError::Auth(
            "GraphQL rejected the JWT (status=401 Unauthorized)".into()
        )));
    }

    #[test]
    fn unrelated_errors_do_not_trigger_a_jwt_retry() {
        assert!(!is_stale_jwt(&DeezerError::Api(
            "GraphQL error: field 'moods' not found".into()
        )));
        assert!(!is_stale_jwt(&DeezerError::Http("connection reset".into())));
        // "Not authenticated" is a missing session, not a stale token.
        assert!(!is_stale_jwt(&DeezerError::Auth(
            "Not authenticated".into()
        )));
    }

    #[tokio::test]
    #[ignore = "live API: requires valid ARL token + network"]
    async fn podcast_episodes_are_playable() {
        let mut client = DeezerClient::new().unwrap();
        client.login_arl(&arl()).await.expect("login failed");

        // A podcast search must yield shows with an ID to open...
        let shows = client
            .search_category("podcast", "SHOW")
            .await
            .expect("show search failed");
        let show_id = shows
            .iter()
            .find_map(|s| s.show_id.clone())
            .expect("no show with an ID in search results");

        // ...and that show must yield episodes carrying a playable source.
        let (name, episodes) = client
            .get_show_episodes(&show_id)
            .await
            .expect("get_show_episodes failed");
        println!("show '{name}' ({show_id}): {} episodes", episodes.len());
        assert!(!episodes.is_empty(), "show should have episodes");

        let track = episodes[0].to_track();
        assert!(
            track.direct_stream_url().is_some() || track.has_track_token(),
            "episode has neither a direct stream URL nor a track token"
        );

        // The direct stream must actually serve audio, unencrypted.
        if let Some(url) = track.direct_stream_url() {
            let audio = crate::player::stream::download_direct(url, client.http())
                .await
                .expect("direct stream download failed");
            println!("downloaded {} bytes for '{}'", audio.len(), track.title);
            assert!(audio.len() > 10_000, "suspiciously small audio payload");
            let is_mp3 = audio.starts_with(b"ID3") || (audio[0] == 0xFF && audio[1] & 0xE0 == 0xE0);
            assert!(is_mp3, "payload is not MP3: {:02X?}", &audio[..4]);
        }
    }
}
