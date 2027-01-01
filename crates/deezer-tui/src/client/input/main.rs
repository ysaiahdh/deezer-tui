use super::super::*;

impl Client {
    /// Navigate to the previous history entry (Alt+Left / Backspace).
    pub(super) fn nav_history_back(&mut self) -> KeyAction {
        if let Some(prev) = self.view.nav_back.pop() {
            let cur = self.view.snapshot_nav();
            self.view.nav_forward.push(cur);
            self.view.restore_nav(prev);
        }
        KeyAction::Continue
    }

    /// Navigate to the next history entry (Alt+Right).
    pub(super) fn nav_history_forward(&mut self) -> KeyAction {
        if let Some(next) = self.view.nav_forward.pop() {
            let cur = self.view.snapshot_nav();
            self.view.nav_back.push(cur);
            self.view.restore_nav(next);
        }
        KeyAction::Continue
    }

    pub(in crate::client) fn handle_key(&mut self, key: KeyEvent) -> KeyAction {
        debug!(?key, "client key event");

        // Ctrl+C always detaches (daemon keeps playing)
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return KeyAction::Detach;
        }

        // c / C: copy Deezer URL or Markdown link of the focused item.
        if self.view.screen == Screen::Main
            && !key.modifiers.contains(KeyModifiers::CONTROL)
            && !self.view.is_text_input_active()
            && self.view.popup.is_none()
        {
            if key.code == KeyCode::Char('c') || key.code == KeyCode::Char('C') {
                let markdown = key.code == KeyCode::Char('C');
                return self.copy_focused(markdown);
            }
        }

        // Ctrl+Shift+S: show the Mini Wrapped statistics screen.
        if matches!(key.code, KeyCode::Char('s') | KeyCode::Char('S'))
            && key.modifiers.contains(KeyModifiers::CONTROL)
            && key.modifiers.contains(KeyModifiers::SHIFT)
        {
            return KeyAction::SendCommand(Command::ShowStats);
        }

        let popup_typing = self
            .view
            .popup
            .as_ref()
            .and_then(|p| p.sub_menu.as_ref())
            .is_some_and(|sm| {
                matches!(
                    sm,
                    SubMenu::CreatePlaylistInput { .. }
                        | SubMenu::RenamePlaylistInput { .. }
                        | SubMenu::CommandPalette { .. }
                ) || matches!(
                    sm,
                    SubMenu::PlaylistPicker {
                        filter_typing: true,
                        ..
                    }
                )
            });

        // ? : toggle help overlay (not during text input)
        if key.code == KeyCode::Char('?')
            && self.view.screen == Screen::Main
            && !self.view.is_text_input_active()
            && !popup_typing
        {
            if matches!(self.view.overlay, Some(Overlay::Help { .. })) {
                self.view.pop_overlay();
            } else {
                self.view.push_overlay(Overlay::Help { scroll: 0 });
            }
            return KeyAction::Continue;
        }

        // Home / End / PageUp / PageDown: jump within the focused list. With
        // no list on screen the key falls through, for modals that scroll.
        if matches!(
            key.code,
            KeyCode::Home | KeyCode::End | KeyCode::PageUp | KeyCode::PageDown
        ) && self.view.screen == Screen::Main
            && !self.view.is_text_input_active()
            && !popup_typing
        {
            if let Some(action) = self.jump_in_list(key.code) {
                return action;
            }
        }

        // e : toggle equalizer enabled/disabled (bypass), E : equalizer editor
        if matches!(key.code, KeyCode::Char('e') | KeyCode::Char('E'))
            && self.view.screen == Screen::Main
            && !self.view.is_text_input_active()
            && !popup_typing
        {
            if key.code == KeyCode::Char('e') {
                let mut eq = self.view.equalizer.clone();
                eq.enabled = !eq.enabled;
                self.view.equalizer = eq.clone();
                return KeyAction::SendCommand(Command::SetEqualizer { settings: eq });
            }
            if matches!(self.view.overlay, Some(Overlay::Equalizer { .. })) {
                self.view.pop_overlay();
            } else {
                self.view.push_overlay(Overlay::Equalizer { column: 1 });
            }
            return KeyAction::Continue;
        }

