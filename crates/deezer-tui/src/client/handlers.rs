use super::*;

impl Client {
    /// Get the current cover art URL from album/artist detail overlay.
    fn current_cover_url(&self) -> Option<&str> {
        // Search overlay chain (current + stack) for an active album/artist detail.
        let active = std::iter::once(self.view.overlay.as_ref())
            .chain(self.view.overlay_stack.iter().rev().map(Some))
            .find(|o| {
                matches!(
                    o,
                    Some(Overlay::AlbumDetail { .. }) | Some(Overlay::ArtistDetail)
                )
            });
        match active {
            Some(Some(Overlay::AlbumDetail { .. })) => self
                .view
                .album_detail
                .as_ref()
                .map(|d| d.cover_url.as_str())
                .filter(|u| !u.is_empty()),
            Some(Some(Overlay::ArtistDetail)) => {
                // When browsing Albums/Lives/Other, show selected album cover if available
                let album_cover = match self.view.artist_detail_sub_tab {
                    ArtistSubTab::Albums | ArtistSubTab::Lives | ArtistSubTab::Other => {
                        self.view.artist_detail.as_ref().and_then(|d| {
                            let filtered = d.albums_for_tab(self.view.artist_detail_sub_tab);
                            filtered
                                .get(self.view.artist_detail_selected)
                                .map(|a| a.cover_url.as_str())
                                .filter(|u| !u.is_empty())
                        })
                    }
                    _ => None,
                };
                album_cover.or_else(|| {
                    self.view
                        .artist_detail
                        .as_ref()
                        .map(|d| d.picture_url.as_str())
                        .filter(|u| !u.is_empty())
                })
            }
            _ => None,
        }
    }

    /// Trigger async image fetch if the cover URL changed.
    /// Uses in-memory cache to avoid re-downloading images already seen on this page.
    /// Returns true when the displayed cover state changed.
    pub(super) fn maybe_fetch_cover_image(&mut self) -> bool {
        let url = match self.current_cover_url() {
            Some(u) => u.to_string(),
            None => {
                // No overlay or no URL — clear image and cache
                let changed = self.view.cover_image.take().is_some();
                self.view.cover_image_url.clear();
                self.image_cache.clear();
                return changed;
            }
        };

        if url == self.view.cover_image_url {
            return false; // Already loaded or loading
        }

        // Mark as loading this URL (prevents re-triggering)
        self.view.cover_image_url = url.clone();
        self.view.cover_image = None;

        // Check cache first — instant display without HTTP fetch
        if let Some(img) = self.image_cache.get(&url) {
            let proto = self.picker.new_resize_protocol(img.clone());
            self.view.cover_image = Some(proto);
            return true;
        }

        let tx = self.image_tx.clone();
        tokio::spawn(async move {
            match reqwest::get(&url).await {
                Ok(resp) => {
                    if let Ok(bytes) = resp.bytes().await {
                        if let Ok(img) = image::load_from_memory(&bytes) {
                            let _ = tx.send((url, img));
                        }
                    }
                }
                Err(e) => {
                    debug!("Failed to fetch cover image: {e}");
                }
            }
        });
        true
    }

    /// Cover URL of the currently playing track (same CDN pattern as MPRIS/SMTC),
    /// or `None` when no track is loaded or it has no album picture.
    fn current_track_cover_url(view: &ViewState) -> Option<String> {
        let track = view.current_track.as_ref()?;
        if track.album_picture.is_empty() {
            return None;
        }
        Some(format!(
            "https://e-cdns-images.dzcdn.net/images/cover/{}/256x256-000000-80-0-0.jpg",
            track.album_picture
        ))
    }

