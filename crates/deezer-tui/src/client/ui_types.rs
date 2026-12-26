use super::*;

/// Input mode for the client (typing in search/login vs normal navigation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputMode {
    Normal,
    Typing,
}

/// Sub-mode for the login screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginMode {
    /// Default: shows a "Login" button (Enter = browser login, w = ARL input).
    Button,
    /// ARL text input (Enter = submit ARL, Esc = back to Button).
    ArlInput,
}

// --- Popup menu types ---

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PopupAction {
    Header,
    ToggleFavorite,
    ToggleFavoriteArtist,
    ToggleFavoriteAlbum,
    AddToPlaylist,
    RemoveFromPlaylist,
    DownloadOffline,
    /// Download a whole album/playlist for offline mode.
    DownloadContainerOffline,
    /// Drop the targeted track/album/playlist from offline storage.
    RemoveOffline,
    DislikeTrack,
    PlayNext,
    AddToQueue,
    MixFromTrack,
    Share,
    CopyUrl,
    CopyMarkdown,
    BanArtist,
    BanTrack,
    TrackInfo,
    ViewAlbum,
    ViewArtist,
    RenamePlaylist,
    DeletePlaylist,
    ExportPlaylistM3u,
    ExportPlaylistCsv,
    ExportPlaylistJson,
    ImportPlaylist,
}

/// What the popup menu is operating on.
#[derive(Debug, Clone)]
pub enum PopupTarget {
    /// Boxed: `TrackData` dwarfs the other variants.
    Track(Box<TrackData>),
    Artist {
        artist_id: String,
        name: String,
    },
    Album {
        album_id: String,
        title: String,
        artist: String,
    },
    Playlist {
        playlist_id: String,
        title: String,
        nb_songs: u64,
    },
}

#[derive(Debug, Clone)]
pub struct PopupMenuItem {
    pub label: String,
    pub action: PopupAction,
    pub is_header: bool,
}

#[derive(Debug, Clone)]
pub enum SubMenu {
    PlaylistPicker {
        playlists: Vec<PlaylistData>,
        selected: usize,
        loading: bool,
        /// Fuzzy filter text typed with `/`; empty means unfiltered.
        filter_input: String,
        /// Whether the filter input box is currently capturing keystrokes.
        filter_typing: bool,
    },
    TrackInfo,
    /// Inline text input shown inside the playlist picker for creating a new
    /// playlist + adding the current track to it.
    CreatePlaylistInput {
        name: String,
        cursor: usize,
    },
    /// Modal text input shown for renaming a playlist (popup target = Playlist).
    RenamePlaylistInput {
        name: String,
        cursor: usize,
    },
    /// Yes/no confirmation for deleting a non-empty playlist.
    /// `confirm_yes` tracks which button is highlighted (true = Yes, false = No).
    ConfirmDeletePlaylist {
        confirm_yes: bool,
    },
    /// Yes/no confirmation for removing a track from favorites while in Favorites tab.
    ConfirmRemoveFavorite {
        confirm_yes: bool,
    },
    /// Command palette popup (`Ctrl+K` / `:`): all commands, fuzzy-filtered.
    CommandPalette {
        items: Vec<CommandPaletteItem>,
        filter_input: String,
        filter_typing: bool,
        selected: usize,
    },
}

#[derive(Debug, Clone)]
pub struct PopupMenu {
    pub title: Option<String>,
    pub items: Vec<PopupMenuItem>,
    pub selected: usize,
    pub target: PopupTarget,
    pub is_favorite: bool,
    pub sub_menu: Option<SubMenu>,
    /// When the popup is opened from inside a playlist detail view, this carries
    /// the playlist's id so actions like `RemoveFromPlaylist` know the context.
    pub playlist_context: Option<String>,
}

impl PopupMenu {
    /// Get the track if this popup targets a track.
    pub fn track(&self) -> Option<&TrackData> {
        match &self.target {
            PopupTarget::Track(t) => Some(t),
            _ => None,
        }
    }

