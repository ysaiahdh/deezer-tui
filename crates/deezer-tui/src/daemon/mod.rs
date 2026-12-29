mod auth;
mod downloads;
mod favorites;
mod handlers;
mod library;
mod playback;
mod playlists;
mod results;

use favorites::FavoritesFetch;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use tokio::io::BufReader;
use tracing::{debug, error, info, warn};

use deezer_core::api::models::{
    AlbumDetail, ArtistDetail, ArtistSubTab, AudioQuality, DeezerError, DisplayItem, ItemKind,
    PlaylistData, PlaylistDetail, TrackData,
};
use deezer_core::api::DeezerClient;
use deezer_core::export_import::ExportFormat;
use deezer_core::offline::OfflineIndex;
use deezer_core::player::engine::{AudioInput, PlayerEngine};
use deezer_core::player::eq::EqHandle;
use deezer_core::player::fx::{AudioFxSettings, FxHandle};
use deezer_core::player::lyrics::Lyrics;
use deezer_core::player::state::{PlaybackStatus, PlayerState, RepeatMode};
use deezer_core::player::stream::StreamReader;
use deezer_core::stats::StatsSummary;
use deezer_core::Config;
use deezer_core::SleepTimerMode;

use crate::favorites_cache::FavoritesCache;
use crate::i18n::t;
use crate::protocol::{
    pid_path, read_line, socket_path, ActiveTab, AudioSettings, Command, DaemonSnapshot,
    ExploreCategory, FavoritesCategory, GenreItem, IpcListener, MoodEntry, OfflineCategory,
    RadioItem, Screen, SearchCategory, ServerMessage, ServerWriteHalf,
};

use deezer_core::api::models::GenreDetail;

const TICK_RATE: Duration = Duration::from_millis(250);

/// Distance kept from the end of the downloaded part when seeking a track that
/// is still streaming: bytes map to time only roughly (FLAC is VBR).
const SEEK_SAFETY_MARGIN_SECS: u64 = 5;

