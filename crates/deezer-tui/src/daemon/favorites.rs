use super::*;

/// Why a favorites category is being fetched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FavoritesFetch {
    /// Nothing usable on screen yet: blank the list, show the loading state.
    Foreground,
    /// A list is already displayed: swap it in only if it actually changed,
    /// without disturbing the selection or the status line.
    Background,
    /// Refresh key: like `Background`, but reports the outcome.
    Manual,
}

impl FavoritesFetch {
    /// Whether the fetch may replace or blank what the user is looking at.
    fn is_foreground(self) -> bool {
        matches!(self, Self::Foreground)
    }
}

/// Order-sensitive fingerprint of a favorite-tracks list, used to tell a
/// background revalidation that found something new from a no-op. It includes
/// the title so a reissued/renamed track counts as a change too.
fn track_signature(tracks: &[TrackData]) -> String {
    let mut signature = String::new();
    for track in tracks {
        signature.push_str(&track.track_id);
        signature.push('\u{1f}');
        signature.push_str(&track.title);
        signature.push('\u{1f}');
    }
    signature
}

impl Daemon {
    /// Reload the favorite tracks — the list behind the heart indicators —
    /// after an in-app add/remove. Reports in the status line only when the
    /// Tracks category is the one on display.
    pub(super) fn start_load_favorites(&mut self) {
        if self.is_offline {
            self.status_msg = Some(t().no_internet.into());
            return;
        }
        let mode = if self.favorites_category == FavoritesCategory::Tracks {
            FavoritesFetch::Foreground
        } else {
            FavoritesFetch::Background
        };
        self.fetch_favorites_category(FavoritesCategory::Tracks, mode);
    }

    /// Load the current favorites category: the cached copy is shown at once
    /// and revalidated in the background once it is old enough.
    pub(super) fn start_load_favorites_category(&mut self) {
        self.load_favorites_category(false);
    }

    /// Refresh key: bypass the cache and fetch the current category now.
    pub(super) fn refresh_favorites_category(&mut self) {
        // Stale-mark first so a failed refresh is retried by the next load
        // instead of being served as fresh — the data itself stays on disk
        // until the new list arrives.
        if let Some(section) = Self::cache_section(self.favorites_category) {
            self.favorites_cache.mark_stale(section);
        }
        self.load_favorites_category(true);
    }

    pub(super) fn load_favorites_category(&mut self, force: bool) {
        if self.is_offline {
            self.status_msg = Some(t().no_internet.into());
            return;
        }

        let category = self.favorites_category;

        if !force {
            // ── Cache hit: served immediately, no network call ──────────
            if self.show_cached_favorites(category) {
                self.favorites_loading = false;
                self.revalidate_favorites_category();
                return;
            }
        }

        // ── Cache miss (or forced refresh): go to the API ───────────────
        let mode = if force {
            FavoritesFetch::Manual
        } else {
            FavoritesFetch::Foreground
        };
        self.fetch_favorites_category(category, mode);
    }

    /// Revalidate the current category in the background when its cached copy
    /// is older than the cache TTL. Favorites can also be added from the web
    /// player or the mobile app, which this process never hears about.
    pub(super) fn revalidate_favorites_category(&mut self) {
        if self.is_offline {
            return;
        }
        let category = self.favorites_category;
        let Some(section) = Self::cache_section(category) else {
            return;
        };
        // One request at a time per category: tab switching must not pile up.
        if self.favorites_revalidating == Some(category) {
            return;
        }
        if self.favorites_cache.needs_revalidation(section) {
            self.fetch_favorites_category(category, FavoritesFetch::Background);
        }
    }

    /// Revalidate every cached favorites section in the background once it is
    /// older than the cache TTL. Runs on each tick so a list that goes stale
    /// while the user stays on one tab still catches up with changes made from
    /// the web player or the mobile app.
    pub(super) fn revalidate_stale_favorites(&mut self) {
        if self.is_offline || self.screen != Screen::Main {
            return;
        }
        for (section, category) in [
            (FavoritesCache::TRACKS, FavoritesCategory::Tracks),
            (FavoritesCache::ARTISTS, FavoritesCategory::Artists),
            (FavoritesCache::ALBUMS, FavoritesCategory::Albums),
            (FavoritesCache::PLAYLISTS, FavoritesCategory::Playlists),
            (FavoritesCache::FOLLOWING, FavoritesCategory::Following),
        ] {
            // One request at a time per category: ticks must not pile up.
            if self.favorites_revalidating == Some(category) {
                continue;
            }
            if self.favorites_cache.needs_revalidation(section) {
                self.fetch_favorites_category(category, FavoritesFetch::Background);
            }
        }
    }

