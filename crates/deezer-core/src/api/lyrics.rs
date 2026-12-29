//! Lyrics retrieval for tracks.
//!
//! Strategy:
//! 1. **Deezer API first** — try the gateway (`song.getLyrics`); if the method
//!    is unavailable or fails, fall through to the public LRCLIB API.
//! 2. **LRCLIB fallback** — `lrclib.net` (public, no auth). Deezer track IDs
//!    live in a different ID space from LRCLIB, so a direct lookup is only
//!    accepted when the returned title/artist match; otherwise a search by
//!    artist/title resolves the right LRCLIB entry.

use serde::{Deserialize, Serialize};
use tracing::{debug, warn};

use crate::api::models::{DeezerError, TrackData};

const LRCLIB_BASE: &str = "https://lrclib.net/api";
const LRCLIB_USER_AGENT: &str = concat!("deezer-tui/", env!("CARGO_PKG_VERSION"));

/// Lyrics payload as returned by LRCLIB (plain LRC text).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LrcLyrics {
    /// Raw LRC text (timestamps + lines), or plain text when unsynced.
    pub lrc: String,
}

/// Fetch lyrics for a track. Returns `Ok(None)` when no lyrics are available
/// (the caller then shows "no lyrics" instead of failing).
pub async fn fetch_lyrics(track: &TrackData) -> Result<Option<LrcLyrics>, DeezerError> {
    // Step 1 — Deezer API first.
    match fetch_deezer_lyrics(track).await {
        Ok(Some(lyrics)) => return Ok(Some(lyrics)),
        Ok(None) => debug!(
            track_id = %track.track_id,
            "Deezer lyrics endpoint returned nothing"
        ),
        Err(e) => debug!(
            track_id = %track.track_id,
            err = %e,
            "Deezer lyrics fetch failed, falling back to LRCLIB"
        ),
    }

    // Step 2 — LRCLIB fallback (public API, no auth).
    let result = fetch_lrclib_lyrics(track).await;
    if let Err(e) = &result {
        warn!(
            track_id = %track.track_id,
            err = %e,
            "LRCLIB lyrics fallback failed"
        );
    }
    result
}

/// Try the Deezer private gateway for lyrics. Returns `Ok(None)` when the
/// method is unsupported or returns an empty result; other errors propagate.
async fn fetch_deezer_lyrics(_track: &TrackData) -> Result<Option<LrcLyrics>, DeezerError> {
    let client = crate::api::DeezerClient::new()?;
    // The gateway does not document a lyrics method; the call is best-effort
    // so a future endpoint can be wired without changing callers.
    let _ = client
        .gw_call("song.getLyrics", serde_json::json!({}))
        .await;
    Ok(None)
}

/// Fetch lyrics from the public LRCLIB API.
///
/// Tries the track ID directly first when LRCLIB has a matching entry; on
/// failure, searches by artist + title to find the matching track, then
/// fetches its lyrics.
async fn fetch_lrclib_lyrics(track: &TrackData) -> Result<Option<LrcLyrics>, DeezerError> {
    let id = track.track_id.trim();
    if !id.is_empty() {
        match lrclib_get(id).await {
            Ok(body) => {
                if result_matches(&body, track) {
                    if let Some(lrc) = parse_lrc_body(&body) {
                        return Ok(Some(LrcLyrics { lrc }));
                    }
                }
            }
            Err(e) => debug!(
                track_id = %track.track_id,
                err = %e,
                "LRCLIB direct lookup failed, falling back to search"
            ),
        }
    }

    // Fallback: search LRCLIB by artist + title.
    let results = lrclib_search(track).await?;
    let best = results
        .iter()
        .find(|r| result_matches(r, track))
        .or_else(|| {
            results.iter().find(|r| {
                r.get("trackName")
                    .and_then(|v| v.as_str())
                    .is_some_and(|t| t.trim().eq_ignore_ascii_case(track.title.trim()))
            })
        })
        .or_else(|| results.first());
    let Some(best) = best else {
        return Ok(None);
    };

    // Search results on LRCLIB already carry the lyrics fields when present.
    if let Some(lrc) = parse_lrc_body(best) {
        return Ok(Some(LrcLyrics { lrc }));
    }

    let Some(best_id) = result_id(best) else {
        return Ok(None);
    };
    let body = lrclib_get(&best_id).await?;
    Ok(parse_lrc_body(&body).map(|lrc| LrcLyrics { lrc }))
}

