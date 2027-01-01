use super::*;

impl Client {
    /// Open the full track context menu for the selected track in the current list.
    /// Open the track list of the selected downloaded album/playlist as a modal.
    pub(super) fn open_offline_detail(&mut self) -> KeyAction {
        let target = match self.view.offline_category {
            OfflineCategory::Playlists => self
                .view
                .offline_selected_playlist()
                .map(|(i, _)| (true, i)),
            _ => self.view.offline_selected_album().map(|(i, _)| (false, i)),
        };
        let Some((playlist, index)) = target else {
            return KeyAction::Continue;
        };
        self.view.offline_detail_filter_input.clear();
        self.view.offline_detail_filter_typing = false;
        self.view.push_overlay(Overlay::OfflineDetail {
            playlist,
            index,
            selected: 0,
        });
        KeyAction::Continue
    }

    /// Optimistically toggle a track's favorite status in the local view and send
    /// the corresponding AddFavorite/RemoveFavorite command to the daemon.
    pub(super) fn toggle_track_favorite(&mut self, track_id: &str) -> KeyAction {
        let is_fav = self.view.is_track_favorite(track_id);
        if is_fav {
            self.view.favorite_track_ids.retain(|id| id != track_id);
            self.view.favorites.retain(|t| t.track_id != track_id);
            KeyAction::SendCommand(Command::RemoveFavorite {
                track_id: track_id.to_string(),
            })
        } else {
            if !self.view.favorite_track_ids.iter().any(|id| id == track_id) {
                self.view.favorite_track_ids.push(track_id.to_string());
            }
            KeyAction::SendCommand(Command::AddFavorite {
                track_id: track_id.to_string(),
            })
        }
    }

    /// Copy the Deezer URL (or Markdown link) of the focused item to the
    /// system clipboard. No-op with a toast when nothing is focused.
    pub(super) fn copy_focused(&mut self, markdown: bool) -> KeyAction {
        let Some(media) = self.view.focused_media() else {
            self.view.toast = Some(Toast::new(t().no_favorites.into(), Duration::from_secs(2)));
            return KeyAction::Continue;
        };
        let text = if markdown {
            format!("[{} - {}]({})", media.artist, media.title, media.url)
        } else {
            media.url.clone()
        };
        match arboard::Clipboard::new().and_then(|mut cb| cb.set_text(&text)) {
            Ok(()) => {
                self.view.toast = Some(Toast::new(
                    t().copied_to_clipboard.into(),
                    Duration::from_secs(2),
                ));
            }
            Err(e) => {
                self.view.toast = Some(Toast::new(
                    format!("Clipboard error: {e}"),
                    Duration::from_secs(3),
                ));
            }
        }
        KeyAction::Continue
    }

