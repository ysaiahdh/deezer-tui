use std::sync::Arc;

use deezer_core::stats::StatsSummary;

use super::*;

/// Media info for the focused row (tracks and albums).
pub struct FocusedMedia {
    pub title: String,
    pub artist: String,
    pub url: String,
    /// Track id when the focused row is a track (used to seed a radio).
    pub track_id: Option<String>,
    /// Artist id when the focused row is an artist (used to seed a radio).
    pub artist_id: Option<String>,
}

/// View state used by UI rendering functions.
/// Combines daemon snapshot with local client-only state.
pub struct ViewState {
    // From daemon snapshot
    pub screen: Screen,
    pub stats_summary: StatsSummary,
    pub active_tab: ActiveTab,
    pub status: PlaybackStatus,
    pub current_track: Option<TrackData>,
    pub quality: AudioQuality,
    pub position_secs: u64,
    pub duration_secs: u64,
    pub volume: f32,
    pub equalizer: EqSettings,
    pub audio: AudioSettings,
    pub output_device: Option<String>,
    pub output_devices: Vec<String>,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub queue: Vec<TrackData>,
    pub queue_index: usize,
    pub search_results: Vec<TrackData>,
    pub search_selected: usize,
    pub search_loading: bool,
    pub search_category: SearchCategory,
    pub search_display: Vec<DisplayItem>,
    pub recent_searches: Vec<String>,
    pub recent_search_selected: usize,
    pub favorites: Vec<TrackData>,
    pub favorites_selected: usize,
    pub favorites_loading: bool,
    pub favorites_category: FavoritesCategory,
    pub favorites_display: Vec<DisplayItem>,
    pub favorites_filter_input: String,
    pub favorites_filter_typing: bool,
    pub favorites_filtered: Vec<(usize, DisplayItem)>,
    pub favorites_filter_selected: usize,
    pub favorite_track_ids: Vec<String>,
    pub favorite_artist_ids: Vec<String>,
    pub favorite_album_ids: Vec<String>,
    pub vim_keys: bool,
    pub offline_category: OfflineCategory,
    pub offline_tracks: Vec<OfflineTrack>,
    pub offline_albums: Vec<AlbumDetail>,
    pub offline_playlists: Vec<PlaylistDetail>,
    pub offline_selected: usize,
    pub offline_loading: bool,
    pub offline_track_ids: Vec<String>,
    pub explore_category: ExploreCategory,
    pub radios: Vec<RadioItem>,
    pub radios_filtered: Vec<RadioItem>,
    pub radios_selected: usize,
    pub radios_loading: bool,
    pub radio_filter_input: String,
    pub radio_filter_typing: bool,
    pub moods: Vec<MoodEntry>,
    pub moods_selected: usize,
    pub moods_loading: bool,
    pub genres: Vec<GenreItem>,
    pub genres_filtered: Vec<GenreItem>,
    pub genres_selected: usize,
    pub genres_loading: bool,
    pub genres_filter_input: String,
    pub genres_filter_typing: bool,
    pub playlists: Vec<PlaylistData>,
    pub album_detail: Option<AlbumDetail>,
    pub album_detail_selected: usize,
    pub album_detail_loading: bool,
    pub album_detail_left_scroll: u16,
    pub album_detail_left_focused: bool,
    pub album_detail_left_scrollable: bool,
    pub artist_detail: Option<ArtistDetail>,
    pub artist_detail_selected: usize,
    pub artist_detail_loading: bool,
    pub artist_detail_sub_tab: ArtistSubTab,
    pub artist_detail_left_scroll: u16,
    pub artist_detail_left_focused: bool,
    pub artist_detail_left_scrollable: bool,
    pub playlist_detail: Option<PlaylistDetail>,
    pub playlist_detail_loading: bool,
    /// Fuzzy filter of the open playlist detail modal's track list (`/`).
    pub playlist_detail_filter_input: String,
    pub playlist_detail_filter_typing: bool,
    /// Fuzzy filter of the Explore > Moods list (`/`).
    pub moods_filter_input: String,
    pub moods_filter_typing: bool,
    pub moods_filtered: Vec<MoodEntry>,
    pub moods_filter_selected: usize,
    /// Display order of the playlist detail modal (`o`). Client-only.
    pub playlist_detail_sort: PlaylistSort,
    /// Sort a playlist opens with, from `config.json`'s `sort_order`.
    pub default_playlist_sort: PlaylistSort,
    /// "What's new" shown in the info modal after an upgrade; empty otherwise.
    pub release_notes: Vec<NoteLine>,
    pub genre_detail: Option<GenreDetail>,
    pub genre_detail_loading: bool,
    pub status_msg: Option<String>,
    /// When `status_msg` last changed — the notification auto-hides after
    /// [`STATUS_MSG_TTL`], even though the daemon keeps the text in snapshots.
    pub status_msg_at: Option<Instant>,
    pub login_error: Option<String>,
    pub login_loading: bool,
    pub user_name: Option<String>,
    pub is_offline: bool,

    // Sleep timer
    /// Seconds left before the sleep timer stops playback (`None` = inactive).
    pub sleep_timer_remaining_secs: Option<u64>,

    // Lyrics & visualizer (local client state)
    /// Parsed lyrics for the current track.
    pub lyrics_data: Option<deezer_core::player::lyrics::Lyrics>,
    /// Non-fatal lyrics retrieval error, shown in the lyrics view.
    pub lyrics_error: Option<String>,
    /// Index of the currently displayed lyrics line.
    /// Whether the visualizer FFT computation is active.
    pub visualizer_active: bool,
    /// Latest FFT magnitude buffer (shared from the engine).
    pub fft_magnitudes: Arc<Vec<f32>>,

    // Local client state — Offline tab
    /// Fuzzy filter applied to the Offline tab (all three categories).
    pub offline_filter_input: String,
    pub offline_filter_typing: bool,
    /// Selection within the filtered list of the active offline category.
    pub offline_filter_selected: usize,
    /// Fuzzy filter of the offline album/playlist detail modal.
    pub offline_detail_filter_input: String,
    pub offline_detail_filter_typing: bool,