/// Async results from background tasks.
enum AsyncResult {
    LyricsLoaded(String),
    LyricsUnavailable,
    LyricsError(String),
    LoginSuccess(String),
    LoginError(String),
    MasterKeyReady([u8; 16]),
    MasterKeyError(String),
    SearchResults(Vec<TrackData>),
    SearchError(String),
    SearchDisplayResults(Vec<DisplayItem>),
    /// Tracks for a favorites category. Carries the category the request was
    /// issued for so a late response cannot be attributed to another one, and
    /// how it was triggered (see [`FavoritesFetch`]).
    FavoritesLoaded {
        category: FavoritesCategory,
        tracks: Vec<TrackData>,
        mode: FavoritesFetch,
    },
    FavoritesError {
        category: FavoritesCategory,
        err: String,
        mode: FavoritesFetch,
    },
    /// Display items for a favorites category (see `FavoritesLoaded`).
    FavoritesDisplayLoaded {
        category: FavoritesCategory,
        items: Vec<DisplayItem>,
        mode: FavoritesFetch,
    },
    TrackReady {
        audio_data: AudioInput,
        track: TrackData,
        quality: AudioQuality,
        generation: u64,
    },
    /// Outcome of fetching the next track ahead of time (see `maybe_prefetch_next`).
    Prefetched {
        track_id: String,
        result: Result<(StreamReader, TrackData, AudioQuality), String>,
    },
    TrackFetchError {
        err: String,
        generation: u64,
    },
    FavoriteAdded(String),
    FavoriteRemoved(String),
    FavoriteError(String),
    FavoriteArtistAdded(String),
    FavoriteArtistRemoved(String),
    FavoriteArtistError(String),
    FavoriteAlbumAdded(String),
    FavoriteAlbumRemoved(String),
    FavoriteAlbumError(String),
    FavoriteIdsLoaded {
        /// Favorite tracks, straight from the API: they seed the tracks cache
        /// and the heart indicators at login. Not optional — a failed request
        /// sends no result at all, so an error can never clear the hearts.
        tracks: Vec<TrackData>,
        artist_ids: Vec<String>,
        album_ids: Vec<String>,
    },
    PlaylistsReady(Vec<PlaylistData>),
    PlaylistsError(String),
    AddedToPlaylist(String),
    AddToPlaylistError(String),
    AlreadyInPlaylist,
    RemovedFromPlaylist {
        playlist_id: String,
        track_id: String,
    },
    RemoveFromPlaylistError(String),
    PlaylistCreatedAndAdded {
        playlist_id: String,
    },
    PlaylistCreatedError(String),
    PlaylistRenamed {
        playlist_id: String,
        new_title: String,
    },
    PlaylistRenameError(String),
    PlaylistDeleted(String),
    PlaylistDeleteError(String),
    DislikeOk,
    DislikeError(String),
    MixReady(Vec<TrackData>),
    MixError(String),
    /// Mix for a track already playing: appended after it, without restarting
    /// playback.
    SeededMixReady {
        seed_id: String,
        tracks: Vec<TrackData>,
    },
    /// A seed track resolved from an artist (radio-from-artist).
    SeedTrackReady {
        seed_id: String,
    },
    /// Playlist import succeeded; tracks are in Deezer order.
    ImportedTracks(Vec<TrackData>),
    /// Playlist import failed.
    ImportError(String),
    /// A playlist detail fetched from the API is ready to be exported.
    ExportPlaylistReady {
        title: String,
        tracks: Vec<TrackData>,
        format: ExportFormat,
    },
    /// Fetching a playlist for export failed.
    ExportPlaylistError(String),
    /// Auto-sync of user playlists at launch (offline_auto_sync).
    AutoSyncPlaylists(Vec<String>),
    FlowReady(Vec<TrackData>),
    FlowError(String),
    AlbumDetailReady(AlbumDetail),
    AlbumDetailError(String),
    ArtistDetailReady(ArtistDetail),
    ArtistDetailError(String),
    PlaylistDetailReady {
        detail: PlaylistDetail,
        background: bool,
    },
    /// Podcast show episodes. Shares the playlist detail view slot but is never
    /// cached: show IDs and playlist IDs are unrelated ID spaces.
    ShowDetailReady(PlaylistDetail),
    ShowDetailError(String),
    PlaylistDetailError {
        err: String,
        background: bool,
    },
    RadiosReady(Vec<RadioItem>),
    RadiosError(String),
    RadioTracksReady(Vec<TrackData>),
    RadioTracksError(String),
    MoodsReady(Vec<MoodEntry>),
    MoodsError(String),
    MoodTracksReady {
        tracks: Vec<TrackData>,
        continuation: bool,
    },
    MoodTracksError {
        err: String,
        continuation: bool,
    },
    GenresReady(Vec<GenreItem>),
    GenresError(String),
    GenreDetailReady(GenreDetail),
    GenreDetailError(String),
    OfflineTrackSaved {
        track: TrackData,
        quality: AudioQuality,
    },
    OfflineTrackSaveError(String),
    OfflineAlbumSaved {
        album: AlbumDetail,
    },
    OfflineAlbumSaveError(String),
    OfflinePlaylistSaved {
        playlist: PlaylistDetail,
    },
    OfflinePlaylistSaveError(String),
    /// Progress of an ongoing offline playlist download, 0-100.
    OfflineDownloadProgress {
        percent: u8,
    },
    /// The API cache was dropped; reload `target` from Deezer.
    CacheInvalidated {
        target: crate::protocol::RefreshTarget,
    },
}

/// The next track, fetched while the current one finishes.
struct Prefetch {
    track_id: String,
    /// Quality asked for: a prefetch made before a quality change is not reused.
    quality: AudioQuality,
    /// Set once the fetch succeeded; stays `None` while in flight or after a
    /// failure (the track is then fetched normally when its turn comes).
    ready: Option<(StreamReader, TrackData, AudioQuality)>,
}

pub struct Daemon {
    config: Config,
    screen: Screen,
    active_tab: ActiveTab,
    status_msg: Option<String>,

    // Login state
    login_error: Option<String>,
    login_loading: bool,
    user_name: Option<String>,

    // Search state
    search_results: Vec<TrackData>,
    search_selected: usize,
    search_loading: bool,
    search_category: SearchCategory,
    search_display: Vec<DisplayItem>,
    last_search_query: String,

    // Favorites state
    favorites: Vec<TrackData>,
    favorites_selected: usize,
    favorites_loading: bool,
    favorites_category: FavoritesCategory,
    favorites_display: Vec<DisplayItem>,
    favorite_track_ids: Vec<String>,
    favorite_artist_ids: Vec<String>,
    favorite_album_ids: Vec<String>,
    favorites_cache: FavoritesCache,
    /// Category with a background (re)validation in flight. Keeps repeated tab
    /// switches from piling up identical requests while one is unanswered.
    favorites_revalidating: Option<FavoritesCategory>,

    // Explore tab
    explore_category: ExploreCategory,

    // Radios
    radios: Vec<RadioItem>,
    radios_selected: usize,
    radios_loading: bool,

    // Moods
    moods: Vec<MoodEntry>,
    moods_selected: usize,
    moods_loading: bool,

    // Genres / Categories
    genres: Vec<GenreItem>,
    genres_selected: usize,
    genres_loading: bool,

