use super::*;

impl DeezerClient {
    /// Get the list of radio stations from the Deezer public API.
    pub async fn get_radios(&self) -> Result<Vec<super::models::RadioData>, DeezerError> {
        let resp: serde_json::Value = self
            .http
            .get("https://api.deezer.com/radio")
            .send()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?
            .json()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?;

        let data = resp
            .get("data")
            .and_then(|d| d.as_array())
            .ok_or_else(|| DeezerError::Api("Missing 'data' in radios response".into()))?;

        let radios: Vec<super::models::RadioData> = data
            .iter()
            .filter_map(|entry| serde_json::from_value(entry.clone()).ok())
            .collect();

        Ok(radios)
    }

    /// Get tracks for a specific radio station from the Deezer public API.
    pub async fn get_radio_tracks(&self, radio_id: u64) -> Result<Vec<TrackData>, DeezerError> {
        let url = format!("https://api.deezer.com/radio/{}/tracks", radio_id);
        let resp: serde_json::Value = self
            .http
            .get(&url)
            .send()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?
            .json()
            .await
            .map_err(|e| DeezerError::Http(e.to_string()))?;

        let data = resp
            .get("data")
            .and_then(|d| d.as_array())
            .ok_or_else(|| DeezerError::Api("Missing 'data' in radio tracks response".into()))?;

        // The public API returns tracks in a different format than gw-light.
        // Extract track IDs and fetch full data via gw-light.
        let track_ids: Vec<String> = data
            .iter()
            .filter_map(|t| t.get("id").and_then(|v| v.as_u64()).map(|v| v.to_string()))
            .collect();

        let track_id_refs: Vec<&str> = track_ids.iter().map(|s| s.as_str()).collect();
        if track_id_refs.is_empty() {
            return Ok(Vec::new());
        }

        self.get_tracks(&track_id_refs).await
    }

    /// Get a smart radio mix inspired by a track.
    pub async fn get_smart_radio(&self, song_id: &str) -> Result<Vec<TrackData>, DeezerError> {
        let params = json!({ "SNG_ID": song_id });
        let results = self.gw_call("song.getSearchTrackMix", params).await?;

        let data = results
            .get("data")
            .ok_or_else(|| DeezerError::Api("Missing 'data' in smart radio response".into()))?;

        serde_json::from_value(data.clone())
            .map_err(|e| DeezerError::Api(format!("Failed to parse smart radio: {e}")))
    }

    /// Get the catalog of "mood" Flow configurations (Happy, Chill, Workout, â€¦).
    /// Queries pipe.deezer.com GraphQL via `me { flowConfigs { moods { â€¦ } } }`.
    /// Falls back to a hardcoded list of mood radios if the call fails.
    pub async fn get_moods(&self) -> Result<Vec<MoodItem>, DeezerError> {
        let query = r#"{ me { flowConfigs { moods { edges { node { id title } } } } } }"#;

        let data = self.graphql_call(query).await?;
        // Temporary diagnostic dump: full GraphQL response written to /tmp.
        let _ = std::fs::write(
            "/tmp/deezer-moods-debug.json",
            serde_json::to_string_pretty(&data).unwrap_or_default(),
        );
        let mut moods = Vec::new();
        if let Some(edges) = data
            .pointer("/me/flowConfigs/moods/edges")
            .and_then(|v| v.as_array())
        {
            for edge in edges {
                let id = edge
                    .pointer("/node/id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let title = edge
                    .pointer("/node/title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                if !id.is_empty() && !title.is_empty() {
                    moods.push(MoodItem {
                        id,
                        title,
                        target: String::new(),
                        radio_id: None,
                    });
                }
            }
        }
        if moods.is_empty() {
            debug!("GraphQL moods returned no entries, using hardcoded fallback");
            return Ok(hardcoded_moods());
        }
        Ok(moods)
    }

    /// Resolve a mood into a track list to play.
    /// Queries `flowConfig(flowConfigId: <id>) { tracks { track { id } } }`,
    /// then fetches full track data via gw-light.
    /// If the mood has a `radio_id` (hardcoded fallback path), uses that directly.
    pub async fn get_mood_tracks(&self, mood: &MoodItem) -> Result<Vec<TrackData>, DeezerError> {
        // Hardcoded fallback path: mood maps to a radio ID.
        if let Some(rid) = mood.radio_id {
            return self.get_radio_tracks(rid).await;
        }

        if mood.id.is_empty() {
            return Err(DeezerError::Api("Mood has no id".into()));
        }

        // Escape the ID for embedding in the GraphQL query string.
        let escaped_id = mood.id.replace('\\', "\\\\").replace('"', "\\\"");
        let query = format!(
            r#"{{ flowConfig(flowConfigId: "{escaped_id}") {{ tracks {{ track {{ id }} }} }} }}"#
        );

        let data = self.graphql_call(&query).await?;

        let track_ids: Vec<String> = data
            .pointer("/flowConfig/tracks")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|t| {
                        t.pointer("/track/id")
                            .and_then(|v| v.as_str())
                            .map(String::from)
                    })
                    .collect()
            })
            .unwrap_or_default();

        if track_ids.is_empty() {
            return Err(DeezerError::Api("No tracks in mood Flow config".into()));
        }

        let refs: Vec<&str> = track_ids.iter().map(String::as_str).collect();
        self.get_tracks(&refs).await
    }

    /// Get the user's personalized Flow (Deezer Flow).
    pub async fn get_flow(&self) -> Result<Vec<TrackData>, DeezerError> {
        let session = self
            .session
            .as_ref()
            .ok_or_else(|| DeezerError::Auth("Not authenticated".into()))?;

        let params = json!({ "user_id": session.user_id });
        let results = self.gw_call("radio.getUserRadio", params).await?;

        let data = results
            .get("data")
            .ok_or_else(|| DeezerError::Api("Missing 'data' in flow response".into()))?;

        serde_json::from_value(data.clone())
            .map_err(|e| DeezerError::Api(format!("Failed to parse flow: {e}")))
    }
}

/// Fallback list of mood radios used when `page.get` is unavailable or empty.
/// IDs are Deezer "smart radio" station IDs that play mood-fitting music.
fn hardcoded_moods() -> Vec<MoodItem> {
    let entries: &[(&str, u64)] = &[
        ("Chill", 132),
        ("Workout", 75),
        ("Pop", 137),
        ("Rock", 152),
        ("Electro", 144),
        ("Hip Hop", 116),
        ("Latin", 84),
        ("R&B", 153),
        ("Reggae", 117),
        ("Indie", 113),
    ];
    entries
        .iter()
        .map(|(title, rid)| MoodItem {
            id: rid.to_string(),
            title: (*title).to_string(),
            target: String::new(),
            radio_id: Some(*rid),
        })
        .collect()
}

// â”€â”€ Chart-API parsers (public API uses lowercase fields, distinct from gw-light) â”€â”€