    /// Fetch the current track's cover and extract the adaptive Liquid Glass
    /// palette from it. Runs at most once per cover URL (same album between
    /// two tracks is not re-fetched); resets the palette when no track is
    /// loaded. Returns true when the palette state changed.
    pub(super) fn maybe_fetch_track_palette(&mut self) -> bool {
        let url = match Self::current_track_cover_url(&self.view) {
            Some(u) => u,
            None => {
                // No track (or no cover): fall back to the default Liquid Glass
                // palette and forget the previous source.
                let changed = self.view.adaptive_palette.take().is_some();
                self.view.palette_url.clear();
                if changed {
                    Theme::set_adaptive_palette(None);
                }
                return changed;
            }
        };

        if url == self.view.palette_url {
            return false; // Already loaded, loading, or unchanged cover
        }

        // Mark as in-flight before spawning (prevents duplicate fetches).
        self.view.palette_url = url.clone();

        let tx = self.palette_tx.clone();
        tokio::spawn(async move {
            match reqwest::get(&url).await {
                Ok(resp) => {
                    if let Ok(bytes) = resp.bytes().await {
                        if let Ok(img) = image::load_from_memory(&bytes) {
                            // Extraction is cheap on the thumbnail-sized image;
                            // done here (off the render thread) once per cover.
                            let palette = crate::adaptive_color::extract(&img);
                            let _ = tx.send((url, palette));
                        }
                    }
                }
                Err(e) => {
                    debug!("Failed to fetch track cover for palette: {e}");
                }
            }
        });
        true
    }

    /// Build the window/tab title for a track: `deezer-tui: ▶ ♥ Title — Artist`.
    /// The heart is only present when the track is one of the user's favorites.
    ///
    /// Track metadata comes from the Deezer API and is written inside an OSC
    /// escape (`ESC ] 0 ; … BEL`), so it must be stripped of control characters
    /// first — a raw BEL would end the OSC string and let the rest of the name
    /// be parsed by the terminal as escape sequences.
    pub(super) fn terminal_title(
        status_icon: &str,
        track: &TrackData,
        is_favorite: bool,
    ) -> String {
        let heart = if is_favorite { "♥ " } else { "" };
        format!(
            "deezer-tui: {status_icon} {heart}{} — {}",
            sanitize(&track.title),
            sanitize(&track.artist)
        )
    }

    /// Update the terminal emulator window/tab title with current playback info.
    pub(super) fn update_terminal_title(&mut self) {
        let title = match (&self.view.status, &self.view.current_track) {
            (PlaybackStatus::Playing, Some(track)) => {
                Self::terminal_title("▶", track, self.view.is_track_favorite(&track.track_id))
            }
            (PlaybackStatus::Paused, Some(track)) => {
                Self::terminal_title("⏸", track, self.view.is_track_favorite(&track.track_id))
            }
            _ => "deezer-tui".to_string(),
        };
        if title == self.last_terminal_title {
            return;
        }
        let _ = io::stdout().execute(SetTitle(&title));
        self.last_terminal_title = title;
    }
}