    // Offline
    offline_index: OfflineIndex,
    offline_category: OfflineCategory,
    offline_selected: usize,
    offline_loading: bool,

    // Playlists (for popup menu playlist picker)
    playlists: Vec<PlaylistData>,

    // Album detail
    album_detail: Option<AlbumDetail>,
    album_detail_selected: usize,
    album_detail_loading: bool,

    // Artist detail
    artist_detail: Option<ArtistDetail>,
    artist_detail_selected: usize,
    artist_detail_loading: bool,
    artist_detail_sub_tab: ArtistSubTab,

    // Playlist detail
    playlist_detail: Option<PlaylistDetail>,
    playlist_detail_selected: usize,
    playlist_detail_loading: bool,

    // Genre detail
    genre_detail: Option<GenreDetail>,
    genre_detail_loading: bool,

    // Navigation overlay stack (persisted across client reconnections)
    nav_overlay: Option<crate::protocol::NavOverlay>,
    nav_overlay_stack: Vec<crate::protocol::NavOverlay>,

    // Player
    player_state: Arc<Mutex<PlayerState>>,
    /// Live equalizer parameters, shared with every `PlayerEngine`.
    eq: EqHandle,
    /// Live playback effects (speed/balance/mono/normalization), shared with
    /// every `PlayerEngine`.
    fx: FxHandle,
    /// Cached list of available output device names for snapshots.
    output_devices: Vec<String>,
    client: Arc<tokio::sync::Mutex<DeezerClient>>,
    engine: Option<PlayerEngine>,
    master_key: Option<[u8; 16]>,

    /// Playback order of the current shuffle cycle: every queue index exactly
    /// once, in random order. Lets shuffle be a full pass over the queue rather
    /// than an endless random walk, which is what makes "repeat all" able to
    /// repeat *the shuffle* instead of the queue's natural order.
    shuffle_order: Vec<usize>,
    /// How far through `shuffle_order` the current cycle is.
    shuffle_pos: usize,

    // Network connectivity
    is_offline: bool,

    // Shared HTTP client for CDN downloads (connection reuse)
    cdn_http: deezer_core::CdnClient,

    // Async channel
    async_tx: tokio::sync::mpsc::UnboundedSender<AsyncResult>,
    async_rx: tokio::sync::mpsc::UnboundedReceiver<AsyncResult>,

    // Generation counter to discard stale track fetch results
    track_generation: u64,
    // Count consecutive failed track fetches to avoid infinite skip loop
    consecutive_skip_count: u32,
    /// Next track fetched ahead of time, used if it is the one played next.
    prefetch: Option<Prefetch>,

    // Flow mode — when true, auto-fetch more Flow tracks when queue ends
    flow_active: bool,

    // Sleep timer
    /// Countdown deadline (Countdown mode), if armed.
    sleep_timer_deadline: Option<Instant>,
    /// Whether the sleep-timer fade-out is already ramping for this track.
    sleep_fade_active: bool,
    // Currently playing mood — when set, auto-fetch more tracks for this mood
    // when the queue ends (mutually exclusive with `flow_active`).
    active_mood: Option<deezer_core::api::models::MoodItem>,

    // Lyrics & visualizer
    lyrics: Option<Lyrics>,
    lyrics_error: Option<String>,
    visualizer_enabled: bool,
    /// Latest FFT magnitude spectrum (32 bins) for the visualizer.
    fft_magnitudes: Vec<f32>,

    // Track ID for which we already sent log.listen during this play.
    // Reset on every new track start so each play is logged exactly once.
    listen_logged_for: Option<String>,

    // Mini Wrapped: track ID already recorded in the local stats log.
    stats_logged_for: Option<String>,

    // Mini Wrapped local listening statistics
    stats_log: deezer_core::stats::StatsLog,
    /// Cached summary sent in snapshots; recomputed when `stats_dirty`.
    stats_summary: std::cell::RefCell<Option<StatsSummary>>,
    /// Set to true after each recorded play so the next snapshot refreshes.
    stats_dirty: std::cell::Cell<bool>,

    // MPRIS D-Bus server (Linux desktops only). Lets media keys / now-playing
    // widgets control playback. `None` if D-Bus is unavailable.
    #[cfg(target_os = "linux")]
    mpris: Option<mpris_server::Server<crate::mpris::MprisHandler>>,
    #[cfg(target_os = "linux")]
    mpris_last: crate::mpris::MprisSnapshot,

    // System Media Transport Controls (Windows). Same role as MPRIS on Linux.
    // `None` if SMTC/WinRT is unavailable.
    #[cfg(target_os = "windows")]
    smtc: Option<crate::smtc::SmtcServer>,
}

