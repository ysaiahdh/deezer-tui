use super::*;

impl Daemon {
    /// Drop the API response cache and reload the requested view from Deezer.
    pub(super) fn start_invalidate_cache(&mut self, target: crate::protocol::RefreshTarget) {
        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();
        tokio::spawn(async move {
            client.lock().await.invalidate_cache();
            let _ = tx.send(AsyncResult::CacheInvalidated { target });
        });
    }

    /// Reload `target` once the API cache has been dropped.
    pub(super) fn apply_cache_invalidation(&mut self, target: crate::protocol::RefreshTarget) {
        use crate::protocol::RefreshTarget;
        match target {
            RefreshTarget::Album { album_id } => self.start_load_album_detail(album_id),
            RefreshTarget::Artist { artist_id } => self.start_load_artist_detail(artist_id),
            RefreshTarget::Playlist { playlist_id } => {
                // Drop the favorites cache copy too so the reload truly hits
                // the API instead of being served from disk.
                if self.playlist_details_remove(&playlist_id) {
                    self.favorites_cache.save();
                }
                self.start_load_playlist_detail(playlist_id);
            }
            RefreshTarget::Genre { genre_id, name } => {
                self.start_load_genre_detail(genre_id, name);
            }
            RefreshTarget::CurrentView => self.refresh_current_view(),
        }
    }

    fn playlist_details_remove(&mut self, playlist_id: &str) -> bool {
        self.favorites_cache
            .playlist_details
            .remove(playlist_id)
            .is_some()
    }

    /// Reload the view currently shown by the daemon (global F5).
    fn refresh_current_view(&mut self) {
        use crate::protocol::NavOverlay;
        match self.nav_overlay.clone() {
            Some(NavOverlay::AlbumDetail { .. }) => {
                if let Some(album_id) = self.album_detail.as_ref().map(|d| d.album_id.clone()) {
                    self.start_load_album_detail(album_id);
                }
            }
            Some(NavOverlay::ArtistDetail) => {
                if let Some(artist_id) = self.artist_detail.as_ref().map(|d| d.artist_id.clone()) {
                    self.start_load_artist_detail(artist_id);
                }
            }
            Some(NavOverlay::PlaylistDetail) => {
                if let Some(playlist_id) =
                    self.playlist_detail.as_ref().map(|d| d.playlist_id.clone())
                {
                    if self.playlist_details_remove(&playlist_id) {
                        self.favorites_cache.save();
                    }
                    self.start_load_playlist_detail(playlist_id);
                }
            }
            Some(NavOverlay::GenreDetail) => {
                if let Some((genre_id, name)) = self
                    .genre_detail
                    .as_ref()
                    .map(|d| (d.genre_id, d.name.clone()))
                {
                    self.start_load_genre_detail(genre_id, name);
                }
            }
            None => match self.active_tab {
                ActiveTab::Search => {
                    if !self.last_search_query.is_empty() {
                        self.start_search(self.last_search_query.clone());
                    }
                }
                ActiveTab::Favorites => self.refresh_favorites_category(),
                ActiveTab::Explore => match self.explore_category {
                    ExploreCategory::Moods => {
                        self.moods.clear();
                        self.start_load_moods();
                    }
                    ExploreCategory::Categories => self.start_load_genres(),
                    ExploreCategory::Radios => self.start_load_radios(),
                },
                ActiveTab::Downloads => {
                    self.offline_index = OfflineIndex::load();
                }
            },
        }
    }

