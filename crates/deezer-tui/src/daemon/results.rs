use super::*;
use tracing::warn;

impl Daemon {
    pub(super) fn process_async_results(&mut self) {
        while let Ok(result) = self.async_rx.try_recv() {
            match result {
                AsyncResult::LoginSuccess(name) => {
                    // A successful login proves Deezer is reachable.
                    self.is_offline = false;
                    self.login_loading = false;
                    self.screen = Screen::Main;
                    self.user_name = Some(name.clone());
                    self.status_msg = Some(t().fmt_connected_as(&name));
                    self.start_fetch_master_key();
                }
                AsyncResult::LoginError(err) => {
                    self.login_loading = false;
                    self.screen = Screen::Login;
                    self.login_error = Some(err);
                }
                AsyncResult::MasterKeyReady(key) => {
                    self.master_key = Some(key);
                    self.status_msg = Some(t().status_ready.into());
                    match PlayerEngine::new(
                        key,
                        Arc::clone(&self.player_state),
                        self.eq.clone(),
                        self.fx.clone(),
                        self.config.output_device.clone(),
                        self.config.crossfade_secs,
                    ) {
                        Ok(mut engine) => {
                            engine.set_volume(self.config.volume);
                            engine.set_visualizer_enabled(self.visualizer_enabled);
                            self.engine = Some(engine);
                        }
                        Err(e) => {
                            self.status_msg =
                                Some(t().fmt_error(t().status_audio_init_error, &e.to_string()));
                        }
                    }
                    self.start_load_favorites_category();
                    self.start_load_favorite_ids();
                    self.start_load_radios();
                    self.start_load_moods();
                    self.start_load_genres();
                }
                AsyncResult::CacheInvalidated { target } => {
                    info!(
                        ?target,
                        "process_async: API cache invalidated, reloading view"
                    );
                    self.apply_cache_invalidation(target);
                }
                AsyncResult::MasterKeyError(err) => {
                    self.status_msg = Some(t().fmt_error(t().status_key_error, &err));
                }
                AsyncResult::SearchResults(tracks) => {
                    self.search_loading = false;
                    self.status_msg = Some(t().fmt_results(tracks.len()));
                    self.search_display = tracks.iter().map(DisplayItem::from_track).collect();
                    self.search_results = tracks;
                    self.search_selected = 0;
                }
                AsyncResult::SearchDisplayResults(items) => {
                    self.search_loading = false;
                    self.status_msg = Some(t().fmt_results(items.len()));
                    self.search_results.clear();
                    self.search_display = items;
                    self.search_selected = 0;
                }
                AsyncResult::SearchError(err) => {
                    self.search_loading = false;
                    self.status_msg = Some(t().fmt_error(t().status_search_error, &err));
                }
                AsyncResult::FavoritesLoaded {
                    category,
                    tracks,
                    mode,
                } => {
                    // Cleared for every outcome, so a late reply re-arms the
                    // next revalidation.
                    if self.favorites_revalidating == Some(category) {
                        self.favorites_revalidating = None;
                    }
                    // Cache under the category that was requested, never the
                    // one displayed — a late response must not overwrite
                    // another category's cache entry. Recently Played is never
                    // cached (it changes after every play).
                    if category == FavoritesCategory::Tracks {
                        self.apply_favorite_tracks(tracks, mode);
                    } else if category == self.favorites_category
                        && mode != FavoritesFetch::Background
                    {
                        self.favorites_loading = false;
                        self.status_msg = Some(t().fmt_loaded(tracks.len()));
                        // A manual refresh (R key) keeps the focused row in place.
                        self.show_favorite_tracks(tracks, mode == FavoritesFetch::Manual);
                    }
                }
                AsyncResult::FavoritesDisplayLoaded {
                    category,
                    items,
                    mode,
                } => {
                    if self.favorites_revalidating == Some(category) {
                        self.favorites_revalidating = None;
                    }
                    self.apply_favorite_display(category, items, mode);
                }
                AsyncResult::FavoritesError {
                    category,
                    err,
                    mode,
                } => {
                    if self.favorites_revalidating == Some(category) {
                        self.favorites_revalidating = None;
                    }
                    if mode == FavoritesFetch::Background {
                        // A silent revalidation must never wipe the list the
                        // user is looking at: the cached copy stays until the
                        // next attempt.
                        debug!("Favorites revalidation failed for {category:?}: {err}");
                    } else if category == self.favorites_category {
                        self.favorites_loading = false;
                        self.favorites_display.clear();
                        self.favorites.clear();
                        self.favorites_selected = 0;
                        self.status_msg = Some(t().fmt_error(t().status_favorites_error, &err));
                    }
                }
                AsyncResult::FavoriteAdded(track_id) => {
                    self.status_msg = Some(t().status_added_to_favorites.into());
                    if !self.favorite_track_ids.contains(&track_id) {
                        self.favorite_track_ids.push(track_id);
                    }
                    self.favorites_cache.invalidate_tracks();
                    self.favorites_cache.save();
                    self.start_load_favorites();
                }
                AsyncResult::FavoriteRemoved(track_id) => {
                    self.status_msg = Some(t().status_removed_from_favorites.into());
                    self.favorite_track_ids.retain(|id| id != &track_id);
                    self.favorites_cache.invalidate_tracks();
                    self.favorites_cache.save();
                    self.start_load_favorites();
                }
                AsyncResult::FavoriteError(err) => {
                    self.status_msg = Some(t().fmt_error(t().status_favorite_error, &err));
                }
                AsyncResult::FavoriteArtistAdded(artist_id) => {
                    self.status_msg = Some(t().status_added_to_favorites.into());
                    if !self.favorite_artist_ids.contains(&artist_id) {
                        self.favorite_artist_ids.push(artist_id);
                    }
                    self.favorites_cache.invalidate_artists();
                    self.favorites_cache.save();
                    self.start_load_favorites_category();
                }
                AsyncResult::FavoriteArtistRemoved(artist_id) => {
                    self.status_msg = Some(t().status_removed_from_favorites.into());
                    self.favorite_artist_ids.retain(|id| id != &artist_id);
                    self.favorites_cache.invalidate_artists();
                    self.favorites_cache.save();
                    self.start_load_favorites_category();
                }
                AsyncResult::FavoriteArtistError(err) => {
                    self.status_msg = Some(t().fmt_error(t().status_favorite_error, &err));
                }
                AsyncResult::FavoriteAlbumAdded(album_id) => {
                    self.status_msg = Some(t().status_added_to_favorites.into());
                    if !self.favorite_album_ids.contains(&album_id) {
                        self.favorite_album_ids.push(album_id);
                    }
                    self.favorites_cache.invalidate_albums();
                    self.favorites_cache.save();
                    self.start_load_favorites_category();
                }
                AsyncResult::FavoriteAlbumRemoved(album_id) => {
                    self.status_msg = Some(t().status_removed_from_favorites.into());
                    self.favorite_album_ids.retain(|id| id != &album_id);
                    self.favorites_cache.invalidate_albums();
                    self.favorites_cache.save();
                    self.start_load_favorites_category();
                }
                AsyncResult::FavoriteAlbumError(err) => {
                    self.status_msg = Some(t().fmt_error(t().status_favorite_error, &err));
                }
                AsyncResult::FavoriteIdsLoaded {
                    tracks,
                    artist_ids,
                    album_ids,
                } => {
                    // Seed the tracks cache and the heart indicators from the API.
                    // This runs at login regardless of the cache TTL, so favorites
                    // added elsewhere (web player, mobile app) are picked up even
                    // if the TUI was closed or idle when they were made.
                    let mut tracks = tracks;
                    deezer_core::sort::tracks_by_date(&mut tracks, self.config.sort_order);
                    let changed = self.store_favorite_tracks(&tracks);
                    self.favorite_artist_ids = artist_ids;
                    self.favorite_album_ids = album_ids;
                    if changed && self.favorites_category == FavoritesCategory::Tracks {
                        self.favorites_loading = false;
                        self.show_favorite_tracks(tracks, true);
                    }
                }
                AsyncResult::PlaylistsReady(playlists) => {
                    self.playlists = playlists;
                    self.status_msg = Some(t().fmt_playlists_loaded(self.playlists.len()));
                }
                AsyncResult::PlaylistsError(err) => {
                    self.status_msg = Some(t().fmt_error(t().status_playlists_error, &err));
                }
                AsyncResult::AddedToPlaylist(playlist_id) => {
                    self.status_msg = Some(t().status_added_to_playlist.into());
                    // Invalidate the playlists list and this specific playlist's detail
                    self.favorites_cache
                        .invalidate_playlists(Some(&playlist_id));
                    self.favorites_cache.save();
                    self.adjust_playlist_count(&playlist_id, 1);
                }
                AsyncResult::AddToPlaylistError(err) => {
                    self.status_msg = Some(t().fmt_error(t().status_add_to_playlist_error, &err));
                }
                AsyncResult::AlreadyInPlaylist => {
                    self.status_msg = Some(t().status_already_in_playlist.into());
                }
                AsyncResult::RemovedFromPlaylist {
                    playlist_id,
                    track_id,
                } => {
                    self.status_msg = Some(t().status_removed_from_playlist.into());
                    self.favorites_cache
                        .invalidate_playlists(Some(&playlist_id));
                    self.favorites_cache.save();
                    if let Some(ref mut detail) = self.playlist_detail {
                        if detail.playlist_id == playlist_id {
                            detail.tracks.retain(|t| t.track_id != track_id);
                            detail.nb_tracks = detail.tracks.len() as u64;
                        }
                    }
                    self.adjust_playlist_count(&playlist_id, -1);
                }
                AsyncResult::RemoveFromPlaylistError(err) => {
                    self.status_msg =
                        Some(t().fmt_error(t().status_remove_from_playlist_error, &err));
                }
                AsyncResult::PlaylistCreatedAndAdded { playlist_id } => {
                    self.status_msg = Some(t().status_playlist_created.into());
                    self.favorites_cache
                        .invalidate_playlists(Some(&playlist_id));
                    self.favorites_cache.save();
                    self.playlists.clear(); // force reload on next picker open
                }
                AsyncResult::PlaylistCreatedError(err) => {
                    self.status_msg = Some(t().fmt_error(t().status_playlist_create_error, &err));
                }
                AsyncResult::PlaylistRenamed {
                    playlist_id,
                    new_title,
                } => {
                    self.status_msg = Some(t().status_playlist_renamed.into());
                    self.favorites_cache
                        .invalidate_playlists(Some(&playlist_id));
                    self.favorites_cache.save();
                    for pl in self.playlists.iter_mut() {
                        if pl.playlist_id == playlist_id {
                            pl.title = new_title.clone();
                        }
                    }
                    // Refresh title in any visible DisplayItem lists.
                    let update = |items: &mut [DisplayItem]| {
                        for it in items.iter_mut() {
                            if it.playlist_id.as_deref() == Some(playlist_id.as_str()) {
                                it.col1 = new_title.clone();
                            }
                        }
                    };
                    update(&mut self.search_display);
                    update(&mut self.favorites_display);
                    if let Some(ref mut detail) = self.playlist_detail {
                        if detail.playlist_id == playlist_id {
                            detail.title = new_title.clone();
                        }
                    }
                }
                AsyncResult::PlaylistRenameError(err) => {
                    self.status_msg = Some(t().fmt_error(t().status_playlist_rename_error, &err));
                }
                AsyncResult::PlaylistDeleted(playlist_id) => {
                    self.status_msg = Some(t().status_playlist_deleted.into());
                    self.favorites_cache
                        .invalidate_playlists(Some(&playlist_id));
                    self.favorites_cache.save();
                    self.playlists.retain(|p| p.playlist_id != playlist_id);
                    self.search_display
                        .retain(|it| it.playlist_id.as_deref() != Some(playlist_id.as_str()));
                    self.favorites_display
                        .retain(|it| it.playlist_id.as_deref() != Some(playlist_id.as_str()));
                    if let Some(ref detail) = self.playlist_detail {
                        if detail.playlist_id == playlist_id {
                            self.playlist_detail = None;
                            self.playlist_detail_selected = 0;
                            self.playlist_detail_loading = false;
                        }
                    }
                }
                AsyncResult::PlaylistDeleteError(err) => {
                    self.status_msg = Some(t().fmt_error(t().status_playlist_delete_error, &err));
                }
                AsyncResult::DislikeOk => {
                    self.status_msg = Some(t().status_track_disliked.into());
                }
                AsyncResult::DislikeError(err) => {
                    self.status_msg = Some(t().fmt_error(t().status_dislike_error, &err));
                }
                AsyncResult::MixReady(tracks) => {
                    // Filter out banned titles and artists from recommendations.
                    let blocklist = deezer_core::blocklist::Blocklist::load();
                    let tracks: Vec<TrackData> = tracks
                        .into_iter()
                        .filter(|t| {
                            !blocklist.is_banned_track(&t.track_id)
                                && !blocklist.is_banned_artist(t.artist_id.as_deref().unwrap_or(""))
                        })
                        .collect();
                    if tracks.is_empty() {
                        self.status_msg = Some(t().status_no_mix_tracks.into());
                    } else {
                        self.status_msg = Some(t().fmt_mix_tracks(tracks.len()));
                        let first = tracks[0].clone();
                        self.flow_active = false;
                        self.active_mood = None;
                        if let Ok(mut state) = self.player_state.lock() {
                            state.queue = tracks;
                            state.queue_index = 0;
                        }
                        self.start_play_track(first);
                    }
                }
                AsyncResult::SeededMixReady { seed_id, tracks } => {
                    let mut appended = 0;
                    if let Ok(mut state) = self.player_state.lock() {
                        // Only if the queue is still the lone seed track: the
                        // user may have started something else meanwhile.
                        let untouched = state.queue.len() == 1
                            && state.queue.first().is_some_and(|t| t.track_id == seed_id);
                        if untouched {
                            let mix: Vec<TrackData> = tracks
                                .into_iter()
                                .filter(|t| t.track_id != seed_id)
                                .collect();
                            appended = mix.len();
                            state.queue.extend(mix);
                        }
                    }
                    if appended > 0 {
                        self.status_msg = Some(t().fmt_mix_tracks(appended));
                    }
                }
                AsyncResult::SeedTrackReady { seed_id } => {
                    // Seed the smart radio with one of the artist's top tracks.
                    self.start_mix(seed_id);
                }
                AsyncResult::ImportedTracks(tracks) => {
                    let count = tracks.len();
                    if let Ok(mut state) = self.player_state.lock() {
                        state.queue = tracks;
                        state.queue_index = 0;
                    }
                    self.status_msg = Some(format!(
                        "{} {}",
                        t().imported_tracks.replace("{n}", &count.to_string()),
                        t().imported_into_queue
                    ));
                }
                AsyncResult::ImportError(err) => {
                    self.status_msg = Some(t().fmt_error(t().import_playlist_error, &err));
                }
                AsyncResult::ExportPlaylistReady {
                    title,
                    tracks,
                    format,
                } => {
                    self.export_playlist_to_file(&title, &tracks, format);
                }
                AsyncResult::ExportPlaylistError(err) => {
                    self.status_msg = Some(err);
                }
                AsyncResult::AutoSyncPlaylists(ids) => {
                    for id in ids {
                        self.start_download_playlist_offline(id);
                    }
                    self.status_msg = Some(t().offline_syncing.into());
                }
                AsyncResult::MixError(err) => {
                    self.status_msg = Some(t().fmt_error(t().status_mix_error, &err));
                }
                AsyncResult::FlowReady(tracks) => {
                    // Filter out banned titles and artists from recommendations.
                    let blocklist = deezer_core::blocklist::Blocklist::load();
                    let tracks: Vec<TrackData> = tracks
                        .into_iter()
                        .filter(|t| {
                            !blocklist.is_banned_track(&t.track_id)
                                && !blocklist.is_banned_artist(t.artist_id.as_deref().unwrap_or(""))
                        })
                        .collect();
                    if tracks.is_empty() {
                        self.status_msg = Some(t().status_no_flow_tracks.into());
                    } else if self.flow_active {
                        // Continuation — append new tracks to existing queue and advance
                        let next_track = tracks[0].clone();
                        let count = tracks.len();
                        if let Ok(mut state) = self.player_state.lock() {
                            let append_idx = state.queue.len();
                            state.queue.extend(tracks);
                            state.queue_index = append_idx;
                        }
                        self.status_msg = Some(t().fmt_flow_tracks(count));
                        self.start_play_track(next_track);
                    } else {
                        // Initial Flow start — replace queue
                        self.status_msg = Some(t().fmt_flow_tracks(tracks.len()));
                        let first = tracks[0].clone();
                        self.flow_active = true;
                        self.active_mood = None;
                        if let Ok(mut state) = self.player_state.lock() {
                            state.queue = tracks;
                            state.queue_index = 0;
                        }
                        self.start_play_track(first);
                    }
                }
                AsyncResult::FlowError(err) => {
                    self.status_msg = Some(t().fmt_error(t().status_flow_error, &err));
                    // Clear the Loading state set before the fetch, otherwise
                    // playback is stuck forever (on_tick only auto-advances
                    // while status == Playing).
                    if let Ok(mut state) = self.player_state.lock() {
                        state.status = PlaybackStatus::Stopped;
                    }
                }
                AsyncResult::AlbumDetailReady(detail) => {
                    self.album_detail_loading = false;
                    self.status_msg =
                        Some(t().fmt_album_tracks_status(&detail.title, detail.tracks.len()));
                    self.album_detail = Some(detail);
                    self.album_detail_selected = 0;
                }
                AsyncResult::AlbumDetailError(err) => {
                    self.album_detail_loading = false;
                    self.status_msg = Some(t().fmt_error(t().status_album_error, &err));
                }
                AsyncResult::ArtistDetailReady(detail) => {
                    self.artist_detail_loading = false;
                    self.status_msg = Some(format!(
                        "{} — {} top {}",
                        detail.name,
                        detail.top_tracks.len(),
                        t().header_tracks
                    ));
                    self.artist_detail = Some(detail);
                    self.artist_detail_selected = 0;
                }
                AsyncResult::ArtistDetailError(err) => {
                    self.artist_detail_loading = false;
                    self.status_msg = Some(t().fmt_error(t().status_artist_error, &err));
                }
                AsyncResult::PlaylistDetailReady { detail, background } => {
                    // Persist the fresh copy for instant re-open, regardless of
                    // whether the user is still looking at this playlist.
                    self.favorites_cache
                        .playlist_details
                        .insert(detail.playlist_id.clone(), detail.clone());
                    self.set_playlist_track_count(&detail.playlist_id, detail.tracks.len());
                    self.favorites_cache.save();

                    let still_viewing = self
                        .playlist_detail
                        .as_ref()
                        .is_some_and(|d| d.playlist_id == detail.playlist_id);

                    if background {
                        // Silent refresh: only touch the view if the user hasn't
                        // navigated away, and keep their selection on the same
                        // track even if it moved places in the list.
                        if still_viewing {
                            let selected_track_id = self
                                .playlist_detail
                                .as_ref()
                                .and_then(|d| d.tracks.get(self.playlist_detail_selected))
                                .map(|t| t.track_id.clone());
                            if let Some(new_idx) = selected_track_id
                                .and_then(|id| detail.tracks.iter().position(|t| t.track_id == id))
                            {
                                self.playlist_detail_selected = new_idx;
                            } else {
                                self.playlist_detail_selected = self
                                    .playlist_detail_selected
                                    .min(detail.tracks.len().saturating_sub(1));
                            }
                            self.playlist_detail = Some(detail);
                        }
                    } else {
                        self.playlist_detail_loading = false;
                        self.status_msg = Some(
                            t().fmt_playlist_tracks_status(&detail.title, detail.tracks.len()),
                        );
                        self.playlist_detail = Some(detail);
                        self.playlist_detail_selected = 0;
                    }
                }
                AsyncResult::PlaylistDetailError { err, background } => {
                    if !background {
                        self.playlist_detail_loading = false;
                        self.status_msg = Some(t().fmt_error(t().status_playlist_error, &err));
                    }
                }
                AsyncResult::ShowDetailReady(detail) => {
                    self.playlist_detail_loading = false;
                    self.status_msg =
                        Some(t().fmt_playlist_tracks_status(&detail.title, detail.tracks.len()));
                    self.playlist_detail_selected = 0;
                    self.playlist_detail = Some(detail);
                }
                AsyncResult::ShowDetailError(err) => {
                    self.playlist_detail_loading = false;
                    self.status_msg = Some(t().fmt_error(t().status_playlist_error, &err));
                }
                AsyncResult::RadiosReady(items) => {
                    self.radios_loading = false;
                    self.status_msg = Some(t().fmt_radios_loaded(items.len()));
                    self.radios = items;
                    self.radios_selected = 0;
                }
                AsyncResult::RadiosError(err) => {
                    self.radios_loading = false;
                    self.status_msg = Some(t().fmt_error(t().status_radios_error, &err));
                }
                AsyncResult::RadioTracksReady(tracks) => {
                    if tracks.is_empty() {
                        self.status_msg = Some(t().status_no_radio_tracks.into());
                    } else {
                        self.status_msg = Some(t().fmt_radio_tracks(tracks.len()));
                        let first = tracks[0].clone();
                        self.flow_active = false;
                        self.active_mood = None;
                        if let Ok(mut state) = self.player_state.lock() {
                            state.queue = tracks;
                            state.queue_index = 0;
                        }
                        self.start_play_track(first);
                    }
                }
                AsyncResult::RadioTracksError(err) => {
                    self.status_msg = Some(t().fmt_error(t().status_radio_tracks_error, &err));
                }
                AsyncResult::MoodsReady(items) => {
                    self.moods_loading = false;
                    self.status_msg = Some(t().fmt_moods_loaded(items.len()));
                    self.moods = items.clone();
                    self.moods_selected = 0;
                    self.favorites_cache.moods = Some(items);
                    self.favorites_cache.save();
                }
                AsyncResult::MoodsError(err) => {
                    self.moods_loading = false;
                    self.status_msg = Some(t().fmt_error(t().status_moods_error, &err));
                }
                AsyncResult::MoodTracksReady {
                    tracks,
                    continuation,
                } => {
                    if tracks.is_empty() {
                        self.status_msg = Some(t().status_no_radio_tracks.into());
                    } else if continuation {
                        // Continuation — append new tracks to existing queue and advance,
                        // mirroring Flow's continuation branch above.
                        let next_track = tracks[0].clone();
                        let count = tracks.len();
                        if let Ok(mut state) = self.player_state.lock() {
                            let append_idx = state.queue.len();
                            state.queue.extend(tracks);
                            state.queue_index = append_idx;
                        }
                        self.status_msg = Some(t().fmt_radio_tracks(count));
                        self.start_play_track(next_track);
                    } else {
                        // Initial mood selection — replace queue
                        self.status_msg = Some(t().fmt_radio_tracks(tracks.len()));
                        let first = tracks[0].clone();
                        self.flow_active = false;
                        if let Ok(mut state) = self.player_state.lock() {
                            state.queue = tracks;
                            state.queue_index = 0;
                        }
                        self.start_play_track(first);
                    }
                }
                AsyncResult::MoodTracksError { err, continuation } => {
                    self.status_msg = Some(t().fmt_error(t().status_radio_tracks_error, &err));
                    if continuation {
                        // Clear the Loading state set before the fetch, otherwise
                        // playback is stuck forever (on_tick only auto-advances
                        // while status == Playing).
                        if let Ok(mut state) = self.player_state.lock() {
                            state.status = PlaybackStatus::Stopped;
                        }
                    }
                }
                AsyncResult::GenresReady(items) => {
                    self.genres_loading = false;
                    self.status_msg = Some(t().fmt_genres_loaded(items.len()));
                    self.genres = items;
                    self.genres_selected = 0;
                }
                AsyncResult::GenresError(err) => {
                    self.genres_loading = false;
                    self.status_msg = Some(t().fmt_error(t().status_genres_error, &err));
                }
                AsyncResult::GenreDetailReady(detail) => {
                    self.genre_detail_loading = false;
                    self.status_msg = Some(t().fmt_genre_detail_loaded(&detail.name));
                    self.genre_detail = Some(detail);
                }
                AsyncResult::GenreDetailError(err) => {
                    self.genre_detail_loading = false;
                    self.status_msg = Some(t().fmt_error(t().status_genre_detail_error, &err));
                }
                AsyncResult::OfflineTrackSaved { track, quality } => {
                    self.offline_loading = false;
                    self.offline_index.add_track(track, quality);
                    let _ = self.offline_index.save();
                    self.enforce_offline_limit();
                    self.status_msg = Some(t().status_track_saved_offline.into());
                }
                AsyncResult::OfflineTrackSaveError(err) => {
                    self.offline_loading = false;
                    self.status_msg = Some(t().fmt_error(t().status_offline_download_error, &err));
                }
                AsyncResult::OfflineAlbumSaved { album } => {
                    self.offline_loading = false;
                    // Add individual tracks to the index
                    for track in &album.tracks {
                        if !self.offline_index.has_track(&track.track_id) {
                            self.offline_index
                                .add_track(track.clone(), self.config.quality);
                        }
                    }
                    self.offline_index.add_album(album);
                    let _ = self.offline_index.save();
                    self.enforce_offline_limit();
                    self.status_msg = Some(t().status_album_saved_offline.into());
                }
                AsyncResult::OfflineAlbumSaveError(err) => {
                    self.offline_loading = false;
                    self.status_msg = Some(t().fmt_error(t().status_offline_download_error, &err));
                }
                AsyncResult::OfflinePlaylistSaved { playlist } => {
                    self.offline_loading = false;
                    // Add individual tracks to the index
                    for track in &playlist.tracks {
                        if !self.offline_index.has_track(&track.track_id) {
                            self.offline_index
                                .add_track(track.clone(), self.config.quality);
                        }
                    }
                    self.offline_index.add_playlist(playlist);
                    let _ = self.offline_index.save();
                    self.enforce_offline_limit();
                    self.status_msg = Some(t().status_playlist_saved_offline.into());
                }
                AsyncResult::OfflinePlaylistSaveError(err) => {
                    self.offline_loading = false;
                    self.status_msg = Some(t().fmt_error(t().status_offline_download_error, &err));
                }
                AsyncResult::OfflineDownloadProgress { percent } => {
                    self.status_msg = Some(t().fmt_download_progress(percent));
                }
                AsyncResult::TrackReady {
                    audio_data,
                    track,
                    quality,
                    generation,
                } => {
                    // Ignore stale results from a previous track request
                    if generation != self.track_generation {
                        info!(
                            gen = generation,
                            current_gen = self.track_generation,
                            track_id = %track.track_id,
                            title = %track.title,
                            "process_async: TrackReady IGNORED (stale generation)"
                        );
                        continue;
                    }
                    info!(
                        gen = generation,
                        track_id = %track.track_id,
                        title = %track.title,
                        bytes = ?audio_data.known_len(),
                        "process_async: TrackReady, calling play_decoded"
                    );
                    if let Some(ref mut engine) = self.engine {
                        match engine.play_decoded(audio_data, &track, quality) {
                            Ok(()) => {
                                info!(gen = generation, track_id = %track.track_id, "process_async: play_decoded OK");
                                self.consecutive_skip_count = 0;
                                self.status_msg = None;
                                // Auto-fetch lyrics for the playing track.
                                self.fetch_lyrics_for(&track);
                            }
                            Err(e) => {
                                warn!(gen = generation, track_id = %track.track_id, err = %e, "process_async: play_decoded FAILED");
                                self.status_msg =
                                    Some(t().fmt_error(t().status_playback_error, &e.to_string()));
                            }
                        }
                    } else {
                        warn!(gen = generation, track_id = %track.track_id, "process_async: TrackReady but engine is None!");
                    }
                }
                AsyncResult::Prefetched { track_id, result } => {
                    let Some(prefetch) = self
                        .prefetch
                        .as_mut()
                        .filter(|p| p.track_id == track_id && p.ready.is_none())
                    else {
                        // Superseded: dropping the stream cancels its download.
                        continue;
                    };
                    match result {
                        Ok(ready) => {
                            info!(track_id = %track_id, "process_async: next track prefetched");
                            prefetch.ready = Some(ready);
                        }
                        Err(err) => {
                            debug!(track_id = %track_id, err = %err, "process_async: prefetch failed");
                        }
                    }
                }
                AsyncResult::LyricsLoaded(lrc) => {
                    let parsed = deezer_core::player::lyrics::parse_lrc(&lrc);
                    self.status_msg = Some(t().fmt_loaded(parsed.tracks.len()));
                    self.lyrics = Some(parsed);
                    self.lyrics_error = None;
                }
                AsyncResult::LyricsUnavailable => {
                    self.lyrics = None;
                    self.lyrics_error = None;
                    self.status_msg = Some(t().no_album_info.into());
                }
                AsyncResult::LyricsError(err) => {
                    warn!(err = %err, "lyrics fetch failed");
                    self.lyrics = None;
                    self.lyrics_error = Some(err);
                }
                AsyncResult::TrackFetchError { err, generation } => {
                    // Ignore stale errors from a previous track request
                    if generation != self.track_generation {
                        info!(
                            gen = generation,
                            current_gen = self.track_generation,
                            err = %err,
                            "process_async: TrackFetchError IGNORED (stale generation)"
                        );
                        continue;
                    }
                    warn!(gen = generation, err = %err, consecutive_skips = self.consecutive_skip_count, "process_async: TrackFetchError, auto-skipping");
                    // `is_offline` is computed once at startup, so a connection
                    // lost mid-session still looks online. If the track is on
                    // disk, play that instead of skipping it.
                    let local = self
                        .player_state
                        .lock()
                        .ok()
                        .and_then(|state| state.current_track.clone())
                        .filter(|track| self.offline_index.has_track(&track.track_id));
                    if let Some(track) = local {
                        info!(track_id = %track.track_id, "process_async: falling back to the downloaded copy");
                        self.consecutive_skip_count = 0;
                        self.start_play_offline_track(track);
                        continue;
                    }
                    self.status_msg = Some(t().fmt_error(t().status_track_error, &err));
                    // Auto-skip to next track instead of stopping,
                    // but limit consecutive skips to avoid infinite loop
                    self.consecutive_skip_count += 1;
                    if self.consecutive_skip_count <= 5 {
                        self.play_next();
                    } else {
                        warn!("Too many consecutive track failures, stopping");
                        self.consecutive_skip_count = 0;
                        if let Ok(mut state) = self.player_state.lock() {
                            state.status = PlaybackStatus::Stopped;
                        }
                    }
                }
            }
        }
    }
}