impl Daemon {
    /// Fetch and cache lyrics for a track, sending the result through the async channel.
    fn fetch_lyrics_for(&self, track: &TrackData) {
        let track = track.clone();
        let tx = self.async_tx.clone();
        tokio::spawn(async move {
            match deezer_core::api::lyrics::fetch_lyrics(&track).await {
                Ok(Some(lyrics)) => {
                    let _ = tx.send(AsyncResult::LyricsLoaded(lyrics.lrc));
                }
                Ok(None) => {
                    let _ = tx.send(AsyncResult::LyricsUnavailable);
                }
                Err(e) => {
                    let _ = tx.send(AsyncResult::LyricsError(e.to_string()));
                }
            }
        });
    }

    pub fn new() -> Result<Self> {
        let config = Config::load();
        let initial_volume = config.volume;
        let initial_quality = config.quality;
        let eq = EqHandle::new(&config.equalizer);
        let fx_settings = AudioFxSettings {
            speed: config.playback_speed,
            balance: config.balance,
            mono: config.mono,
            normalize: config.normalize_audio,
        };
        let fx = FxHandle::new(&fx_settings);
        let output_devices = deezer_core::player::engine::output_devices();

        // Check network connectivity against Deezer itself (a public DNS
        // server may be blocked on networks where Deezer is reachable).
        let is_offline = !std::net::ToSocketAddrs::to_socket_addrs("www.deezer.com:443")
            .map(|mut addrs| {
                addrs.any(|addr| {
                    std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(2)).is_ok()
                })
            })
            .unwrap_or(false);

        let screen = if is_offline {
            Screen::Main
        } else if config.arl.is_some() {
            Screen::Main
        } else {
            Screen::Login
        };

        let client = DeezerClient::new().map_err(|e| anyhow::anyhow!("{e}"))?;
        let cdn_http =
            deezer_core::player::stream::new_cdn_client().map_err(|e| anyhow::anyhow!("{e}"))?;
        let (async_tx, async_rx) = tokio::sync::mpsc::unbounded_channel();

        // Arm the sleep-timer countdown from config (re-armed on every
        // daemon start; the CLI can also re-arm it while running).
        let sleep_timer_deadline = match config.sleep_timer {
            Some(SleepTimerMode::Countdown { seconds }) => {
                Some(Instant::now() + Duration::from_secs(seconds))
            }
            _ => None,
        };

        let mut favorites_cache = FavoritesCache::load();
        // A cache written by an older build is stored in API order (oldest
        // added first); re-apply the configured order so the first Favorites
        // screen after an upgrade already matches the web player.
        if let Some(tracks) = favorites_cache.tracks.as_mut() {
            deezer_core::sort::tracks_by_date(tracks, config.sort_order);
        }
        let cached_moods = favorites_cache.moods.clone().unwrap_or_default();
        let favorite_track_ids = favorites_cache
            .tracks
            .as_ref()
            .map(|tracks| tracks.iter().map(|t| t.track_id.clone()).collect())
            .unwrap_or_default();

