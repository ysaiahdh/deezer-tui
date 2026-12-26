use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::api::models::TrackData;

/// Format used to export a playlist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportFormat {
    M3U,
    Csv,
    Json,
}

impl ExportFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::M3U => "m3u",
            Self::Csv => "csv",
            Self::Json => "json",
        }
    }
}

/// Deezer URL of a track, in the same shape as the Share action.
pub fn track_url(track_id: &str) -> String {
    format!("https://www.deezer.com/track/{track_id}")
}

/// Deezer URL of an album.
pub fn album_url(album_id: &str) -> String {
    format!("https://www.deezer.com/album/{album_id}")
}

/// Deezer URL of an artist.
pub fn artist_url(artist_id: &str) -> String {
    format!("https://www.deezer.com/artist/{artist_id}")
}

/// Deezer URL of a playlist.
pub fn playlist_url(playlist_id: &str) -> String {
    format!("https://www.deezer.com/playlist/{playlist_id}")
}

/// Markdown link for a track: `[Artiste - Titre](url)`.
pub fn track_markdown(track: &TrackData) -> String {
    let url = track_url(&track.track_id);
    format!("[{} - {}]({})", track.artist, track.title, url)
}

/// Plain Deezer URL for a track (used by the `c` shortcut).
pub fn track_link(track: &TrackData) -> String {
    track_url(&track.track_id)
}

/// Export a list of tracks as M3U (UTF-8), with `#EXTM3U` and `#EXTINF`.
pub fn export_m3u(tracks: &[TrackData]) -> String {
    let mut out = String::from("#EXTM3U\n");
    for t in tracks {
        let secs = t.duration_secs();
        out.push_str(&format!("#EXTINF:{} - {},{}", t.artist, t.title, secs));
        out.push('\n');
        out.push_str(&track_url(&t.track_id));
        out.push('\n');
    }
    out
}

/// Export as CSV: `track_id,title,artist,album,duration_secs`.
pub fn export_csv(tracks: &[TrackData]) -> String {
    let mut out = String::from("track_id,title,artist,album,duration_secs\n");
    for t in tracks {
        out.push_str(&format!(
            "{},{},{},{},{}\n",
            t.track_id,
            t.title.replace(',', ";"),
            t.artist.replace(',', ";"),
            t.album.replace(',', ";"),
            t.duration_secs()
        ));
    }
    out
}

/// Export as JSON array of objects.
pub fn export_json(tracks: &[TrackData]) -> String {
    let items: Vec<serde_json::Value> = tracks
        .iter()
        .map(|t| {
            serde_json::json!({
                "track_id": t.track_id,
                "title": t.title,
                "artist": t.artist,
                "album": t.album,
                "duration_secs": t.duration_secs(),
            })
        })
        .collect();
    serde_json::to_string(&items).unwrap_or_else(|_| String::from("[]"))
}

/// Detect the import format from a file extension.
pub fn detect_format(path: &Path) -> Option<ExportFormat> {
    let ext = path.extension()?.to_str()?;
    match ext {
        "m3u" | "mlp" => Some(ExportFormat::M3U),
        "csv" => Some(ExportFormat::Csv),
        "json" => Some(ExportFormat::Json),
        _ => None,
    }
}

/// Extract track IDs from an exported file, preserving order.
pub fn import_track_ids(text: &str, format: ExportFormat) -> Vec<String> {
    match format {
        ExportFormat::M3U => extract_from_m3u(text),
        ExportFormat::Csv => extract_from_csv(text),
        ExportFormat::Json => extract_from_json(text),
    }
}

fn extract_from_m3u(text: &str) -> Vec<String> {
    let mut ids = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with("http") || trimmed.starts_with("#") {
            continue;
        }
        // https://www.deezer.com/track/<id> (optionally with /en/ prefix)
        let rest = trimmed
            .strip_prefix("https://www.deezer.com/")
            .unwrap_or(trimmed);
        let rest = rest.strip_prefix("en/").unwrap_or(rest);
        if let Some(rest) = rest.strip_prefix("track/") {
            ids.push(rest.trim_end_matches('/').to_string());
        }
    }
    ids
}

