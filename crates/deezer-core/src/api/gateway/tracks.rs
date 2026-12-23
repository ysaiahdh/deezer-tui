use super::*;

impl DeezerClient {
    /// Report that a track was played, so it shows up in the user's
    /// listening history. Mirrors what the web player sends after ~30s.
    pub async fn log_listen(
        &self,
        track_id: &str,
        format: &str,
        ctxt_id: &str,
        ctxt_type: &str,
    ) -> Result<(), DeezerError> {
        let ts_listen = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let track_num: serde_json::Value = parse_id(track_id);
        let ctxt_num: serde_json::Value = parse_id(ctxt_id);
        let params = json!({
            "params": {
                "ts_listen": ts_listen,
                "type": 0,
                "stat": { "seek": 0, "pause": 0, "sync": 1 },
                "media": { "id": track_num, "type": "song", "format": format },
                "ctxt": { "id": ctxt_num, "t": ctxt_type },
            }
        });
        self.gw_call_void("log.listen", params).await
    }

    /// Get full track data by song ID (includes TRACK_TOKEN and MD5_ORIGIN).
    pub async fn get_track(&self, song_id: &str) -> Result<TrackData, DeezerError> {
        let params = json!({ "sng_id": song_id });
        let results = self.gw_call("song.getData", params).await?;

        if song_id.starts_with('-') {
            debug!(track_id = %song_id, payload = %results, "song.getData (user-uploaded)");
        }

        let track: TrackData = serde_json::from_value(results)
            .map_err(|e| DeezerError::Api(format!("Failed to parse track data: {e}")))?;

        if let Some(ref fb) = track.fallback {
            debug!(track_id = %track.track_id, fallback_id = %fb.track_id, "Track has FALLBACK");
        }

        Ok(track)
    }

    /// Get multiple tracks at once (includes TRACK_TOKEN and MD5_ORIGIN).
    pub async fn get_tracks(&self, song_ids: &[&str]) -> Result<Vec<TrackData>, DeezerError> {
        let sng_ids: Vec<serde_json::Value> = song_ids
            .iter()
            .filter_map(|id| id.parse::<u64>().ok().map(|n| json!(n)))
            .collect();

        let params = json!({ "sng_ids": sng_ids });
        let results = self.gw_call("song.getListData", params).await?;

        let data = results
            .get("data")
            .ok_or_else(|| DeezerError::Api("Missing 'data' in track list response".into()))?;

        serde_json::from_value(data.clone())
            .map_err(|e| DeezerError::Api(format!("Failed to parse track list: {e}")))
    }

    /// Ensure a TrackData has a TRACK_TOKEN (fetch from song.getData if missing).
    pub async fn ensure_track_token(&self, track: &TrackData) -> Result<TrackData, DeezerError> {
        if track.has_track_token() {
            Ok(track.clone())
        } else {
            debug!(track_id = %track.track_id, "Fetching full track data (missing TRACK_TOKEN)");
            self.get_track(&track.track_id).await
        }
    }
}
