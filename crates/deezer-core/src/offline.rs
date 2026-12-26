#[cfg(test)]
use std::sync::OnceLock;

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::api::models::{AlbumDetail, AudioQuality, DeezerError, PlaylistDetail, TrackData};
use crate::Config;

/// Metadata for a single offline track.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OfflineTrack {
    pub track: TrackData,
    pub quality: AudioQuality,
}

/// Persistent index of all offline content.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OfflineIndex {
    #[serde(default)]
    pub tracks: Vec<OfflineTrack>,
    #[serde(default)]
    pub albums: Vec<AlbumDetail>,
    #[serde(default)]
    pub playlists: Vec<PlaylistDetail>,
}

#[cfg(test)]
static TEST_DIR_OVERRIDE: OnceLock<std::sync::Mutex<Option<PathBuf>>> = OnceLock::new();

#[cfg(test)]
fn set_test_dir(dir: PathBuf) {
    TEST_DIR_OVERRIDE
        .get_or_init(|| std::sync::Mutex::new(None))
        .lock()
        .unwrap()
        .replace(dir);
}

#[cfg(test)]
fn test_override_dir() -> Option<PathBuf> {
    TEST_DIR_OVERRIDE
        .get_or_init(|| std::sync::Mutex::new(None))
        .lock()
        .unwrap()
        .clone()
}

impl OfflineIndex {
    /// Directory where offline data is stored.
    pub fn dir() -> Option<PathBuf> {
        Config::data_dir().map(|d| d.join("offline"))
    }

    /// Path to the index JSON file.
    fn index_path() -> Option<PathBuf> {
        Self::dir().map(|d| d.join("index.json"))
    }

    /// Directory for audio files.
    fn tracks_dir() -> Option<PathBuf> {
        #[cfg(test)]
        if let Some(d) = test_override_dir() {
            return Some(d.join("offline").join("tracks"));
        }
        Self::dir().map(|d| d.join("tracks"))
    }