    pub input_mode: InputMode,
    pub search_input: String,
    pub login_mode: LoginMode,
    pub login_input: String,
    pub login_cursor: usize,
    pub popup: Option<PopupMenu>,
    pub overlay: Option<Overlay>,
    /// Navigation history stack for overlays (Esc pops back).
    pub overlay_stack: Vec<Overlay>,
    /// Pending navigation commands to send to daemon (queued by overlay changes).
    pub nav_commands: Vec<Command>,
    /// True once we've synced nav overlay state from the daemon on initial connect.
    /// After that, the client is authoritative for nav state — daemon snapshots
    /// must not overwrite it, or we get glitches when a snapshot arrives between
    /// a client-side push and the daemon's ack of the corresponding nav command.
    pub nav_synced_from_daemon: bool,
    pub toast: Option<Toast>,
    /// Previous theme before opening ThemePicker (restored on Esc).
    pub prev_theme: Option<crate::theme::ThemeId>,
    /// Full navigation history (tab, category, overlay, scroll) for Alt+Left / Alt+Right / Backspace.
    pub nav_back: Vec<NavSnapshot>,
    pub nav_forward: Vec<NavSnapshot>,
    /// Compact mini-player mode (`z` or `--mini`).
    pub mini_player: bool,
    /// True while the left mouse button is held on the progress bar.
    pub progress_dragging: bool,
    /// Last drawn progress bar rect, used by mouse drag seeking.
    pub progress_bar_rect: Cell<Option<Rect>>,

    // Cover art image (client-side only)
    pub cover_image: Option<StatefulProtocol>,
    /// URL of the currently loaded cover image (to avoid re-fetching).
    pub cover_image_url: String,
    /// Palette derived from the current track's cover art (Liquid Glass only,
    /// client-side). `None` when no track is loaded or the cover is still
    /// loading — the theme then falls back to its static glacier/lavender colors.
    pub adaptive_palette: Option<AdaptivePalette>,
    /// Cover URL the adaptive palette was (being) derived from, so the same
    /// album is never fetched/extracted twice.
    pub palette_url: String,
    /// Screen rect where the real cover image was last drawn, so overlays can
    /// dim the background around it without touching the image cells (dimming
    /// sixel/kitty image cells corrupts the artwork). `None` when no image.
    pub cover_image_area: Option<Rect>,

    /// Button area set by the UI draw pass, used for mouse hit-testing.
    pub login_button_area: Cell<Option<Rect>>,
    /// Clickable regions of the last drawn frame.
    pub click: RefCell<ClickAreas>,
    /// Scroll offset each list was drawn with last frame, so the next draw can
    /// resume from it instead of recomputing the viewport from the top.
    pub scroll: RefCell<HashMap<RowsKind, usize>>,
}

/// How long a status notification stays visible before hiding itself.
pub const STATUS_MSG_TTL: Duration = Duration::from_secs(7);

/// Snapshot of a visited view for navigation history (Alt+Left / Alt+Right / Backspace).
#[derive(Debug, Clone)]
pub struct NavSnapshot {
    pub tab: ActiveTab,
    pub category: usize,
    pub explore_category: ExploreCategory,
    pub overlay: Option<Overlay>,
    pub overlay_stack: Vec<Overlay>,
    pub album_detail: Option<AlbumDetail>,
    pub artist_detail: Option<ArtistDetail>,
    pub playlist_detail: Option<PlaylistDetail>,
    pub genre_detail: Option<GenreDetail>,
    pub artist_detail_sub_tab: ArtistSubTab,
    pub scroll_offset: usize,
    pub selected_index: usize,
}

impl NavSnapshot {
    fn same_view(&self, other: &Self) -> bool {
        self.tab == other.tab
            && self.category == other.category
            && self.explore_category == other.explore_category
            && self.overlay == other.overlay
            && self.scroll_offset == other.scroll_offset
            && self.selected_index == other.selected_index
    }
}

/// Whether an overlay is a browsable page that belongs in the back/forward history.
fn is_history_overlay(overlay: &Overlay) -> bool {
    matches!(
        overlay,
        Overlay::AlbumDetail { .. }
            | Overlay::ArtistDetail
            | Overlay::PlaylistDetail { .. }
            | Overlay::ShowDetail { .. }
            | Overlay::GenreDetail { .. }
            | Overlay::WaitingList { .. }
            | Overlay::OfflineDetail { .. }
            | Overlay::Lyrics { .. }
    )
}

/// A temporary notification message that auto-dismisses.
#[derive(Debug, Clone)]
pub struct Toast {
    pub message: String,
    pub created_at: Instant,
    pub duration: Duration,
    pub is_error: bool,
}

impl Toast {
    pub fn new(message: String, duration: Duration) -> Self {
        Self {
            message,
            created_at: Instant::now(),
            duration,
            is_error: false,
        }
    }

    pub fn error(message: String, duration: Duration) -> Self {
        Self {
            message,
            created_at: Instant::now(),
            duration,
            is_error: true,
        }
    }

    pub fn is_expired(&self) -> bool {
        self.created_at.elapsed() >= self.duration
    }
}

/// Fuzzy match: returns true if every character of `query` appears in `target`
/// as a subsequence (in order, not necessarily contiguous). Both inputs should
/// already be lowercased by the caller.
pub(crate) fn fuzzy_match(query: &str, target: &str) -> bool {
    let mut target_chars = target.chars();
    'outer: for qc in query.chars() {
        loop {
            match target_chars.next() {
                Some(tc) if tc == qc => continue 'outer,
                Some(_) => continue,
                None => return false,
            }
        }
    }
    true
}