    /// Build the full menu (for `x` key on a selected track in a list).
    pub(super) fn full(track: TrackData, is_favorite: bool) -> Self {
        let s = t();
        let fav_label = if is_favorite {
            s.remove_from_favorites
        } else {
            s.add_to_favorites
        };
        let items = vec![
            PopupMenuItem {
                label: s.menu_manage.into(),
                action: PopupAction::Header,
                is_header: true,
            },
            PopupMenuItem {
                label: fav_label.into(),
                action: PopupAction::ToggleFavorite,
                is_header: false,
            },
            PopupMenuItem {
                label: s.add_to_playlist.into(),
                action: PopupAction::AddToPlaylist,
                is_header: false,
            },
            PopupMenuItem {
                label: s.download_for_offline.into(),
                action: PopupAction::DownloadOffline,
                is_header: false,
            },
            PopupMenuItem {
                label: s.dont_recommend.into(),
                action: PopupAction::DislikeTrack,
                is_header: false,
            },
            PopupMenuItem {
                label: s.ban_track.into(),
                action: PopupAction::BanTrack,
                is_header: false,
            },
            PopupMenuItem {
                label: s.menu_playback.into(),
                action: PopupAction::Header,
                is_header: true,
            },
            PopupMenuItem {
                label: s.play_next.into(),
                action: PopupAction::PlayNext,
                is_header: false,
            },
            PopupMenuItem {
                label: s.add_to_queue.into(),
                action: PopupAction::AddToQueue,
                is_header: false,
            },
            PopupMenuItem {
                label: s.mix_inspired.into(),
                action: PopupAction::MixFromTrack,
                is_header: false,
            },
            PopupMenuItem {
                label: s.menu_media.into(),
                action: PopupAction::Header,
                is_header: true,
            },
            PopupMenuItem {
                label: s.track_album.into(),
                action: PopupAction::ViewAlbum,
                is_header: false,
            },
            PopupMenuItem {
                label: s.track_artist.into(),
                action: PopupAction::ViewArtist,
                is_header: false,
            },
            PopupMenuItem {
                label: s.share.into(),
                action: PopupAction::Share,
                is_header: false,
            },
            PopupMenuItem {
                label: s.copy_url.into(),
                action: PopupAction::CopyUrl,
                is_header: false,
            },
            PopupMenuItem {
                label: s.copy_markdown.into(),
                action: PopupAction::CopyMarkdown,
                is_header: false,
            },
            PopupMenuItem {
                label: s.start_radio_track.into(),
                action: PopupAction::MixFromTrack,
                is_header: false,
            },
            PopupMenuItem {
                label: s.track_info.into(),
                action: PopupAction::TrackInfo,
                is_header: false,
            },
        ];
        Self {
            title: None,
            items,
            selected: 1, // First selectable item
            target: PopupTarget::Track(Box::new(track)),
            is_favorite,
            sub_menu: None,
            playlist_context: None,
        }
    }

    /// Like `full`, but for a track displayed inside a playlist detail view.
    /// "Add to playlist" is replaced by "Remove from this playlist".
    pub(super) fn full_in_playlist(
        track: TrackData,
        is_favorite: bool,
        playlist_id: String,
    ) -> Self {
        let mut menu = Self::full(track, is_favorite);
        for item in menu.items.iter_mut() {
            if matches!(item.action, PopupAction::AddToPlaylist) {
                item.label = t().remove_from_playlist.into();
                item.action = PopupAction::RemoveFromPlaylist;
            }
        }
        menu.playlist_context = Some(playlist_id);
        menu
    }