    /// Load the offline index from disk, or return empty if not found.
    pub fn load() -> Self {
        let Some(path) = Self::index_path() else {
            return Self::default();
        };
        match fs::read_to_string(&path) {
            Ok(content) => serde_json::from_str(&content).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    /// Save the index to disk.
    pub fn save(&self) -> Result<(), DeezerError> {
        let dir = Self::dir()
            .ok_or_else(|| DeezerError::Api("Could not determine data directory".into()))?;
        fs::create_dir_all(&dir)
            .map_err(|e| DeezerError::Api(format!("Failed to create offline dir: {e}")))?;

        let path = dir.join("index.json");
        let content = serde_json::to_string_pretty(self)
            .map_err(|e| DeezerError::Api(format!("Failed to serialize offline index: {e}")))?;
        fs::write(&path, content)
            .map_err(|e| DeezerError::Api(format!("Failed to write offline index: {e}")))?;
        Ok(())
    }

    /// Save audio data to disk for a track.
    pub fn save_track_audio(track_id: &str, audio_data: &[u8]) -> Result<(), DeezerError> {
        let dir = Self::tracks_dir()
            .ok_or_else(|| DeezerError::Api("Could not determine data directory".into()))?;
        fs::create_dir_all(&dir)
            .map_err(|e| DeezerError::Api(format!("Failed to create tracks dir: {e}")))?;

        let path = dir.join(format!("{track_id}.audio"));
        fs::write(&path, audio_data)
            .map_err(|e| DeezerError::Api(format!("Failed to write track audio: {e}")))?;
        Ok(())
    }

    /// Load audio data from disk for a track.
    pub fn load_track_audio(track_id: &str) -> Result<Vec<u8>, DeezerError> {
        let dir = Self::tracks_dir()
            .ok_or_else(|| DeezerError::Api("Could not determine data directory".into()))?;
        let path = dir.join(format!("{track_id}.audio"));
        fs::read(&path).map_err(|e| DeezerError::Api(format!("Failed to read track audio: {e}")))
    }

    /// Remove a track's audio file from disk.
    fn remove_track_file(track_id: &str) {
        if let Some(dir) = Self::tracks_dir() {
            let _ = fs::remove_file(dir.join(format!("{track_id}.audio")));
        }
    }

    /// Check if a track is in the offline index.
    pub fn has_track(&self, track_id: &str) -> bool {
        self.tracks.iter().any(|t| t.track.track_id == track_id)
    }

    /// Add a track to the index (no-op if already present).
    pub fn add_track(&mut self, track: TrackData, quality: AudioQuality) {
        if !self.has_track(&track.track_id) {
            self.tracks.push(OfflineTrack { track, quality });
        }
    }

    /// Remove a track from the index and delete its audio file. Downloaded
    /// albums and playlists drop it too, so they never list a track whose audio
    /// is gone.
    pub fn remove_track(&mut self, track_id: &str) {
        Self::remove_track_file(track_id);
        self.tracks.retain(|t| t.track.track_id != track_id);
        for album in &mut self.albums {
            album.tracks.retain(|t| t.track_id != track_id);
            album.nb_tracks = album.tracks.len() as u64;
        }
        for playlist in &mut self.playlists {
            playlist.tracks.retain(|t| t.track_id != track_id);
            playlist.nb_tracks = playlist.tracks.len() as u64;
        }
    }

    /// Check if an album is in the offline index.
    pub fn has_album(&self, album_id: &str) -> bool {
        self.albums.iter().any(|a| a.album_id == album_id)
    }

    /// Add an album to the index (no-op if already present).
    pub fn add_album(&mut self, album: AlbumDetail) {
        if !self.has_album(&album.album_id) {
            self.albums.push(album);
        }
    }

    /// Remove an album and all its tracks from the index and disk.
    pub fn remove_album(&mut self, album_id: &str) {
        let track_ids = self
            .albums
            .iter()
            .find(|a| a.album_id == album_id)
            .map(|a| a.tracks.iter().map(|t| t.track_id.clone()).collect())
            .unwrap_or_else(Vec::new);
        self.albums.retain(|a| a.album_id != album_id);
        for track_id in &track_ids {
            self.remove_orphan_track(track_id);
        }
    }

    /// Check if a playlist is in the offline index.
    pub fn has_playlist(&self, playlist_id: &str) -> bool {
        self.playlists.iter().any(|p| p.playlist_id == playlist_id)
    }

    /// Add a playlist to the index, replacing any previous copy so a re-download
    /// picks up tracks added from another device.
    pub fn add_playlist(&mut self, playlist: PlaylistDetail) {
        self.playlists
            .retain(|p| p.playlist_id != playlist.playlist_id);
        self.playlists.push(playlist);
    }

    /// Remove a playlist and its tracks from the index and disk.
    pub fn remove_playlist(&mut self, playlist_id: &str) {
        let track_ids = self
            .playlists
            .iter()
            .find(|p| p.playlist_id == playlist_id)
            .map(|p| p.tracks.iter().map(|t| t.track_id.clone()).collect())
            .unwrap_or_else(Vec::new);
        self.playlists.retain(|p| p.playlist_id != playlist_id);
        for track_id in &track_ids {
            self.remove_orphan_track(track_id);
        }
    }

    /// Drop a track from the index and disk unless another offline album or
    /// playlist still needs it.
    fn remove_orphan_track(&mut self, track_id: &str) {
        let still_used = self
            .albums
            .iter()
            .any(|a| a.tracks.iter().any(|t| t.track_id == track_id))
            || self
                .playlists
                .iter()
                .any(|p| p.tracks.iter().any(|t| t.track_id == track_id));
        if still_used {
            return;
        }
        Self::remove_track_file(track_id);
        self.tracks.retain(|t| t.track.track_id != track_id);
    }

    /// Get all offline track IDs (for UI indicators).
    pub fn track_ids(&self) -> Vec<String> {
        self.tracks
            .iter()
            .map(|t| t.track.track_id.clone())
            .collect()
    }

    /// Total size in bytes of the offline audio files on disk.
    pub fn total_bytes(&self) -> u64 {
        let Some(dir) = Self::tracks_dir() else {
            return 0;
        };
        let mut total = 0u64;
        let Ok(entries) = fs::read_dir(&dir) else {
            return total;
        };
        for entry in entries {
            let Ok(entry) = entry else { continue };
            let name = entry.file_name();
            if name.to_string_lossy().ends_with(".audio") {
                if let Ok(meta) = entry.metadata() {
                    total += meta.len();
                }
            }
        }
        total
    }

    /// Enforce a disk budget with an LRU eviction of the oldest audio files.
    /// `limit` is the configured `offline_max_bytes`. Never fails hard: it just
    /// trims what no longer fits, oldest first.
    pub fn enforce_size_limit(&mut self, limit: u64) -> Result<(), DeezerError> {
        let Some(dir) = Self::tracks_dir() else {
            return Err(DeezerError::Api(
                "Could not determine data directory".into(),
            ));
        };

        // Track each offline track by its audio file mtime (oldest first).
        let mut ranked: Vec<(std::time::SystemTime, String)> = self
            .tracks
            .iter()
            .filter_map(|t| {
                let id = t.track.track_id.clone();
                let path = dir.join(format!("{id}.audio"));
                match std::fs::metadata(&path) {
                    Ok(m) => Some((m.modified().unwrap_or(std::time::UNIX_EPOCH), id)),
                    Err(_) => None,
                }
            })
            .collect();
        ranked.sort_by_key(|entry| entry.0);

        let mut total = self.total_bytes();
        while total > limit && !ranked.is_empty() {
            let (_, track_id) = ranked.remove(0);
            self.remove_track(&track_id);
            total = self.total_bytes();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write_track(dir: &std::path::Path, id: &str) -> u64 {
        let tracks = dir.join("offline").join("tracks");
        let path = tracks.join(format!("{id}.audio"));
        fs::write(&path, vec![0u8; 100]).unwrap();
        std::fs::metadata(&path).unwrap().len()
    }

    #[test]
    fn total_bytes_and_lru_eviction() {
        let dir =
            std::env::temp_dir().join(format!("deezer-tui-offline-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("offline").join("tracks")).unwrap();
        set_test_dir(dir.clone());

        // Two tracks, 100 bytes each.
        let mut idx = OfflineIndex {
            tracks: Vec::new(),
            albums: Vec::new(),
            playlists: Vec::new(),
        };
        for id in ["old", "new"] {
            idx.tracks.push(OfflineTrack {
                track: track(id),
                quality: AudioQuality::Mp3_128,
            });
        }
        let _ = write_track(&dir, "old");
        let _ = write_track(&dir, "new");

        assert_eq!(idx.total_bytes(), 200);
        // Budget of 150 bytes evicts the oldest track.
        idx.enforce_size_limit(150).unwrap();
        assert_eq!(idx.tracks.len(), 1);
        assert!(idx.has_track("new"));
        assert_eq!(idx.total_bytes(), 100);
    }

    fn track(id: &str) -> TrackData {
        TrackData {
            track_id: id.into(),
            title: id.to_string(),
            artist: "A".into(),
            album: "Album".into(),
            duration: "3:00".into(),
            album_picture: String::new(),
            album_id: None,
            artist_id: None,
            direct_stream_url: None,
            track_token: None,
            md5_origin: String::new(),
            fallback: None,
            date_add: 0,
        }
    }
}