impl ViewState {
    pub(super) fn from_snapshot(snap: &DaemonSnapshot) -> Self {
        let config = Config::load();
        let default_playlist_sort = PlaylistSort::from_config(config.sort_order);
        Self {
            screen: snap.screen,
            stats_summary: snap.stats_summary.clone(),
            active_tab: snap.active_tab,
            status: snap.status,
            current_track: snap.current_track.clone(),
            quality: snap.quality,
            position_secs: snap.position_secs,
            duration_secs: snap.duration_secs,
            volume: snap.volume,
            equalizer: snap.equalizer.clone(),
            audio: snap.audio.clone(),
            output_device: snap.output_device.clone(),
            output_devices: snap.output_devices.clone(),
            shuffle: snap.shuffle,
            repeat: snap.repeat,
            queue: snap.queue.clone(),
            queue_index: snap.queue_index,
            search_results: snap.search_results.clone(),
            search_selected: snap.search_selected,
            search_loading: snap.search_loading,
            search_category: snap.search_category,
            search_display: snap.search_display.clone(),
            recent_searches: snap.recent_searches.clone(),
            recent_search_selected: 0,
            favorites: snap.favorites.clone(),
            favorites_selected: snap.favorites_selected,
            favorites_loading: snap.favorites_loading,
            favorites_category: snap.favorites_category,
            favorites_display: snap.favorites_display.clone(),
            favorites_filter_input: String::new(),
            favorites_filter_typing: false,
            favorites_filtered: snap
                .favorites_display
                .iter()
                .enumerate()
                .map(|(i, item)| (i, item.clone()))
                .collect(),
            favorites_filter_selected: 0,
            favorite_track_ids: snap.favorite_track_ids.clone(),
            favorite_artist_ids: snap.favorite_artist_ids.clone(),
            favorite_album_ids: snap.favorite_album_ids.clone(),
            offline_category: snap.offline_category,
            offline_tracks: snap.offline_tracks.clone(),
            offline_albums: snap.offline_albums.clone(),
            offline_playlists: snap.offline_playlists.clone(),
            offline_selected: snap.offline_selected,
            offline_loading: snap.offline_loading,
            offline_track_ids: snap.offline_track_ids.clone(),
            explore_category: snap.explore_category,
            radios: snap.radios.clone(),
            radios_filtered: snap.radios.clone(),
            radios_selected: snap.radios_selected,
            radios_loading: snap.radios_loading,
            radio_filter_input: String::new(),
            radio_filter_typing: false,
            moods: snap.moods.clone(),
            moods_selected: snap.moods_selected,
            moods_loading: snap.moods_loading,
            genres: snap.genres.clone(),
            genres_filtered: snap.genres.clone(),
            genres_selected: snap.genres_selected,
            genres_loading: snap.genres_loading,
            genres_filter_input: String::new(),
            genres_filter_typing: false,
            playlists: snap.playlists.clone(),
            album_detail: snap.album_detail.clone(),
            album_detail_selected: snap.album_detail_selected,
            album_detail_loading: snap.album_detail_loading,
            album_detail_left_scroll: 0,
            album_detail_left_focused: false,
            album_detail_left_scrollable: false,
            artist_detail: snap.artist_detail.clone(),
            artist_detail_selected: snap.artist_detail_selected,
            artist_detail_loading: snap.artist_detail_loading,
            artist_detail_sub_tab: snap.artist_detail_sub_tab,
            artist_detail_left_scroll: 0,
            artist_detail_left_focused: false,
            artist_detail_left_scrollable: false,
            playlist_detail: snap.playlist_detail.clone(),
            playlist_detail_loading: snap.playlist_detail_loading,
            playlist_detail_filter_input: String::new(),
            playlist_detail_filter_typing: false,
            playlist_detail_sort: default_playlist_sort,
            default_playlist_sort,
            moods_filter_input: String::new(),
            moods_filter_typing: false,
            moods_filtered: Vec::new(),
            moods_filter_selected: 0,
            release_notes: Vec::new(),
            genre_detail: snap.genre_detail.clone(),
            genre_detail_loading: snap.genre_detail_loading,
            status_msg: snap.status_msg.clone(),
            status_msg_at: snap.status_msg.as_ref().map(|_| Instant::now()),
            login_error: snap.login_error.clone(),
            login_loading: snap.login_loading,
            user_name: snap.user_name.clone(),
            is_offline: snap.is_offline,
            lyrics_data: snap.lyrics.clone(),
            lyrics_error: snap.lyrics_error.clone(),
            sleep_timer_remaining_secs: snap.sleep_timer_remaining_secs,
            visualizer_active: snap.visualizer_enabled,
            fft_magnitudes: Arc::new(snap.fft_magnitudes.clone()),
            vim_keys: config.vim_keys,

            offline_filter_input: String::new(),
            offline_filter_typing: false,
            offline_filter_selected: 0,
            offline_detail_filter_input: String::new(),
            offline_detail_filter_typing: false,

            input_mode: InputMode::Normal,
            search_input: String::new(),
            login_mode: LoginMode::Button,
            login_input: String::new(),
            login_cursor: 0,
            popup: None,
            overlay: snap.nav_overlay.clone().map(|n| n.to_overlay()),
            overlay_stack: snap
                .nav_overlay_stack
                .iter()
                .cloned()
                .map(|n| n.to_overlay())
                .collect(),
            nav_commands: Vec::new(),
            nav_synced_from_daemon: true, // initial snapshot was consumed in the constructor
            toast: None,
            prev_theme: None,
            nav_back: Vec::new(),
            nav_forward: Vec::new(),
            mini_player: std::env::args().any(|a| a == "--mini"),
            progress_dragging: false,
            progress_bar_rect: Cell::new(None),
            cover_image: None,
            cover_image_url: String::new(),
            adaptive_palette: None,
            palette_url: String::new(),
            cover_image_area: None,
            login_button_area: Cell::new(None),
            click: RefCell::default(),
            scroll: RefCell::default(),
        }
    }

    /// Whether a key represents navigating up (Up arrow, or 'k' if vim_keys is enabled).
    pub fn is_nav_up(&self, code: KeyCode) -> bool {
        Self::nav_up(code, self.vim_keys)
    }

    pub fn nav_up(code: KeyCode, vim_keys: bool) -> bool {
        code == KeyCode::Up || (vim_keys && code == KeyCode::Char('k'))
    }

    /// Whether a key represents navigating down (Down arrow, or 'j' if vim_keys is enabled).
    pub fn is_nav_down(&self, code: KeyCode) -> bool {
        Self::nav_down(code, self.vim_keys)
    }

    pub fn nav_down(code: KeyCode, vim_keys: bool) -> bool {
        code == KeyCode::Down || (vim_keys && code == KeyCode::Char('j'))
    }

    /// Whether a key represents navigating left (Left arrow, or 'h' if vim_keys is enabled).
    pub fn is_nav_left(&self, code: KeyCode) -> bool {
        Self::nav_left(code, self.vim_keys)
    }

    pub fn nav_left(code: KeyCode, vim_keys: bool) -> bool {
        code == KeyCode::Left || (vim_keys && code == KeyCode::Char('h'))
    }

    /// Whether a key represents navigating right (Right arrow, or 'l' if vim_keys is enabled).
    pub fn is_nav_right(&self, code: KeyCode) -> bool {
        Self::nav_right(code, self.vim_keys)
    }

    pub fn nav_right(code: KeyCode, vim_keys: bool) -> bool {
        code == KeyCode::Right || (vim_keys && code == KeyCode::Char('l'))
    }

    /// Set the transient status notification and restart its display timer.
    pub fn set_status_msg(&mut self, msg: Option<String>) {
        self.status_msg_at = msg.as_ref().map(|_| Instant::now());
        self.status_msg = msg;
    }

    /// The status notification, or `None` once it has been on screen for
    /// [`STATUS_MSG_TTL`].
    pub fn visible_status_msg(&self) -> Option<&str> {
        match self.status_msg_at {
            Some(at) if at.elapsed() < STATUS_MSG_TTL => self.status_msg.as_deref(),
            _ => None,
        }
    }