impl ViewState {
    /// Apply the daemon snapshot to the visible state and report whether any
    /// applied field changed, so the client can skip redrawing idle frames.
    pub(super) fn update_from_snapshot(&mut self, snap: DaemonSnapshot) -> bool {
        let prev_screen = self.screen;

        let mut changed = false;
        let recent_searches_changed = self.recent_searches != snap.recent_searches;
        macro_rules! mark_changed {
            ($($field:ident),+ $(,)?) => {
                $(changed |= self.$field != snap.$field;)+
            };
        }
        mark_changed!(
            screen,
            active_tab,
            status,
            current_track,
            quality,
            position_secs,
            duration_secs,
            volume,
            equalizer,
            audio,
            output_device,
            output_devices,
            shuffle,
            repeat,
            queue,
            queue_index,
            search_results,
            search_selected,
            search_loading,
            search_category,
            search_display,
            recent_searches,
            favorites,
            favorites_selected,
            favorites_loading,
            favorites_category,
            favorites_display,
            favorite_track_ids,
            favorite_artist_ids,
            favorite_album_ids,
            offline_category,
            offline_tracks,
            offline_albums,
            offline_playlists,
            offline_selected,
            offline_loading,
            offline_track_ids,
            explore_category,
            album_detail,
            album_detail_loading,
            artist_detail,
            artist_detail_loading,
            playlist_detail,
            playlist_detail_loading,
            genre_detail,
            genre_detail_loading,
            login_error,
            login_loading,
            user_name,
            is_offline,
            sleep_timer_remaining_secs,
        );
        let radios_changed =
            self.radios != snap.radios || self.radios_loading != snap.radios_loading;
        let moods_changed = self.moods != snap.moods || self.moods_loading != snap.moods_loading;
        let genres_changed =
            self.genres != snap.genres || self.genres_loading != snap.genres_loading;
        let nav_sync = !self.nav_synced_from_daemon && self.is_nav_or_none_overlay();
        let status_msg_changed = snap.status_msg != self.status_msg;
        let visualizer_changed = self.visualizer_active != snap.visualizer_enabled
            || self.fft_magnitudes.as_ref() != &snap.fft_magnitudes;
        let lyrics_changed =
            self.lyrics_data != snap.lyrics || self.lyrics_error != snap.lyrics_error;
        changed |= radios_changed
            || moods_changed
            || genres_changed
            || nav_sync
            || visualizer_changed
            || lyrics_changed;

        self.screen = snap.screen;
        self.active_tab = snap.active_tab;
        self.status = snap.status;
        self.current_track = snap.current_track;
        self.quality = snap.quality;
        self.position_secs = snap.position_secs;
        self.duration_secs = snap.duration_secs;
        self.volume = snap.volume;
        self.equalizer = snap.equalizer;
        self.audio = snap.audio;
        self.output_device = snap.output_device;
        self.output_devices = snap.output_devices;
        self.shuffle = snap.shuffle;
        self.repeat = snap.repeat;
        self.queue = snap.queue;
        self.queue_index = snap.queue_index;
        self.search_results = snap.search_results;
        self.search_selected = snap.search_selected;
        self.search_loading = snap.search_loading;
        self.search_category = snap.search_category;
        self.search_display = snap.search_display;
        self.recent_searches = snap.recent_searches;
        if recent_searches_changed {
            self.recent_search_selected = 0;
        } else if self.recent_search_selected >= self.recent_searches.len() {
            self.recent_search_selected = 0;
        }
        self.favorites = snap.favorites;
        self.favorites_selected = snap.favorites_selected;
        self.favorites_loading = snap.favorites_loading;
        // Reset filter when category changes
        if self.favorites_category != snap.favorites_category {
            self.favorites_filter_input.clear();
            self.favorites_filter_typing = false;
        }
        self.favorites_category = snap.favorites_category;
        self.favorites_display = snap.favorites_display;
        self.apply_favorites_filter();
        self.favorite_track_ids = snap.favorite_track_ids;
        self.favorite_artist_ids = snap.favorite_artist_ids;
        self.favorite_album_ids = snap.favorite_album_ids;
        self.offline_category = snap.offline_category;
        self.offline_tracks = snap.offline_tracks;
        self.offline_albums = snap.offline_albums;
        self.offline_playlists = snap.offline_playlists;
        self.clamp_offline_selection();
        self.offline_selected = snap.offline_selected;
        self.offline_loading = snap.offline_loading;
        self.offline_track_ids = snap.offline_track_ids;
        self.explore_category = snap.explore_category;
        // Update radios and re-apply filter
        if radios_changed {
            self.radios = snap.radios;
            self.radios_loading = snap.radios_loading;
            self.apply_radio_filter();
        }
        // Update moods
        if moods_changed {
            self.moods = snap.moods;
            self.moods_loading = snap.moods_loading;
        }
        // Update genres and re-apply filter
        if genres_changed {
            self.genres = snap.genres;
            self.genres_loading = snap.genres_loading;
            self.apply_genres_filter();
        }

        self.album_detail = snap.album_detail;
        // Don't overwrite album_detail_selected — it's managed client-side
        self.album_detail_loading = snap.album_detail_loading;
        self.artist_detail = snap.artist_detail;
        // Don't overwrite artist_detail_selected or sub_tab — managed client-side
        self.artist_detail_loading = snap.artist_detail_loading;
        self.playlist_detail = snap.playlist_detail;
        // Don't overwrite playlist_detail selected — it's managed client-side via Overlay
        self.playlist_detail_loading = snap.playlist_detail_loading;
        self.genre_detail = snap.genre_detail;
        self.genre_detail_loading = snap.genre_detail_loading;

        // Restore navigation overlay from daemon state.
        // Only apply if the current overlay is a nav type or None (don't clobber UI overlays).
        // Skip entirely once we've synced once — the client is authoritative for nav
        // afterwards. Reapplying every tick races with pending client-side pushes
        // (which are async to the daemon) and causes flicker + loss of stack state.
        if nav_sync {
            let new_overlay = snap.nav_overlay.map(|n| n.to_overlay());
            // Preserve client-side `selected` for PlaylistDetail: the daemon only
            // tracks that the overlay *exists*, not the cursor position within it.
            // Without this, every 250ms tick would reset selected to 0.
            self.overlay = match (new_overlay, &self.overlay) {
                (
                    Some(Overlay::PlaylistDetail { .. }),
                    Some(Overlay::PlaylistDetail { selected }),
                ) => Some(Overlay::PlaylistDetail {
                    selected: *selected,
                }),
                (
                    Some(Overlay::GenreDetail { .. }),
                    Some(Overlay::GenreDetail { sub_tab, selected }),
                ) => Some(Overlay::GenreDetail {
                    sub_tab: *sub_tab,
                    selected: *selected,
                }),
                (new, _) => new,
            };
            // Rebuild overlay_stack from daemon, but preserve UI-only fields
            // (sub_tab, selected) of matching client-side entries — the daemon
            // doesn't track those.
            let prev_stack = std::mem::take(&mut self.overlay_stack);
            self.overlay_stack = snap
                .nav_overlay_stack
                .into_iter()
                .enumerate()
                .map(|(i, n)| {
                    let new = n.to_overlay();
                    match (new, prev_stack.get(i)) {
                        (
                            Overlay::GenreDetail { .. },
                            Some(Overlay::GenreDetail { sub_tab, selected }),
                        ) => Overlay::GenreDetail {
                            sub_tab: *sub_tab,
                            selected: *selected,
                        },
                        (
                            Overlay::PlaylistDetail { .. },
                            Some(Overlay::PlaylistDetail { selected }),
                        ) => Overlay::PlaylistDetail {
                            selected: *selected,
                        },
                        (new, _) => new,
                    }
                })
                .collect();
            self.nav_synced_from_daemon = true;
        }
        if status_msg_changed {
            let msg = snap.status_msg.clone();
            if let Some(ref m) = msg {
                if !m.is_empty() {
                    let lower = m.to_lowercase();
                    let is_error = [
                        "error", "erreur", "erro", "fehler", "failed", "échec", "fallo", "falha",
                    ]
                    .iter()
                    .any(|needle| lower.contains(needle));
                    let duration = if is_error {
                        Duration::from_secs(5)
                    } else {
                        Duration::from_secs(3)
                    };
                    self.toast = Some(if is_error {
                        Toast::error(m.clone(), duration)
                    } else {
                        Toast::new(m.clone(), duration)
                    });
                }
            }
            self.set_status_msg(msg);
        }
        self.login_error = snap.login_error;
        self.login_loading = snap.login_loading;
        self.user_name = snap.user_name;
        self.is_offline = snap.is_offline;
        self.sleep_timer_remaining_secs = snap.sleep_timer_remaining_secs;
        if self.visualizer_active != snap.visualizer_enabled {
            self.visualizer_active = snap.visualizer_enabled;
        }
        if self.fft_magnitudes.as_ref() != &snap.fft_magnitudes {
            self.fft_magnitudes = std::sync::Arc::new(snap.fft_magnitudes.clone());
        }
        if self.lyrics_data != snap.lyrics {
            self.lyrics_data = snap.lyrics.clone();
        }
        if self.lyrics_error != snap.lyrics_error {
            self.lyrics_error = snap.lyrics_error.clone();
        }

        // Update playlists and sync into popup if playlist picker is loading
        if !snap.playlists.is_empty() {
            changed |= self.playlists != snap.playlists;
            self.playlists = snap.playlists;
            if let Some(ref mut popup) = self.popup {
                if let Some(SubMenu::PlaylistPicker {
                    ref mut playlists,
                    ref mut loading,
                    ..
                }) = popup.sub_menu
                {
                    if *loading {
                        changed = true;
                        *playlists = self.playlists.clone();
                        *loading = false;
                    }
                }
            }
        }

        // After login transition (Login → Main), reset typing mode
        if prev_screen == Screen::Login && self.screen == Screen::Main {
            self.input_mode = InputMode::Normal;
        }

        // After logout transition (Main → Login), reset local state
        if prev_screen == Screen::Main && self.screen == Screen::Login {
            self.input_mode = InputMode::Normal;
            self.login_mode = LoginMode::Button;
            self.login_input.clear();
            self.login_cursor = 0;
            self.overlay = None;
            self.overlay_stack.clear();
            self.popup = None;
            self.radio_filter_input.clear();
            self.radio_filter_typing = false;
            self.genres_filter_input.clear();
            self.genres_filter_typing = false;
            self.favorites_filter_input.clear();
            self.favorites_filter_typing = false;
        }

        changed
    }
}