        Ok(Self {
            config,
            screen,
            active_tab: if is_offline {
                ActiveTab::Downloads
            } else {
                ActiveTab::Search
            },
            status_msg: None,

            login_error: None,
            login_loading: false,
            user_name: None,

            search_results: Vec::new(),
            search_selected: 0,
            search_loading: false,
            search_category: SearchCategory::default(),
            search_display: Vec::new(),
            last_search_query: String::new(),

            favorites: Vec::new(),
            favorites_selected: 0,
            favorites_loading: false,
            favorites_category: FavoritesCategory::default(),
            favorites_display: Vec::new(),
            favorite_track_ids,
            favorite_artist_ids: Vec::new(),
            favorite_album_ids: Vec::new(),
            favorites_cache,
            favorites_revalidating: None,

            offline_index: OfflineIndex::load(),
            offline_category: OfflineCategory::default(),
            offline_selected: 0,
            offline_loading: false,

            explore_category: ExploreCategory::default(),
            radios: Vec::new(),
            radios_selected: 0,
            radios_loading: false,
            moods: cached_moods,
            moods_selected: 0,
            moods_loading: false,
            genres: Vec::new(),
            genres_selected: 0,
            genres_loading: false,

            playlists: Vec::new(),

            album_detail: None,
            album_detail_selected: 0,
            album_detail_loading: false,

            artist_detail: None,
            artist_detail_selected: 0,
            artist_detail_loading: false,
            artist_detail_sub_tab: ArtistSubTab::default(),

            playlist_detail: None,
            playlist_detail_selected: 0,
            playlist_detail_loading: false,

            genre_detail: None,
            genre_detail_loading: false,

            nav_overlay: None,
            nav_overlay_stack: Vec::new(),

            eq,
            fx,
            output_devices,
            player_state: Arc::new(Mutex::new(PlayerState {
                volume: initial_volume,
                quality: initial_quality,
                ..PlayerState::default()
            })),

            client: Arc::new(tokio::sync::Mutex::new(client)),
            cdn_http,
            engine: None,
            master_key: None,
            shuffle_order: Vec::new(),
            shuffle_pos: 0,

            is_offline,

            async_tx,
            async_rx,

            track_generation: 0,
            consecutive_skip_count: 0,
            lyrics: None,
            lyrics_error: None,
            visualizer_enabled: false,
            fft_magnitudes: Vec::new(),
            stats_logged_for: None,

            stats_log: deezer_core::stats::StatsLog::new(),
            stats_summary: std::cell::RefCell::new(None),
            stats_dirty: std::cell::Cell::new(true),
            prefetch: None,
            flow_active: false,
            sleep_timer_deadline,
            sleep_fade_active: false,
            active_mood: None,
            listen_logged_for: None,

            #[cfg(target_os = "linux")]
            mpris: None,
            #[cfg(target_os = "linux")]
            mpris_last: crate::mpris::MprisSnapshot::default(),

            #[cfg(target_os = "windows")]
            smtc: None,
        })
    }

    /// Run the daemon: listen for client connections and process commands.
    pub async fn run(&mut self) -> Result<()> {
        // Silent update check: once per day, compare the running version with
        // the latest GitHub release and surface a toast when newer.
        if !self.config.skip_update_check {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            if (now as i64) - self.config.last_update_check >= 24 * 60 * 60 {
                // Surface a toast only when a newer release exists.
                let remote = crate::release_notes::latest_remote_version().await;
                if let Some(version) = remote {
                    if crate::release_notes::is_newer_version(env!("CARGO_PKG_VERSION"), &version) {
                        self.status_msg = Some(format!("{} {}", t().update_available, version));
                    }
                }
                let _ = Config::update(|c| c.last_update_check = now as i64);
            }
        }

        // Offline advanced: auto-sync of user playlists at launch.
        if self.config.offline_auto_sync && !self.is_offline && self.config.arl.is_some() {
            let client = Arc::clone(&self.client);
            let tx = self.async_tx.clone();
            tokio::spawn(async move {
                let client = client.lock().await;
                match client.get_playlists().await {
                    Ok(items) => {
                        let ids: Vec<String> =
                            items.iter().filter_map(|i| i.playlist_id.clone()).collect();
                        let _ = tx.send(AsyncResult::AutoSyncPlaylists(ids));
                    }
                    Err(e) => {
                        debug!(err = %e, "auto-sync of playlists failed");
                    }
                }
            });
        }

        let sock_path = socket_path();

        // Unix: replaces a stale socket file. Windows: claims the named pipe,
        // which also fails if another daemon already owns it.
        let mut listener = IpcListener::bind().await?;
        info!(?sock_path, "Daemon listening");

        // Write PID file so the client can kill us during updates
        let pid_file = pid_path();
        let _ = std::fs::write(&pid_file, std::process::id().to_string());

        if self.is_offline {
            // In offline mode, create the audio engine immediately (no master key needed for local playback)
            match PlayerEngine::new(
                [0u8; 16],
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
                    warn!("Failed to init audio engine in offline mode: {e}");
                }
            }
        } else if let Some(arl) = self.config.arl.clone() {
            self.status_msg = Some(t().login_connecting.into());
            self.start_login(arl);
        }

        // Main daemon loop — supports multiple concurrent clients.
        // Each client has a spawned reader task that pushes commands into a channel.
        // Writers are kept in a shared map; snapshots are broadcast to all clients.
        type ClientWriters =
            Arc<tokio::sync::Mutex<HashMap<u64, Arc<tokio::sync::Mutex<ServerWriteHalf>>>>>;
        let clients: ClientWriters = Arc::new(tokio::sync::Mutex::new(HashMap::new()));
        let mut next_client_id: u64 = 0;
        let (client_cmd_tx, mut client_cmd_rx) =
            tokio::sync::mpsc::unbounded_channel::<(u64, Option<Command>)>();

        // Register the OS media controls: MPRIS D-Bus on Linux, SMTC on
        // Windows. Commands from media keys / now-playing widgets arrive on
        // `mpris_cmd_rx` and are fed through the normal command path below.
        // On other platforms the sender is dropped immediately so the
        // receiver branch stays dormant.
        let (mpris_cmd_tx, mut mpris_cmd_rx) = tokio::sync::mpsc::unbounded_channel::<Command>();
        #[cfg(target_os = "linux")]
        {
            let handler =
                crate::mpris::MprisHandler::new(mpris_cmd_tx, Arc::clone(&self.player_state));
            match mpris_server::Server::new(crate::mpris::BUS_SUFFIX, handler).await {
                Ok(server) => {
                    info!("MPRIS server registered");
                    self.mpris = Some(server);
                }
                Err(e) => {
                    warn!("MPRIS unavailable (no D-Bus session?): {e}");
                }
            }
        }
        #[cfg(target_os = "windows")]
        {
            match crate::smtc::SmtcServer::new(mpris_cmd_tx) {
                Ok(server) => {
                    info!("System Media Transport Controls registered");
                    self.smtc = Some(server);
                }
                Err(e) => {
                    warn!("SMTC unavailable: {e}");
                }
            }
        }
        #[cfg(not(any(target_os = "linux", target_os = "windows")))]
        drop(mpris_cmd_tx);

        loop {
            // Build tick interval
            let tick = tokio::time::sleep(TICK_RATE);

            tokio::select! {
                // Accept new client connection
                accept_result = listener.accept() => {
                    match accept_result {
                        Ok(stream) => {
                            let id = next_client_id;
                            next_client_id += 1;
                            info!(client_id = id, "Client connected");

                            let (read_half, write_half) = tokio::io::split(stream);
                            let writer = Arc::new(tokio::sync::Mutex::new(write_half));

                            // Register the client BEFORE any I/O so one-shot commands
                            // (which disconnect immediately after writing) are always read.
                            clients.lock().await.insert(id, writer.clone());

                            // Spawn reader task for this client
                            let cmd_tx = client_cmd_tx.clone();
                            tokio::spawn(async move {
                                let mut reader = BufReader::new(read_half);
                                loop {
                                    match read_line::<Command, _>(&mut reader).await {
                                        Ok(Some(cmd)) => {
                                            if cmd_tx.send((id, Some(cmd))).is_err() {
                                                break;
                                            }
                                        }
                                        Ok(None) | Err(_) => {
                                            let _ = cmd_tx.send((id, None));
                                            break;
                                        }
                                    }
                                }
                            });

                            // Best-effort initial snapshot. One-shot clients (`-n`/`-b`/`-p`)
                            // may have already disconnected — that's fine, the reader task
                            // will still deliver their command from the kernel buffer.
                            let snap = self.snapshot();
                            let msg = ServerMessage::Snapshot(snap);
                            let mut w = writer.lock().await;
                            if let Err(e) = send_line_writer(&mut *w, &msg).await {
                                debug!(client_id = id, "Initial snapshot failed (likely one-shot client): {e}");
                            }
                        }
                        Err(e) => {
                            error!("Accept error: {e}");
                            // Don't spin (and flood the log) if accept keeps
                            // failing, e.g. while the pipe is being recreated.
                            tokio::time::sleep(Duration::from_millis(100)).await;
                        }
                    }
                }

                // Command received from any connected client (or disconnect notification)
                Some((id, maybe_cmd)) = client_cmd_rx.recv() => {
                    match maybe_cmd {
                        Some(command) => {
                            debug!(client_id = id, ?command, "Received command");
                            let should_shutdown = matches!(command, Command::Shutdown);
                            self.handle_command(command);

                            // Broadcast snapshot to all clients
                            let snap = self.snapshot();
                            broadcast_snapshot(&clients, snap).await;
                            self.mpris_refresh().await;

                            if should_shutdown {
                                info!("Shutdown requested, exiting daemon");
                                break;
                            }
                        }
                        None => {
                            info!(client_id = id, "Client disconnected");
                            clients.lock().await.remove(&id);
                        }
                    }
                }

                // Command received from the OS media controls (MPRIS on Linux,
                // SMTC on Windows): media keys, now-playing widgets, etc.
                Some(command) = mpris_cmd_rx.recv() => {
                    debug!(?command, "Received media control command");
                    let should_shutdown = matches!(command, Command::Shutdown);
                    self.handle_command(command);

                    let snap = self.snapshot();
                    broadcast_snapshot(&clients, snap).await;
                    self.mpris_refresh().await;

                    if should_shutdown {
                        info!("Shutdown requested via media controls, exiting daemon");
                        break;
                    }
                }

                // Tick: update position, auto-advance, process async results
                _ = tick => {
                    self.process_async_results();
                    self.revalidate_stale_favorites();
                    self.on_tick();

                    // Broadcast periodic snapshot to all clients
                    let snap = self.snapshot();
                    broadcast_snapshot(&clients, snap).await;
                    self.mpris_refresh().await;
                }
            }
        }

        // Cleanup
        let _ = std::fs::remove_file(&sock_path);
        let _ = std::fs::remove_file(&pid_file);
        info!("Daemon stopped");
        Ok(())
    }
}