    /// Toggle favorite for the currently focused track in any list/overlay, or
    /// fall back to toggling the currently playing track.
    pub(super) fn toggle_like_focused_or_playing(&mut self) -> KeyAction {
        // 1. If an overlay with tracks is open:
        if let Some(ref overlay) = self.view.overlay {
            match overlay {
                Overlay::AlbumDetail { .. } => {
                    if let Some(ref detail) = self.view.album_detail {
                        if let Some(track) = detail.tracks.get(self.view.album_detail_selected) {
                            let track_id = track.track_id.clone();
                            return self.toggle_track_favorite(&track_id);
                        }
                    }
                }
                Overlay::ArtistDetail => {
                    if self.view.artist_detail_sub_tab == ArtistSubTab::TopTracks {
                        if let Some(ref detail) = self.view.artist_detail {
                            if let Some(track) =
                                detail.top_tracks.get(self.view.artist_detail_selected)
                            {
                                let track_id = track.track_id.clone();
                                return self.toggle_track_favorite(&track_id);
                            }
                        }
                    }
                }
                Overlay::PlaylistDetail { selected } => {
                    let filtered = self.view.playlist_detail_tracks_filtered();
                    if let Some((_, track)) = filtered.get(*selected) {
                        let track_id = track.track_id.clone();
                        drop(filtered);
                        return self.toggle_track_favorite(&track_id);
                    }
                }
                Overlay::GenreDetail { sub_tab, selected } => {
                    if *sub_tab == GenreDetailSubTab::Tracks {
                        if let Some(ref detail) = self.view.genre_detail {
                            if let Some(track) = detail.tracks.get(*selected) {
                                let track_id = track.track_id.clone();
                                return self.toggle_track_favorite(&track_id);
                            }
                        }
                    }
                }
                Overlay::WaitingList { selected } => {
                    if let Some(track) = self.view.queue.get(*selected) {
                        let track_id = track.track_id.clone();
                        return self.toggle_track_favorite(&track_id);
                    }
                }
                _ => {}
            }
        }

        // 2. If on main screen without popup/modal:
        if self.view.screen == Screen::Main
            && self.view.overlay.is_none()
            && self.view.popup.is_none()
        {
            match self.view.active_tab {
                ActiveTab::Search => {
                    if matches!(
                        self.view.search_category,
                        SearchCategory::Track | SearchCategory::All
                    ) {
                        if let Some(item) = self.view.search_display.get(self.view.search_selected)
                        {
                            if let Some(track) = item
                                .track
                                .as_ref()
                                .filter(|_| item.kind() == ItemKind::Track)
                            {
                                let track_id = track.track_id.clone();
                                return self.toggle_track_favorite(&track_id);
                            }
                        }
                    }
                }
                ActiveTab::Favorites => match self.view.favorites_category {
                    FavoritesCategory::Tracks | FavoritesCategory::RecentlyPlayed => {
                        let selected = if self.view.favorites_filter_active() {
                            self.view.favorites_filter_selected
                        } else {
                            self.view.favorites_selected
                        };
                        let items: Vec<_> = if self.view.favorites_filter_active() {
                            self.view
                                .favorites_filtered
                                .iter()
                                .map(|(_, item)| item)
                                .collect()
                        } else {
                            self.view.favorites_display.iter().collect()
                        };
                        if let Some(item) = items.get(selected) {
                            if let Some(ref track) = item.track {
                                if self.view.favorites_category == FavoritesCategory::Tracks {
                                    self.view.popup =
                                        Some(PopupMenu::confirm_remove_favorite(track.clone()));
                                    return KeyAction::Continue;
                                }
                                let track_id = track.track_id.clone();
                                return self.toggle_track_favorite(&track_id);
                            }
                        }
                    }
                    FavoritesCategory::Artists => {
                        if let Some(item) = self
                            .view
                            .favorites_display
                            .get(self.view.favorites_selected)
                        {
                            if let Some(ref artist_id) = item.artist_id {
                                let is_fav = self.view.is_artist_favorite(artist_id);
                                let cmd = if is_fav {
                                    Command::RemoveFavoriteArtist {
                                        artist_id: artist_id.clone(),
                                    }
                                } else {
                                    Command::AddFavoriteArtist {
                                        artist_id: artist_id.clone(),
                                    }
                                };
                                return KeyAction::SendCommand(cmd);
                            }
                        }
                    }
                    FavoritesCategory::Albums => {
                        if let Some(item) = self
                            .view
                            .favorites_display
                            .get(self.view.favorites_selected)
                        {
                            if let Some(ref album_id) = item.album_id {
                                let is_fav = self.view.is_album_favorite(album_id);
                                let cmd = if is_fav {
                                    Command::RemoveFavoriteAlbum {
                                        album_id: album_id.clone(),
                                    }
                                } else {
                                    Command::AddFavoriteAlbum {
                                        album_id: album_id.clone(),
                                    }
                                };
                                return KeyAction::SendCommand(cmd);
                            }
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }

        // 3. Fallback: toggle currently playing track
        if let Some(ref track) = self.view.current_track {
            let track_id = track.track_id.clone();
            return self.toggle_track_favorite(&track_id);
        }

        KeyAction::Continue
    }

    /// Player controls that stay available while a detail overlay is open.
    /// Returns `None` when the key is not a player control, so callers keep
    /// their own fallthrough behaviour.
    ///
    /// Shared by every detail overlay so the set can't drift between them —
    /// `s` and `r` used to be missing from all of them.
    pub(super) fn player_control_action(&self, key: KeyCode) -> Option<KeyAction> {
        let cmd = match key {
            KeyCode::Char(' ') => Command::TogglePause,
            KeyCode::Char('n') => Command::NextTrack,
            KeyCode::Char('b') => Command::PrevTrack,
            KeyCode::Char('s') => Command::ToggleShuffle,
            KeyCode::Char('r') => Command::CycleRepeat,
            KeyCode::Char('L') => {
                if let Some(ref track) = self.view.current_track {
                    let is_fav = self.view.is_track_favorite(&track.track_id);
                    let cmd = if is_fav {
                        Command::RemoveFavorite {
                            track_id: track.track_id.clone(),
                        }
                    } else {
                        Command::AddFavorite {
                            track_id: track.track_id.clone(),
                        }
                    };
                    return Some(KeyAction::SendCommand(cmd));
                }
                return None;
            }
            KeyCode::Char('+') | KeyCode::Char('=') => Command::SetVolume {
                volume: (self.view.volume + 0.05).min(1.0),
            },
            KeyCode::Char('-') => Command::SetVolume {
                volume: (self.view.volume - 0.05).max(0.0),
            },
            _ => return None,
        };
        Some(KeyAction::SendCommand(cmd))
    }

    /// Move the cursor of the offline detail modal.
    pub(super) fn set_offline_detail_selected(&mut self, index: usize) {
        if let Some(Overlay::OfflineDetail { selected, .. }) = self.view.overlay.as_mut() {
            *selected = index;
        }
    }

    pub(super) fn open_item_popup(&mut self) {
        // Downloads tab: everything listed is already stored locally, so the
        // only action offered is dropping it from offline storage.
        if self.view.active_tab == ActiveTab::Downloads {
            if let Some(target) = self.offline_popup_target() {
                self.view.popup = Some(PopupMenu::remove_offline_only(target));
            }
            return;
        }

        // Try to get a DisplayItem from the current tab
        let display_item = match self.view.active_tab {
            ActiveTab::Search => self
                .view
                .search_display
                .get(self.view.search_selected)
                .cloned(),
            ActiveTab::Favorites => self.view.favorites_selected_item().cloned(),
            _ => None,
        };

        // Check if the item is an artist or album (non-track item)
        if let Some(ref item) = display_item {
            if let Some(ref artist_id) = item.artist_id {
                if item.track.is_none() {
                    let is_fav = self.view.is_artist_favorite(artist_id);
                    self.view.popup = Some(PopupMenu::for_artist(
                        artist_id.clone(),
                        item.col1.clone(),
                        is_fav,
                    ));
                    return;
                }
            }
            if let Some(ref album_id) = item.album_id {
                if item.track.is_none() {
                    let is_fav = self.view.is_album_favorite(album_id);
                    self.view.popup = Some(PopupMenu::for_album(
                        album_id.clone(),
                        item.col1.clone(),
                        item.col2.clone(),
                        is_fav,
                    ));
                    return;
                }
            }
            if let Some(ref playlist_id) = item.playlist_id {
                if item.track.is_none() {
                    let nb_songs = item
                        .col3
                        .split_whitespace()
                        .next()
                        .and_then(|n| n.parse::<u64>().ok())
                        .unwrap_or(0);
                    self.view.popup = Some(PopupMenu::for_playlist(
                        playlist_id.clone(),
                        item.col1.clone(),
                        nb_songs,
                    ));
                    return;
                }
            }
        }

        // Fall back to track popup
        let track = match self.view.active_tab {
            ActiveTab::Search | ActiveTab::Favorites => display_item.and_then(|d| d.track),
            _ => None,
        };

        if let Some(track) = track {
            let is_fav = self.view.is_track_favorite(&track.track_id);
            self.view.popup = Some(PopupMenu::full(track, is_fav));
        }
    }

    /// What the Downloads tab cursor is pointing at: a stand-alone track, a
    /// downloaded album/playlist, or a track inside one of them.
    fn offline_popup_target(&self) -> Option<PopupTarget> {
        match self.view.offline_category {
            OfflineCategory::Tracks => self
                .view
                .offline_selected_track()
                .map(|ot| PopupTarget::Track(Box::new(ot.track.clone()))),
            OfflineCategory::Albums => {
                let (_, album) = self.view.offline_selected_album()?;
                Some(PopupTarget::Album {
                    album_id: album.album_id.clone(),
                    title: album.title.clone(),
                    artist: album.artist.clone(),
                })
            }
            OfflineCategory::Playlists => {
                let (_, playlist) = self.view.offline_selected_playlist()?;
                Some(PopupTarget::Playlist {
                    playlist_id: playlist.playlist_id.clone(),
                    title: playlist.title.clone(),
                    nb_songs: playlist.nb_tracks,
                })
            }
        }
    }

    /// Open the album detail overlay for the selected item.
    pub(super) fn open_album_detail(&mut self) -> KeyAction {
        let item = match self.view.active_tab {
            ActiveTab::Search => self.view.search_display.get(self.view.search_selected),
            ActiveTab::Favorites => self.view.favorites_selected_item(),
            _ => None,
        };

        // Try to get album_id from the DisplayItem directly (album search/favorites)
        if let Some(album_id) = item.and_then(|i| i.album_id.clone()) {
            self.view
                .set_nav_overlay(Overlay::AlbumDetail { from_artist: false });
            self.view.album_detail_selected = 0;
            return KeyAction::SendCommand(Command::GetAlbumDetail { album_id });
        }

        // For tracks, get album_id from the embedded TrackData
        if let Some(album_id) = item
            .and_then(|i| i.track.as_ref())
            .and_then(|t| t.album_id.clone())
        {
            self.view
                .set_nav_overlay(Overlay::AlbumDetail { from_artist: false });
            self.view.album_detail_selected = 0;
            return KeyAction::SendCommand(Command::GetAlbumDetail { album_id });
        }

        KeyAction::Continue
    }

    /// Open artist detail page for the currently selected item.
    pub(super) fn open_artist_detail(&mut self) -> KeyAction {
        let item = match self.view.active_tab {
            ActiveTab::Search => self.view.search_display.get(self.view.search_selected),
            ActiveTab::Favorites => self.view.favorites_selected_item(),
            _ => None,
        };

        // Try artist_id directly from the DisplayItem (artist search/favorites)
        if let Some(artist_id) = item.and_then(|i| i.artist_id.clone()) {
            self.view.set_nav_overlay(Overlay::ArtistDetail);
            self.view.artist_detail_selected = 0;
            return KeyAction::SendCommand(Command::GetArtistDetail { artist_id });
        }

        // For tracks, get artist_id from the embedded TrackData
        if let Some(artist_id) = item
            .and_then(|i| i.track.as_ref())
            .and_then(|t| t.artist_id.clone())
        {
            self.view.set_nav_overlay(Overlay::ArtistDetail);
            self.view.artist_detail_selected = 0;
            return KeyAction::SendCommand(Command::GetArtistDetail { artist_id });
        }

        KeyAction::Continue
    }

    /// Execute an action selected from the Command Palette.
    pub(super) fn execute_palette_action(&mut self, action: PaletteAction) -> KeyAction {
        match action {
            PaletteAction::Command(cmd) => KeyAction::SendCommand(cmd),
            PaletteAction::FocusFilter => {
                self.view.focus_filter_input(true);
                KeyAction::Continue
            }
            PaletteAction::ToggleLike => self.toggle_like_focused_or_playing(),
            PaletteAction::VolumeUp => KeyAction::SendCommand(Command::SetVolume {
                volume: (self.view.volume + 0.05).min(1.0),
            }),
            PaletteAction::VolumeDown => KeyAction::SendCommand(Command::SetVolume {
                volume: (self.view.volume - 0.05).max(0.0),
            }),
            PaletteAction::ContextMenu => {
                self.open_item_popup();
                KeyAction::Continue
            }
            PaletteAction::AlbumDetail => self.open_album_detail(),
            PaletteAction::ArtistDetail => self.open_artist_detail(),
            PaletteAction::WaitingList => {
                self.view.push_overlay(Overlay::WaitingList { selected: 0 });
                KeyAction::Continue
            }
            PaletteAction::PlayingMenu => {
                if let Some(ref track) = self.view.current_track {
                    let is_fav = self.view.is_track_favorite(&track.track_id);
                    self.view.popup = Some(PopupMenu::manage_only(track.clone(), is_fav));
                }
                KeyAction::Continue
            }
            PaletteAction::Help => {
                self.view.push_overlay(Overlay::Help { scroll: 0 });
                KeyAction::Continue
            }
            PaletteAction::Settings => {
                self.view.push_overlay(Overlay::Settings { selected: 0 });
                KeyAction::Continue
            }
            PaletteAction::Themes => {
                let current = Theme::current();
                self.view.prev_theme = Some(current);
                let idx = ThemeId::ALL
                    .iter()
                    .position(|&theme| theme == current)
                    .unwrap_or(0);
                self.view
                    .push_overlay(Overlay::ThemePicker { selected: idx });
                KeyAction::Continue
            }
            PaletteAction::Info => {
                self.view.push_overlay(Overlay::Info { scroll: 0 });
                KeyAction::Continue
            }
            PaletteAction::ToggleEqualizer => {
                let mut eq = self.view.equalizer.clone();
                eq.enabled = !eq.enabled;
                self.view.equalizer = eq.clone();
                KeyAction::SendCommand(Command::SetEqualizer { settings: eq })
            }
            PaletteAction::EqualizerEditor => {
                self.view.push_overlay(Overlay::Equalizer { column: 1 });
                KeyAction::Continue
            }
            PaletteAction::AudioSettings => {
                self.view.push_overlay(Overlay::Audio { selected: 0 });
                KeyAction::Continue
            }
            PaletteAction::QualityPicker => {
                self.view
                    .push_overlay(Overlay::QualityPicker { selected: 0 });
                KeyAction::Continue
            }
            PaletteAction::Lyrics => {
                self.view.push_overlay(Overlay::Lyrics {
                    selected: 0,
                    manual: false,
                });
                KeyAction::Continue
            }
            PaletteAction::Visualizer => {
                self.view.push_overlay(Overlay::Visualizer);
                if self.view.visualizer_active {
                    KeyAction::Continue
                } else {
                    self.view.visualizer_active = true;
                    KeyAction::SendCommand(Command::ToggleVisualizer)
                }
            }
            PaletteAction::MiniPlayer => {
                self.view.mini_player = !self.view.mini_player;
                KeyAction::Continue
            }
            PaletteAction::Stats => KeyAction::SendCommand(Command::ShowStats),
            PaletteAction::Detach => KeyAction::Detach,
        }
    }

    /// Move the cursor of the playlist detail modal.
    pub(super) fn set_playlist_detail_selected(&mut self, index: usize) {
        if let Some(Overlay::PlaylistDetail { selected }) = self.view.overlay.as_mut() {
            *selected = index;
        }
    }

    /// Execute a popup menu action.
    pub(super) fn execute_popup_action(&mut self, action: PopupAction) -> KeyAction {
        let popup = self.view.popup.as_ref().unwrap();
        let target = popup.target.clone();
        let is_favorite = popup.is_favorite;

        match action {
            PopupAction::Header => KeyAction::Continue,
            PopupAction::ToggleFavorite => {
                if let PopupTarget::Track(track) = target {
                    let cmd = if is_favorite {
                        Command::RemoveFavorite {
                            track_id: track.track_id,
                        }
                    } else {
                        Command::AddFavorite {
                            track_id: track.track_id,
                        }
                    };
                    self.view.popup = None;
                    KeyAction::SendCommand(cmd)
                } else {
                    KeyAction::Continue
                }
            }
            PopupAction::ToggleFavoriteArtist => {
                if let PopupTarget::Artist { artist_id, .. } = target {
                    let cmd = if is_favorite {
                        Command::RemoveFavoriteArtist { artist_id }
                    } else {
                        Command::AddFavoriteArtist { artist_id }
                    };
                    self.view.popup = None;
                    KeyAction::SendCommand(cmd)
                } else {
                    KeyAction::Continue
                }
            }
            PopupAction::ToggleFavoriteAlbum => {
                if let PopupTarget::Album { album_id, .. } = target {
                    let cmd = if is_favorite {
                        Command::RemoveFavoriteAlbum { album_id }
                    } else {
                        Command::AddFavoriteAlbum { album_id }
                    };
                    self.view.popup = None;
                    KeyAction::SendCommand(cmd)
                } else {
                    KeyAction::Continue
                }
            }
            PopupAction::AddToPlaylist => {
                // Open playlist picker sub-menu
                if self.view.playlists.is_empty() {
                    // Request playlists from daemon and show loading
                    if let Some(ref mut popup) = self.view.popup {
                        popup.sub_menu = Some(SubMenu::PlaylistPicker {
                            playlists: Vec::new(),
                            selected: 0,
                            loading: true,
                            filter_input: String::new(),
                            filter_typing: false,
                        });
                    }
                    KeyAction::SendCommand(Command::RequestPlaylists)
                } else {
                    // Playlists already loaded
                    let playlists = self.view.playlists.clone();
                    if let Some(ref mut popup) = self.view.popup {
                        popup.sub_menu = Some(SubMenu::PlaylistPicker {
                            playlists,
                            selected: 0,
                            loading: false,
                            filter_input: String::new(),
                            filter_typing: false,
                        });
                    }
                    KeyAction::Continue
                }
            }
            PopupAction::DownloadOffline => {
                if let PopupTarget::Track(track) = target {
                    self.view.popup = None;
                    KeyAction::SendCommand(Command::DownloadOffline { track: *track })
                } else {
                    KeyAction::Continue
                }
            }
            PopupAction::DownloadContainerOffline => {
                self.view.popup = None;
                match target {
                    PopupTarget::Playlist { playlist_id, .. } => {
                        KeyAction::SendCommand(Command::DownloadPlaylistOffline { playlist_id })
                    }
                    PopupTarget::Album { album_id, .. } => {
                        KeyAction::SendCommand(Command::DownloadAlbumOffline { album_id })
                    }
                    _ => KeyAction::Continue,
                }
            }
            PopupAction::RemoveOffline => {
                self.view.popup = None;
                match target {
                    PopupTarget::Track(track) => {
                        KeyAction::SendCommand(Command::RemoveOfflineTrack {
                            track_id: track.track_id,
                        })
                    }
                    PopupTarget::Album { album_id, .. } => {
                        KeyAction::SendCommand(Command::RemoveOfflineAlbum { album_id })
                    }
                    PopupTarget::Playlist { playlist_id, .. } => {
                        KeyAction::SendCommand(Command::RemoveOfflinePlaylist { playlist_id })
                    }
                    PopupTarget::Artist { .. } => KeyAction::Continue,
                }
            }
            PopupAction::DislikeTrack => {
                if let PopupTarget::Track(track) = target {
                    self.view.popup = None;
                    KeyAction::SendCommand(Command::DislikeTrack {
                        track_id: track.track_id,
                    })
                } else {
                    KeyAction::Continue
                }
            }
            PopupAction::PlayNext => {
                if let PopupTarget::Track(track) = target {
                    self.view.popup = None;
                    KeyAction::SendCommand(Command::PlayNext { track: *track })
                } else {
                    KeyAction::Continue
                }
            }
            PopupAction::AddToQueue => {
                if let PopupTarget::Track(track) = target {
                    self.view.popup = None;
                    KeyAction::SendCommand(Command::AddToQueue { track: *track })
                } else {
                    KeyAction::Continue
                }
            }
            PopupAction::MixFromTrack => {
                if let PopupTarget::Track(track) = target {
                    self.view.popup = None;
                    KeyAction::SendCommand(Command::StartMix {
                        track_id: track.track_id,
                    })
                } else {
                    KeyAction::Continue
                }
            }
            PopupAction::Share => {
                let url = match &target {
                    PopupTarget::Track(track) => {
                        format!("https://www.deezer.com/track/{}", track.track_id)
                    }
                    PopupTarget::Artist { artist_id, .. } => {
                        format!("https://www.deezer.com/artist/{artist_id}")
                    }
                    PopupTarget::Album { album_id, .. } => {
                        format!("https://www.deezer.com/album/{album_id}")
                    }
                    PopupTarget::Playlist { playlist_id, .. } => {
                        format!("https://www.deezer.com/playlist/{playlist_id}")
                    }
                };
                match arboard::Clipboard::new().and_then(|mut cb| cb.set_text(&url)) {
                    Ok(()) => {
                        self.view.toast =
                            Some(Toast::new(t().link_copied.into(), Duration::from_secs(2)));
                    }
                    Err(e) => {
                        self.view.toast = Some(Toast::new(
                            format!("Clipboard error: {e}"),
                            Duration::from_secs(3),
                        ));
                    }
                }
                self.view.popup = None;
                KeyAction::Continue
            }
            PopupAction::CopyUrl => {
                let url = match &target {
                    PopupTarget::Track(track) => {
                        format!("https://www.deezer.com/track/{}", track.track_id)
                    }
                    PopupTarget::Artist { artist_id, .. } => {
                        format!("https://www.deezer.com/artist/{artist_id}")
                    }
                    PopupTarget::Album { album_id, .. } => {
                        format!("https://www.deezer.com/album/{album_id}")
                    }
                    PopupTarget::Playlist { playlist_id, .. } => {
                        format!("https://www.deezer.com/playlist/{playlist_id}")
                    }
                };
                match arboard::Clipboard::new().and_then(|mut cb| cb.set_text(&url)) {
                    Ok(()) => {
                        self.view.toast = Some(Toast::new(
                            t().copied_to_clipboard.into(),
                            Duration::from_secs(2),
                        ));
                    }
                    Err(e) => {
                        self.view.toast = Some(Toast::new(
                            format!("Clipboard error: {e}"),
                            Duration::from_secs(3),
                        ));
                    }
                }
                self.view.popup = None;
                KeyAction::Continue
            }
            PopupAction::CopyMarkdown => {
                let md = match &target {
                    PopupTarget::Track(track) => {
                        format!(
                            "[{} - {}](https://www.deezer.com/track/{})",
                            track.artist, track.title, track.track_id
                        )
                    }
                    PopupTarget::Artist { artist_id, .. } => {
                        format!("[{}](https://www.deezer.com/artist/{artist_id})", artist_id)
                    }
                    PopupTarget::Album { album_id, .. } => {
                        format!("[{}](https://www.deezer.com/album/{album_id})", album_id)
                    }
                    PopupTarget::Playlist { playlist_id, .. } => {
                        format!(
                            "[{}](https://www.deezer.com/playlist/{playlist_id})",
                            playlist_id
                        )
                    }
                };
                match arboard::Clipboard::new().and_then(|mut cb| cb.set_text(&md)) {
                    Ok(()) => {
                        self.view.toast = Some(Toast::new(
                            t().copied_to_clipboard.into(),
                            Duration::from_secs(2),
                        ));
                    }
                    Err(e) => {
                        self.view.toast = Some(Toast::new(
                            format!("Clipboard error: {e}"),
                            Duration::from_secs(3),
                        ));
                    }
                }
                self.view.popup = None;
                KeyAction::Continue
            }
            PopupAction::BanArtist => {
                if let PopupTarget::Artist { artist_id, .. } = target {
                    self.view.popup = None;
                    return KeyAction::SendCommand(Command::BanArtist {
                        artist_id: artist_id.clone(),
                    });
                }
                KeyAction::Continue
            }
            PopupAction::BanTrack => {
                if let PopupTarget::Track(track) = target {
                    self.view.popup = None;
                    return KeyAction::SendCommand(Command::BanTrack {
                        track_id: track.track_id.clone(),
                    });
                }
                KeyAction::Continue
            }
            PopupAction::TrackInfo => {
                if let Some(ref mut popup) = self.view.popup {
                    popup.sub_menu = Some(SubMenu::TrackInfo);
                }
                KeyAction::Continue
            }
            PopupAction::ViewAlbum => {
                let album_id = match &target {
                    PopupTarget::Track(track) => track.album_id.clone(),
                    PopupTarget::Album { album_id, .. } => Some(album_id.clone()),
                    _ => None,
                };
                if let Some(album_id) = album_id {
                    self.view.popup = None;
                    self.view
                        .push_overlay(Overlay::AlbumDetail { from_artist: false });
                    self.view.album_detail_selected = 0;
                    KeyAction::SendCommand(Command::GetAlbumDetail { album_id })
                } else {
                    self.view.popup = None;
                    self.view.toast =
                        Some(Toast::new(t().no_album_info.into(), Duration::from_secs(2)));
                    KeyAction::Continue
                }
            }
            PopupAction::ViewArtist => {
                let artist_id = match &target {
                    PopupTarget::Track(track) => track.artist_id.clone(),
                    PopupTarget::Artist { artist_id, .. } => Some(artist_id.clone()),
                    _ => None,
                };
                if let Some(artist_id) = artist_id {
                    self.view.popup = None;
                    self.view.push_overlay(Overlay::ArtistDetail);
                    self.view.artist_detail_selected = 0;
                    KeyAction::SendCommand(Command::GetArtistDetail { artist_id })
                } else {
                    self.view.popup = None;
                    KeyAction::Continue
                }
            }
            PopupAction::RemoveFromPlaylist => {
                let popup = self.view.popup.as_ref().unwrap();
                let playlist_id = popup.playlist_context.clone();
                if let (PopupTarget::Track(track), Some(playlist_id)) = (target, playlist_id) {
                    self.view.popup = None;
                    KeyAction::SendCommand(Command::RemoveFromPlaylist {
                        playlist_id,
                        track_id: track.track_id,
                    })
                } else {
                    KeyAction::Continue
                }
            }
            PopupAction::RenamePlaylist => {
                if let PopupTarget::Playlist { ref title, .. } = target {
                    let prefill = title.clone();
                    let cursor = prefill.chars().count();
                    if let Some(ref mut popup) = self.view.popup {
                        popup.sub_menu = Some(SubMenu::RenamePlaylistInput {
                            name: prefill,
                            cursor,
                        });
                    }
                }
                KeyAction::Continue
            }
            PopupAction::DeletePlaylist => {
                if let PopupTarget::Playlist {
                    playlist_id,
                    nb_songs,
                    ..
                } = target
                {
                    if nb_songs == 0 {
                        self.view.popup = None;
                        KeyAction::SendCommand(Command::DeletePlaylist { playlist_id })
                    } else {
                        if let Some(ref mut popup) = self.view.popup {
                            popup.sub_menu =
                                Some(SubMenu::ConfirmDeletePlaylist { confirm_yes: false });
                        }
                        KeyAction::Continue
                    }
                } else {
                    KeyAction::Continue
                }
            }
            PopupAction::ExportPlaylistM3u
            | PopupAction::ExportPlaylistCsv
            | PopupAction::ExportPlaylistJson => {
                let format = match action {
                    PopupAction::ExportPlaylistM3u => deezer_core::export_import::ExportFormat::M3U,
                    PopupAction::ExportPlaylistCsv => deezer_core::export_import::ExportFormat::Csv,
                    _ => deezer_core::export_import::ExportFormat::Json,
                };
                if let PopupTarget::Playlist { playlist_id, .. } = target {
                    self.view.popup = None;
                    KeyAction::SendCommand(Command::ExportPlaylist {
                        playlist_id,
                        format,
                    })
                } else {
                    KeyAction::Continue
                }
            }
            PopupAction::ImportPlaylist => {
                self.view.popup = None;
                self.view.push_overlay(Overlay::ImportPlaylistPath {
                    input: String::new(),
                    cursor: 0,
                });
                KeyAction::Continue
            }
        }
    }

    /// Scroll the album / artist detail left column when the wheel turns over
    /// it. Returns false when the cursor is elsewhere.
    pub(super) fn scroll_detail_left_panel(&mut self, col: u16, row: u16, up: bool) -> bool {
        let over_panel = matches!(
            self.view.click.borrow().hit(col, row),
            Some(ClickTarget::DetailLeftPanel)
        );
        if !over_panel {
            return false;
        }
        let step = |scroll: u16| {
            if up {
                scroll.saturating_sub(1)
            } else {
                scroll.saturating_add(1)
            }
        };
        // The draw pass clamps the scroll to the panel's content height.
        match self.view.overlay {
            Some(Overlay::AlbumDetail { .. }) => {
                self.view.album_detail_left_scroll = step(self.view.album_detail_left_scroll);
            }
            Some(Overlay::ArtistDetail) => {
                self.view.artist_detail_left_scroll = step(self.view.artist_detail_left_scroll);
            }
            _ => return false,
        }
        true
    }

    /// Activate the clicked option of the open modal. The cursor is walked there
    /// with the same keys the keyboard uses, so per-modal side effects (the
    /// theme picker's live preview, for one) still run.
    pub(super) fn click_modal_row(&mut self, index: usize) -> KeyAction {
        // Section titles inside a context menu are not selectable.
        if let Some(popup) = &self.view.popup {
            if popup.sub_menu.is_none() && popup.items.get(index).is_some_and(|i| i.is_header) {
                return KeyAction::Continue;
            }
        }
        self.walk_modal_cursor(index);
        self.handle_key(KeyEvent::from(KeyCode::Enter))
    }

    /// Walk the open modal's cursor towards `index` with the arrow keys. Stops
    /// at an end of the list, or once it steps over `index` (a section title
    /// the cursor skips).
    fn walk_modal_cursor(&mut self, index: usize) {
        let Some(start) = self.modal_selection() else {
            return;
        };
        let down = start < index;
        let key = KeyEvent::from(if down { KeyCode::Down } else { KeyCode::Up });
        let mut current = start;
        for _ in 0..MAX_MODAL_OPTIONS {
            if current == index || (current < index) != down {
                break;
            }
            self.handle_key(key);
            match self.modal_selection() {
                // The cursor hit an end of the list: stop rather than spin.
                Some(next) if next != current => current = next,
                _ => break,
            }
        }
    }

    /// Home / End / PageUp / PageDown on the topmost list drawn last frame:
    /// first row, last row, or one screenful up / down. `None` when no list
    /// was drawn, so the key can go to the open modal instead.
    pub(super) fn jump_in_list(&mut self, code: KeyCode) -> Option<KeyAction> {
        let rows = self.view.click.borrow().rows?;
        // A focused album / artist description scrolls with the arrows; there
        // is no row cursor to move.
        let left_panel_focused = match rows.kind {
            RowsKind::AlbumDetail => self.view.album_detail_left_focused,
            RowsKind::ArtistDetail => self.view.artist_detail_left_focused,
            _ => false,
        };
        if rows.len == 0 || left_panel_focused {
            return Some(KeyAction::Continue);
        }
        let Some(current) = self.row_selection(rows.kind) else {
            return Some(KeyAction::Continue);
        };
        let target = jump_target(code, current, rows.len, rows.area.height as usize);
        if rows.kind == RowsKind::Modal {
            self.walk_modal_cursor(target);
            return Some(KeyAction::Continue);
        }
        Some(match self.select_row(rows.kind, target) {
            Some(cmd) => KeyAction::SendCommand(cmd),
            None => KeyAction::Continue,
        })
    }

    /// Cursor position of the list `kind` — the read side of `select_row`.
    fn row_selection(&self, kind: RowsKind) -> Option<usize> {
        let view = &self.view;
        let selected = match kind {
            RowsKind::Tab => match view.active_tab {
                ActiveTab::Search => view.search_selected,
                ActiveTab::Favorites if view.favorites_filter_active() => {
                    view.favorites_filter_selected
                }
                ActiveTab::Favorites => view.favorites_selected,
                ActiveTab::Explore => match view.explore_category {
                    ExploreCategory::Moods => view.moods_selected,
                    ExploreCategory::Categories => view.genres_selected,
                    ExploreCategory::Radios => view.radios_selected,
                },
                ActiveTab::Downloads if view.offline_filter_active() => {
                    view.offline_filter_selected
                }
                ActiveTab::Downloads => view.offline_selected,
            },
            RowsKind::AlbumDetail => view.album_detail_selected,
            RowsKind::ArtistDetail => view.artist_detail_selected,
            RowsKind::GenreDetail => match view.overlay {
                Some(Overlay::GenreDetail { selected, .. }) => selected,
                _ => return None,
            },
            RowsKind::PlaylistDetail => match view.overlay {
                Some(Overlay::PlaylistDetail { selected })
                | Some(Overlay::ShowDetail { selected }) => selected,
                _ => return None,
            },
            RowsKind::WaitingList => match view.overlay {
                Some(Overlay::WaitingList { selected }) => selected,
                _ => return None,
            },
            RowsKind::Lyrics => match view.overlay {
                Some(Overlay::Lyrics { selected, .. }) => selected,
                _ => return None,
            },
            RowsKind::OfflineDetail => match view.overlay {
                Some(Overlay::OfflineDetail { selected, .. }) => selected,
                _ => return None,
            },
            RowsKind::Modal => return self.modal_selection(),
        };
        Some(selected)
    }

    /// Cursor position within the open modal's option list.
    fn modal_selection(&self) -> Option<usize> {
        if let Some(popup) = &self.view.popup {
            return match &popup.sub_menu {
                Some(SubMenu::PlaylistPicker { selected, .. }) => Some(*selected),
                Some(_) => None,
                None => Some(popup.selected),
            };
        }
        match self.view.overlay {
            Some(Overlay::Settings { selected })
            | Some(Overlay::ThemePicker { selected })
            | Some(Overlay::LanguagePicker { selected })
            | Some(Overlay::QualityPicker { selected })
            | Some(Overlay::UpdateAvailable { selected, .. }) => Some(selected),
            _ => None,
        }
    }

    /// Perform the action of a clicked widget (tab, category chip, button…).
    pub(super) fn activate_click_target(&mut self, target: ClickTarget) -> KeyAction {
        match target {
            // Offline mode shows a single tab — there is nothing to switch to.
            ClickTarget::Tab(_) if self.view.is_offline => KeyAction::Continue,
            ClickTarget::Tab(tab) => {
                if self.view.active_tab != tab {
                    self.view.push_nav_history();
                }
                KeyAction::SendCommand(Command::SetTab { tab })
            }
            ClickTarget::Category(index) => {
                self.view.push_nav_history();
                KeyAction::SendCommand(Command::SetCategory { index })
            }
            ClickTarget::ArtistSubTab(index) => {
                if let Some(&sub_tab) = ArtistSubTab::ALL.get(index) {
                    self.view.artist_detail_sub_tab = sub_tab;
                    self.view.artist_detail_selected = 0;
                    self.view.artist_detail_left_focused = false;
                }
                KeyAction::Continue
            }
            ClickTarget::GenreSubTab(index) => {
                if let (Some(&new_tab), Some(Overlay::GenreDetail { sub_tab, selected })) = (
                    GenreDetailSubTab::ALL.get(index),
                    self.view.overlay.as_mut(),
                ) {
                    *sub_tab = new_tab;
                    *selected = 0;
                }
                KeyAction::Continue
            }
            ClickTarget::FilterInput => {
                self.view.focus_filter_input(false);
                KeyAction::Continue
            }
            ClickTarget::FlowChip => KeyAction::SendCommand(Command::StartFlow),
            ClickTarget::ToggleLikeCurrentTrack => {
                if let Some(ref track) = self.view.current_track {
                    let track_id = track.track_id.clone();
                    self.toggle_track_favorite(&track_id)
                } else {
                    KeyAction::Continue
                }
            }
            ClickTarget::ShuffleFavorites => KeyAction::SendCommand(Command::ShuffleFavorites),
            // Player bar: right click only.
            ClickTarget::CurrentTrack | ClickTarget::ProgressBar(_) | ClickTarget::VolumeBar => {
                KeyAction::Continue
            }
            ClickTarget::Back => self.handle_key(KeyEvent::from(KeyCode::Esc)),
            // Focus the left column, as `h` does — only when it has something to
            // scroll, otherwise focus there means nothing.
            ClickTarget::DetailLeftPanel => {
                match self.view.overlay {
                    Some(Overlay::AlbumDetail { .. }) => {
                        self.view.album_detail_left_focused =
                            self.view.album_detail_left_scrollable;
                    }
                    Some(Overlay::ArtistDetail) => {
                        self.view.artist_detail_left_focused =
                            self.view.artist_detail_left_scrollable;
                    }
                    _ => {}
                }
                KeyAction::Continue
            }
            ClickTarget::PlaylistFilterInput => {
                if let Some(SubMenu::PlaylistPicker { filter_typing, .. }) = self
                    .view
                    .popup
                    .as_mut()
                    .and_then(|popup| popup.sub_menu.as_mut())
                {
                    *filter_typing = true;
                }
                KeyAction::Continue
            }
            // Left/Right flip the switch; aim at the side that changes it.
            ClickTarget::TransparencyToggle => {
                let key = if Theme::is_transparent() {
                    KeyCode::Left
                } else {
                    KeyCode::Right
                };
                self.handle_key(KeyEvent::from(key))
            }
            ClickTarget::ConfirmChoice(yes) => {
                self.handle_key(KeyEvent::from(KeyCode::Char(if yes { 'y' } else { 'n' })))
            }
            ClickTarget::PlayPause => KeyAction::SendCommand(Command::TogglePause),
            ClickTarget::NextTrack => KeyAction::SendCommand(Command::NextTrack),
            ClickTarget::PrevTrack => KeyAction::SendCommand(Command::PrevTrack),
        }
    }

    /// Move a list's cursor to a clicked row. Returns the command that syncs the
    /// daemon's cursor, for the lists the daemon owns.
    pub(super) fn select_row(&mut self, kind: RowsKind, index: usize) -> Option<Command> {
        match kind {
            RowsKind::Tab => match self.view.active_tab {
                ActiveTab::Search => {
                    self.view.search_selected = index;
                    Some(Command::SelectIndex { index })
                }
                ActiveTab::Favorites => {
                    if self.view.favorites_filter_active() {
                        self.view.favorites_filter_selected = index;
                        return None;
                    }
                    self.view.favorites_selected = index;
                    Some(Command::SelectIndex { index })
                }
                ActiveTab::Explore => {
                    match self.view.explore_category {
                        ExploreCategory::Moods => self.view.moods_selected = index,
                        ExploreCategory::Categories => self.view.genres_selected = index,
                        ExploreCategory::Radios => self.view.radios_selected = index,
                    }
                    None
                }
                ActiveTab::Downloads => {
                    if self.view.offline_filter_active() {
                        self.view.offline_filter_selected = index;
                        return None;
                    }
                    self.view.offline_selected = index;
                    Some(Command::SelectIndex { index })
                }
            },
            RowsKind::AlbumDetail => {
                self.view.album_detail_left_focused = false;
                self.view.album_detail_selected = index;
                None
            }
            RowsKind::ArtistDetail => {
                self.view.artist_detail_left_focused = false;
                self.view.artist_detail_selected = index;
                None
            }
            RowsKind::GenreDetail => {
                if let Some(Overlay::GenreDetail { selected, .. }) = self.view.overlay.as_mut() {
                    *selected = index;
                }
                None
            }
            RowsKind::PlaylistDetail => {
                match self.view.overlay.as_mut() {
                    Some(Overlay::PlaylistDetail { selected })
                    | Some(Overlay::ShowDetail { selected }) => *selected = index,
                    _ => {}
                }
                None
            }
            RowsKind::WaitingList => {
                if let Some(Overlay::WaitingList { selected }) = self.view.overlay.as_mut() {
                    *selected = index;
                }
                None
            }
            RowsKind::Lyrics => {
                if let Some(Overlay::Lyrics { selected, manual }) = self.view.overlay.as_mut() {
                    *selected = index;
                    *manual = true;
                }
                None
            }
            RowsKind::OfflineDetail => {
                if let Some(Overlay::OfflineDetail { selected, .. }) = self.view.overlay.as_mut() {
                    *selected = index;
                }
                None
            }
            // Handled by `click_modal_row`, which walks the modal's own cursor.
            RowsKind::Modal => None,
        }
    }
}