        // i : toggle info modal (not during text input)
        if key.code == KeyCode::Char('i')
            && self.view.screen == Screen::Main
            && !self.view.is_text_input_active()
            && !popup_typing
        {
            if matches!(self.view.overlay, Some(Overlay::Info { .. })) {
                self.view.pop_overlay();
            } else {
                self.view.push_overlay(Overlay::Info { scroll: 0 });
            }
            return KeyAction::Continue;
        }

        // Ctrl+O : toggle settings overlay
        if key.code == KeyCode::Char('o') && key.modifiers.contains(KeyModifiers::CONTROL) {
            if matches!(self.view.overlay, Some(Overlay::Settings { .. })) {
                self.view.pop_overlay();
            } else {
                self.view.push_overlay(Overlay::Settings { selected: 0 });
            }
            return KeyAction::Continue;
        }

        // Ctrl+F: enter search/filter mode (same as /)
        if key.code == KeyCode::Char('f') && key.modifiers.contains(KeyModifiers::CONTROL) {
            if self.view.screen == Screen::Main && self.view.popup.is_none() {
                self.view.focus_filter_input(true);
            }
            return KeyAction::Continue;
        }

        // Ctrl+K or : : open the Command Palette from any screen.
        if (key.code == KeyCode::Char('k') && key.modifiers.contains(KeyModifiers::CONTROL))
            || (key.code == KeyCode::Char(':') && self.view.popup.is_none())
        {
            if !self.view.is_text_input_active()
                && self.view.screen == Screen::Main
                && self.view.popup.is_none()
            {
                self.view.popup = Some(PopupMenu::command_palette());
                return KeyAction::Continue;
            }
            return KeyAction::Continue;
        }

        // Ctrl+L: toggle favorite / like for focused track or playing track
        if key.code == KeyCode::Char('l') && key.modifiers.contains(KeyModifiers::CONTROL) {
            if self.view.screen == Screen::Main && self.view.popup.is_none() {
                return self.toggle_like_focused_or_playing();
            }
            return KeyAction::Continue;
        }

        // Ctrl+Right: seek forward 10s
        if key.code == KeyCode::Right && key.modifiers.contains(KeyModifiers::CONTROL) {
            return KeyAction::SendCommand(Command::SeekForward { secs: 10 });
        }

        // Ctrl+Left: seek backward 10s
        if key.code == KeyCode::Left && key.modifiers.contains(KeyModifiers::CONTROL) {
            return KeyAction::SendCommand(Command::SeekBackward { secs: 10 });
        }

        // Ctrl+Z: detach (daemon keeps playing)
        #[cfg(unix)]
        if matches!(key.code, KeyCode::Char('z') | KeyCode::Char('Z'))
            && key.modifiers.contains(KeyModifiers::CONTROL)
        {
            return KeyAction::Detach;
        }

