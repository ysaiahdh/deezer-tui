use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::api::models::DeezerError;
use crate::Config;

/// Local blocklist for recommendations (Flow / Mix): titles or artists the
/// user asked to never see again. Stored as JSON in the data directory.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Blocklist {
    pub artists: Vec<String>,
    pub tracks: Vec<String>,
}

impl Blocklist {
    /// Path of the blocklist file.
    fn path() -> Option<PathBuf> {
        Config::data_dir().map(|d| d.join("blocked.json"))
    }

    /// Load the blocklist from disk (empty when missing or invalid).
    pub fn load() -> Self {
        let Some(path) = Self::path() else {
            return Self::default();
        };
        match fs::read_to_string(&path) {
            Ok(content) => serde_json::from_str(&content).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    /// Persist the blocklist.
    pub fn save(&self) -> Result<(), DeezerError> {
        let Some(path) = Self::path() else {
            return Err(DeezerError::Api(
                "Could not determine data directory".into(),
            ));
        };
        fs::create_dir_all(path.parent().unwrap_or(&Config::data_dir().unwrap()))
            .map_err(|e| DeezerError::Api(format!("Failed to create blocklist dir: {e}")))?;
        let content = serde_json::to_string(self)
            .map_err(|e| DeezerError::Api(format!("Failed to serialize blocklist: {e}")))?;
        fs::write(&path, content)
            .map_err(|e| DeezerError::Api(format!("Failed to write blocklist: {e}")))
    }

    /// Ban an artist from recommendations.
    pub fn ban_artist(&mut self, artist_id: &str) -> bool {
        if self.artists.iter().any(|a| a == artist_id) {
            return false;
        }
        self.artists.push(artist_id.to_string());
        let _ = self.save();
        true
    }

    /// Ban a track from recommendations.
    pub fn ban_track(&mut self, track_id: &str) -> bool {
        if self.tracks.iter().any(|t| t == track_id) {
            return false;
        }
        self.tracks.push(track_id.to_string());
        let _ = self.save();
        true
    }

    /// Whether an artist is banned.
    pub fn is_banned_artist(&self, artist_id: &str) -> bool {
        self.artists.iter().any(|a| a == artist_id)
    }

    /// Whether a track is banned.
    pub fn is_banned_track(&self, track_id: &str) -> bool {
        self.tracks.iter().any(|t| t == track_id)
    }
}