/// Send a line-delimited JSON message over a write half.
async fn send_line_writer<T: serde::Serialize>(
    writer: &mut ServerWriteHalf,
    msg: &T,
) -> std::io::Result<()> {
    use tokio::io::AsyncWriteExt;
    let mut json = serde_json::to_string(msg)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    json.push('\n');
    writer.write_all(json.as_bytes()).await?;
    writer.flush().await
}

/// Broadcast a snapshot to every connected client. Serializes once, writes to all.
/// Dead clients (write errors) are removed from the map.
async fn broadcast_snapshot(
    clients: &Arc<tokio::sync::Mutex<HashMap<u64, Arc<tokio::sync::Mutex<ServerWriteHalf>>>>>,
    snap: DaemonSnapshot,
) {
    let msg = ServerMessage::Snapshot(snap);
    let mut json = match serde_json::to_string(&msg) {
        Ok(s) => s,
        Err(_) => return,
    };
    json.push('\n');
    let bytes = json.into_bytes();

    // Collect writers outside the map lock to avoid holding it during I/O.
    let writers: Vec<(u64, Arc<tokio::sync::Mutex<ServerWriteHalf>>)> = {
        let g = clients.lock().await;
        g.iter().map(|(k, v)| (*k, v.clone())).collect()
    };

    let mut dead = Vec::new();
    for (id, w) in writers {
        use tokio::io::AsyncWriteExt;
        let mut guard = w.lock().await;
        if guard.write_all(&bytes).await.is_err() || guard.flush().await.is_err() {
            dead.push(id);
        }
    }

    if !dead.is_empty() {
        let mut g = clients.lock().await;
        for id in dead {
            g.remove(&id);
        }
    }
}