        match self.view.screen {
            Screen::Login => self.handle_login_key(key),
            Screen::Main => self.handle_main_key(key),
            Screen::Stats => self.handle_stats_key(key),
        }
    }

    fn handle_stats_key(&mut self, key: KeyEvent) -> KeyAction {
        // Esc returns to the main screen.
        if key.code == KeyCode::Esc {
            return KeyAction::SendCommand(Command::ShowMain);
        }
        KeyAction::Continue
    }

    fn handle_login_key(&mut self, key: KeyEvent) -> KeyAction {
        if self.view.login_loading {
            return KeyAction::Continue;
        }

        match self.view.login_mode {
            LoginMode::Button => match key.code {
                KeyCode::Enter => KeyAction::WebLogin,
                KeyCode::Char('w') => {
                    self.view.login_mode = LoginMode::ArlInput;
                    self.view.login_input.clear();
                    self.view.login_cursor = 0;
                    KeyAction::Continue
                }
                KeyCode::Esc => KeyAction::Quit,
                _ => KeyAction::Continue,
            },
            LoginMode::ArlInput => match key.code {
                KeyCode::Esc => {
                    self.view.login_mode = LoginMode::Button;
                    self.view.login_input.clear();
                    self.view.login_cursor = 0;
                    KeyAction::Continue
                }
                KeyCode::Enter => {
                    if !self.view.login_input.is_empty() {
                        let arl = self.view.login_input.clone();
                        self.view.login_loading = true;
                        KeyAction::SendCommand(Command::Login { arl })
                    } else {
                        KeyAction::Continue
                    }
                }
                KeyCode::Char(c) => {
                    self.view.login_input.insert(self.view.login_cursor, c);
                    self.view.login_cursor += 1;
                    KeyAction::Continue
                }
                KeyCode::Backspace => {
                    if self.view.login_cursor > 0 {
                        self.view.login_cursor -= 1;
                        self.view.login_input.remove(self.view.login_cursor);
                    }
                    KeyAction::Continue
                }
                KeyCode::Left => {
                    self.view.login_cursor = self.view.login_cursor.saturating_sub(1);
                    KeyAction::Continue
                }
                KeyCode::Right => {
                    if self.view.login_cursor < self.view.login_input.len() {
                        self.view.login_cursor += 1;
                    }
                    KeyAction::Continue
                }
                _ => KeyAction::Continue,
            },
        }
    }

    fn handle_main_key(&mut self, key: KeyEvent) -> KeyAction {
        // Ctrl+Q: quit from anywhere (send Shutdown to daemon)
        if key.code == KeyCode::Char('q') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return KeyAction::Quit;
        }

        // F5: drop the API cache and reload the current view (works over any
        // overlay, popup or tab).
        if key.code == KeyCode::F(5) {
            return KeyAction::SendCommand(Command::InvalidateCache {
                target: crate::protocol::RefreshTarget::CurrentView,
            });
        }

        // Popup mode takes priority over overlays (popups can open on top of overlays)
        if self.view.popup.is_some() {
            return self.handle_popup_key(key);
        }

        // Ctrl+Space: open manage popup for currently playing track (global)
        if key.code == KeyCode::Char(' ') && key.modifiers.contains(KeyModifiers::CONTROL) {
            if let Some(ref track) = self.view.current_track {
                let is_fav = self.view.is_track_favorite(&track.track_id);
                self.view.popup = Some(PopupMenu::manage_only(track.clone(), is_fav));
            }
            return KeyAction::Continue;
        }

        // Overlay mode — intercept all keys
        if self.view.overlay.is_some() {
            return self.handle_overlay_key(key);
        }

        // Typing mode (search input)
        if self.view.input_mode == InputMode::Typing {
            match key.code {
                KeyCode::Esc => {
                    self.view.input_mode = InputMode::Normal;
                    return KeyAction::Continue;
                }
                KeyCode::Enter => {
                    if !self.view.search_input.is_empty() {
                        let query = self.view.search_input.clone();
                        self.view.input_mode = InputMode::Normal;
                        self.view.recent_search_selected = 0;
                        return KeyAction::SendCommand(Command::Search { query });
                    }
                    self.view.input_mode = InputMode::Normal;
                    return KeyAction::Continue;
                }
                KeyCode::Char(c) => {
                    self.view.search_input.push(c);
                    return KeyAction::Continue;
                }
                KeyCode::Backspace => {
                    self.view.search_input.pop();
                    return KeyAction::Continue;
                }
                _ => return KeyAction::Continue,
            }
        }

        // Favorites filter typing mode
        if self.view.favorites_filter_typing {
            match key.code {
                KeyCode::Esc => {
                    self.view.favorites_filter_typing = false;
                    return KeyAction::Continue;
                }
                KeyCode::Enter => {
                    self.view.favorites_filter_typing = false;
                    return KeyAction::Continue;
                }
                KeyCode::Char(c) => {
                    self.view.favorites_filter_input.push(c);
                    self.view.apply_favorites_filter();
                    return KeyAction::Continue;
                }
                KeyCode::Backspace => {
                    self.view.favorites_filter_input.pop();
                    self.view.apply_favorites_filter();
                    return KeyAction::Continue;
                }
                _ => return KeyAction::Continue,
            }
        }

        // Downloads filter typing mode
        if self.view.offline_filter_typing {
            match key.code {
                KeyCode::Esc => {
                    self.view.offline_filter_typing = false;
                    self.view.offline_filter_input.clear();
                    self.view.offline_filter_selected = 0;
                    return KeyAction::Continue;
                }
                KeyCode::Enter => {
                    self.view.offline_filter_typing = false;
                    return KeyAction::Continue;
                }
                KeyCode::Char(c) => {
                    self.view.offline_filter_input.push(c);
                    self.view.offline_filter_selected = 0;
                    return KeyAction::Continue;
                }
                KeyCode::Backspace => {
                    self.view.offline_filter_input.pop();
                    self.view.offline_filter_selected = 0;
                    return KeyAction::Continue;
                }
                _ => return KeyAction::Continue,
            }
        }

        // Radio filter typing mode
        if self.view.radio_filter_typing {
            match key.code {
                KeyCode::Esc => {
                    self.view.radio_filter_typing = false;
                    return KeyAction::Continue;
                }
                KeyCode::Enter => {
                    self.view.radio_filter_typing = false;
                    return KeyAction::Continue;
                }
                KeyCode::Char(c) => {
                    self.view.radio_filter_input.push(c);
                    self.view.apply_radio_filter();
                    return KeyAction::Continue;
                }
                KeyCode::Backspace => {
                    self.view.radio_filter_input.pop();
                    self.view.apply_radio_filter();
                    return KeyAction::Continue;
                }
                _ => return KeyAction::Continue,
            }
        }

        // Genres filter typing mode
        if self.view.genres_filter_typing {
            match key.code {
                KeyCode::Esc | KeyCode::Enter => {
                    self.view.genres_filter_typing = false;
                    return KeyAction::Continue;
                }
                KeyCode::Char(c) => {
                    self.view.genres_filter_input.push(c);
                    self.view.apply_genres_filter();
                    return KeyAction::Continue;
                }
                KeyCode::Backspace => {
                    self.view.genres_filter_input.pop();
                    self.view.apply_genres_filter();
                    return KeyAction::Continue;
                }
                _ => return KeyAction::Continue,
            }
        }

        // Moods filter typing mode
        if self.view.moods_filter_typing {
            match key.code {
                KeyCode::Esc | KeyCode::Enter => {
                    self.view.moods_filter_typing = false;
                    return KeyAction::Continue;
                }
                KeyCode::Char(c) => {
                    self.view.moods_filter_input.push(c);
                    self.view.apply_moods_filter();
                    return KeyAction::Continue;
                }
                KeyCode::Backspace => {
                    self.view.moods_filter_input.pop();
                    self.view.apply_moods_filter();
                    return KeyAction::Continue;
                }
                _ => return KeyAction::Continue,
            }
        }

        // Normal mode
        match key.code {
            // Tab navigation (disabled in offline mode — only Offline tab available)
            KeyCode::Tab | KeyCode::BackTab if self.view.is_offline => KeyAction::Continue,
            KeyCode::Tab => {
                self.view.push_nav_history();
                KeyAction::SendCommand(Command::NextTab)
            }
            KeyCode::BackTab => {
                self.view.push_nav_history();
                KeyAction::SendCommand(Command::PrevTab)
            }

            // Enter search/filter typing mode
            KeyCode::Char('/') => {
                self.view.focus_filter_input(true);
                KeyAction::Continue
            }

            // Open track context menu
            KeyCode::Char('x') | KeyCode::Char('m') => {
                self.open_item_popup();
                KeyAction::Continue
            }

            // Quit (same as Ctrl+Q)
            KeyCode::Char('q') => KeyAction::Quit,

            // Open album detail page
            KeyCode::Char('a') => self.open_album_detail(),

            // Open artist detail page
            KeyCode::Char('t') => self.open_artist_detail(),

            // Toggle mini-player mode
            KeyCode::Char('z') if !self.view.is_text_input_active() => {
                self.view.mini_player = !self.view.mini_player;
                KeyAction::Continue
            }

            // Navigation history back (Alt+Left / Backspace)
            KeyCode::Left if key.modifiers.contains(KeyModifiers::ALT) => self.nav_history_back(),

            // Navigation history forward (Alt+Right)
            KeyCode::Right if key.modifiers.contains(KeyModifiers::ALT) => {
                self.nav_history_forward()
            }

            // Backspace: back in navigation history
            KeyCode::Backspace => self.nav_history_back(),

            // Open waiting list
            KeyCode::Char('w') => {
                self.view.push_overlay(Overlay::WaitingList { selected: 0 });
                KeyAction::Continue
            }

            // Open synchronized lyrics view (LRC)
            KeyCode::Char('y') if !self.view.is_text_input_active() => {
                if matches!(self.view.overlay, Some(Overlay::Lyrics { .. })) {
                    self.view.pop_overlay();
                } else {
                    self.view.push_overlay(Overlay::Lyrics {
                        selected: 0,
                        manual: false,
                    });
                }
                KeyAction::Continue
            }

            // Toggle visualizer (FFT)
            KeyCode::Char('v') if !self.view.is_text_input_active() => {
                if matches!(self.view.overlay, Some(Overlay::Visualizer)) {
                    self.view.pop_overlay();
                    self.view.visualizer_active = false;
                    return KeyAction::SendCommand(Command::ToggleVisualizer);
                }
                self.view.push_overlay(Overlay::Visualizer);
                if self.view.visualizer_active {
                    KeyAction::Continue
                } else {
                    self.view.visualizer_active = true;
                    KeyAction::SendCommand(Command::ToggleVisualizer)
                }
            }

            // Category navigation (h/l or left/right)
            code if self.view.is_nav_left(code) => {
                self.view.push_nav_history();
                KeyAction::SendCommand(Command::PrevCategory)
            }
            code if self.view.is_nav_right(code) => {
                self.view.push_nav_history();
                KeyAction::SendCommand(Command::NextCategory)
            }

            // List navigation
            code if self.view.is_nav_up(code) => {
                if self.view.active_tab == ActiveTab::Search
                    && self.view.search_display.is_empty()
                    && self.view.search_input.is_empty()
                    && !self.view.recent_searches.is_empty()
                {
                    self.view.recent_search_selected =
                        self.view.recent_search_selected.saturating_sub(1);
                    return KeyAction::Continue;
                }
                if self.view.active_tab == ActiveTab::Explore {
                    match self.view.explore_category {
                        ExploreCategory::Moods => {
                            self.view.moods_selected = self.view.moods_selected.saturating_sub(1);
                        }
                        ExploreCategory::Categories => {
                            self.view.genres_selected = self.view.genres_selected.saturating_sub(1);
                        }
                        ExploreCategory::Radios => {
                            self.view.radios_selected = self.view.radios_selected.saturating_sub(1);
                        }
                    }
                    return KeyAction::Continue;
                }
                if self.view.active_tab == ActiveTab::Downloads && self.view.offline_filter_active()
                {
                    self.view.offline_filter_selected =
                        self.view.offline_filter_selected.saturating_sub(1);
                    return KeyAction::Continue;
                }
                if self.view.active_tab == ActiveTab::Favorites
                    && self.view.favorites_filter_active()
                {
                    self.view.favorites_filter_selected =
                        self.view.favorites_filter_selected.saturating_sub(1);
                    return KeyAction::Continue;
                }
                KeyAction::SendCommand(Command::SelectUp)
            }
            code if self.view.is_nav_down(code) => {
                if self.view.active_tab == ActiveTab::Explore {
                    match self.view.explore_category {
                        ExploreCategory::Moods => {
                            if !self.view.moods.is_empty() {
                                self.view.moods_selected =
                                    (self.view.moods_selected + 1).min(self.view.moods.len() - 1);
                            }
                        }
                        ExploreCategory::Categories => {
                            if !self.view.genres_filtered.is_empty() {
                                self.view.genres_selected = (self.view.genres_selected + 1)
                                    .min(self.view.genres_filtered.len() - 1);
                            }
                        }
                        ExploreCategory::Radios => {
                            if !self.view.radios_filtered.is_empty() {
                                self.view.radios_selected = (self.view.radios_selected + 1)
                                    .min(self.view.radios_filtered.len() - 1);
                            }
                        }
                    }
                    return KeyAction::Continue;
                }
                if self.view.active_tab == ActiveTab::Search
                    && self.view.search_display.is_empty()
                    && self.view.search_input.is_empty()
                    && !self.view.recent_searches.is_empty()
                {
                    self.view.recent_search_selected = (self.view.recent_search_selected + 1)
                        .min(self.view.recent_searches.len() - 1);
                    return KeyAction::Continue;
                }
                if self.view.active_tab == ActiveTab::Downloads && self.view.offline_filter_active()
                {
                    let len = self.view.offline_list_len();
                    if len > 0 {
                        self.view.offline_filter_selected =
                            (self.view.offline_filter_selected + 1).min(len - 1);
                    }
                    return KeyAction::Continue;
                }
                if self.view.active_tab == ActiveTab::Favorites
                    && self.view.favorites_filter_active()
                {
                    if !self.view.favorites_filtered.is_empty() {
                        self.view.favorites_filter_selected = (self.view.favorites_filter_selected
                            + 1)
                        .min(self.view.favorites_filtered.len() - 1);
                    }
                    return KeyAction::Continue;
                }
                KeyAction::SendCommand(Command::SelectDown)
            }

            // Play selected track or open album detail
            KeyCode::Enter => {
                if self.view.active_tab == ActiveTab::Search
                    && self.view.search_display.is_empty()
                    && self.view.search_input.is_empty()
                    && !self.view.recent_searches.is_empty()
                {
                    let idx = self
                        .view
                        .recent_search_selected
                        .min(self.view.recent_searches.len() - 1);
                    let query = self.view.recent_searches[idx].clone();
                    self.view.search_input = query.clone();
                    self.view.recent_search_selected = 0;
                    return KeyAction::SendCommand(Command::Search { query });
                }
                // Check if the selected item is an album (has album_id but no track)
                let item = match self.view.active_tab {
                    ActiveTab::Search => self.view.search_display.get(self.view.search_selected),
                    ActiveTab::Favorites => self.view.favorites_selected_item(),
                    _ => None,
                };
                if let Some(item) = item {
                    if item.track.is_none() {
                        if let Some(artist_id) = item.artist_id.clone() {
                            self.view.set_nav_overlay(Overlay::ArtistDetail);
                            self.view.artist_detail_selected = 0;
                            self.view.artist_detail_left_scroll = 0;
                            self.view.artist_detail_left_focused = false;
                            return KeyAction::SendCommand(Command::GetArtistDetail { artist_id });
                        }
                        if let Some(album_id) = item.album_id.clone() {
                            self.view
                                .set_nav_overlay(Overlay::AlbumDetail { from_artist: false });
                            self.view.album_detail_selected = 0;
                            self.view.album_detail_left_scroll = 0;
                            self.view.album_detail_left_focused = false;
                            return KeyAction::SendCommand(Command::GetAlbumDetail { album_id });
                        }
                        if let Some(playlist_id) = item.playlist_id.clone() {
                            self.view.reset_playlist_detail_filter();
                            self.view
                                .set_nav_overlay(Overlay::PlaylistDetail { selected: 0 });
                            return KeyAction::SendCommand(Command::GetPlaylistDetail {
                                playlist_id,
                            });
                        }
                        if let Some(show_id) = item.show_id.clone() {
                            // Shows reuse the playlist detail; drop its filter/sort.
                            self.view.reset_playlist_detail_filter();
                            self.view
                                .set_nav_overlay(Overlay::ShowDetail { selected: 0 });
                            return KeyAction::SendCommand(Command::GetShowDetail { show_id });
                        }
                    }
                }
                match self.view.active_tab {
                    ActiveTab::Search => KeyAction::SendCommand(Command::PlayFromSearch {
                        index: self.view.search_selected,
                    }),
                    ActiveTab::Favorites => KeyAction::SendCommand(Command::PlayFromFavorites {
                        index: self.view.favorites_selected_original_index(),
                    }),
                    ActiveTab::Explore => match self.view.explore_category {
                        ExploreCategory::Moods => {
                            if self.view.moods.is_empty() {
                                KeyAction::Continue
                            } else {
                                KeyAction::SendCommand(Command::PlayFromMood {
                                    index: self.view.moods_selected,
                                })
                            }
                        }
                        ExploreCategory::Radios => {
                            // Find the original index of the filtered radio in the full list
                            if let Some(filtered_radio) =
                                self.view.radios_filtered.get(self.view.radios_selected)
                            {
                                let original_idx = self
                                    .view
                                    .radios
                                    .iter()
                                    .position(|r| r.id == filtered_radio.id)
                                    .unwrap_or(0);
                                KeyAction::SendCommand(Command::PlayFromRadio {
                                    index: original_idx,
                                })
                            } else {
                                KeyAction::Continue
                            }
                        }
                        ExploreCategory::Categories => {
                            if let Some(genre) =
                                self.view.genres_filtered.get(self.view.genres_selected)
                            {
                                let genre_id = genre.id;
                                let name = genre.name.clone();
                                self.view.set_nav_overlay(Overlay::GenreDetail {
                                    sub_tab: GenreDetailSubTab::default(),
                                    selected: 0,
                                });
                                KeyAction::SendCommand(Command::GetGenreDetail { genre_id, name })
                            } else {
                                KeyAction::Continue
                            }
                        }
                    },
                    ActiveTab::Downloads => match self.view.offline_category {
                        OfflineCategory::Tracks => {
                            KeyAction::SendCommand(Command::PlayFromOffline {
                                index: self.view.offline_selected_track_index(),
                            })
                        }
                        OfflineCategory::Albums | OfflineCategory::Playlists => {
                            self.open_offline_detail()
                        }
                    },
                }
            }

            // Shuffle favorites
            KeyCode::Char('g') => {
                if self.view.active_tab == ActiveTab::Favorites {
                    return KeyAction::SendCommand(Command::ShuffleFavorites);
                }
                KeyAction::Continue
            }

            // Refresh the current favorites category from Deezer (Favorites tab)
            // or start a radio from the focused track/artist elsewhere.
            KeyCode::Char('R') => {
                if self.view.active_tab == ActiveTab::Favorites {
                    return KeyAction::SendCommand(Command::RefreshFavorites);
                }
                let media = self.view.focused_media();
                match (
                    media.as_ref().and_then(|m| m.track_id.as_ref()),
                    media.as_ref().and_then(|a| a.artist_id.as_ref()),
                ) {
                    (Some(track_id), _) => {
                        return KeyAction::SendCommand(Command::StartMix {
                            track_id: track_id.clone(),
                        });
                    }
                    (_, Some(artist_id)) => {
                        return KeyAction::SendCommand(Command::StartRadioFromArtist {
                            artist_id: artist_id.clone(),
                        });
                    }
                    _ => {}
                }
                KeyAction::Continue
            }

            // Deezer Flow
            KeyCode::Char('f') => KeyAction::SendCommand(Command::StartFlow),

            // Toggle favorite / like for focused track or playing track
            KeyCode::Char('L') | KeyCode::Char('l') => self.toggle_like_focused_or_playing(),

            // Player controls
            KeyCode::Char(' ') => KeyAction::SendCommand(Command::TogglePause),
            KeyCode::Char('n') => KeyAction::SendCommand(Command::NextTrack),
            KeyCode::Char('b') => KeyAction::SendCommand(Command::PrevTrack),
            KeyCode::Char('s') => KeyAction::SendCommand(Command::ToggleShuffle),
            KeyCode::Char('r') => KeyAction::SendCommand(Command::CycleRepeat),

            // Volume
            KeyCode::Char('+') | KeyCode::Char('=') => {
                let new_vol = (self.view.volume + 0.05).min(1.0);
                KeyAction::SendCommand(Command::SetVolume { volume: new_vol })
            }
            KeyCode::Char('-') => {
                let new_vol = (self.view.volume - 0.05).max(0.0);
                KeyAction::SendCommand(Command::SetVolume { volume: new_vol })
            }

            // Escape in normal mode: open settings
            KeyCode::Esc => {
                self.view.push_overlay(Overlay::Settings { selected: 0 });
                KeyAction::Continue
            }

            _ => KeyAction::Continue,
        }
    }
}