    /// Build the manage-only menu (for `Ctrl+Space` on currently playing track).
    pub(super) fn manage_only(track: TrackData, is_favorite: bool) -> Self {
        let s = t();
        let fav_label = if is_favorite {
            s.remove_from_favorites
        } else {
            s.add_to_favorites
        };
        let title = format!("{} — {}", track.title, track.artist);
        let items = vec![
            PopupMenuItem {
                label: s.menu_manage.into(),
                action: PopupAction::Header,
                is_header: true,
            },
            PopupMenuItem {
                label: fav_label.into(),
                action: PopupAction::ToggleFavorite,
                is_header: false,
            },
            PopupMenuItem {
                label: s.add_to_playlist.into(),
                action: PopupAction::AddToPlaylist,
                is_header: false,
            },
            PopupMenuItem {
                label: s.download_for_offline.into(),
                action: PopupAction::DownloadOffline,
                is_header: false,
            },
            PopupMenuItem {
                label: s.dont_recommend.into(),
                action: PopupAction::DislikeTrack,
                is_header: false,
            },
            PopupMenuItem {
                label: s.track_info.into(),
                action: PopupAction::TrackInfo,
                is_header: false,
            },
        ];
        Self {
            title: Some(title),
            items,
            selected: 1,
            target: PopupTarget::Track(Box::new(track)),
            is_favorite,
            sub_menu: None,
            playlist_context: None,
        }
    }

    /// Build the Command Palette popup listing every command.
    pub fn command_palette() -> Self {
        let s = t();
        let mut items = vec![
            CommandPaletteItem {
                label: s.nav_search.into(),
                shortcut: " / or Ctrl+F ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.nav_tabs.into(),
                shortcut: " Tab / Shift+Tab ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.nav_categories.into(),
                shortcut: " h / l or Left / Right ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.nav_list.into(),
                shortcut: " j / k or Up / Down ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.nav_first_last.into(),
                shortcut: " Home / End ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.nav_page.into(),
                shortcut: " PgUp / PgDn ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.play_pause.into(),
                shortcut: " Space ".into(),
                command: Some(Command::TogglePause),
            },
            CommandPaletteItem {
                label: s.next.into(),
                shortcut: " n ".into(),
                command: Some(Command::NextTrack),
            },
            CommandPaletteItem {
                label: s.prev.into(),
                shortcut: " b ".into(),
                command: Some(Command::PrevTrack),
            },
            CommandPaletteItem {
                label: s.shuffle.into(),
                shortcut: " s ".into(),
                command: Some(Command::ToggleShuffle),
            },
            CommandPaletteItem {
                label: s.repeat.into(),
                shortcut: " r ".into(),
                command: Some(Command::CycleRepeat),
            },
            CommandPaletteItem {
                label: s.seek_forward.into(),
                shortcut: " Ctrl+Right ".into(),
                command: Some(Command::SeekForward { secs: 10 }),
            },
            CommandPaletteItem {
                label: s.seek_backward.into(),
                shortcut: " Ctrl+Left ".into(),
                command: Some(Command::SeekBackward { secs: 10 }),
            },
            CommandPaletteItem {
                label: s.like_track.into(),
                shortcut: " L / Ctrl+L ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.volume_up.into(),
                shortcut: " + / = ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.volume_down.into(),
                shortcut: " - ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.context_menu.into(),
                shortcut: " x / m ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.album_detail.into(),
                shortcut: " a ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.artist_detail.into(),
                shortcut: " t ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.cmd_waiting_list.into(),
                shortcut: " w ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.playing_menu.into(),
                shortcut: " Ctrl+Space ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.help.into(),
                shortcut: " ? ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.settings.into(),
                shortcut: " Ctrl+O ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.info.into(),
                shortcut: " i ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.equalizer.into(),
                shortcut: " e ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.flow.into(),
                shortcut: " f ".into(),
                command: Some(Command::StartFlow),
            },
            CommandPaletteItem {
                label: s.shuffle_favorites.into(),
                shortcut: " g ".into(),
                command: Some(Command::ShuffleFavorites),
            },
            CommandPaletteItem {
                label: s.offline_syncing.into(),
                shortcut: " (toggle)".into(),
                command: Some(Command::ToggleOfflineAutoSync),
            },
            CommandPaletteItem {
                label: s.switch_profile.into(),
                shortcut: " (cycle)".into(),
                command: Some(Command::CycleProfile),
            },
            CommandPaletteItem {
                label: s.refresh_favorites.into(),
                shortcut: " R ".into(),
                command: Some(Command::RefreshFavorites),
            },
            CommandPaletteItem {
                label: s.quit.into(),
                shortcut: " q ".into(),
                command: Some(Command::Shutdown),
            },
            CommandPaletteItem {
                label: s.detach.into(),
                shortcut: " Ctrl+Z ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.login.into(),
                shortcut: " Enter / w (login screen) ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.rename_playlist.into(),
                shortcut: " (popup) ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.delete_playlist.into(),
                shortcut: " (popup) ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.create_playlist.into(),
                shortcut: " (popup) ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.add_to_playlist.into(),
                shortcut: " (popup) ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.remove_from_playlist.into(),
                shortcut: " (popup) ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.download_for_offline.into(),
                shortcut: " (popup) ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.download_album.into(),
                shortcut: " (popup / album detail) ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.download_playlist.into(),
                shortcut: " (popup) ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.quality.into(),
                shortcut: " (settings) ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.eq_preset.into(),
                shortcut: " p / P (in EQ) ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.sort.into(),
                shortcut: " o (in playlist detail) ".into(),
                command: None,
            },
            CommandPaletteItem {
                label: s.search.into(),
                shortcut: " / on search tab ".into(),
                command: None,
            },
        ];
        // One palette entry per saved profile, so SwitchProfile can target it.
        for (index, profile) in Config::load().profiles.iter().enumerate() {
            items.push(CommandPaletteItem {
                label: format!("{}: {}", s.switch_profile, profile.name),
                shortcut: format!(" (profile {}) ", index + 1),
                command: Some(Command::SwitchProfile { index }),
            });
        }
        Self {
            title: None,
            items: Vec::new(),
            selected: 0,
            target: PopupTarget::Track(Box::new(TrackData {
                track_id: String::new(),
                title: String::new(),
                artist: String::new(),
                artist_id: None,
                album: String::new(),
                duration: String::new(),
                album_picture: String::new(),
                album_id: None,
                track_token: None,
                md5_origin: String::new(),
                fallback: None,
                direct_stream_url: None,
                date_add: 0,
            })),
            is_favorite: false,
            sub_menu: Some(SubMenu::CommandPalette {
                items,
                filter_input: String::new(),
                filter_typing: false,
                selected: 0,
            }),
            playlist_context: None,
        }
    }