    pub(super) fn start_search(&mut self, query: String) {
        if self.is_offline {
            self.status_msg = Some(t().no_internet.into());
            return;
        }
        // Persist the query in the recent-search history (served from the
        // favorites cache file on startup).
        if self.favorites_cache.push_recent_search(&query) {
            self.favorites_cache.save();
        }
        self.search_loading = true;
        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();
        let category = self.search_category;
        let api_key = category.api_key().to_string();

        if category == SearchCategory::All {
            tokio::spawn(async move {
                let client = client.lock().await;
                match client.search_all(&query).await {
                    Ok(items) => {
                        let _ = tx.send(AsyncResult::SearchDisplayResults(items));
                    }
                    Err(e) => {
                        let _ = tx.send(AsyncResult::SearchError(e.to_string()));
                    }
                }
            });
        } else if category == SearchCategory::Track {
            // Track search: populate both search_results (for playback) and search_display
            tokio::spawn(async move {
                let client = client.lock().await;
                match client.search(&query).await {
                    Ok(results) => {
                        let _ = tx.send(AsyncResult::SearchResults(results.data));
                    }
                    Err(e) => {
                        let _ = tx.send(AsyncResult::SearchError(e.to_string()));
                    }
                }
            });
        } else {
            // Non-track search: only populate search_display
            tokio::spawn(async move {
                let client = client.lock().await;
                match client.search_category(&query, &api_key).await {
                    Ok(items) => {
                        let _ = tx.send(AsyncResult::SearchDisplayResults(items));
                    }
                    Err(e) => {
                        let _ = tx.send(AsyncResult::SearchError(e.to_string()));
                    }
                }
            });
        }
    }

    pub(super) fn start_load_album_detail(&mut self, album_id: String) {
        if self.is_offline {
            self.status_msg = Some(t().no_internet.into());
            return;
        }
        self.album_detail_loading = true;
        self.album_detail = None;
        self.album_detail_selected = 0;
        self.status_msg = Some(t().status_loading_album.into());
        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();
        tokio::spawn(async move {
            let client = client.lock().await;
            match client.get_album_detail(&album_id).await {
                Ok(detail) => {
                    let _ = tx.send(AsyncResult::AlbumDetailReady(detail));
                }
                Err(e) => {
                    let _ = tx.send(AsyncResult::AlbumDetailError(e.to_string()));
                }
            }
        });
    }

    pub(super) fn start_load_artist_detail(&mut self, artist_id: String) {
        if self.is_offline {
            self.status_msg = Some(t().no_internet.into());
            return;
        }
        self.artist_detail_loading = true;
        self.artist_detail = None;
        self.artist_detail_selected = 0;
        self.artist_detail_sub_tab = ArtistSubTab::default();
        self.status_msg = Some(t().status_loading_artist.into());
        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();
        tokio::spawn(async move {
            let client = client.lock().await;
            match client.get_artist_detail(&artist_id).await {
                Ok(detail) => {
                    let _ = tx.send(AsyncResult::ArtistDetailReady(detail));
                }
                Err(e) => {
                    let _ = tx.send(AsyncResult::ArtistDetailError(e.to_string()));
                }
            }
        });
    }

    /// Load a podcast show's episodes into the playlist detail slot: episodes
    /// are `TrackData`, so the detail overlay and playback work unchanged.
    pub(super) fn start_load_show_detail(&mut self, show_id: String) {
        if self.is_offline {
            self.status_msg = Some(t().no_internet.into());
            return;
        }

        self.playlist_detail_loading = true;
        self.playlist_detail = None;
        self.playlist_detail_selected = 0;
        self.status_msg = Some(t().loading.into());

        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();
        tokio::spawn(async move {
            let client = client.lock().await;
            match client.get_show_episodes(&show_id).await {
                Ok((name, episodes)) => {
                    let tracks: Vec<TrackData> = episodes.iter().map(|e| e.to_track()).collect();
                    let detail = PlaylistDetail {
                        playlist_id: show_id,
                        title: name,
                        creator: String::new(),
                        nb_tracks: tracks.len() as u64,
                        tracks,
                    };
                    let _ = tx.send(AsyncResult::ShowDetailReady(detail));
                }
                Err(e) => {
                    let _ = tx.send(AsyncResult::ShowDetailError(e.to_string()));
                }
            }
        });
    }

    pub(super) fn start_load_radios(&mut self) {
        if self.is_offline {
            return;
        }
        self.radios_loading = true;
        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();

        tokio::spawn(async move {
            let client = client.lock().await;
            match client.get_radios().await {
                Ok(radios) => {
                    let items: Vec<RadioItem> = radios
                        .iter()
                        .map(|r| RadioItem {
                            id: r.id,
                            title: r.title.clone(),
                        })
                        .collect();
                    let _ = tx.send(AsyncResult::RadiosReady(items));
                }
                Err(e) => {
                    let _ = tx.send(AsyncResult::RadiosError(e.to_string()));
                }
            }
        });
    }