    /// Push current overlay onto the stack and navigate to a new one.
    /// Also queues the corresponding daemon nav command if it's a nav overlay.
    pub(super) fn push_overlay(&mut self, new: Overlay) {
        if is_history_overlay(&new) && self.overlay.as_ref().is_none_or(|cur| cur != &new) {
            self.push_nav_history();
        }
        if let Some(nav) = new.to_nav() {
            self.nav_commands.push(Command::PushNavOverlay(nav));
        }
        if let Some(current) = self.overlay.take() {
            self.overlay_stack.push(current);
        }
        self.overlay = Some(new);
    }

    /// Pop back to the previous overlay (or None if stack is empty).
    /// Only sends daemon nav command if the current overlay is a nav type.
    pub(super) fn pop_overlay(&mut self) {
        if self.overlay.as_ref().is_some_and(is_history_overlay) {
            self.push_nav_history();
        }
        if self.overlay.as_ref().and_then(|o| o.to_nav()).is_some() {
            self.nav_commands.push(Command::PopNavOverlay);
        }
        self.overlay = self.overlay_stack.pop();
    }

    /// Capture the current view (tab, category, overlay, selection, scroll) for history.
    pub(super) fn snapshot_nav(&self) -> NavSnapshot {
        let category = match self.active_tab {
            ActiveTab::Search => SearchCategory::ALL
                .iter()
                .position(|c| *c == self.search_category)
                .unwrap_or(0),
            ActiveTab::Favorites => FavoritesCategory::ALL
                .iter()
                .position(|c| *c == self.favorites_category)
                .unwrap_or(0),
            _ => 0,
        };
        let (selected_index, scroll_kind) = match &self.overlay {
            Some(Overlay::AlbumDetail { .. }) => {
                (self.album_detail_selected, RowsKind::AlbumDetail)
            }
            Some(Overlay::ArtistDetail) => (self.artist_detail_selected, RowsKind::ArtistDetail),
            Some(Overlay::PlaylistDetail { selected }) | Some(Overlay::ShowDetail { selected }) => {
                (*selected, RowsKind::PlaylistDetail)
            }
            Some(Overlay::GenreDetail { selected, .. }) => (*selected, RowsKind::GenreDetail),
            Some(Overlay::WaitingList { selected }) => (*selected, RowsKind::WaitingList),
            Some(Overlay::OfflineDetail { selected, .. }) => (*selected, RowsKind::OfflineDetail),
            _ => {
                let selected = match self.active_tab {
                    ActiveTab::Search => self.search_selected,
                    ActiveTab::Favorites => self.favorites_selected,
                    ActiveTab::Explore => match self.explore_category {
                        ExploreCategory::Moods => self.moods_selected,
                        ExploreCategory::Categories => self.genres_selected,
                        ExploreCategory::Radios => self.radios_selected,
                    },
                    ActiveTab::Downloads => self.offline_selected,
                };
                (selected, RowsKind::Tab)
            }
        };
        let scroll_offset = self.scroll.borrow().get(&scroll_kind).copied().unwrap_or(0);
        NavSnapshot {
            tab: self.active_tab,
            category,
            explore_category: self.explore_category,
            overlay: self.overlay.clone(),
            overlay_stack: self.overlay_stack.clone(),
            album_detail: self.album_detail.clone(),
            artist_detail: self.artist_detail.clone(),
            playlist_detail: self.playlist_detail.clone(),
            genre_detail: self.genre_detail.clone(),
            artist_detail_sub_tab: self.artist_detail_sub_tab,
            scroll_offset,
            selected_index,
        }
    }

    /// Push the current view onto `nav_back` and clear `nav_forward`.
    pub(super) fn push_nav_history(&mut self) {
        let snap = self.snapshot_nav();
        if self
            .nav_back
            .last()
            .is_none_or(|last| !last.same_view(&snap))
        {
            self.nav_back.push(snap);
            if self.nav_back.len() > 50 {
                self.nav_back.remove(0);
            }
        }
        self.nav_forward.clear();
    }

    /// Restore a previously captured navigation snapshot (tab, overlay, selection, scroll).
    pub(super) fn restore_nav(&mut self, snap: NavSnapshot) {
        self.active_tab = snap.tab;
        match snap.tab {
            ActiveTab::Search => {
                if let Some(category) = SearchCategory::ALL.get(snap.category) {
                    self.search_category = *category;
                }
            }
            ActiveTab::Favorites => {
                if let Some(category) = FavoritesCategory::ALL.get(snap.category) {
                    self.favorites_category = *category;
                }
            }
            _ => {}
        }
        self.explore_category = snap.explore_category;
        self.overlay = snap.overlay;
        self.overlay_stack = snap.overlay_stack;
        self.album_detail = snap.album_detail;
        self.artist_detail = snap.artist_detail;
        self.playlist_detail = snap.playlist_detail;
        self.genre_detail = snap.genre_detail;
        self.artist_detail_sub_tab = snap.artist_detail_sub_tab;
        let scroll_kind = match &mut self.overlay {
            Some(Overlay::AlbumDetail { .. }) => {
                self.album_detail_selected = snap.selected_index;
                RowsKind::AlbumDetail
            }
            Some(Overlay::ArtistDetail) => {
                self.artist_detail_selected = snap.selected_index;
                RowsKind::ArtistDetail
            }
            Some(Overlay::PlaylistDetail { selected }) | Some(Overlay::ShowDetail { selected }) => {
                *selected = snap.selected_index;
                RowsKind::PlaylistDetail
            }
            Some(Overlay::GenreDetail { selected, .. }) => {
                *selected = snap.selected_index;
                RowsKind::GenreDetail
            }
            Some(Overlay::WaitingList { selected }) => {
                *selected = snap.selected_index;
                RowsKind::WaitingList
            }
            Some(Overlay::OfflineDetail { selected, .. }) => {
                *selected = snap.selected_index;
                RowsKind::OfflineDetail
            }
            _ => {
                match self.active_tab {
                    ActiveTab::Search => self.search_selected = snap.selected_index,
                    ActiveTab::Favorites => self.favorites_selected = snap.selected_index,
                    ActiveTab::Explore => match self.explore_category {
                        ExploreCategory::Moods => self.moods_selected = snap.selected_index,
                        ExploreCategory::Categories => self.genres_selected = snap.selected_index,
                        ExploreCategory::Radios => self.radios_selected = snap.selected_index,
                    },
                    ActiveTab::Downloads => self.offline_selected = snap.selected_index,
                }
                RowsKind::Tab
            }
        };
        self.scroll
            .borrow_mut()
            .insert(scroll_kind, snap.scroll_offset);

        // Keep the daemon's tab/category and overlay stack in sync with the
        // restored view so subsequent snapshots/commands operate on the same page.
        self.nav_commands.push(Command::SetTab {
            tab: self.active_tab,
        });
        match self.active_tab {
            ActiveTab::Search | ActiveTab::Favorites => {
                self.nav_commands.push(Command::SetCategory {
                    index: snap.category,
                });
            }
            _ => {}
        }
        self.nav_commands.push(Command::ClearNavOverlayStack);
        for overlay in &self.overlay_stack {
            if let Some(nav) = overlay.to_nav() {
                self.nav_commands.push(Command::PushNavOverlay(nav));
            }
        }
        if let Some(nav) = self.overlay.as_ref().and_then(Overlay::to_nav) {
            self.nav_commands.push(Command::PushNavOverlay(nav));
        }
    }