    /// Build a confirmation modal for removing a track from favorites.
    pub fn confirm_remove_favorite(track: TrackData) -> Self {
        Self {
            title: None,
            items: Vec::new(),
            selected: 0,
            target: PopupTarget::Track(Box::new(track)),
            is_favorite: true,
            sub_menu: Some(SubMenu::ConfirmRemoveFavorite { confirm_yes: false }),
            playlist_context: None,
        }
    }

    /// Build a context menu for an artist item.
    pub(super) fn for_artist(artist_id: String, name: String, is_favorite: bool) -> Self {
        let s = t();
        let fav_label = if is_favorite {
            s.remove_from_favorites
        } else {
            s.add_to_favorites
        };
        let items = vec![
            PopupMenuItem {
                label: s.menu_manage.into(),
                action: PopupAction::Header,
                is_header: true,
            },
            PopupMenuItem {
                label: fav_label.into(),
                action: PopupAction::ToggleFavoriteArtist,
                is_header: false,
            },
            PopupMenuItem {
                label: s.track_artist.into(),
                action: PopupAction::ViewArtist,
                is_header: false,
            },
            PopupMenuItem {
                label: s.ban_artist.into(),
                action: PopupAction::BanArtist,
                is_header: false,
            },
        ];
        Self {
            title: Some(format!(" {} ", name)),
            items,
            selected: 1,
            target: PopupTarget::Artist { artist_id, name },
            is_favorite,
            sub_menu: None,
            playlist_context: None,
        }
    }

