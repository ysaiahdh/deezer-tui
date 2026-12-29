use std::fs;

use deezer_core::config::Profile;

use super::*;

impl Daemon {
    /// Selection cursor of the list currently shown by the active tab.
    pub(super) fn selection_mut(&mut self) -> &mut usize {
        match self.active_tab {
            ActiveTab::Search => &mut self.search_selected,
            ActiveTab::Favorites => &mut self.favorites_selected,
            ActiveTab::Explore => match self.explore_category {
                ExploreCategory::Moods => &mut self.moods_selected,
                ExploreCategory::Categories => &mut self.genres_selected,
                ExploreCategory::Radios => &mut self.radios_selected,
            },
            ActiveTab::Downloads => &mut self.offline_selected,
        }
    }

    pub(super) fn export_playlist_to_file(
        &mut self,
        title: &str,
        tracks: &[TrackData],
        format: ExportFormat,
    ) {
        let content = match format {
            ExportFormat::M3U => deezer_core::export_import::export_m3u(tracks),
            ExportFormat::Csv => deezer_core::export_import::export_csv(tracks),
            ExportFormat::Json => deezer_core::export_import::export_json(tracks),
        };
        let dir = Config::data_dir()
            .map(|d| d.join("exports"))
            .unwrap_or_else(std::env::temp_dir);
        let _ = fs::create_dir_all(&dir);
        let mut safe_name = String::new();
        for c in title.chars() {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                safe_name.push(c);
            }
        }
        if safe_name.is_empty() {
            safe_name = "playlist".to_string();
        }
        let ext = match format {
            ExportFormat::M3U => "m3u",
            ExportFormat::Csv => "csv",
            ExportFormat::Json => "json",
        };
        let path = dir.join(format!("{safe_name}.{ext}"));
        if let Err(e) = fs::write(&path, content.as_bytes()) {
            self.status_msg = Some(t().export_error.replace("{e}", &e.to_string()));
        } else {
            self.status_msg = Some(format!("{} {}", t().export_playlist, path.display()));
        }
    }

    /// Item count of the list currently shown by the active tab.
    pub(super) fn current_list_len(&self) -> usize {
        match self.active_tab {
            ActiveTab::Search => self.search_display.len(),
            ActiveTab::Favorites => self.favorites_display.len(),
            ActiveTab::Explore => match self.explore_category {
                ExploreCategory::Moods => self.moods.len(),
                ExploreCategory::Categories => self.genres.len(),
                ExploreCategory::Radios => self.radios.len(),
            },
            ActiveTab::Downloads => match self.offline_category {
                OfflineCategory::Tracks => self.offline_index.tracks.len(),
                OfflineCategory::Albums => self.offline_index.albums.len(),
                OfflineCategory::Playlists => self.offline_index.playlists.len(),
            },
        }
    }

    /// Position of the active tab's category within its `ALL` list, and that
    /// list's length.
    pub(super) fn category_position(&self) -> (usize, usize) {
        fn pos<T: PartialEq>(all: &[T], current: &T) -> (usize, usize) {
            (
                all.iter().position(|c| c == current).unwrap_or(0),
                all.len(),
            )
        }
        match self.active_tab {
            ActiveTab::Search => pos(&SearchCategory::ALL, &self.search_category),
            ActiveTab::Favorites => pos(&FavoritesCategory::ALL, &self.favorites_category),
            ActiveTab::Explore => pos(&ExploreCategory::ALL, &self.explore_category),
            ActiveTab::Downloads => pos(&OfflineCategory::ALL, &self.offline_category),
        }
    }

    /// Switch the active tab's category to `index` in its `ALL` list, resetting
    /// the selection and kicking off whatever load the new category needs.
    /// Out-of-range indices and no-op switches are ignored.
    pub(super) fn set_category_index(&mut self, index: usize) {
        match self.active_tab {
            ActiveTab::Search => {
                let Some(&cat) = SearchCategory::ALL.get(index) else {
                    return;
                };
                if cat == self.search_category {
                    return;
                }
                self.search_category = cat;
                self.search_selected = 0;
                if !self.last_search_query.is_empty() {
                    self.start_search(self.last_search_query.clone());
                }
            }
            ActiveTab::Favorites => {
                let Some(&cat) = FavoritesCategory::ALL.get(index) else {
                    return;
                };
                if cat == self.favorites_category {
                    return;
                }
                self.favorites_category = cat;
                self.favorites_selected = 0;
                self.start_load_favorites_category();
            }
            ActiveTab::Explore => {
                let Some(&cat) = ExploreCategory::ALL.get(index) else {
                    return;
                };
                if cat == self.explore_category {
                    return;
                }
                self.explore_category = cat;
                if cat == ExploreCategory::Categories
                    && self.genres.is_empty()
                    && !self.genres_loading
                {
                    self.start_load_genres();
                }
            }
            ActiveTab::Downloads => {
                let Some(&cat) = OfflineCategory::ALL.get(index) else {
                    return;
                };
                if cat == self.offline_category {
                    return;
                }
                self.offline_category = cat;
                self.offline_selected = 0;
            }
        }
    }

    pub(super) fn handle_command(&mut self, cmd: Command) {
        match cmd {
            Command::GetSnapshot => {} // Snapshot is sent after every command anyway
            Command::Login { arl } => {
                self.config.arl = Some(arl.clone());
                // Multi-profile bookkeeping: keep the ARL in the active slot.
                let mut profiles = self.config.profiles.clone();
                let mut active = self
                    .config
                    .active_profile
                    .min(profiles.len().saturating_sub(1));
                if profiles.is_empty() {
                    profiles.push(Profile {
                        name: "Profil 1".into(),
                        arl: Some(arl.clone()),
                    });
                    active = 0;
                } else if profiles[active].arl.as_deref() != Some(arl.as_str()) {
                    profiles[active].arl = Some(arl.clone());
                }
                self.config.profiles = profiles.clone();
                self.config.active_profile = active;
                if let Err(e) = Config::update(|c| {
                    c.arl = Some(arl.clone());
                    c.profiles = profiles;
                    c.active_profile = active;
                }) {
                    warn!(err = %e, "failed to persist login profile");
                }
                self.start_login(arl);
            }
            Command::Search { query } => {
                self.last_search_query = query.clone();
                self.start_search(query);
            }
            Command::PlayFromSearch { index } => {
                // All view: play the picked item alone; a track also gets a
                // mix inspired by it queued up behind it.
                if self.search_category == SearchCategory::All {
                    if let Some(item) = self.search_display.get(index) {
                        if let Some(track) = item.track.clone() {
                            let with_mix = item.kind() == ItemKind::Track;
                            self.flow_active = false;
                            self.active_mood = None;
                            if let Ok(mut state) = self.player_state.lock() {
                                state.queue = vec![track.clone()];
                                state.queue_index = 0;
                            }
                            if with_mix {
                                self.start_seeded_mix(track.track_id.clone());
                            }
                            self.start_play_track(track);
                        }
                    }
                    return;
                }
                // Try to get a playable track from display items
                if let Some(item) = self.search_display.get(index) {
                    if let Some(track) = &item.track {
                        // Build queue from all playable tracks in search results
                        let playable: Vec<TrackData> = self
                            .search_display
                            .iter()
                            .filter_map(|d| d.track.clone())
                            .collect();
                        let queue_idx = playable
                            .iter()
                            .position(|t| t.track_id == track.track_id)
                            .unwrap_or(0);
                        self.flow_active = false;
                        self.active_mood = None;
                        if let Ok(mut state) = self.player_state.lock() {
                            state.queue = playable;
                            state.queue_index = queue_idx;
                        }
                        self.start_play_track(track.clone());
                    }
                }
            }
            Command::PlayFromFavorites { index } => {
                info!(
                    index,
                    favorites_display_len = self.favorites_display.len(),
                    "PlayFromFavorites"
                );
                if let Some(item) = self.favorites_display.get(index) {
                    if let Some(track) = &item.track {
                        let playable: Vec<TrackData> = self
                            .favorites_display
                            .iter()
                            .filter_map(|d| d.track.clone())
                            .collect();
                        let queue_idx = playable
                            .iter()
                            .position(|t| t.track_id == track.track_id)
                            .unwrap_or(0);
                        info!(track_id = %track.track_id, title = %track.title, queue_len = playable.len(), queue_idx, "PlayFromFavorites: setting queue and playing");
                        self.flow_active = false;
                        self.active_mood = None;
                        if let Ok(mut state) = self.player_state.lock() {
                            state.queue = playable;
                            state.queue_index = queue_idx;
                        }
                        self.start_play_track(track.clone());
                    }
                }
            }
            Command::TogglePause => {
                if let Some(ref engine) = self.engine {
                    engine.toggle_pause();
                }
            }
            Command::NextTrack => self.play_next(),
            Command::PrevTrack => self.play_prev(),
            Command::SetVolume { volume } => {
                let volume = volume.clamp(0.0, 1.0);
                if let Some(ref engine) = self.engine {
                    engine.set_volume(volume);
                } else if let Ok(mut state) = self.player_state.lock() {
                    // No engine yet (nothing playing) — keep state authoritative
                    // so the UI and MPRIS reflect the new volume.
                    state.volume = volume;
                }
                self.config.volume = volume;
                let _ = Config::update(|c| c.volume = volume);
            }
            Command::SetEqualizer { settings } => {
                self.eq.apply(&settings);
                let _ = Config::update(|c| c.equalizer = settings.clone());
                self.config.equalizer = settings;
            }
            Command::SetAudioSettings { mut settings } => {
                settings.sanitize();
                self.fx.set_speed(settings.playback_speed);
                self.fx.set_balance(settings.balance);
                self.fx.set_mono(settings.mono);
                self.fx.set_normalize(settings.normalize_audio);
                if let Some(engine) = self.engine.as_mut() {
                    engine.set_crossfade_secs(settings.crossfade_secs);
                }
                self.config.playback_speed = settings.playback_speed;
                self.config.balance = settings.balance;
                self.config.mono = settings.mono;
                self.config.normalize_audio = settings.normalize_audio;
                self.config.crossfade_secs = settings.crossfade_secs;
                self.config.low_data = settings.low_data;
                self.config.cache_ttl_secs = settings.cache_ttl_secs;
                self.config.prebuffer_bytes = settings.prebuffer_bytes;
                self.config.cdn_backoff_secs = settings.cdn_backoff_secs;
                self.config.offline_max_bytes = settings.offline_max_bytes;
                let saved = settings.clone();
                let _ = Config::update(move |c| {
                    c.playback_speed = saved.playback_speed;
                    c.balance = saved.balance;
                    c.mono = saved.mono;
                    c.normalize_audio = saved.normalize_audio;
                    c.crossfade_secs = saved.crossfade_secs;
                    c.low_data = saved.low_data;
                    c.cache_ttl_secs = saved.cache_ttl_secs;
                    c.prebuffer_bytes = saved.prebuffer_bytes;
                    c.cdn_backoff_secs = saved.cdn_backoff_secs;
                    c.offline_max_bytes = saved.offline_max_bytes;
                });
            }
            Command::SetOutputDevice { device } => {
                let mut switched = true;
                if let Some(engine) = self.engine.as_mut() {
                    match engine.switch_output_device(device.as_deref()) {
                        Ok(()) => {
                            info!(?device, "output device switched");
                        }
                        Err(e) => {
                            warn!(?device, err = %e, "failed to switch output device");
                            self.status_msg =
                                Some(t().fmt_error(t().status_audio_error, &e.to_string()));
                            switched = false;
                        }
                    }
                }
                if switched {
                    self.config.output_device = device.clone();
                    let saved = device.clone();
                    let _ = Config::update(move |c| c.output_device = saved);
                    self.output_devices = deezer_core::player::engine::output_devices();
                }
            }
            Command::SetQuality { quality } => {
                self.config.quality = quality;
                let _ = Config::update(|c| c.quality = quality);
                info!(
                    quality = quality.as_api_format(),
                    "preferred quality updated (applies to next track)"
                );
            }
            Command::SeekForward { secs } => {
                self.seek_relative(secs as i64);
            }
            Command::SeekBackward { secs } => {
                self.seek_relative(-(secs as i64));
            }
            Command::SeekAbsolute { secs } => {
                self.seek_absolute(secs);
            }
            Command::Stop => {
                if let Some(engine) = self.engine.as_mut() {
                    engine.stop();
                }
                self.prefetch = None;
            }
            Command::ToggleShuffle => {
                let (shuffle, queue_len, current) = {
                    let mut state = self.player_state.lock().unwrap();
                    state.shuffle = !state.shuffle;
                    if state.shuffle {
                        // Turning shuffle on clears repeat: the two are set from
                        // scratch, and repeat is then free to be re-enabled on
                        // top of shuffle (repeat does not clear shuffle).
                        state.repeat = RepeatMode::Off;
                    }
                    (state.shuffle, state.queue.len(), state.queue_index)
                };
                if shuffle {
                    // Start a fresh cycle from whatever is playing now.
                    self.rebuild_shuffle_order(queue_len, current);
                } else {
                    self.shuffle_order.clear();
                    self.shuffle_pos = 0;
                }
            }
            Command::CycleRepeat => {
                let mut state = self.player_state.lock().unwrap();
                state.repeat = match state.repeat {
                    RepeatMode::Off => RepeatMode::Queue,
                    RepeatMode::Queue => RepeatMode::Track,
                    RepeatMode::Track => RepeatMode::Off,
                };
            }
            Command::SetSleepTimer { mode } => {
                let _ = Config::update(|c| c.sleep_timer = mode);
                self.config.sleep_timer = mode;
                match mode {
                    Some(SleepTimerMode::Countdown { seconds }) => {
                        self.sleep_timer_deadline =
                            Some(Instant::now() + Duration::from_secs(seconds));
                        self.sleep_fade_active = false;
                    }
                    _ => {
                        self.sleep_timer_deadline = None;
                        self.sleep_fade_active = false;
                    }
                }
            }
            Command::RefreshFavorites => {
                self.refresh_favorites_category();
            }
            Command::InvalidateCache { target } => {
                self.start_invalidate_cache(target);
            }
            Command::SelectUp => {
                let sel = self.selection_mut();
                *sel = sel.saturating_sub(1);
            }
            Command::SelectDown => {
                let len = self.current_list_len();
                let sel = self.selection_mut();
                if len > 0 {
                    *sel = (*sel + 1).min(len - 1);
                }
            }
            Command::NextTab => {
                self.active_tab = match self.active_tab {
                    ActiveTab::Search => ActiveTab::Favorites,
                    ActiveTab::Favorites => ActiveTab::Explore,
                    ActiveTab::Explore => ActiveTab::Downloads,
                    ActiveTab::Downloads => ActiveTab::Search,
                };
            }
            Command::PrevTab => {
                self.active_tab = match self.active_tab {
                    ActiveTab::Search => ActiveTab::Downloads,
                    ActiveTab::Favorites => ActiveTab::Search,
                    ActiveTab::Explore => ActiveTab::Favorites,
                    ActiveTab::Downloads => ActiveTab::Explore,
                };
            }
            Command::NextCategory => {
                let (idx, count) = self.category_position();
                self.set_category_index((idx + 1) % count);
            }
            Command::PrevCategory => {
                let (idx, count) = self.category_position();
                self.set_category_index((idx + count - 1) % count);
            }
            Command::SetCategory { index } => self.set_category_index(index),
            Command::SetTab { tab } => self.active_tab = tab,
            Command::SelectIndex { index } => {
                let len = self.current_list_len();
                let sel = self.selection_mut();
                if len > 0 {
                    *sel = index.min(len - 1);
                }
            }
            Command::ShuffleFavorites => {
                // `self.favorites` is whatever the Favorites tab displays
                // (Recently Played, …): only trust it on the Tracks category.
                let favorites = match &self.favorites_cache.tracks {
                    Some(tracks) => tracks.clone(),
                    None if self.favorites_category == FavoritesCategory::Tracks => {
                        self.favorites.clone()
                    }
                    None => Vec::new(),
                };
                if !favorites.is_empty() {
                    // Set queue from favorites with shuffle enabled
                    self.flow_active = false;
                    self.active_mood = None;
                    if let Ok(mut state) = self.player_state.lock() {
                        state.queue = favorites.clone();
                        state.shuffle = true;
                        // Same rule as toggling shuffle by hand: enabling it
                        // clears repeat.
                        state.repeat = RepeatMode::Off;
                    }
                    // Pick a random track to start
                    use std::collections::hash_map::DefaultHasher;
                    use std::hash::{Hash, Hasher};
                    let mut hasher = DefaultHasher::new();
                    Instant::now().hash(&mut hasher);
                    let idx = hasher.finish() as usize % favorites.len();
                    if let Ok(mut state) = self.player_state.lock() {
                        state.queue_index = idx;
                    }
                    // Build the cycle around the track we're about to start.
                    self.rebuild_shuffle_order(favorites.len(), idx);
                    if let Some(track) = favorites.get(idx).cloned() {
                        self.start_play_track(track);
                    }
                }
            }
            Command::AddFavorite { track_id } => {
                if !self.favorite_track_ids.contains(&track_id) {
                    self.favorite_track_ids.push(track_id.clone());
                }
                self.start_add_favorite(track_id);
            }
            Command::RemoveFavorite { track_id } => {
                self.favorite_track_ids.retain(|id| id != &track_id);
                self.start_remove_favorite(track_id);
            }
            Command::AddFavoriteArtist { artist_id } => {
                self.start_add_favorite_artist(artist_id);
            }
            Command::RemoveFavoriteArtist { artist_id } => {
                self.start_remove_favorite_artist(artist_id);
            }
            Command::AddFavoriteAlbum { album_id } => {
                self.start_add_favorite_album(album_id);
            }
            Command::RemoveFavoriteAlbum { album_id } => {
                self.start_remove_favorite_album(album_id);
            }
            Command::RequestPlaylists => {
                self.start_load_playlists();
            }
            Command::AddToPlaylist {
                playlist_id,
                track_id,
            } => {
                self.start_add_to_playlist(playlist_id, track_id);
            }
            Command::RemoveFromPlaylist {
                playlist_id,
                track_id,
            } => {
                self.start_remove_from_playlist(playlist_id, track_id);
            }
            Command::CreatePlaylistAndAdd { title, track_id } => {
                self.start_create_playlist_and_add(title, track_id);
            }
            Command::RenamePlaylist {
                playlist_id,
                new_title,
            } => {
                self.start_rename_playlist(playlist_id, new_title);
            }
            Command::DeletePlaylist { playlist_id } => {
                self.start_delete_playlist(playlist_id);
            }
            Command::DislikeTrack { track_id } => {
                self.start_dislike_track(track_id);
            }
            Command::PlayNext { track } => {
                if let Ok(mut state) = self.player_state.lock() {
                    let insert_idx = state.queue_index + 1;
                    if insert_idx <= state.queue.len() {
                        state.queue.insert(insert_idx, track.clone());
                    } else {
                        state.queue.push(track.clone());
                    }
                }
                self.status_msg = Some(t().status_play_next.into());
            }
            Command::AddToQueue { track } => {
                if let Ok(mut state) = self.player_state.lock() {
                    state.queue.push(track.clone());
                }
                self.status_msg = Some(t().status_added_to_queue.into());
            }
            Command::PlayFromQueue { index } => {
                let track = {
                    let mut state = self.player_state.lock().unwrap();
                    if let Some(track) = state.queue.get(index).cloned() {
                        state.queue_index = index;
                        Some(track)
                    } else {
                        None
                    }
                };
                // Jumping straight to a track moves the shuffle cycle to it, so
                // next/prev continue from where the user actually is.
                if let Some(pos) = self.shuffle_order.iter().position(|&i| i == index) {
                    self.shuffle_pos = pos;
                }
                if let Some(track) = track {
                    self.start_play_track(track);
                }
            }
            Command::RemoveFromQueue { index } => {
                if let Ok(mut state) = self.player_state.lock() {
                    if index < state.queue.len() && index != state.queue_index {
                        state.queue.remove(index);
                        // Adjust queue_index if the removed track was before the current one
                        if index < state.queue_index {
                            state.queue_index = state.queue_index.saturating_sub(1);
                        }
                    }
                }
            }
            Command::MoveQueueItem { from, to } => {
                if let Ok(mut state) = self.player_state.lock() {
                    let len = state.queue.len();
                    if from < len && to < len && from != to {
                        let item = state.queue.remove(from);
                        state.queue.insert(to, item);
                        if state.queue_index == from {
                            state.queue_index = to;
                        } else if from < state.queue_index && to >= state.queue_index {
                            state.queue_index -= 1;
                        } else if from > state.queue_index && to <= state.queue_index {
                            state.queue_index += 1;
                        }
                    }
                }
            }
            Command::SaveQueueAsPlaylist { title } => {
                let track_ids: Vec<String> = self
                    .player_state
                    .lock()
                    .map(|s| s.queue.iter().map(|t| t.track_id.clone()).collect())
                    .unwrap_or_default();
                if !track_ids.is_empty() {
                    let client = Arc::clone(&self.client);
                    let tx = self.async_tx.clone();
                    tokio::spawn(async move {
                        let guard = client.lock().await;
                        match guard.create_playlist(&title).await {
                            Ok(playlist_id) => {
                                let ids: Vec<&str> = track_ids.iter().map(String::as_str).collect();
                                match guard.add_to_playlist(&playlist_id, &ids).await {
                                    Ok(_) => {
                                        let _ = tx.send(AsyncResult::PlaylistCreatedAndAdded {
                                            playlist_id,
                                        });
                                    }
                                    Err(e) => {
                                        let _ = tx
                                            .send(AsyncResult::PlaylistCreatedError(e.to_string()));
                                    }
                                }
                            }
                            Err(e) => {
                                let _ = tx.send(AsyncResult::PlaylistCreatedError(e.to_string()));
                            }
                        }
                    });
                }
            }
            Command::StartMix { track_id } => {
                self.start_mix(track_id);
            }
            Command::StartFlow => {
                self.flow_active = false;
                self.active_mood = None;
                self.start_flow();
            }
            Command::GetAlbumDetail { album_id } => {
                self.start_load_album_detail(album_id);
            }
            Command::GetArtistDetail { artist_id } => {
                self.start_load_artist_detail(artist_id);
            }
            Command::PlayFromArtist { index } => {
                if let Some(ref detail) = self.artist_detail {
                    if let Some(track) = detail.top_tracks.get(index).cloned() {
                        self.flow_active = false;
                        self.active_mood = None;
                        if let Ok(mut state) = self.player_state.lock() {
                            state.queue = detail.top_tracks.clone();
                            state.queue_index = index;
                        }
                        self.start_play_track(track);
                    }
                }
            }
            Command::OpenArtistAlbum { index } => {
                if let Some(ref detail) = self.artist_detail {
                    let albums = detail.albums_for_tab(self.artist_detail_sub_tab);
                    if let Some(album) = albums.get(index) {
                        let album_id = album.album_id.clone();
                        self.start_load_album_detail(album_id);
                    }
                }
            }
            Command::PlayFromAlbum { index } => {
                if let Some(ref detail) = self.album_detail {
                    if let Some(track) = detail.tracks.get(index).cloned() {
                        // Set queue from album tracks
                        self.flow_active = false;
                        self.active_mood = None;
                        if let Ok(mut state) = self.player_state.lock() {
                            state.queue = detail.tracks.clone();
                            state.queue_index = index;
                        }
                        self.start_play_track(track);
                    }
                }
            }
            Command::GetPlaylistDetail { playlist_id } => {
                self.start_load_playlist_detail(playlist_id);
            }
            Command::GetShowDetail { show_id } => {
                self.start_load_show_detail(show_id);
            }
            Command::PlayFromPlaylist { index, order } => {
                if let Some(ref detail) = self.playlist_detail {
                    if let Some(track) = detail.tracks.get(index).cloned() {
                        self.flow_active = false;
                        self.active_mood = None;
                        let (queue, queue_index) = playlist_queue(&detail.tracks, index, &order);
                        if let Ok(mut state) = self.player_state.lock() {
                            state.queue = queue;
                            state.queue_index = queue_index;
                        }
                        self.start_play_track(track);
                    }
                }
            }
            Command::GetGenreDetail { genre_id, name } => {
                self.start_load_genre_detail(genre_id, name);
            }
            Command::PlayFromGenreTrack { index } => {
                if let Some(ref detail) = self.genre_detail {
                    if let Some(track) = detail.tracks.get(index).cloned() {
                        self.flow_active = false;
                        self.active_mood = None;
                        if let Ok(mut state) = self.player_state.lock() {
                            state.queue = detail.tracks.clone();
                            state.queue_index = index;
                        }
                        self.start_play_track(track);
                    }
                }
            }
            Command::PlayFromGenreRadio { index } => {
                if let Some(ref detail) = self.genre_detail {
                    if let Some(radio) = detail.radios.get(index) {
                        let radio_id = radio.id;
                        self.start_play_radio(radio_id);
                    }
                }
            }
            Command::Logout => {
                // Clear ARL, stop playback, return to login screen
                self.config.arl = None;
                let _ = Config::update(|c| c.arl = None);
                self.screen = Screen::Login;
                self.user_name = None;
                self.master_key = None;
                self.engine = None;
                if let Ok(mut state) = self.player_state.lock() {
                    state.status = PlaybackStatus::Stopped;
                    state.current_track = None;
                    state.queue.clear();
                    state.queue_index = 0;
                }
                self.search_results.clear();
                self.search_display.clear();
                self.favorites.clear();
                self.favorites_display.clear();
                self.radios.clear();
                self.genres.clear();
                self.genre_detail = None;
                self.playlists.clear();
                self.nav_overlay = None;
                self.nav_overlay_stack.clear();
                self.status_msg = None;
                self.login_error = None;
                self.login_loading = false;
            }
            Command::LoadRadios => {
                self.start_load_radios();
            }
            Command::PlayFromRadio { index } => {
                if let Some(radio) = self.radios.get(index) {
                    let radio_id = radio.id;
                    self.start_play_radio(radio_id);
                }
            }
            Command::LoadMoods => {
                self.start_load_moods();
            }
            Command::PlayFromMood { index } => {
                if let Some(mood) = self.moods.get(index).cloned() {
                    self.flow_active = false;
                    let core_mood = deezer_core::api::models::MoodItem {
                        id: mood.id,
                        title: mood.title,
                        target: mood.target,
                        radio_id: mood.radio_id,
                    };
                    self.start_play_mood(core_mood, false);
                }
            }
            Command::LoadGenres => {
                self.start_load_genres();
            }
            Command::DownloadOffline { track } => {
                self.start_download_offline(track);
            }
            Command::DownloadAlbumOffline { album_id } => {
                self.start_download_album_offline(album_id);
            }
            Command::DownloadPlaylistOffline { playlist_id } => {
                self.start_download_playlist_offline(playlist_id);
            }
            Command::RemoveOfflineTrack { track_id } => {
                self.offline_index.remove_track(&track_id);
                let _ = self.offline_index.save();
                self.status_msg = Some(t().status_removed_offline.into());
            }
            Command::RemoveOfflineAlbum { album_id } => {
                self.offline_index.remove_album(&album_id);
                let _ = self.offline_index.save();
                self.status_msg = Some(t().status_removed_offline.into());
            }
            Command::RemoveOfflinePlaylist { playlist_id } => {
                self.offline_index.remove_playlist(&playlist_id);
                let _ = self.offline_index.save();
                self.status_msg = Some(t().status_removed_offline.into());
            }
            Command::ExportPlaylist {
                playlist_id,
                format,
            } => {
                let cached = self
                    .offline_index
                    .playlists
                    .iter()
                    .find(|p| p.playlist_id == *playlist_id)
                    .map(|p| (p.title.clone(), p.tracks.clone()))
                    .or_else(|| {
                        self.playlist_detail
                            .as_ref()
                            .filter(|d| d.playlist_id == *playlist_id)
                            .map(|d| (d.title.clone(), d.tracks.clone()))
                    })
                    .or_else(|| {
                        self.favorites_cache
                            .playlist_details
                            .get(&playlist_id)
                            .map(|d| (d.title.clone(), d.tracks.clone()))
                    });
                if let Some((title, tracks)) = cached {
                    self.export_playlist_to_file(&title, &tracks, format);
                    return;
                }
                let tx = self.async_tx.clone();
                let client = Arc::clone(&self.client);
                let id = playlist_id.clone();
                tokio::spawn(async move {
                    let client = client.lock().await;
                    match client.get_playlist_detail(&id).await {
                        Ok(detail) => {
                            let _ = tx.send(AsyncResult::ExportPlaylistReady {
                                title: detail.title,
                                tracks: detail.tracks,
                                format,
                            });
                        }
                        Err(e) => {
                            let _ = tx.send(AsyncResult::ExportPlaylistError(format!(
                                "{} {}: {}",
                                t().export_playlist,
                                id,
                                e
                            )));
                        }
                    }
                });
            }
            Command::ImportPlaylistFile { path: file_path } => {
                let text = match fs::read_to_string(file_path.as_str()) {
                    Ok(c) => c,
                    Err(e) => {
                        self.status_msg =
                            Some(format!("{} {}: {}", t().import_playlist, file_path, e));
                        return;
                    }
                };
                let format = match deezer_core::export_import::detect_format(file_path.as_ref()) {
                    Some(f) => f,
                    None => {
                        self.status_msg = Some(format!(
                            "{} {}: unsupported format",
                            t().import_playlist,
                            file_path
                        ));
                        return;
                    }
                };
                let ids = deezer_core::export_import::import_track_ids(&text, format);
                if ids.is_empty() {
                    self.status_msg = Some(t().imported_tracks.replace("{n}", "0"));
                    return;
                }
                let tx = self.async_tx.clone();
                let client = Arc::clone(&self.client);
                tokio::spawn(async move {
                    let client = client.lock().await;
                    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
                    match client.get_tracks(&refs).await {
                        Ok(tracks) => {
                            let _ = tx.send(AsyncResult::ImportedTracks(tracks));
                        }
                        Err(e) => {
                            let _ = tx.send(AsyncResult::ImportError(e.to_string()));
                        }
                    }
                });
            }
            Command::PlayFromOffline { index } => {
                let tracks: Vec<TrackData> = self
                    .offline_index
                    .tracks
                    .iter()
                    .map(|ot| ot.track.clone())
                    .collect();
                if let Some(track) = tracks.get(index).cloned() {
                    self.flow_active = false;
                    self.active_mood = None;
                    if let Ok(mut state) = self.player_state.lock() {
                        state.queue = tracks;
                        state.queue_index = index;
                    }
                    self.start_play_offline_track(track);
                }
            }
            Command::PlayOfflineAlbum {
                album_id,
                track_index,
            } => {
                if let Some(album) = self
                    .offline_index
                    .albums
                    .iter()
                    .find(|a| a.album_id == album_id)
                {
                    let tracks = album.tracks.clone();
                    if let Some(track) = tracks.get(track_index).cloned() {
                        self.flow_active = false;
                        self.active_mood = None;
                        if let Ok(mut state) = self.player_state.lock() {
                            state.queue = tracks;
                            state.queue_index = track_index;
                        }
                        self.start_play_offline_track(track);
                    }
                }
            }
            Command::PlayOfflinePlaylist {
                playlist_id,
                track_index,
            } => {
                if let Some(playlist) = self
                    .offline_index
                    .playlists
                    .iter()
                    .find(|p| p.playlist_id == playlist_id)
                {
                    let tracks = playlist.tracks.clone();
                    if let Some(track) = tracks.get(track_index).cloned() {
                        self.flow_active = false;
                        self.active_mood = None;
                        if let Ok(mut state) = self.player_state.lock() {
                            state.queue = tracks;
                            state.queue_index = track_index;
                        }
                        self.start_play_offline_track(track);
                    }
                }
            }
            Command::PushNavOverlay(nav) => {
                if let Some(current) = self.nav_overlay.take() {
                    self.nav_overlay_stack.push(current);
                }
                self.nav_overlay = Some(nav);
            }
            Command::PopNavOverlay => {
                self.nav_overlay = self.nav_overlay_stack.pop();
            }
            Command::ClearNavOverlayStack => {
                self.nav_overlay = None;
                self.nav_overlay_stack.clear();
            }
            Command::GetLyrics { track_id } => {
                // Fetch lyrics for the currently playing track (or the given id
                // if it matches). Uses cached metadata from player_state.
                self.lyrics_error = None;
                let track = self
                    .player_state
                    .lock()
                    .ok()
                    .and_then(|s| s.current_track.clone());
                match track {
                    Some(t) if t.track_id == track_id => {
                        self.fetch_lyrics_for(&t);
                    }
                    _ => {
                        // No matching playing track — report unavailable.
                        let tx = self.async_tx.clone();
                        tokio::spawn(async move {
                            let _ = tx.send(AsyncResult::LyricsUnavailable);
                        });
                    }
                }
            }
            Command::ToggleVisualizer => {
                self.visualizer_enabled = !self.visualizer_enabled;
                if let Some(engine) = self.engine.as_mut() {
                    engine.set_visualizer_enabled(self.visualizer_enabled);
                }
                if !self.visualizer_enabled {
                    self.fft_magnitudes.clear();
                }
            }
            Command::Shutdown => {
                // Handled in the main loop
            }
            Command::ShowStats => {
                self.screen = Screen::Stats;
            }
            Command::ShowMain => {
                self.screen = Screen::Main;
            }
            Command::StartRadioFromArtist { artist_id } => {
                // Resolve one of the artist's top tracks, then seed the smart
                // radio with it (same machinery as StartMix).
                let client = Arc::clone(&self.client);
                let tx = self.async_tx.clone();
                tokio::spawn(async move {
                    let client = client.lock().await;
                    match client.get_artist_detail(&artist_id).await {
                        Ok(detail) => {
                            if let Some(first) = detail.top_tracks.first() {
                                let _ = tx.send(AsyncResult::SeedTrackReady {
                                    seed_id: first.track_id.clone(),
                                });
                            } else {
                                let _ = tx
                                    .send(AsyncResult::MixError("Artist has no top tracks".into()));
                            }
                        }
                        Err(e) => {
                            let _ = tx.send(AsyncResult::MixError(e.to_string()));
                        }
                    }
                });
            }
            Command::CycleProfile => {
                let n = self.config.profiles.len();
                if n == 0 {
                    self.status_msg = Some(t().no_profiles.into());
                    return;
                }
                let idx = (self.config.active_profile + 1) % n;
                let arl = self.config.profiles[idx].arl.clone();
                if let Some(arl) = arl {
                    self.config.active_profile = idx;
                    self.config.arl = Some(arl.clone());
                    if let Err(e) = Config::update(|c| {
                        c.active_profile = idx;
                        c.arl = Some(arl.clone());
                    }) {
                        warn!(err = %e, "failed to persist active profile");
                    }
                    self.start_login(arl);
                } else {
                    self.status_msg = Some(t().no_profiles.into());
                }
            }
            Command::ToggleOfflineAutoSync => {
                let _ = Config::update(|c| c.offline_auto_sync = !c.offline_auto_sync);
                self.config.offline_auto_sync = !self.config.offline_auto_sync;
                self.status_msg = Some(if self.config.offline_auto_sync {
                    t().offline_auto_sync_on.into()
                } else {
                    t().offline_auto_sync_off.into()
                });
            }
            Command::BanArtist { artist_id } => {
                let mut blocklist = deezer_core::blocklist::Blocklist::load();
                if blocklist.ban_artist(&artist_id) {
                    self.status_msg = Some(t().artist_banned.replace("{id}", &artist_id));
                } else {
                    self.status_msg = Some(t().ban_artist.into());
                }
            }
            Command::BanTrack { track_id } => {
                let mut blocklist = deezer_core::blocklist::Blocklist::load();
                if blocklist.ban_track(&track_id) {
                    self.status_msg = Some(t().track_banned.replace("{id}", &track_id));
                } else {
                    self.status_msg = Some(t().ban_track.into());
                }
            }
            Command::SwitchProfile { index } => {
                if index >= self.config.profiles.len() {
                    self.status_msg = Some(t().no_profiles.into());
                    return;
                }
                let profile = self.config.profiles[index].clone();
                if let Some(arl) = profile.arl.clone() {
                    self.config.active_profile = index;
                    self.config.arl = Some(arl.clone());
                    if let Err(e) = Config::update(|c| {
                        c.active_profile = index;
                        c.arl = Some(arl.clone());
                    }) {
                        warn!(err = %e, "failed to persist active profile");
                    }
                    self.start_login(arl);
                } else {
                    self.status_msg = Some(t().no_profiles.into());
                }
            }
        }
    }

    pub(super) fn snapshot(&self) -> DaemonSnapshot {
        let state = self.player_state.lock().unwrap();
        DaemonSnapshot {
            screen: self.screen,
            active_tab: self.active_tab,
            status: state.status,
            current_track: state.current_track.clone(),
            quality: state.quality,
            position_secs: state.position_secs,
            duration_secs: state.duration_secs,
            volume: state.volume,
            shuffle: state.shuffle,
            repeat: state.repeat,
            equalizer: self.config.equalizer.clone(),
            audio: AudioSettings {
                playback_speed: self.config.playback_speed,
                balance: self.config.balance,
                mono: self.config.mono,
                normalize_audio: self.config.normalize_audio,
                crossfade_secs: self.config.crossfade_secs,
                low_data: self.config.low_data,
                cache_ttl_secs: self.config.cache_ttl_secs,
                prebuffer_bytes: self.config.prebuffer_bytes,
                cdn_backoff_secs: self.config.cdn_backoff_secs,
                offline_max_bytes: self.config.offline_max_bytes,
            },
            output_device: self.config.output_device.clone(),
            output_devices: self.output_devices.clone(),
            queue: state.queue.clone(),
            queue_index: state.queue_index,
            search_results: self.search_results.clone(),
            search_selected: self.search_selected,
            search_loading: self.search_loading,
            search_category: self.search_category,
            search_display: self.search_display.clone(),
            recent_searches: self.favorites_cache.recent_searches.clone(),
            favorites: self.favorites.clone(),
            favorites_selected: self.favorites_selected,
            favorites_loading: self.favorites_loading,
            favorites_category: self.favorites_category,
            favorites_display: self.favorites_display.clone(),
            favorite_track_ids: self.favorite_track_ids.clone(),
            favorite_artist_ids: self.favorite_artist_ids.clone(),
            favorite_album_ids: self.favorite_album_ids.clone(),
            offline_category: self.offline_category,
            offline_tracks: {
                // Tracks listed on their own: those not covered by a downloaded
                // album or playlist.
                let grouped_track_ids: std::collections::HashSet<&str> = self
                    .offline_index
                    .albums
                    .iter()
                    .flat_map(|a| a.tracks.iter().map(|t| t.track_id.as_str()))
                    .chain(
                        self.offline_index
                            .playlists
                            .iter()
                            .flat_map(|p| p.tracks.iter().map(|t| t.track_id.as_str())),
                    )
                    .collect();
                self.offline_index
                    .tracks
                    .iter()
                    .filter(|t| !grouped_track_ids.contains(t.track.track_id.as_str()))
                    .cloned()
                    .collect()
            },
            offline_albums: self.offline_index.albums.clone(),
            offline_playlists: self.offline_index.playlists.clone(),
            offline_selected: self.offline_selected,
            offline_loading: self.offline_loading,
            offline_track_ids: self.offline_index.track_ids(),
            explore_category: self.explore_category,
            radios: self.radios.clone(),
            radios_selected: self.radios_selected,
            radios_loading: self.radios_loading,
            moods: self.moods.clone(),
            moods_selected: self.moods_selected,
            moods_loading: self.moods_loading,
            genres: self.genres.clone(),
            genres_selected: self.genres_selected,
            genres_loading: self.genres_loading,
            playlists: self.playlists.clone(),
            album_detail: self.album_detail.clone(),
            album_detail_selected: self.album_detail_selected,
            album_detail_loading: self.album_detail_loading,
            artist_detail: self.artist_detail.clone(),
            artist_detail_selected: self.artist_detail_selected,
            artist_detail_loading: self.artist_detail_loading,
            artist_detail_sub_tab: self.artist_detail_sub_tab,
            playlist_detail: self.playlist_detail.clone(),
            playlist_detail_selected: self.playlist_detail_selected,
            playlist_detail_loading: self.playlist_detail_loading,
            genre_detail: self.genre_detail.clone(),
            genre_detail_loading: self.genre_detail_loading,
            nav_overlay: self.nav_overlay.clone(),
            nav_overlay_stack: self.nav_overlay_stack.clone(),

            sleep_timer_remaining_secs: match self.config.sleep_timer {
                None => None,
                Some(SleepTimerMode::Countdown { .. }) => self
                    .sleep_timer_deadline
                    .map(|d| d.duration_since(Instant::now()).as_secs())
                    .filter(|r| *r > 0),
                Some(SleepTimerMode::EndOfTrack) => {
                    if state.status == PlaybackStatus::Playing
                        || state.status == PlaybackStatus::Paused
                    {
                        (state.duration_secs - state.position_secs).into()
                    } else {
                        None
                    }
                }
            },
            stats_summary: {
                if self.stats_dirty.get() {
                    let fresh = deezer_core::stats::StatsLog::new().summary();
                    self.stats_dirty.set(false);
                    *self.stats_summary.borrow_mut() = Some(fresh.clone());
                    fresh
                } else {
                    self.stats_summary.borrow().clone().unwrap_or_default()
                }
            },
            status_msg: self.status_msg.clone(),
            login_error: self.login_error.clone(),
            login_loading: self.login_loading,
            user_name: self.user_name.clone(),
            is_offline: self.is_offline,
            lyrics: self.lyrics.clone(),
            lyrics_error: self.lyrics_error.clone(),
            visualizer_enabled: self.visualizer_enabled,
            fft_magnitudes: self.fft_magnitudes.clone(),
        }
    }

    // --- Async actions ---
}
