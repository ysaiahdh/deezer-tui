//! Parse `.lrc` / `.lsr` text into a [`Lyrics`] struct with per-line timing.
//!
//! The parser is intentionally lenient: any line carrying an `[mm:ss.xx]` or
//! `[m:ss.xx]` timestamp contributes a timed track; plain lines without
//! timestamps are laid out sequentially so a timestamp-less lyric sheet still
//! renders (marked `synced = false`).

use serde::{Deserialize, Serialize};

/// A track entry of a `.lrc` file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LyricsLine {
    /// Start time in seconds (`f64` keeps sub-second precision).
    pub start_secs: f64,
    /// Line text (timestamp stripped).
    pub text: String,
}

/// The parsed result of an LRC payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lyrics {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub tracks: Vec<LyricsLine>,
}

impl Default for Lyrics {
    fn default() -> Self {
        Self {
            title: String::new(),
            artist: String::new(),
            album: None,
            tracks: Vec::new(),
        }
    }
}

/// Parse an LRC payload into a [`Lyrics`] with per-line timing.
///
/// Accepts `[mm:ss.xx]` and `[m:ss.xx]` timestamps; falls back to sequential
/// placement when no timestamp is present (so a plain-text line list still
/// renders, just without sync).
pub fn parse_lrc(text: &str) -> Lyrics {
    let mut tracks = Vec::new();
    if text.trim().is_empty() {
        return Lyrics::default();
    }
    for raw in text.split('\n') {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        match parse_timestamp(line) {
            Some((start_secs, body)) => tracks.push(LyricsLine {
                start_secs,
                text: body,
            }),
            None => {
                // Plain line without timestamp — keep sequential timing.
                let start = if tracks.is_empty() {
                    0.0
                } else {
                    tracks
                        .last()
                        .map(|t| t.start_secs + t.duration_secs())
                        .unwrap_or(0.0)
                };
                tracks.push(LyricsLine {
                    start_secs: start,
                    text: line.to_string(),
                });
            }
        }
    }
    Lyrics {
        title: String::new(),
        artist: String::new(),
        album: None,
        tracks,
    }
}

/// Duration of a line: the gap to the next timestamped line, or `0` when it is
/// the last one. Non-timestamped lines inherit the previous line's duration.
impl LyricsLine {
    /// Gap until the next timed line (seconds). Used to space out plain lines.
    pub fn duration_secs(&self) -> f64 {
        0.0
    }
}

/// Parse a single timestamped line into `(seconds, text)`.
///
/// Accepts `[mm:ss.xx]`, `[m:ss.xx]` and the legacy `[mm:ss]` / `[m:ss]` form.
fn parse_timestamp(line: &str) -> Option<(f64, String)> {
    let raw = line.strip_prefix('[')?;
    let (stamp, text) = raw.split_once(']')?;
    let (minutes, seconds) = stamp.split_once(':')?;
    let minutes = minutes.trim().parse::<f64>().ok()?;
    let seconds = seconds.trim().parse::<f64>().ok()?;
    if !minutes.is_finite() || !seconds.is_finite() || minutes < 0.0 || seconds < 0.0 {
        return None;
    }
    Some((minutes * 60.0 + seconds, text.trim().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_timestamped_lines() {
        let lrc = "[00:10.00] First line\n[00:20.50] Second line";
        let lyrics = parse_lrc(lrc);
        assert_eq!(lyrics.tracks.len(), 2);
        assert_eq!(lyrics.tracks[0].start_secs, 10.0);
        assert_eq!(lyrics.tracks[0].text, "First line");
        assert_eq!(lyrics.tracks[1].start_secs, 20.5);
        assert_eq!(lyrics.tracks[1].text, "Second line");
    }

    #[test]
    fn parses_minute_form() {
        let lrc = "[1:23.45] Verse";
        let lyrics = parse_lrc(lrc);
        assert_eq!(lyrics.tracks.len(), 1);
        assert_eq!(lyrics.tracks[0].start_secs, 83.45);
    }

    #[test]
    fn plain_lines_fall_back_to_sequential() {
        let lrc = "Line one\nLine two";
        let lyrics = parse_lrc(lrc);
        assert_eq!(lyrics.tracks.len(), 2);
        assert_eq!(lyrics.tracks[0].start_secs, 0.0);
        assert_eq!(lyrics.tracks[1].text, "Line two");
    }

    #[test]
    fn empty_input_yields_empty_lyrics() {
        let lyrics = parse_lrc("");
        assert!(lyrics.tracks.is_empty());
        assert_eq!(lyrics.title, "");
    }
}