    /// Build a context menu for an album item.
    pub(super) fn for_album(
        album_id: String,
        title: String,
        artist: String,
        is_favorite: bool,
    ) -> Self {
        let s = t();
        let fav_label = if is_favorite {
            s.remove_from_favorites
        } else {
            s.add_to_favorites
        };
        let items = vec![
            PopupMenuItem {
                label: s.menu_manage.into(),
                action: PopupAction::Header,
                is_header: true,
            },
            PopupMenuItem {
                label: fav_label.into(),
                action: PopupAction::ToggleFavoriteAlbum,
                is_header: false,
            },
            PopupMenuItem {
                label: s.album_page.into(),
                action: PopupAction::ViewAlbum,
                is_header: false,
            },
        ];
        Self {
            title: Some(format!(" {} — {} ", title, artist)),
            items,
            selected: 1,
            target: PopupTarget::Album {
                album_id,
                title,
                artist,
            },
            is_favorite,
            sub_menu: None,
            playlist_context: None,
        }
    }

    /// Build a context menu for a playlist item.
    pub(super) fn for_playlist(playlist_id: String, title: String, nb_songs: u64) -> Self {
        let s = t();
        let items = vec![
            PopupMenuItem {
                label: s.menu_manage.into(),
                action: PopupAction::Header,
                is_header: true,
            },
            PopupMenuItem {
                label: s.rename_playlist.into(),
                action: PopupAction::RenamePlaylist,
                is_header: false,
            },
            PopupMenuItem {
                label: s.delete_playlist.into(),
                action: PopupAction::DeletePlaylist,
                is_header: false,
            },
            PopupMenuItem {
                label: s.download_for_offline.into(),
                action: PopupAction::DownloadContainerOffline,
                is_header: false,
            },
            PopupMenuItem {
                label: format!("{} ({})", s.export_playlist, s.export_m3u),
                action: PopupAction::ExportPlaylistM3u,
                is_header: false,
            },
            PopupMenuItem {
                label: format!("{} ({})", s.export_playlist, s.export_csv),
                action: PopupAction::ExportPlaylistCsv,
                is_header: false,
            },
            PopupMenuItem {
                label: format!("{} ({})", s.export_playlist, s.export_json),
                action: PopupAction::ExportPlaylistJson,
                is_header: false,
            },
            PopupMenuItem {
                label: s.import_playlist.into(),
                action: PopupAction::ImportPlaylist,
                is_header: false,
            },
        ];
        Self {
            title: Some(format!(" {} ", title)),
            items,
            selected: 1,
            target: PopupTarget::Playlist {
                playlist_id,
                title,
                nb_songs,
            },
            is_favorite: false,
            sub_menu: None,
            playlist_context: None,
        }
    }

    /// Menu shown in offline mode: the only thing that can be done to a
    /// downloaded track, album or playlist is dropping it from storage.
    pub(super) fn remove_offline_only(target: PopupTarget) -> Self {
        let s = t();
        let title = match &target {
            PopupTarget::Track(track) => format!(" {} — {} ", track.title, track.artist),
            PopupTarget::Album { title, artist, .. } => format!(" {title} — {artist} "),
            PopupTarget::Playlist { title, .. } => format!(" {title} "),
            PopupTarget::Artist { name, .. } => format!(" {name} "),
        };
        let items = vec![
            PopupMenuItem {
                label: s.menu_manage.into(),
                action: PopupAction::Header,
                is_header: true,
            },
            PopupMenuItem {
                label: s.remove_from_offline.into(),
                action: PopupAction::RemoveOffline,
                is_header: false,
            },
        ];
        Self {
            title: Some(title),
            items,
            selected: 1,
            target,
            is_favorite: false,
            sub_menu: None,
            playlist_context: None,
        }
    }

    /// Move selection to next selectable item.
    pub(super) fn select_next(&mut self) {
        let len = self.items.len();
        let mut next = self.selected + 1;
        for _ in 0..len {
            if next >= len {
                next = 0;
            }
            if !self.items[next].is_header {
                self.selected = next;
                return;
            }
            next += 1;
        }
    }

