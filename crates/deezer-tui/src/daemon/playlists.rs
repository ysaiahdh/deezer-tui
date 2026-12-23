use super::*;

impl Daemon {
    /// Apply a delta to a playlist's track count in cached `self.playlists` and
    /// in any visible DisplayItem lists (col3 = plain track count).
    pub(super) fn adjust_playlist_count(&mut self, playlist_id: &str, delta: i64) {
        for pl in self.playlists.iter_mut() {
            if pl.playlist_id == playlist_id {
                pl.nb_songs = (pl.nb_songs as i64 + delta).max(0) as u64;
            }
        }
        let bump = |items: &mut [DisplayItem]| {
            for it in items.iter_mut() {
                if it.playlist_id.as_deref() == Some(playlist_id) {
                    let new_count = it
                        .col3
                        .split_whitespace()
                        .next()
                        .and_then(|n| n.parse::<i64>().ok())
                        .map(|n| (n + delta).max(0))
                        .unwrap_or(0);
                    it.col3 = new_count.to_string();
                }
            }
        };
        bump(&mut self.search_display);
        bump(&mut self.favorites_display);
    }

    /// Set a playlist's track count to an authoritative value (e.g. from a
    /// freshly-fetched `PlaylistDetail`), everywhere it's cached or displayed —
    /// unlike `adjust_playlist_count`, this also updates the on-disk favorites
    /// cache, so counts stay correct after a track was added/removed from
    /// another device rather than just after a local add/remove.
    pub(super) fn set_playlist_track_count(&mut self, playlist_id: &str, count: usize) {
        for pl in self.playlists.iter_mut() {
            if pl.playlist_id == playlist_id {
                pl.nb_songs = count as u64;
            }
        }
        let set = |items: &mut [DisplayItem]| {
            for it in items.iter_mut() {
                if it.playlist_id.as_deref() == Some(playlist_id) {
                    it.col3 = count.to_string();
                }
            }
        };
        set(&mut self.search_display);
        set(&mut self.favorites_display);
        if let Some(ref mut cached) = self.favorites_cache.playlists {
            set(cached);
        }
    }

    pub(super) fn start_load_playlists(&mut self) {
        if self.is_offline {
            return;
        }
        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();
        tokio::spawn(async move {
            let client = client.lock().await;
            match client.get_user_playlists_raw().await {
                Ok(playlists) => {
                    let _ = tx.send(AsyncResult::PlaylistsReady(playlists));
                }
                Err(e) => {
                    let _ = tx.send(AsyncResult::PlaylistsError(e.to_string()));
                }
            }
        });
    }

    pub(super) fn start_add_to_playlist(&mut self, playlist_id: String, track_id: String) {
        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();
        tokio::spawn(async move {
            let client = client.lock().await;
            match client
                .add_to_playlist(&playlist_id, &[track_id.as_str()])
                .await
            {
                Ok(()) => {
                    let _ = tx.send(AsyncResult::AddedToPlaylist(playlist_id));
                }
                Err(DeezerError::TrackAlreadyInPlaylist) => {
                    let _ = tx.send(AsyncResult::AlreadyInPlaylist);
                }
                Err(e) => {
                    let _ = tx.send(AsyncResult::AddToPlaylistError(e.to_string()));
                }
            }
        });
    }

    pub(super) fn start_remove_from_playlist(&mut self, playlist_id: String, track_id: String) {
        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();
        tokio::spawn(async move {
            let client = client.lock().await;
            match client
                .remove_from_playlist(&playlist_id, &[track_id.as_str()])
                .await
            {
                Ok(()) => {
                    let _ = tx.send(AsyncResult::RemovedFromPlaylist {
                        playlist_id,
                        track_id,
                    });
                }
                Err(e) => {
                    let _ = tx.send(AsyncResult::RemoveFromPlaylistError(e.to_string()));
                }
            }
        });
    }

    pub(super) fn start_create_playlist_and_add(&mut self, title: String, track_id: String) {
        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();
        tokio::spawn(async move {
            let client = client.lock().await;
            match client.create_playlist(&title).await {
                Ok(playlist_id) => match client
                    .add_to_playlist(&playlist_id, &[track_id.as_str()])
                    .await
                {
                    Ok(()) => {
                        let _ = tx.send(AsyncResult::PlaylistCreatedAndAdded { playlist_id });
                    }
                    Err(DeezerError::TrackAlreadyInPlaylist) => {
                        let _ = tx.send(AsyncResult::AlreadyInPlaylist);
                    }
                    Err(e) => {
                        let _ = tx.send(AsyncResult::AddToPlaylistError(e.to_string()));
                    }
                },
                Err(e) => {
                    let _ = tx.send(AsyncResult::PlaylistCreatedError(e.to_string()));
                }
            }
        });
    }

    pub(super) fn start_rename_playlist(&mut self, playlist_id: String, new_title: String) {
        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();
        tokio::spawn(async move {
            let client = client.lock().await;
            match client.rename_playlist(&playlist_id, &new_title).await {
                Ok(()) => {
                    let _ = tx.send(AsyncResult::PlaylistRenamed {
                        playlist_id,
                        new_title,
                    });
                }
                Err(e) => {
                    let _ = tx.send(AsyncResult::PlaylistRenameError(e.to_string()));
                }
            }
        });
    }

    pub(super) fn start_delete_playlist(&mut self, playlist_id: String) {
        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();
        tokio::spawn(async move {
            let client = client.lock().await;
            match client.delete_playlist(&playlist_id).await {
                Ok(()) => {
                    let _ = tx.send(AsyncResult::PlaylistDeleted(playlist_id));
                }
                Err(e) => {
                    let _ = tx.send(AsyncResult::PlaylistDeleteError(e.to_string()));
                }
            }
        });
    }

    pub(super) fn start_load_playlist_detail(&mut self, playlist_id: String) {
        if self.is_offline {
            self.status_msg = Some(t().no_internet.into());
            return;
        }

        // Cache hit: serve immediately without a network call, then refresh
        // in the background so stale content (e.g. tracks added from another
        // device) eventually shows up without a jarring reload.
        let background = self
            .favorites_cache
            .playlist_details
            .get(&playlist_id)
            .cloned()
            .is_some_and(|cached| {
                self.status_msg =
                    Some(t().fmt_playlist_tracks_status(&cached.title, cached.tracks.len()));
                self.playlist_detail = Some(cached);
                self.playlist_detail_selected = 0;
                self.playlist_detail_loading = false;
                true
            });

        if !background {
            self.playlist_detail_loading = true;
            self.playlist_detail = None;
            self.playlist_detail_selected = 0;
            self.status_msg = Some(t().status_loading_playlist.into());
        }

        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();
        tokio::spawn(async move {
            let client = client.lock().await;
            match client.get_playlist_detail(&playlist_id).await {
                Ok(detail) => {
                    let _ = tx.send(AsyncResult::PlaylistDetailReady { detail, background });
                }
                Err(e) => {
                    let _ = tx.send(AsyncResult::PlaylistDetailError {
                        err: e.to_string(),
                        background,
                    });
                }
            }
        });
    }
}