fn extract_from_csv(text: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let mut header_seen = false;
    for line in text.lines() {
        if line.starts_with("track_id") {
            header_seen = true;
            continue;
        }
        if !header_seen {
            continue;
        }
        let fields: Vec<&str> = line.split(',').collect();
        if let Some(id) = fields.first().map(|f| f.trim()) {
            if !id.is_empty() {
                ids.push(id.to_string());
            }
        }
    }
    ids
}

fn extract_from_json(text: &str) -> Vec<String> {
    let value: serde_json::Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };
    let Some(arr) = value.as_array() else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| item.get("track_id"))
        .map(|v| v.as_str().unwrap_or("").to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: u64, title: &str) -> TrackData {
        TrackData {
            track_id: format!("t-{id}"),
            title: title.to_string(),
            artist: "Artiste".into(),
            album: "Album".into(),
            duration: "180".into(),
            album_picture: String::new(),
            album_id: None,
            artist_id: Some("a-1".into()),
            track_token: None,
            md5_origin: String::new(),
            fallback: None,
            direct_stream_url: None,
            date_add: 0,
        }
    }

    #[test]
    fn m3u_export_has_header_and_inf_lines() {
        let tracks = vec![track(1, "Alive"), track(2, "The Sound of Silence")];
        let out = export_m3u(&tracks);
        assert!(out.starts_with("#EXTM3U\n"));
        assert!(out.contains("#EXTINF:Artiste - Alive,180"));
        assert!(out.contains("https://www.deezer.com/track/t-1"));
    }

    #[test]
    fn csv_export_keeps_order() {
        let tracks = vec![track(1, "First"), track(2, "Second")];
        let out = export_csv(&tracks);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[0], "track_id,title,artist,album,duration_secs");
        assert_eq!(lines[1].split(',').next(), Some("t-1"));
        assert_eq!(lines[2].split(',').next(), Some("t-2"));
    }

    #[test]
    fn json_export_is_an_array() {
        let tracks = vec![track(1, "First")];
        let out = export_json(&tracks);
        let value: serde_json::Value = serde_json::from_str(&out).unwrap();
        let arr = value.as_array().unwrap();
        assert_eq!(arr.len(), 1);
        assert_eq!(arr[0].get("track_id").and_then(|v| v.as_str()), Some("t-1"));
    }

    #[test]
    fn import_m3u_extracts_ids_in_order() {
        let text = "#EXTM3U\nhttps://www.deezer.com/track/t-1\n# comment\nhttps://www.deezer.com/en/track/t-2\n";
        let ids = import_track_ids(text, ExportFormat::M3U);
        assert_eq!(ids, vec!["t-1".to_string(), "t-2".to_string()]);
    }

    #[test]
    fn import_csv_extracts_ids_in_order() {
        let text = "track_id,title\n t-1 ,First\nt-2,Second\n";
        let ids = import_track_ids(text, ExportFormat::Csv);
        assert_eq!(ids, vec!["t-1".to_string(), "t-2".to_string()]);
    }

    #[test]
    fn import_json_extracts_ids_in_order() {
        let text = "[{\"track_id\":\"t-1\"},{\"track_id\":\"t-2\"}]";
        let ids = import_track_ids(text, ExportFormat::Json);
        assert_eq!(ids, vec!["t-1".to_string(), "t-2".to_string()]);
    }

    #[test]
    fn detect_format_by_extension() {
        assert_eq!(detect_format(Path::new("a.m3u")), Some(ExportFormat::M3U));
        assert_eq!(detect_format(Path::new("b.csv")), Some(ExportFormat::Csv));
        assert_eq!(detect_format(Path::new("c.json")), Some(ExportFormat::Json));
        assert_eq!(detect_format(Path::new("d.txt")), None);
    }
}