    /// Move selection to previous selectable item.
    pub(super) fn select_prev(&mut self) {
        let len = self.items.len();
        let mut prev = if self.selected == 0 {
            len - 1
        } else {
            self.selected - 1
        };
        for _ in 0..len {
            if !self.items[prev].is_header {
                self.selected = prev;
                return;
            }
            prev = if prev == 0 { len - 1 } else { prev - 1 };
        }
    }
}

/// One entry in the Command Palette: label + shortcut + optional command.
#[derive(Debug, Clone)]
pub struct CommandPaletteItem {
    pub label: String,
    pub shortcut: String,
    /// When `Some`, pressing Enter sends this command to the daemon.
    pub command: Option<crate::protocol::Command>,
}

/// The Command Palette popup state.
#[derive(Debug, Clone)]
pub struct CommandPalette {
    pub items: Vec<CommandPaletteItem>,
    pub filter_input: String,
    pub filter_typing: bool,
    pub selected: usize,
}

/// Overlay menus independent from track popups.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Overlay {
    /// Keyboard shortcuts help screen.
    Help { scroll: usize },
    /// Settings menu with selectable entries.
    Settings { selected: usize },
    /// Theme picker.
    ThemePicker { selected: usize },
    /// Audio quality picker.
    QualityPicker { selected: usize },
    /// Language picker.
    LanguagePicker { selected: usize },
    /// Graphic equalizer; `column` is the focused column: 0 is the global
    /// gain, band `i` is column `i + 1`.
    Equalizer { column: usize },
    /// Audio settings popup; `selected` is the focused control (0..=5).
    Audio { selected: usize },
    /// Name prompt for saving the current equalizer curve.
    EqSaveName { input: String, cursor: usize },
    /// Name prompt for saving the current queue as a new playlist.
    SaveQueueName { input: String, cursor: usize },
    /// Path prompt for importing a playlist file (M3U/CSV/JSON).
    ImportPlaylistPath { input: String, cursor: usize },
    /// Album detail view. `from_artist` is true when opened from the artist detail page.
    AlbumDetail { from_artist: bool },
    /// Artist detail view.
    ArtistDetail,
    /// Playlist detail modal.
    PlaylistDetail { selected: usize },
    /// Podcast show episodes modal. Reads the same `playlist_detail` state as
    /// `PlaylistDetail`, minus the playlist-only actions.
    ShowDetail { selected: usize },
    /// Genre/category detail page.
    GenreDetail {
        sub_tab: GenreDetailSubTab,
        selected: usize,
    },
    /// Waiting list (upcoming tracks in queue).
    WaitingList { selected: usize },
    /// Track list of a downloaded album or playlist (Offline tab), as a modal.
    OfflineDetail {
        /// True when the target is a playlist, false for an album.
        playlist: bool,
        /// Index into `offline_playlists` / `offline_albums`.
        index: usize,
        /// Cursor within the modal's (filtered) track list.
        selected: usize,
    },
    /// Application info modal; `scroll` is the first visible line of its
    /// release notes, when it shows some.
    Info { scroll: usize },
    /// Update available dialog with 3 options.
    UpdateAvailable {
        version: String,
        download_url: String,
        selected: usize,
    },
    /// Synchronized lyrics view (LRC). `selected` is the focused line.
    Lyrics { selected: usize },
    /// Full-screen audio visualizer (FFT).
    Visualizer,
    /// Update in progress (downloading/installing).
    Updating {
        version: String,
        progress_msg: String,
    },
}

impl NavOverlay {
    /// Convert a daemon-side NavOverlay into a client-side Overlay.
    pub(super) fn to_overlay(self) -> Overlay {
        match self {
            NavOverlay::ArtistDetail => Overlay::ArtistDetail,
            NavOverlay::AlbumDetail { from_artist } => Overlay::AlbumDetail { from_artist },
            NavOverlay::PlaylistDetail => Overlay::PlaylistDetail { selected: 0 },
            NavOverlay::GenreDetail => Overlay::GenreDetail {
                sub_tab: GenreDetailSubTab::default(),
                selected: 0,
            },
        }
    }
}

