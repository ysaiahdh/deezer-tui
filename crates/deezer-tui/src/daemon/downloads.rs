use super::*;

impl Daemon {
    /// Enforce the configured offline disk budget after new audio files were
    /// added to the index: evicts the oldest tracks and saves the index when
    /// anything was removed.
    pub(super) fn enforce_offline_limit(&mut self) {
        let limit = self.config.offline_max_bytes;
        let before: Vec<String> = self
            .offline_index
            .tracks
            .iter()
            .map(|t| t.track.track_id.clone())
            .collect();
        if let Err(e) = self.offline_index.enforce_size_limit(limit) {
            warn!(
                err = %e,
                limit_bytes = limit,
                "failed to enforce offline storage limit"
            );
            return;
        }
        let evicted: Vec<String> = before
            .into_iter()
            .filter(|id| !self.offline_index.has_track(id))
            .collect();
        if !evicted.is_empty() {
            warn!(
                count = evicted.len(),
                limit_bytes = limit,
                evicted = ?evicted,
                "offline storage limit reached: evicted oldest tracks"
            );
            let _ = self.offline_index.save();
        }
    }

    pub(super) fn start_download_offline(&mut self, track: TrackData) {
        if self.is_offline {
            self.status_msg = Some(t().no_internet.into());
            return;
        }
        if self.offline_index.has_track(&track.track_id) {
            self.status_msg = Some(t().status_track_saved_offline.into());
            return;
        }

        let Some(master_key) = self.master_key else {
            self.status_msg = Some(t().status_player_not_ready.into());
            return;
        };

        self.offline_loading = true;
        self.status_msg = Some(t().status_downloading_track.into());

        let client = Arc::clone(&self.client);
        let cdn_http = self.cdn_http.clone();
        let tx = self.async_tx.clone();
        let quality = self.config.quality;

        tokio::spawn(async move {
            // Ensure we have a track token
            let track = {
                let client = client.lock().await;
                match client.ensure_track_token(&track).await {
                    Ok(t) => t,
                    Err(e) => {
                        let _ = tx.send(AsyncResult::OfflineTrackSaveError(e.to_string()));
                        return;
                    }
                }
            };

            // Get stream URL
            let (url, actual_quality) = {
                let client = client.lock().await;
                match client.get_stream_url(&track, quality).await {
                    Ok(r) => r,
                    Err(e) => {
                        let _ = tx.send(AsyncResult::OfflineTrackSaveError(e.to_string()));
                        return;
                    }
                }
            };

            // Download and decrypt
            match deezer_core::player::stream::download_and_decrypt(
                &url,
                &track.track_id,
                &master_key,
                &cdn_http,
            )
            .await
            {
                Ok(audio_data) => {
                    // Save to disk
                    if let Err(e) = OfflineIndex::save_track_audio(&track.track_id, &audio_data) {
                        let _ = tx.send(AsyncResult::OfflineTrackSaveError(e.to_string()));
                        return;
                    }
                    let _ = tx.send(AsyncResult::OfflineTrackSaved {
                        track,
                        quality: actual_quality,
                    });
                }
                Err(e) => {
                    let _ = tx.send(AsyncResult::OfflineTrackSaveError(e.to_string()));
                }
            }
        });
    }

    pub(super) fn start_download_album_offline(&mut self, album_id: String) {
        if self.is_offline {
            self.status_msg = Some(t().no_internet.into());
            return;
        }
        if self.offline_index.has_album(&album_id) {
            self.status_msg = Some(t().status_album_saved_offline.into());
            return;
        }

        let Some(master_key) = self.master_key else {
            self.status_msg = Some(t().status_player_not_ready.into());
            return;
        };

        self.offline_loading = true;
        self.status_msg = Some(t().status_downloading_track.into());

        let client = Arc::clone(&self.client);
        let cdn_http = self.cdn_http.clone();
        let tx = self.async_tx.clone();
        let quality = self.config.quality;

        tokio::spawn(async move {
            // First fetch album detail
            let detail = {
                let client = client.lock().await;
                match client.get_album_detail(&album_id).await {
                    Ok(d) => d,
                    Err(e) => {
                        let _ = tx.send(AsyncResult::OfflineAlbumSaveError(e.to_string()));
                        return;
                    }
                }
            };

            // Download each track
            for track in &detail.tracks {
                let track = {
                    let client = client.lock().await;
                    match client.ensure_track_token(track).await {
                        Ok(t) => t,
                        Err(_) => continue,
                    }
                };

                let (url, _actual_quality) = {
                    let client = client.lock().await;
                    match client.get_stream_url(&track, quality).await {
                        Ok(r) => r,
                        Err(_) => continue,
                    }
                };

                match deezer_core::player::stream::download_and_decrypt(
                    &url,
                    &track.track_id,
                    &master_key,
                    &cdn_http,
                )
                .await
                {
                    Ok(audio_data) => {
                        let _ = OfflineIndex::save_track_audio(&track.track_id, &audio_data);
                    }
                    Err(_) => continue,
                }
            }

            let _ = tx.send(AsyncResult::OfflineAlbumSaved { album: detail });
        });
    }