    /// Set a nav overlay as the top-level (clear stack first).
    /// Used when entering a detail view from the main content area.
    pub(super) fn set_nav_overlay(&mut self, new: Overlay) {
        if self.overlay.as_ref().is_none_or(|cur| cur != &new) {
            self.push_nav_history();
        }
        self.overlay_stack.clear();
        self.overlay = Some(new.clone());
        if let Some(nav) = new.to_nav() {
            self.nav_commands.push(Command::ClearNavOverlayStack);
            self.nav_commands.push(Command::PushNavOverlay(nav));
        }
    }

    /// Returns true if the current overlay is a navigation overlay (or None).
    /// Used to decide whether to sync from daemon nav state.
    pub(super) fn is_nav_or_none_overlay(&self) -> bool {
        matches!(
            &self.overlay,
            None | Some(Overlay::ArtistDetail)
                | Some(Overlay::AlbumDetail { .. })
                | Some(Overlay::PlaylistDetail { .. })
                | Some(Overlay::GenreDetail { .. }),
        )
    }

    /// Update from a new daemon snapshot, preserving local-only state.
    /// True while a returning modal (help, settings, pickers, dialogs) is open.
    /// Detail pages and the waiting list are not modals — they render as page
    /// content and register their own clickable rows.
    pub fn has_modal_overlay(&self) -> bool {
        matches!(
            self.overlay,
            Some(
                Overlay::Help { .. }
                    | Overlay::Settings { .. }
                    | Overlay::ThemePicker { .. }
                    | Overlay::QualityPicker { .. }
                    | Overlay::LanguagePicker { .. }
                    | Overlay::Equalizer { .. }
                    | Overlay::Audio { .. }
                    | Overlay::EqSaveName { .. }
                    | Overlay::SaveQueueName { .. }
                    | Overlay::ImportPlaylistPath { .. }
                    | Overlay::Info { .. }
                    | Overlay::UpdateAvailable { .. }
                    | Overlay::Updating { .. }
            )
        )
    }

    /// Drop the previous frame's clickable regions. Called once per draw pass,
    /// and again by each modal so the page behind it stops being clickable.
    pub fn clear_click_areas(&self) {
        let mut click = self.click.borrow_mut();
        click.targets.clear();
        click.rows = None;
        click.modal = None;
        self.progress_bar_rect.set(None);
    }

    /// Record the outline of a modal being drawn: clicks outside it close it.
    /// Also clears what was recorded behind, which the modal covers.
    pub fn record_modal(&self, area: Rect) {
        self.clear_click_areas();
        self.click.borrow_mut().modal = Some(area);
    }

    /// Record a clickable widget drawn at `rect`.
    pub fn record_click(&self, rect: Rect, target: ClickTarget) {
        self.click.borrow_mut().targets.push((rect, target));
    }

    /// Record the list drawn in `area` as clickable. `top` is how many lines the
    /// table spends on its title and header before the first data row; `offset`
    /// is the scroll offset ratatui laid the table out with this frame.
    pub fn record_rows(&self, area: Rect, top: u16, offset: usize, len: usize, kind: RowsKind) {
        let rows = Rect {
            y: area.y + top,
            height: area.height.saturating_sub(top),
            ..area
        };
        self.click.borrow_mut().rows = Some(RowsArea {
            area: rows,
            offset,
            len,
            kind,
        });
        // Carry the offset into the next frame so `table_state` can resume from it.
        self.scroll.borrow_mut().insert(kind, offset);
    }

    /// `TableState` for `kind`, seeded with the offset the same list was drawn
    /// with last frame.
    ///
    /// Building a `TableState::default()` per frame instead pins the offset at
    /// 0, and ratatui then scrolls the minimum needed to reveal the cursor —
    /// which parks the cursor on the last visible row and scrolls the viewport
    /// under it on every move. Resuming from the previous offset keeps the
    /// cursor moving inside the viewport and only scrolls at the edges.
    ///
    /// A stale offset (list swapped, items removed) is self-correcting:
    /// ratatui clamps it to keep `selected` visible.
    pub fn table_state(&self, kind: RowsKind, selected: usize) -> TableState {
        let offset = self.scroll.borrow().get(&kind).copied().unwrap_or(0);
        TableState::default()
            .with_selected(Some(selected))
            .with_offset(offset)
    }

    /// Focus the active tab's search or filter input — the `/` and `Ctrl+F`
    /// shortcuts, and clicking the input bar.
    pub fn focus_filter_input(&mut self, clear: bool) {
        // An open playlist detail modal captures the filter shortcut for its
        // own track search instead of the tab underneath.
        if let Some(Overlay::PlaylistDetail { selected }) = self.overlay.as_mut() {
            *selected = 0;
            self.playlist_detail_filter_typing = true;
            if clear {
                self.playlist_detail_filter_input.clear();
            }
            return;
        }
        match self.active_tab {
            ActiveTab::Search => {
                self.input_mode = InputMode::Typing;
                if clear {
                    self.search_input.clear();
                }
            }
            ActiveTab::Favorites => {
                self.favorites_filter_typing = true;
                if clear {
                    self.favorites_filter_input.clear();
                }
                self.apply_favorites_filter();
            }
            ActiveTab::Explore => match self.explore_category {
                ExploreCategory::Moods => {
                    self.moods_filter_typing = true;
                    if clear {
                        self.moods_filter_input.clear();
                    }
                    self.apply_moods_filter();
                }
                ExploreCategory::Categories => {
                    self.genres_filter_typing = true;
                    if clear {
                        self.genres_filter_input.clear();
                    }
                    self.apply_genres_filter();
                }
                ExploreCategory::Radios => {
                    self.radio_filter_typing = true;
                    if clear {
                        self.radio_filter_input.clear();
                    }
                    self.apply_radio_filter();
                }
            },
            ActiveTab::Downloads => {
                self.offline_filter_typing = true;
                if clear {
                    self.offline_filter_input.clear();
                    self.offline_filter_selected = 0;
                }
            }
        }
    }