    /// Cache section backing a category, `None` for the ones never cached
    /// (Recently Played changes after every track play).
    pub(super) fn cache_section(category: FavoritesCategory) -> Option<&'static str> {
        match category {
            FavoritesCategory::Tracks => Some(FavoritesCache::TRACKS),
            FavoritesCategory::Artists => Some(FavoritesCache::ARTISTS),
            FavoritesCategory::Albums => Some(FavoritesCache::ALBUMS),
            FavoritesCategory::Playlists => Some(FavoritesCache::PLAYLISTS),
            FavoritesCategory::Following => Some(FavoritesCache::FOLLOWING),
            FavoritesCategory::RecentlyPlayed => None,
        }
    }

    /// Show the cached copy of `category`, if there is one. Returns whether
    /// anything was displayed.
    pub(super) fn show_cached_favorites(&mut self, category: FavoritesCategory) -> bool {
        match category {
            FavoritesCategory::Tracks => {
                let Some(tracks) = self.favorites_cache.tracks.clone() else {
                    return false;
                };
                self.show_favorite_tracks(tracks, false);
                true
            }
            FavoritesCategory::RecentlyPlayed => false,
            _ => {
                let Some(section) = Self::cache_section(category) else {
                    return false;
                };
                let Some(items) = self.favorites_cache.display_items(section) else {
                    return false;
                };
                let items = items.to_vec();
                self.show_favorite_items(items, false);
                true
            }
        }
    }

    /// Display `tracks` in the Favorites tab. `keep_selection` keeps the
    /// focused row where it is (clamped) instead of jumping back to the top.
    pub(super) fn show_favorite_tracks(&mut self, tracks: Vec<TrackData>, keep_selection: bool) {
        let selected = if keep_selection {
            self.favorites_selected
        } else {
            0
        };
        self.favorites_display = tracks.iter().map(DisplayItem::from_track).collect();
        self.favorites_selected = selected.min(self.favorites_display.len().saturating_sub(1));
        self.favorites = tracks;
    }

    /// Display non-track favorites items (see `show_favorite_tracks`).
    pub(super) fn show_favorite_items(&mut self, items: Vec<DisplayItem>, keep_selection: bool) {
        let selected = if keep_selection {
            self.favorites_selected
        } else {
            0
        };
        self.favorites.clear();
        self.favorites_selected = selected.min(items.len().saturating_sub(1));
        self.favorites_display = items;
    }

    /// Install a freshly fetched favorite-tracks list: cache, on-disk file,
    /// heart-indicator ids and — when that category is the one displayed — the
    /// tab itself.
    pub(super) fn apply_favorite_tracks(&mut self, tracks: Vec<TrackData>, mode: FavoritesFetch) {
        let changed = self.store_favorite_tracks(&tracks);
        if self.favorites_category != FavoritesCategory::Tracks {
            return;
        }
        match mode {
            FavoritesFetch::Foreground | FavoritesFetch::Manual => {
                self.favorites_loading = false;
                self.status_msg = Some(t().fmt_loaded(tracks.len()));
                self.show_favorite_tracks(tracks, !mode.is_foreground());
            }
            // A revalidation that found nothing new must not disturb the view.
            FavoritesFetch::Background => {
                if changed {
                    self.show_favorite_tracks(tracks, true);
                }
            }
        }
    }

    /// Store freshly fetched favorite tracks, returning whether the list
    /// actually changed.
    pub(super) fn store_favorite_tracks(&mut self, tracks: &[TrackData]) -> bool {
        let next = track_signature(tracks);
        let changed = self
            .favorites_cache
            .tracks
            .as_deref()
            .is_none_or(|cached| track_signature(cached) != next);
        self.favorite_track_ids = tracks.iter().map(|t| t.track_id.clone()).collect();
        self.favorites_cache.tracks = Some(tracks.to_vec());
        self.favorites_cache.mark_synced(FavoritesCache::TRACKS);
        self.favorites_cache.save();
        changed
    }

    /// Store freshly fetched display items for `category`, returning whether
    /// anything the tab shows changed.
    pub(super) fn store_favorite_display(
        &mut self,
        category: FavoritesCategory,
        items: &[DisplayItem],
    ) -> bool {
        let Some(section) = Self::cache_section(category) else {
            return false;
        };
        let changed = self
            .favorites_cache
            .set_display_items(section, items.to_vec());
        self.favorites_cache.save();
        changed
    }

    /// Install freshly fetched display items (see `apply_favorite_tracks`).
    pub(super) fn apply_favorite_display(
        &mut self,
        category: FavoritesCategory,
        items: Vec<DisplayItem>,
        mode: FavoritesFetch,
    ) {
        let changed = self.store_favorite_display(category, &items);
        if category != self.favorites_category {
            return;
        }
        match mode {
            FavoritesFetch::Foreground | FavoritesFetch::Manual => {
                self.favorites_loading = false;
                self.status_msg = Some(t().fmt_loaded(items.len()));
                self.show_favorite_items(items, !mode.is_foreground());
            }
            FavoritesFetch::Background => {
                if changed {
                    self.show_favorite_items(items, true);
                }
            }
        }
    }

    /// Fetch `category` from the API. `mode` decides whether the result may
    /// disturb what the user is looking at (see [`FavoritesFetch`]).
    pub(super) fn fetch_favorites_category(
        &mut self,
        category: FavoritesCategory,
        mode: FavoritesFetch,
    ) {
        if mode.is_foreground() {
            self.favorites_loading = true;
        } else {
            self.favorites_revalidating = Some(category);
        }

        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();

        match category {
            FavoritesCategory::Tracks => {
                let order = self.config.sort_order;
                tokio::spawn(async move {
                    let client = client.lock().await;
                    match client.get_favorites_ordered(order).await {
                        Ok(tracks) => {
                            let _ = tx.send(AsyncResult::FavoritesLoaded {
                                category,
                                tracks,
                                mode,
                            });
                        }
                        Err(e) => {
                            let _ = tx.send(AsyncResult::FavoritesError {
                                category,
                                err: e.to_string(),
                                mode,
                            });
                        }
                    }
                });
            }
            FavoritesCategory::RecentlyPlayed => {
                tokio::spawn(async move {
                    let client = client.lock().await;
                    match client.get_listening_history().await {
                        Ok(tracks) => {
                            let _ = tx.send(AsyncResult::FavoritesLoaded {
                                category,
                                tracks,
                                mode,
                            });
                        }
                        Err(e) => {
                            let _ = tx.send(AsyncResult::FavoritesError {
                                category,
                                err: e.to_string(),
                                mode,
                            });
                        }
                    }
                });
            }
            FavoritesCategory::Artists => {
                tokio::spawn(async move {
                    let client = client.lock().await;
                    debug!("Loading favorite artists...");
                    match client.get_favorite_artists().await {
                        Ok(items) => {
                            debug!("Favorite artists loaded: {} items", items.len());
                            let _ = tx.send(AsyncResult::FavoritesDisplayLoaded {
                                category,
                                items,
                                mode,
                            });
                        }
                        Err(e) => {
                            debug!("Favorite artists error: {e}");
                            let _ = tx.send(AsyncResult::FavoritesError {
                                category,
                                err: e.to_string(),
                                mode,
                            });
                        }
                    }
                });
            }
            FavoritesCategory::Albums => {
                tokio::spawn(async move {
                    let client = client.lock().await;
                    match client.get_favorite_albums().await {
                        Ok(items) => {
                            let _ = tx.send(AsyncResult::FavoritesDisplayLoaded {
                                category,
                                items,
                                mode,
                            });
                        }
                        Err(e) => {
                            let _ = tx.send(AsyncResult::FavoritesError {
                                category,
                                err: e.to_string(),
                                mode,
                            });
                        }
                    }
                });
            }
            FavoritesCategory::Playlists => {
                tokio::spawn(async move {
                    let client = client.lock().await;
                    match client.get_playlists().await {
                        Ok(items) => {
                            let _ = tx.send(AsyncResult::FavoritesDisplayLoaded {
                                category,
                                items,
                                mode,
                            });
                        }
                        Err(e) => {
                            let _ = tx.send(AsyncResult::FavoritesError {
                                category,
                                err: e.to_string(),
                                mode,
                            });
                        }
                    }
                });
            }
            FavoritesCategory::Following => {
                tokio::spawn(async move {
                    let client = client.lock().await;
                    match client.get_following().await {
                        Ok(items) => {
                            let _ = tx.send(AsyncResult::FavoritesDisplayLoaded {
                                category,
                                items,
                                mode,
                            });
                        }
                        Err(e) => {
                            let _ = tx.send(AsyncResult::FavoritesError {
                                category,
                                err: e.to_string(),
                                mode,
                            });
                        }
                    }
                });
            }
        }
    }

    pub(super) fn start_add_favorite(&mut self, track_id: String) {
        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();
        tokio::spawn(async move {
            let client = client.lock().await;
            match client.add_favorite(&track_id).await {
                Ok(()) => {
                    let _ = tx.send(AsyncResult::FavoriteAdded(track_id));
                }
                Err(e) => {
                    let _ = tx.send(AsyncResult::FavoriteError(e.to_string()));
                }
            }
        });
    }

    pub(super) fn start_remove_favorite(&mut self, track_id: String) {
        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();
        tokio::spawn(async move {
            let client = client.lock().await;
            match client.remove_favorite(&track_id).await {
                Ok(()) => {
                    let _ = tx.send(AsyncResult::FavoriteRemoved(track_id));
                }
                Err(e) => {
                    let _ = tx.send(AsyncResult::FavoriteError(e.to_string()));
                }
            }
        });
    }

    pub(super) fn start_add_favorite_artist(&mut self, artist_id: String) {
        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();
        tokio::spawn(async move {
            let client = client.lock().await;
            match client.add_favorite_artist(&artist_id).await {
                Ok(()) => {
                    let _ = tx.send(AsyncResult::FavoriteArtistAdded(artist_id));
                }
                Err(e) => {
                    let _ = tx.send(AsyncResult::FavoriteArtistError(e.to_string()));
                }
            }
        });
    }

    pub(super) fn start_remove_favorite_artist(&mut self, artist_id: String) {
        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();
        tokio::spawn(async move {
            let client = client.lock().await;
            match client.remove_favorite_artist(&artist_id).await {
                Ok(()) => {
                    let _ = tx.send(AsyncResult::FavoriteArtistRemoved(artist_id));
                }
                Err(e) => {
                    let _ = tx.send(AsyncResult::FavoriteArtistError(e.to_string()));
                }
            }
        });
    }

    pub(super) fn start_add_favorite_album(&mut self, album_id: String) {
        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();
        tokio::spawn(async move {
            let client = client.lock().await;
            match client.add_favorite_album(&album_id).await {
                Ok(()) => {
                    let _ = tx.send(AsyncResult::FavoriteAlbumAdded(album_id));
                }
                Err(e) => {
                    let _ = tx.send(AsyncResult::FavoriteAlbumError(e.to_string()));
                }
            }
        });
    }

    pub(super) fn start_remove_favorite_album(&mut self, album_id: String) {
        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();
        tokio::spawn(async move {
            let client = client.lock().await;
            match client.remove_favorite_album(&album_id).await {
                Ok(()) => {
                    let _ = tx.send(AsyncResult::FavoriteAlbumRemoved(album_id));
                }
                Err(e) => {
                    let _ = tx.send(AsyncResult::FavoriteAlbumError(e.to_string()));
                }
            }
        });
    }

    /// Fetch the favorite ids that back the heart indicators, and seed the
    /// tracks cache with the list that comes with them — this is what makes
    /// favorites added from another device show up when the daemon starts.
    pub(super) fn start_load_favorite_ids(&mut self) {
        if self.is_offline {
            return;
        }
        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();
        tokio::spawn(async move {
            let client = client.lock().await;
            // A failed tracks request sends nothing at all: an error must never
            // clear every heart indicator.
            let Ok(tracks) = client.get_favorites().await else {
                debug!("Favorite tracks unavailable, heart indicators left as-is");
                return;
            };
            let artist_ids = match client.get_favorite_artists().await {
                Ok(items) => items.iter().filter_map(|d| d.artist_id.clone()).collect(),
                Err(_) => Vec::new(),
            };
            let album_ids = match client.get_favorite_albums().await {
                Ok(items) => items.iter().filter_map(|d| d.album_id.clone()).collect(),
                Err(_) => Vec::new(),
            };
            let _ = tx.send(AsyncResult::FavoriteIdsLoaded {
                tracks,
                artist_ids,
                album_ids,
            });
        });
    }

    pub(super) fn start_dislike_track(&mut self, track_id: String) {
        let client = Arc::clone(&self.client);
        let tx = self.async_tx.clone();
        tokio::spawn(async move {
            let client = client.lock().await;
            match client.dislike_track(&track_id).await {
                Ok(()) => {
                    let _ = tx.send(AsyncResult::DislikeOk);
                }
                Err(e) => {
                    let _ = tx.send(AsyncResult::DislikeError(e.to_string()));
                }
            }
        });
    }
}