    pub(super) fn start_load_genres(&mut self) {
        if self.is_offline {
            return;
        }
        self.genres_loading = true;
        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();

        tokio::spawn(async move {
            let client = client.lock().await;
            match client.get_genres().await {
                Ok(genres) => {
                    let items: Vec<GenreItem> = genres
                        .iter()
                        .map(|g| GenreItem {
                            id: g.id,
                            name: g.name.clone(),
                        })
                        .collect();
                    let _ = tx.send(AsyncResult::GenresReady(items));
                }
                Err(e) => {
                    let _ = tx.send(AsyncResult::GenresError(e.to_string()));
                }
            }
        });
    }

    pub(super) fn start_load_genre_detail(&mut self, genre_id: u64, name: String) {
        if self.is_offline {
            self.status_msg = Some(t().no_internet.into());
            return;
        }
        self.genre_detail = None;
        self.genre_detail_loading = true;
        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();

        tokio::spawn(async move {
            let client = client.lock().await;
            match client.get_genre_detail(genre_id, name).await {
                Ok(detail) => {
                    let _ = tx.send(AsyncResult::GenreDetailReady(detail));
                }
                Err(e) => {
                    let _ = tx.send(AsyncResult::GenreDetailError(e.to_string()));
                }
            }
        });
    }

    pub(super) fn start_play_radio(&mut self, radio_id: u64) {
        if self.is_offline {
            self.status_msg = Some(t().no_internet.into());
            return;
        }
        self.status_msg = Some(t().status_loading_radio_tracks.into());
        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();

        tokio::spawn(async move {
            let client = client.lock().await;
            match client.get_radio_tracks(radio_id).await {
                Ok(tracks) => {
                    let _ = tx.send(AsyncResult::RadioTracksReady(tracks));
                }
                Err(e) => {
                    let _ = tx.send(AsyncResult::RadioTracksError(e.to_string()));
                }
            }
        });
    }

    pub(super) fn start_load_moods(&mut self) {
        if self.is_offline {
            return;
        }
        // Skip if we already have a cached list — moods rarely change.
        if !self.moods.is_empty() {
            return;
        }
        self.moods_loading = true;
        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();

        tokio::spawn(async move {
            let client = client.lock().await;
            match client.get_moods().await {
                Ok(moods) => {
                    let items: Vec<MoodEntry> = moods
                        .iter()
                        .map(|m| MoodEntry {
                            id: m.id.clone(),
                            title: m.title.clone(),
                            target: m.target.clone(),
                            radio_id: m.radio_id,
                        })
                        .collect();
                    let _ = tx.send(AsyncResult::MoodsReady(items));
                }
                Err(e) => {
                    let _ = tx.send(AsyncResult::MoodsError(e.to_string()));
                }
            }
        });
    }

    pub(super) fn start_play_mood(
        &mut self,
        core_mood: deezer_core::api::models::MoodItem,
        continuation: bool,
    ) {
        if self.is_offline {
            self.status_msg = Some(t().no_internet.into());
            return;
        }
        self.status_msg = Some(t().status_loading_radio_tracks.into());
        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();

        // Remember which mood is active so play_next() can fetch more of it
        // once the queue runs out — mirrors `flow_active` for Deezer Flow.
        if !continuation {
            self.active_mood = Some(core_mood.clone());
        }

        tokio::spawn(async move {
            let client = client.lock().await;
            match client.get_mood_tracks(&core_mood).await {
                Ok(tracks) => {
                    let _ = tx.send(AsyncResult::MoodTracksReady {
                        tracks,
                        continuation,
                    });
                }
                Err(e) => {
                    let _ = tx.send(AsyncResult::MoodTracksError {
                        err: e.to_string(),
                        continuation,
                    });
                }
            }
        });
    }
}