    pub(super) fn start_download_playlist_offline(&mut self, playlist_id: String) {
        if self.is_offline {
            self.status_msg = Some(t().no_internet.into());
            return;
        }

        let Some(master_key) = self.master_key else {
            self.status_msg = Some(t().status_player_not_ready.into());
            return;
        };

        self.offline_loading = true;
        self.status_msg = Some(t().fmt_download_progress(0));

        let client = Arc::clone(&self.client);
        let cdn_http = self.cdn_http.clone();
        let tx = self.async_tx.clone();
        let quality = self.config.quality;

        tokio::spawn(async move {
            // First fetch playlist detail (tracks list)
            let detail = {
                let client = client.lock().await;
                match client.get_playlist_detail(&playlist_id).await {
                    Ok(d) => d,
                    Err(e) => {
                        let _ = tx.send(AsyncResult::OfflinePlaylistSaveError(e.to_string()));
                        return;
                    }
                }
            };

            // Download each track, reporting progress as a percentage. Tracks
            // that fail are skipped but still count towards progress.
            let total = detail.tracks.len();
            for (i, track) in detail.tracks.iter().enumerate() {
                'track: {
                    let track = {
                        let client = client.lock().await;
                        match client.ensure_track_token(track).await {
                            Ok(t) => t,
                            Err(_) => break 'track,
                        }
                    };

                    let (url, _actual_quality) = {
                        let client = client.lock().await;
                        match client.get_stream_url(&track, quality).await {
                            Ok(r) => r,
                            Err(_) => break 'track,
                        }
                    };

                    if let Ok(audio_data) = deezer_core::player::stream::download_and_decrypt(
                        &url,
                        &track.track_id,
                        &master_key,
                        &cdn_http,
                    )
                    .await
                    {
                        let _ = OfflineIndex::save_track_audio(&track.track_id, &audio_data);
                    }
                }

                let percent = ((i + 1) * 100 / total.max(1)) as u8;
                let _ = tx.send(AsyncResult::OfflineDownloadProgress { percent });
            }

            let _ = tx.send(AsyncResult::OfflinePlaylistSaved { playlist: detail });
        });
    }

    pub(super) fn start_play_offline_track(&mut self, track: TrackData) {
        self.track_generation += 1;
        let generation = self.track_generation;
        self.listen_logged_for = None;
        self.stats_logged_for = None;

        if let Ok(mut state) = self.player_state.lock() {
            state.status = PlaybackStatus::Loading;
            state.current_track = Some(track.clone());
            state.duration_secs = track.duration_secs();
            state.position_secs = 0;
        }

        self.status_msg = Some(t().loading.into());

        let tx = self.async_tx.clone();
        let track_id = track.track_id.clone();

        // Load audio from disk in a blocking task
        tokio::spawn(async move {
            match OfflineIndex::load_track_audio(&track_id) {
                Ok(audio_data) => {
                    let _ = tx.send(AsyncResult::TrackReady {
                        audio_data: audio_data.into(),
                        track,
                        quality: AudioQuality::Mp3_128, // actual quality stored in index
                        generation,
                    });
                }
                Err(e) => {
                    let _ = tx.send(AsyncResult::TrackFetchError {
                        err: e.to_string(),
                        generation,
                    });
                }
            }
        });
    }
}