/// A shuffle cycle over `len` tracks: every index exactly once, in random
/// order, with `start` moved to the front so the track playing right now isn't
/// immediately replayed.
///
/// Fisher-Yates over an xorshift64* stream. The project has no `rand`
/// dependency and this picks a play order, not anything needing a real CSPRNG.
fn shuffled_indices(len: usize, start: usize, seed: u64) -> Vec<usize> {
    let mut order: Vec<usize> = (0..len).collect();
    let mut seed = seed | 1;
    for i in (1..order.len()).rev() {
        seed ^= seed >> 12;
        seed ^= seed << 25;
        seed ^= seed >> 27;
        let j = (seed.wrapping_mul(0x2545_f491_4f6c_dd1d) as usize) % (i + 1);
        order.swap(i, j);
    }
    if let Some(pos) = order.iter().position(|&i| i == start) {
        order.swap(0, pos);
    }
    order
}

/// Queue positions to try after the current one, in playback order, as
/// `(shuffle_pos, queue_index)` pairs.
///
/// Shuffle walks the remainder of the current cycle; sequential playback walks
/// to the end of the queue and wraps once when repeat-all is on. The list is
/// always shorter than the queue, so scanning it always terminates.
fn forward_candidates(
    queue_len: usize,
    queue_index: usize,
    shuffle_order: &[usize],
    shuffle_pos: usize,
    shuffle: bool,
    repeat_queue: bool,
) -> Vec<(usize, usize)> {
    if queue_len == 0 {
        return Vec::new();
    }
    if shuffle {
        return shuffle_order
            .iter()
            .enumerate()
            .skip(shuffle_pos + 1)
            .map(|(pos, &idx)| (pos, idx))
            .collect();
    }
    let mut out = Vec::new();
    let mut idx = queue_index;
    for _ in 0..queue_len - 1 {
        let next = idx + 1;
        idx = if next >= queue_len {
            if repeat_queue {
                0
            } else {
                break;
            }
        } else {
            next
        };
        out.push((shuffle_pos, idx));
    }
    out
}

/// Queue for a track started from the playlist detail, and the started
/// track's position in it.
///
/// `order` is the sorted display order sent by the client. It is honoured only
/// when it is a permutation of the playlist: a stale order (playlist reloaded
/// in between) falls back to the playlist's own order rather than dropping or
/// duplicating tracks.
fn playlist_queue(tracks: &[TrackData], index: usize, order: &[usize]) -> (Vec<TrackData>, usize) {
    let mut seen = vec![false; tracks.len()];
    let is_permutation = order.len() == tracks.len()
        && order
            .iter()
            .all(|&i| i < tracks.len() && !std::mem::replace(&mut seen[i], true));
    match order.iter().position(|&i| i == index) {
        Some(pos) if is_permutation => (order.iter().map(|&i| tracks[i].clone()).collect(), pos),
        _ => (tracks.to_vec(), index),
    }
}