impl Overlay {
    /// Convert a client-side Overlay to a daemon-side NavOverlay (if applicable).
    pub(super) fn to_nav(&self) -> Option<NavOverlay> {
        match self {
            Overlay::ArtistDetail => Some(NavOverlay::ArtistDetail),
            Overlay::AlbumDetail { from_artist } => Some(NavOverlay::AlbumDetail {
                from_artist: *from_artist,
            }),
            Overlay::PlaylistDetail { .. } => Some(NavOverlay::PlaylistDetail),
            Overlay::GenreDetail { .. } => Some(NavOverlay::GenreDetail),
            _ => None,
        }
    }
}

/// A clickable widget recorded by the draw pass.
#[derive(Debug, Clone, Copy)]
pub enum ClickTarget {
    /// Tab in the top tab bar.
    Tab(ActiveTab),
    /// Category chip of the active tab, by index in the category's `ALL` list.
    Category(usize),
    /// Sub-tab of the artist detail page, by index in `ArtistSubTab::ALL`.
    ArtistSubTab(usize),
    /// Sub-tab of the genre detail page, by index in `GenreDetailSubTab::ALL`.
    GenreSubTab(usize),
    /// Search / filter text input of the active tab.
    FilterInput,
    /// "f Flow" chip in the player bar.
    FlowChip,
    /// Heart icon / Like button in the player bar to toggle favorite for current track.
    ToggleLikeCurrentTrack,
    /// Playing track's name in the player bar.
    CurrentTrack,
    /// Progress bar in the player bar (stores rect for seek calculation).
    ProgressBar(Rect),
    /// Volume indicator in the player bar (scroll wheel adjusts volume).
    VolumeBar,
    /// "g Shuffle" button on the Favorites tab.
    ShuffleFavorites,
    /// "Esc Back to …" hint at the top of a detail page.
    Back,
    /// Cover + metadata column of the album / artist detail pages.
    DetailLeftPanel,
    /// Filter input of the "Add to playlist" picker.
    PlaylistFilterInput,
    /// Transparency switch of the theme picker.
    TransparencyToggle,
    /// Yes / no button of the delete-playlist confirmation.
    ConfirmChoice(bool),
    /// Player bar transport buttons.
    PlayPause,
    NextTrack,
    PrevTrack,
}

/// Which list the rows recorded by the draw pass belong to — a click selects
/// the row in that list's own cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RowsKind {
    /// Main list of the active tab (and its category).
    Tab,
    AlbumDetail,
    ArtistDetail,
    GenreDetail,
    PlaylistDetail,
    WaitingList,
    /// Track list of the lyrics view.
    Lyrics,
    /// Track list of the offline album/playlist detail modal.
    OfflineDetail,
    /// Option list of the open modal (menus, pickers, settings).
    Modal,
}

/// The visible rows of the topmost list, as laid out by the last draw pass.
#[derive(Debug, Clone, Copy)]
pub struct RowsArea {
    /// Data rows only — title, header and footer lines excluded.
    pub(super) area: Rect,
    /// Index of the list's first visible row.
    pub(super) offset: usize,
    /// Item count, so clicks past the last row are ignored.
    pub(super) len: usize,
    pub(super) kind: RowsKind,
}

impl RowsArea {
    /// Index of the list item drawn at this cell, if any.
    pub(super) fn index_at(&self, col: u16, row: u16) -> Option<usize> {
        if !contains(self.area, col, row) {
            return None;
        }
        let index = self.offset + (row - self.area.y) as usize;
        (index < self.len).then_some(index)
    }
}

