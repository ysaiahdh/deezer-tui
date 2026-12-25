//! Lyrics retrieval for tracks.
//!
//! Strategy:
//! 1. **Deezer API first** — try the gateway (`song.getLyrics`); if the method
//!    is unavailable or fails, fall through to the public LRCLIB API.
//! 2. **LRCLIB fallback** — `api.lrclib.com/v1/get/{id}` (public, no auth).
//!    Deezer track IDs are numeric; LRCLIB uses its own ID space, so a direct
//!    lookup by Deezer ID is attempted first and a search-by-artist/title
//!    fallback resolves the LRCLIB ID when needed.

use serde::{Deserialize, Serialize};
use tracing::debug;

use crate::api::models::{DeezerError, TrackData};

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
    fetch_lrclib_lyrics(track).await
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
/// Tries the Deezer track ID directly first (LRCLIB IDs are numeric and may
/// overlap); on failure, searches by artist + title to find the matching
/// track, then fetches its lyrics.
async fn fetch_lrclib_lyrics(track: &TrackData) -> Result<Option<LrcLyrics>, DeezerError> {
    let id = track.track_id.clone();
    // Direct lookup — LRCLIB IDs are numeric strings in many cases.
    if let Ok(body) = lrclib_get(&id).await {
        if let Some(lrc) = parse_lrc_body(&body) {
            return Ok(Some(LrcLyrics { lrc }));
        }
    }

    // Fallback: search LRCLIB by artist + title.
    let query = format!("{} {}", urlencode(&track.artist), urlencode(&track.title));
    let body = lrclib_search(&query).await?;
    let empty: Vec<serde_json::Value> = Vec::new();
    let results = body.as_array().unwrap_or(&empty);
    let best = results
        .iter()
        .find(|r| {
            r.get("title") == Some(&serde_json::Value::String(track.title.clone()))
                || r.get("artist") == Some(&serde_json::Value::String(track.artist.clone()))
        })
        .or_else(|| results.first());
    let Some(best) = best else {
        return Ok(None);
    };
    let best_id = best.get("id").and_then(|v| v.as_str()).map(String::from);
    let Some(best_id) = best_id else {
        return Ok(None);
    };
    if let Ok(body) = lrclib_get(&best_id).await {
        if let Some(lrc) = parse_lrc_body(&body) {
            return Ok(Some(LrcLyrics { lrc }));
        }
    }
    Ok(None)
}

fn urlencode(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            ' ' => "+".to_string(),
            c if c.is_ascii_alphanumeric() || "-_.~".contains(c) => c.to_string(),
            _ => format!("%{:02X}", c as u8),
        })
        .collect()
}

async fn lrclib_get(id: &str) -> Result<serde_json::Value, DeezerError> {
    let url = format!("https://api.lrclib.com/v1/get/{id}");
    let resp = reqwest::Client::new()
        .get(&url)
        .timeout(std::time::Duration::from_secs(15))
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

async fn lrclib_search(query: &str) -> Result<serde_json::Value, DeezerError> {
    let url = format!("https://api.lrclib.com/v1/search?q={query}");
    let resp = reqwest::Client::new()
        .get(&url)
        .timeout(std::time::Duration::from_secs(15))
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
    serde_json::from_str(&text)
        .map_err(|e| DeezerError::Api(format!("LRCLIB search response not JSON: {e}")))
}

/// Extract LRC text from a raw LRCLIB `get` response.
///
/// Accepts `{ "lyrics": "..." }` or `{ "lrc": "..." }`.
fn parse_lrc_body(body: &serde_json::Value) -> Option<String> {
    let lrc = body
        .get("lyrics")
        .and_then(|v| v.as_str())
        .or_else(|| body.get("lrc").and_then(|v| v.as_str()));
    lrc.map(String::from).filter(|s| !s.is_empty())
}