    /// Clear the playlist detail modal's track filter and sort (on open /
    /// re-open). The sort returns to the configured default, so a re-opened
    /// playlist shows the same order as a freshly started TUI.
    pub fn reset_playlist_detail_filter(&mut self) {
        self.playlist_detail_filter_input.clear();
        self.playlist_detail_filter_typing = false;
        self.playlist_detail_sort = self.default_playlist_sort;
    }

    /// Leave every text input: the mouse moved the focus somewhere else.
    pub fn blur_inputs(&mut self) {
        self.input_mode = InputMode::Normal;
        self.favorites_filter_typing = false;
        self.radio_filter_typing = false;
        self.genres_filter_typing = false;
        self.moods_filter_typing = false;
        self.offline_filter_typing = false;
        self.playlist_detail_filter_typing = false;
        if let Some(SubMenu::PlaylistPicker { filter_typing, .. }) = self
            .popup
            .as_mut()
            .and_then(|popup| popup.sub_menu.as_mut())
        {
            *filter_typing = false;
        }
    }
}

impl ViewState {
    /// Check if a track is in the user's favorites.
    ///
    /// Only `favorite_track_ids` is authoritative: `favorites` holds whatever
    /// the Favorites tab currently displays (e.g. Recently Played).
    pub fn is_track_favorite(&self, track_id: &str) -> bool {
        self.favorite_track_ids.iter().any(|id| id == track_id)
    }

    /// True when this track is the one loaded in the player, playing or paused.
    pub fn is_playing_track(&self, track_id: &str) -> bool {
        self.current_track
            .as_ref()
            .is_some_and(|t| t.track_id == track_id)
    }

    /// Check if an artist is in the user's favorites.
    pub(super) fn is_artist_favorite(&self, artist_id: &str) -> bool {
        self.favorite_artist_ids.iter().any(|id| id == artist_id)
    }

    /// Check if an album is in the user's favorites.
    pub(super) fn is_album_favorite(&self, album_id: &str) -> bool {
        self.favorite_album_ids.iter().any(|id| id == album_id)
    }

    /// Apply the current filter text to the full genres list.
    pub(super) fn apply_genres_filter(&mut self) {
        if self.genres_filter_input.is_empty() {
            self.genres_filtered = self.genres.clone();
        } else {
            let query = self.genres_filter_input.to_lowercase();
            self.genres_filtered = self
                .genres
                .iter()
                .filter(|g| fuzzy_match(&query, &g.name.to_lowercase()))
                .cloned()
                .collect();
        }
        self.genres_selected = 0;
    }

    /// Apply the current filter text to the full radios list.
    pub(super) fn apply_radio_filter(&mut self) {
        if self.radio_filter_input.is_empty() {
            self.radios_filtered = self.radios.clone();
        } else {
            let query = self.radio_filter_input.to_lowercase();
            self.radios_filtered = self
                .radios
                .iter()
                .filter(|r| fuzzy_match(&query, &r.title.to_lowercase()))
                .cloned()
                .collect();
        }
        self.radios_selected = 0;
    }

    /// Apply the current filter text to the full moods list.
    pub(super) fn apply_moods_filter(&mut self) {
        if self.moods_filter_input.is_empty() {
            self.moods_filtered = self.moods.clone();
        } else {
            let query = self.moods_filter_input.to_lowercase();
            self.moods_filtered = self
                .moods
                .iter()
                .filter(|m| fuzzy_match(&query, &m.title.to_lowercase()))
                .cloned()
                .collect();
        }
        self.moods_filter_selected = self
            .moods_filter_selected
            .min(self.moods_filtered.len().saturating_sub(1));
    }