/// Screen regions recorded by the draw pass so mouse clicks can be routed to
/// the widget under the cursor. Rebuilt from scratch on every frame.
#[derive(Debug, Default)]
pub struct ClickAreas {
    pub(super) targets: Vec<(Rect, ClickTarget)>,
    pub(super) rows: Option<RowsArea>,
    /// Outline of the topmost modal, if one is open: clicking outside it closes
    /// the modal, and nothing drawn behind it is clickable.
    pub(super) modal: Option<Rect>,
}

impl ClickAreas {
    /// Topmost target under this cell — later draws win, as they render on top.
    pub(super) fn hit(&self, col: u16, row: u16) -> Option<ClickTarget> {
        self.targets
            .iter()
            .rev()
            .find(|(rect, _)| contains(*rect, col, row))
            .map(|(_, target)| *target)
    }
}

pub(super) fn contains(rect: Rect, col: u16, row: u16) -> bool {
    col >= rect.x && col < rect.right() && row >= rect.y && row < rect.bottom()
}

/// Display order of the playlist detail modal's tracks, cycled with `o`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaylistSort {
    /// The playlist's own order.
    #[default]
    Default,
    /// Most recently added first (`DATE_ADD`).
    RecentlyAdded,
    /// Oldest added first.
    OldestAdded,
    Title,
    Artist,
    Album,
    Duration,
}

impl PlaylistSort {
    pub fn next(self) -> Self {
        match self {
            Self::Default => Self::RecentlyAdded,
            Self::RecentlyAdded => Self::OldestAdded,
            Self::OldestAdded => Self::Title,
            Self::Title => Self::Artist,
            Self::Artist => Self::Album,
            Self::Album => Self::Duration,
            Self::Duration => Self::Default,
        }
    }

    /// Sort a playlist opens with, from `config.json`'s `sort_order`.
    pub fn from_config(order: SortOrder) -> Self {
        match order {
            SortOrder::DateDesc => Self::RecentlyAdded,
            SortOrder::DateAsc => Self::OldestAdded,
            SortOrder::Api => Self::Default,
        }
    }

    pub fn label(self) -> &'static str {
        let s = t();
        match self {
            Self::Default => s.sort_default,
            Self::RecentlyAdded => s.sort_recently_added,
            Self::OldestAdded => s.sort_oldest_added,
            Self::Title => s.sort_title,
            Self::Artist => s.sort_artist,
            Self::Album => s.sort_album,
            Self::Duration => s.sort_duration,
        }
    }

    /// Track indices of `tracks` in this display order. Ties keep the
    /// playlist's order (stable sort), so an artist's tracks stay grouped by
    /// album and an album's tracks stay in playlist order.
    pub fn order(self, tracks: &[TrackData]) -> Vec<usize> {
        let mut order: Vec<usize> = (0..tracks.len()).collect();
        let key = |i: usize, f: fn(&TrackData) -> &str| f(&tracks[i]).to_lowercase();
        match self {
            Self::Default => {}
            // Without any DATE_ADD (not every endpoint sends it), fall back to
            // the reverse playlist order, which is the order tracks were added
            // in for a playlist that was never reordered by hand.
            Self::RecentlyAdded if tracks.iter().all(|t| t.date_add == 0) => order.reverse(),
            Self::RecentlyAdded => order.sort_by_key(|&i| std::cmp::Reverse(tracks[i].date_add)),
            // Ascending already matches the playlist order when undated.
            Self::OldestAdded => order.sort_by_key(|&i| tracks[i].date_add),
            Self::Title => {
                order.sort_by_cached_key(|&i| (key(i, |t| &t.title), key(i, |t| &t.artist)))
            }
            Self::Artist => {
                order.sort_by_cached_key(|&i| (key(i, |t| &t.artist), key(i, |t| &t.album)))
            }
            Self::Album => {
                order.sort_by_cached_key(|&i| (key(i, |t| &t.album), key(i, |t| &t.artist)))
            }
            Self::Duration => order.sort_by_key(|&i| tracks[i].duration_secs()),
        }
        order
    }
}