#[cfg(test)]
mod tests {
    use super::{forward_candidates, playlist_queue, shuffled_indices};
    use deezer_core::api::models::TrackData;

    fn track(id: &str) -> TrackData {
        serde_json::from_value(serde_json::json!({
            "SNG_ID": id,
            "SNG_TITLE": id,
            "ART_NAME": "artist",
        }))
        .unwrap()
    }

    fn ids(queue: &[TrackData]) -> Vec<&str> {
        queue.iter().map(|t| t.track_id.as_str()).collect()
    }

    #[test]
    fn playlist_queue_follows_the_sorted_order() {
        let tracks = vec![track("a"), track("b"), track("c")];
        let (queue, pos) = playlist_queue(&tracks, 0, &[2, 0, 1]);
        assert_eq!(ids(&queue), vec!["c", "a", "b"]);
        assert_eq!(pos, 1);
    }

    #[test]
    fn playlist_queue_keeps_the_playlist_order_without_sort() {
        let tracks = vec![track("a"), track("b"), track("c")];
        let (queue, pos) = playlist_queue(&tracks, 1, &[]);
        assert_eq!(ids(&queue), vec!["a", "b", "c"]);
        assert_eq!(pos, 1);
    }

    #[test]
    fn playlist_queue_ignores_a_stale_order() {
        let tracks = vec![track("a"), track("b"), track("c")];
        // Wrong length, out of range, duplicate.
        for order in [&[1, 0][..], &[0, 1, 5], &[0, 0, 1]] {
            let (queue, pos) = playlist_queue(&tracks, 2, order);
            assert_eq!(ids(&queue), vec!["a", "b", "c"]);
            assert_eq!(pos, 2);
        }
    }

    #[test]
    fn forward_candidates_stop_at_the_end_without_repeat() {
        let got = forward_candidates(5, 2, &[], 0, false, false);
        assert_eq!(got, vec![(0, 3), (0, 4)]);
    }

    #[test]
    fn forward_candidates_wrap_once_with_repeat_all() {
        let got: Vec<usize> = forward_candidates(5, 3, &[], 0, false, true)
            .into_iter()
            .map(|(_, idx)| idx)
            .collect();
        // Every other position exactly once, never back to the starting one.
        assert_eq!(got, vec![4, 0, 1, 2]);
    }

    #[test]
    fn forward_candidates_never_outlive_the_queue() {
        for len in [0usize, 1, 2, 7, 64] {
            for start in 0..len.max(1) {
                for repeat in [false, true] {
                    let got = forward_candidates(len, start, &[], 0, false, repeat);
                    assert!(got.len() < len.max(1), "len={len} start={start}");
                    assert!(got.iter().all(|&(_, idx)| idx < len || len == 0));
                }
            }
        }
    }

    #[test]
    fn forward_candidates_follow_the_shuffle_cycle() {
        let order = vec![4, 1, 3, 0, 2];
        let got = forward_candidates(5, 4, &order, 1, true, false);
        assert_eq!(got, vec![(2, 3), (3, 0), (4, 2)]);
    }

    /// The whole point of a cycle: "repeat all" can only repeat *the shuffle*
    /// if the shuffle is a full pass that plays each track exactly once.
    #[test]
    fn a_shuffle_cycle_covers_every_track_exactly_once() {
        for len in [1usize, 2, 5, 50, 500] {
            for start in [0, len / 2, len.saturating_sub(1)] {
                let order = shuffled_indices(len, start, 0x9E37_79B9_7F4A_7C15);
                assert_eq!(order.len(), len, "len={len} start={start}");
                let mut seen = order.clone();
                seen.sort_unstable();
                assert_eq!(
                    seen,
                    (0..len).collect::<Vec<_>>(),
                    "every index exactly once (len={len} start={start})"
                );
            }
        }
    }

    #[test]
    fn the_playing_track_leads_the_cycle() {
        for start in 0..20usize {
            let order = shuffled_indices(20, start, 0xDEAD_BEEF_CAFE_1234);
            assert_eq!(order[0], start, "cycle must open on the current track");
        }
    }

    #[test]
    fn the_order_is_actually_shuffled() {
        // Not a randomness test — just a guard against returning 0..len as-is.
        let order = shuffled_indices(100, 0, 0x1234_5678_9ABC_DEF0);
        assert_ne!(order, (0..100).collect::<Vec<_>>());
    }

    #[test]
    fn an_empty_queue_yields_an_empty_cycle() {
        assert!(shuffled_indices(0, 0, 42).is_empty());
    }
}