    /// Apply the current filter text to the full favorites list.
    pub(super) fn apply_favorites_filter(&mut self) {
        let query = self.favorites_filter_input.to_lowercase();
        self.favorites_filtered = self
            .favorites_display
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                query.is_empty()
                    || fuzzy_match(&query, &item.col1.to_lowercase())
                    || fuzzy_match(&query, &item.col2.to_lowercase())
            })
            .map(|(i, item)| (i, item.clone()))
            .collect();
        self.favorites_filter_selected = self
            .favorites_filter_selected
            .min(self.favorites_filtered.len().saturating_sub(1));
    }

    /// Whether a text input currently has focus, so single-letter global
    /// shortcuts (`i`, `?`) must not fire.
    ///
    /// Every filter flag has to be listed here: the guards used to spell the
    /// list out at each call site and `offline_detail_filter_typing` was
    /// missing from it, so typing `i` while filtering inside a downloaded
    /// playlist opened the info modal (issue #28).
    pub fn is_text_input_active(&self) -> bool {
        self.input_mode == InputMode::Typing
            || self.radio_filter_typing
            || self.genres_filter_typing
            || self.favorites_filter_typing
            || self.moods_filter_typing
            || self.offline_filter_typing
            || self.offline_detail_filter_typing
            || self.playlist_detail_filter_typing
            || matches!(
                self.overlay,
                Some(Overlay::EqSaveName { .. })
                    | Some(Overlay::SaveQueueName { .. })
                    | Some(Overlay::ImportPlaylistPath { .. })
            )
    }

    /// Whether the favorites filter is active (has content or is being typed).
    pub fn favorites_filter_active(&self) -> bool {
        self.favorites_filter_typing || !self.favorites_filter_input.is_empty()
    }

    /// Get the currently selected DisplayItem in the favorites tab, respecting filter state.
    pub fn favorites_selected_item(&self) -> Option<&DisplayItem> {
        if self.favorites_filter_active() {
            self.favorites_filtered
                .get(self.favorites_filter_selected)
                .map(|(_, item)| item)
        } else {
            self.favorites_display.get(self.favorites_selected)
        }
    }

    /// Get the original (daemon-side) index of the currently selected favorites item.
    pub fn favorites_selected_original_index(&self) -> usize {
        if self.favorites_filter_active() {
            self.favorites_filtered
                .get(self.favorites_filter_selected)
                .map(|(i, _)| *i)
                .unwrap_or(0)
        } else {
            self.favorites_selected
        }
    }

    /// Offline tracks matching the filter, paired with their daemon-side index.
    pub fn offline_tracks_filtered(&self) -> Vec<(usize, &OfflineTrack)> {
        self.offline_tracks
            .iter()
            .enumerate()
            .filter(|(_, ot)| {
                self.offline_filter_matches(&[&ot.track.title, &ot.track.artist, &ot.track.album])
            })
            .collect()
    }

    /// Downloaded albums matching the filter, paired with their index.
    pub fn offline_albums_filtered(&self) -> Vec<(usize, &AlbumDetail)> {
        self.offline_albums
            .iter()
            .enumerate()
            .filter(|(_, a)| self.offline_filter_matches(&[&a.title, &a.artist]))
            .collect()
    }

    /// Downloaded playlists matching the filter, paired with their index.
    pub fn offline_playlists_filtered(&self) -> Vec<(usize, &PlaylistDetail)> {
        self.offline_playlists
            .iter()
            .enumerate()
            .filter(|(_, p)| self.offline_filter_matches(&[&p.title, &p.creator]))
            .collect()
    }

    /// Number of rows currently shown by the Offline tab.
    pub fn offline_list_len(&self) -> usize {
        match self.offline_category {
            OfflineCategory::Tracks => self.offline_tracks_filtered().len(),
            OfflineCategory::Albums => self.offline_albums_filtered().len(),
            OfflineCategory::Playlists => self.offline_playlists_filtered().len(),
        }
    }

    /// Cursor position within the rows the Offline tab currently shows.
    pub fn offline_list_selected(&self) -> usize {
        if self.offline_filter_active() {
            self.offline_filter_selected
        } else {
            self.offline_selected
        }
    }

    /// Whether the Offline tab filter is active (typed into, or has content).
    pub fn offline_filter_active(&self) -> bool {
        self.offline_filter_typing || !self.offline_filter_input.is_empty()
    }

    /// True when any of `fields` fuzzy-matches the Offline tab filter.
    fn offline_filter_matches(&self, fields: &[&str]) -> bool {
        if self.offline_filter_input.is_empty() {
            return true;
        }
        let query = self.offline_filter_input.to_lowercase();
        fields
            .iter()
            .any(|f| fuzzy_match(&query, &f.to_lowercase()))
    }

    /// Daemon-side index of the selected offline track, respecting the filter.
    pub fn offline_selected_track_index(&self) -> usize {
        if self.offline_filter_active() {
            self.offline_tracks_filtered()
                .get(self.offline_filter_selected)
                .map(|(i, _)| *i)
                .unwrap_or(0)
        } else {
            self.offline_selected
        }
    }

    /// The offline track under the cursor in the Tracks category.
    pub fn offline_selected_track(&self) -> Option<&OfflineTrack> {
        if self.offline_filter_active() {
            self.offline_tracks_filtered()
                .get(self.offline_filter_selected)
                .map(|(_, ot)| *ot)
        } else {
            self.offline_tracks.get(self.offline_selected)
        }
    }

    /// The album under the cursor in the Albums category, with its index.
    pub fn offline_selected_album(&self) -> Option<(usize, &AlbumDetail)> {
        self.offline_albums_filtered()
            .get(self.offline_list_selected())
            .copied()
    }

    /// The playlist under the cursor in the Playlists category, with its index.
    pub fn offline_selected_playlist(&self) -> Option<(usize, &PlaylistDetail)> {
        self.offline_playlists_filtered()
            .get(self.offline_list_selected())
            .copied()
    }

    /// Media info for the focused row: a track (full metadata) or an album
    /// (id only, title/artist from the display columns). Used by the `c` / `C`
    /// clipboard shortcuts and the context-menu copy actions.
    pub fn focused_media(&self) -> Option<FocusedMedia> {
        // Overlays first: album detail, artist top tracks, playlist detail,
        // waiting list — reuse the same focused-row logic as likes.
        if let Some(ref overlay) = self.overlay {
            match overlay {
                Overlay::AlbumDetail { .. } => {
                    if let Some(detail) = self.album_detail.as_ref() {
                        if let Some(track) = detail.tracks.get(self.album_detail_selected) {
                            return Some(FocusedMedia {
                                title: track.title.clone(),
                                artist: track.artist.clone(),
                                url: deezer_core::export_import::track_url(&track.track_id),
                                track_id: Some(track.track_id.clone()),
                                artist_id: track.artist_id.clone(),
                            });
                        }
                    }
                }
                Overlay::ArtistDetail => {
                    if self.artist_detail_sub_tab == ArtistSubTab::TopTracks {
                        if let Some(detail) = self.artist_detail.as_ref() {
                            if let Some(track) = detail.top_tracks.get(self.artist_detail_selected)
                            {
                                return Some(FocusedMedia {
                                    title: track.title.clone(),
                                    artist: track.artist.clone(),
                                    url: deezer_core::export_import::track_url(&track.track_id),
                                    track_id: Some(track.track_id.clone()),
                                    artist_id: track.artist_id.clone(),
                                });
                            }
                        }
                    }
                }
                Overlay::PlaylistDetail { selected } => {
                    if let Some((_, track)) = self.playlist_detail_tracks_filtered().get(*selected)
                    {
                        return Some(FocusedMedia {
                            title: track.title.clone(),
                            artist: track.artist.clone(),
                            url: deezer_core::export_import::track_url(&track.track_id),
                            track_id: Some(track.track_id.clone()),
                            artist_id: track.artist_id.clone(),
                        });
                    }
                }
                Overlay::WaitingList { selected } => {
                    if let Some(track) = self.queue.get(*selected) {
                        return Some(FocusedMedia {
                            title: track.title.clone(),
                            artist: track.artist.clone(),
                            url: deezer_core::export_import::track_url(&track.track_id),
                            track_id: Some(track.track_id.clone()),
                            artist_id: track.artist_id.clone(),
                        });
                    }
                }
                _ => {}
            }
        }

        if self.screen != Screen::Main || self.overlay.is_some() || self.popup.is_some() {
            return None;
        }

        match self.active_tab {
            ActiveTab::Search => {
                let selected = self.search_selected;
                let item = self.search_display.get(selected)?;
                if let Some(track) = &item.track {
                    return Some(FocusedMedia {
                        title: track.title.clone(),
                        artist: track.artist.clone(),
                        url: deezer_core::export_import::track_url(&track.track_id),
                        track_id: Some(track.track_id.clone()),
                        artist_id: track.artist_id.clone(),
                    });
                }
                if item.kind() == ItemKind::Album && item.album_id.is_some() {
                    return Some(FocusedMedia {
                        title: item.col1.clone(),
                        artist: item.col2.clone(),
                        url: deezer_core::export_import::album_url(
                            item.album_id.as_deref().unwrap(),
                        ),
                        track_id: None,
                        artist_id: None,
                    });
                }
                if item.kind() == ItemKind::Artist && item.artist_id.is_some() {
                    return Some(FocusedMedia {
                        title: item.col1.clone(),
                        artist: String::new(),
                        url: deezer_core::export_import::artist_url(
                            item.artist_id.as_deref().unwrap(),
                        ),
                        track_id: None,
                        artist_id: item.artist_id.clone(),
                    });
                }
                None
            }
            ActiveTab::Favorites => {
                let selected = if self.favorites_filter_active() {
                    self.favorites_filter_selected
                } else {
                    self.favorites_selected
                };
                let items: Vec<_> = if self.favorites_filter_active() {
                    self.favorites_filtered.iter().map(|(_, i)| i).collect()
                } else {
                    self.favorites_display.iter().collect()
                };
                let Some(item) = items.get(selected) else {
                    return None;
                };
                if let Some(track) = &item.track {
                    return Some(FocusedMedia {
                        title: track.title.clone(),
                        artist: track.artist.clone(),
                        url: deezer_core::export_import::track_url(&track.track_id),
                        track_id: Some(track.track_id.clone()),
                        artist_id: track.artist_id.clone(),
                    });
                }
                if item.kind() == ItemKind::Album && item.album_id.is_some() {
                    return Some(FocusedMedia {
                        title: item.col1.clone(),
                        artist: item.col2.clone(),
                        url: deezer_core::export_import::album_url(
                            item.album_id.as_deref().unwrap(),
                        ),
                        track_id: None,
                        artist_id: None,
                    });
                }
                if item.kind() == ItemKind::Artist && item.artist_id.is_some() {
                    return Some(FocusedMedia {
                        title: item.col1.clone(),
                        artist: String::new(),
                        url: deezer_core::export_import::artist_url(
                            item.artist_id.as_deref().unwrap(),
                        ),
                        track_id: None,
                        artist_id: item.artist_id.clone(),
                    });
                }
                None
            }
            ActiveTab::Downloads => match self.offline_category {
                OfflineCategory::Tracks => {
                    let selected = if self.offline_filter_active() {
                        self.offline_filter_selected
                    } else {
                        self.offline_list_selected()
                    };
                    let filtered = self.offline_tracks_filtered();
                    let Some((_, ot)) = filtered.get(selected) else {
                        return None;
                    };
                    Some(FocusedMedia {
                        title: ot.track.title.clone(),
                        artist: ot.track.artist.clone(),
                        url: deezer_core::export_import::track_url(&ot.track.track_id),
                        track_id: Some(ot.track.track_id.clone()),
                        artist_id: ot.track.artist_id.clone(),
                    })
                }
                OfflineCategory::Albums => {
                    let selected = if self.offline_filter_active() {
                        self.offline_filter_selected
                    } else {
                        self.offline_list_selected()
                    };
                    let filtered = self.offline_albums_filtered();
                    let Some((_, album)) = filtered.get(selected) else {
                        return None;
                    };
                    Some(FocusedMedia {
                        title: album.title.clone(),
                        artist: album.artist.clone(),
                        url: deezer_core::export_import::album_url(&album.album_id),
                        track_id: None,
                        artist_id: None,
                    })
                }
                OfflineCategory::Playlists => None,
            },
            _ => None,
        }
    }

    /// Tracks of the album/playlist shown in the detail modal, matching its own
    /// filter, paired with their index inside that album/playlist.
    pub fn offline_detail_tracks(&self, playlist: bool, index: usize) -> Vec<(usize, &TrackData)> {
        let tracks: &[TrackData] = if playlist {
            match self.offline_playlists.get(index) {
                Some(p) => &p.tracks,
                None => return Vec::new(),
            }
        } else {
            match self.offline_albums.get(index) {
                Some(a) => &a.tracks,
                None => return Vec::new(),
            }
        };
        let query = self.offline_detail_filter_input.to_lowercase();
        tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                query.is_empty()
                    || fuzzy_match(&query, &t.title.to_lowercase())
                    || fuzzy_match(&query, &t.artist.to_lowercase())
            })
            .collect()
    }

    /// Tracks of the open playlist detail modal matching its `/` filter, in
    /// its sort order, each paired with its original index in the playlist.
    /// Empty filter returns all.
    pub fn playlist_detail_tracks_filtered(&self) -> Vec<(usize, &TrackData)> {
        let Some(detail) = self.playlist_detail.as_ref() else {
            return Vec::new();
        };
        let query = self.playlist_detail_filter_input.to_lowercase();
        self.playlist_detail_sort
            .order(&detail.tracks)
            .into_iter()
            .map(|i| (i, &detail.tracks[i]))
            .filter(|(_, t)| {
                query.is_empty()
                    || fuzzy_match(&query, &t.title.to_lowercase())
                    || fuzzy_match(&query, &t.artist.to_lowercase())
            })
            .collect()
    }

    /// Play the playlist detail's track `index`, queueing the whole playlist in
    /// the on-screen sort order (the `/` filter only narrows what is shown).
    pub(super) fn play_from_playlist(&self, index: usize) -> Command {
        let order = match (self.playlist_detail_sort, self.playlist_detail.as_ref()) {
            (PlaylistSort::Default, _) | (_, None) => Vec::new(),
            (sort, Some(detail)) => sort.order(&detail.tracks),
        };
        Command::PlayFromPlaylist { index, order }
    }

    /// Title shown by the offline detail modal.
    pub fn offline_detail_title(&self, playlist: bool, index: usize) -> String {
        if playlist {
            self.offline_playlists
                .get(index)
                .map(|p| format!(" {} — {} ", p.title, p.creator))
                .unwrap_or_default()
        } else {
            self.offline_albums
                .get(index)
                .map(|a| format!(" {} — {} ", a.title, a.artist))
                .unwrap_or_default()
        }
    }

    /// Keep the offline cursors inside their lists after a snapshot changed them.
    pub(super) fn clamp_offline_selection(&mut self) {
        let len = self.offline_list_len();
        self.offline_filter_selected = self.offline_filter_selected.min(len.saturating_sub(1));
        let detail = match self.overlay {
            Some(Overlay::OfflineDetail {
                playlist, index, ..
            }) => Some((playlist, index)),
            _ => None,
        };
        if let Some((playlist, index)) = detail {
            let count = if playlist {
                self.offline_playlists.get(index).map(|p| p.tracks.len())
            } else {
                self.offline_albums.get(index).map(|a| a.tracks.len())
            }
            .unwrap_or(0);
            if let Some(Overlay::OfflineDetail { selected, .. }) = self.overlay.as_mut() {
                *selected = (*selected).min(count.saturating_sub(1));
            }
        }
    }

    /// Progress ratio for the progress bar.
    pub fn progress_percent(&self) -> f64 {
        if self.duration_secs == 0 {
            0.0
        } else {
            self.position_secs as f64 / self.duration_secs as f64
        }
    }

    /// Format position as "m:ss / m:ss".
    pub fn format_position(&self) -> String {
        format!(
            "{}:{:02} / {}:{:02}",
            self.position_secs / 60,
            self.position_secs % 60,
            self.duration_secs / 60,
            self.duration_secs % 60,
        )
    }
}