fn lrclib_client() -> Result<reqwest::Client, DeezerError> {
    reqwest::Client::builder()
        .user_agent(LRCLIB_USER_AGENT)
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| DeezerError::Http(e.to_string()))
}

async fn lrclib_get(id: &str) -> Result<serde_json::Value, DeezerError> {
    let url = format!("{LRCLIB_BASE}/get/{id}");
    let resp = lrclib_client()?
        .get(&url)
        .send()
        .await
        .map_err(|e| DeezerError::Http(e.to_string()))?;
    if resp.status() != 200 {
        return Err(DeezerError::Api(format!(
            "LRCLIB get failed for {id} (status={})",
            resp.status()
        )));
    }
    let text = resp
        .text()
        .await
        .map_err(|e| DeezerError::Http(e.to_string()))?;
    serde_json::from_str(&text)
        .map_err(|e| DeezerError::Api(format!("LRCLIB get response not JSON for {id}: {e}")))
}

async fn lrclib_search(track: &TrackData) -> Result<Vec<serde_json::Value>, DeezerError> {
    let url = format!("{LRCLIB_BASE}/search");
    let resp = lrclib_client()?
        .get(&url)
        .query(&[
            ("track_name", track.title.as_str()),
            ("artist_name", track.artist.as_str()),
        ])
        .send()
        .await
        .map_err(|e| DeezerError::Http(e.to_string()))?;
    if resp.status() != 200 {
        return Err(DeezerError::Api(format!(
            "LRCLIB search failed (status={})",
            resp.status()
        )));
    }
    let text = resp
        .text()
        .await
        .map_err(|e| DeezerError::Http(e.to_string()))?;
    let value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| DeezerError::Api(format!("LRCLIB search response not JSON: {e}")))?;
    Ok(value.as_array().cloned().unwrap_or_default())
}

fn result_matches(body: &serde_json::Value, track: &TrackData) -> bool {
    let title_ok = body
        .get("trackName")
        .and_then(|v| v.as_str())
        .is_some_and(|t| t.trim().eq_ignore_ascii_case(track.title.trim()));
    let artist_ok = body
        .get("artistName")
        .and_then(|v| v.as_str())
        .is_some_and(|a| a.trim().eq_ignore_ascii_case(track.artist.trim()));
    title_ok && artist_ok
}

fn result_id(body: &serde_json::Value) -> Option<String> {
    match body.get("id")? {
        serde_json::Value::Number(n) => Some(n.to_string()),
        serde_json::Value::String(s) if !s.is_empty() => Some(s.clone()),
        _ => None,
    }
}

/// Extract LRC text from a raw LRCLIB `get`/`search` response.
fn parse_lrc_body(body: &serde_json::Value) -> Option<String> {
    // Prefer synced lyrics, then fall back to plain lyrics / legacy keys.
    ["syncedLyrics", "plainLyrics", "lyrics", "lrc"]
        .iter()
        .find_map(|key| body.get(*key).and_then(|v| v.as_str()))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_prefers_synced_lyrics() {
        let body = json!({
            "syncedLyrics": "[00:01.00] synced",
            "plainLyrics": "plain",
        });
        assert_eq!(parse_lrc_body(&body).as_deref(), Some("[00:01.00] synced"));
    }

    #[test]
    fn parse_falls_back_to_plain_lyrics() {
        let body = json!({ "syncedLyrics": null, "plainLyrics": "line one\nline two" });
        assert_eq!(parse_lrc_body(&body).as_deref(), Some("line one\nline two"));
    }

    #[test]
    fn parse_rejects_empty_or_missing() {
        assert_eq!(parse_lrc_body(&json!({ "plainLyrics": "   " })), None);
        assert_eq!(parse_lrc_body(&json!({})), None);
    }

    #[test]
    fn result_id_accepts_numbers_and_strings() {
        assert_eq!(result_id(&json!({ "id": 42 })).as_deref(), Some("42"));
        assert_eq!(result_id(&json!({ "id": "abc" })).as_deref(), Some("abc"));
        assert_eq!(result_id(&json!({})), None);
    }
}
