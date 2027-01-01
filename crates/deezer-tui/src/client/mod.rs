mod actions;
mod handlers;
mod input;
mod state;
mod ui_types;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io;
use std::time::{Duration, Instant};

use anyhow::Result;
use crossterm::cursor::Show;
use crossterm::event::{
    self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent,
    MouseEventKind,
};
use crossterm::event::{DisableMouseCapture, EnableMouseCapture};
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen, SetTitle,
};
use crossterm::ExecutableCommand;
use ratatui::prelude::*;
use ratatui::widgets::TableState;
use ratatui::Terminal;
use ratatui_image::picker::Picker;
use ratatui_image::protocol::StatefulProtocol;
use tokio::io::BufReader;
use tokio::sync::mpsc;
use tracing::debug;

use deezer_core::api::models::{
    AlbumDetail, ArtistDetail, ArtistSubTab, AudioQuality, DisplayItem, ItemKind, PlaylistData,
    PlaylistDetail, TrackData,
};
use deezer_core::config::Config;
use deezer_core::player::eq::{CustomEqCurve, EqPreset, EqSettings, EQ_BAND_COUNT};
use deezer_core::player::state::{PlaybackStatus, RepeatMode};
use deezer_core::SortOrder;

use crate::adaptive_color::AdaptivePalette;
use crate::i18n::{self, t, Locale};
use crate::release_notes::{self, NoteLine};
use deezer_core::offline::OfflineTrack;

use crate::protocol::{
    connect, connect_sync, pid_path, read_line, ActiveTab, AudioSettings, ClientWriteHalf, Command,
    DaemonSnapshot, ExploreCategory, FavoritesCategory, GenreDetailSubTab, GenreItem, MoodEntry,
    NavOverlay, OfflineCategory, RadioItem, Screen, SearchCategory, ServerMessage,
};
use crate::terminal_text::sanitize;
use crate::theme::{Theme, ThemeId};
use crate::ui;
use deezer_core::api::models::GenreDetail;

pub(crate) use state::fuzzy_match;
#[allow(unused_imports)]
pub use state::STATUS_MSG_TTL;
pub use state::{Toast, ViewState};
use ui_types::contains;
#[allow(unused_imports)]
pub use ui_types::PopupMenuItem;
pub use ui_types::{
    ClickAreas, ClickTarget, CommandPalette, InputMode, LoginMode, Overlay, PaletteAction,
    PlaylistSort, PopupAction, PopupMenu, PopupTarget, RowsArea, RowsKind, SubMenu,
};

const TICK_RATE: Duration = Duration::from_millis(50);

/// Two left clicks on the same row within this delay count as a double click.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

/// Upper bound on the steps taken to walk a modal's cursor to a clicked option.
const MAX_MODAL_OPTIONS: usize = 64;

/// Result of handling a key press.
enum KeyAction {
    /// Do nothing special.
    Continue,
    /// Send a command to the daemon.
    SendCommand(Command),
    /// Send multiple commands to the daemon.
    #[allow(dead_code)]
    MultiCommand(Vec<Command>),
    /// Quit: send shutdown to daemon and exit.
    Quit,
    /// Detach: exit client but keep daemon running (Ctrl+Z / Ctrl+C).
    Detach,
    /// Open browser for Deezer web login.
    WebLogin,
    /// Download and install an update, then restart.
    PerformUpdate {
        version: String,
        download_url: String,
    },
}

pub struct Client {
    view: ViewState,
    /// Parsed messages from the daemon, produced by a dedicated reader task.
    /// `read_line` is not cancellation-safe, so it must never be raced against
    /// a timeout on a shared reader — that silently truncates/desyncs the
    /// stream. Reading to completion in its own task and forwarding results
    /// over this channel avoids that entirely.
    server_rx: mpsc::UnboundedReceiver<io::Result<ServerMessage>>,
    writer: ClientWriteHalf,
    picker: Picker,
    image_tx: mpsc::UnboundedSender<(String, image::DynamicImage)>,
    image_rx: mpsc::UnboundedReceiver<(String, image::DynamicImage)>,
    /// Adaptive-palette channel: background tasks send `(cover_url, palette)`
    /// once the cover of the current track has been decoded and analyzed.
    palette_tx: mpsc::UnboundedSender<(String, AdaptivePalette)>,
    palette_rx: mpsc::UnboundedReceiver<(String, AdaptivePalette)>,
    /// Cache of downloaded images by URL, cleared when leaving overlay pages.
    image_cache: HashMap<String, image::DynamicImage>,
    /// Cell and time of the last left click, for double-click detection.
    last_click: Option<(u16, u16, Instant)>,
    /// Last string written to the terminal title, to avoid rewriting it on
    /// every snapshot (the daemon ticks 4x per second).
    last_terminal_title: String,
}

/// Put the tty back in raw mode if something took it out behind our back.
///
/// The terminal-graphics probe (`Picker::from_query_stdio`) reads the reply on
/// a helper thread; when the terminal answers after its timeout, that thread
/// stays blocked on stdin and, on the first key or mouse event, restores the
/// termios it saved *before* raw mode. Echo and line mode come back and every
/// mouse report gets printed as `^[[<35;…M`. Cheap to check every tick.
#[cfg(unix)]
fn ensure_raw_mode() {
    use std::os::unix::io::AsRawFd;
    let fd = io::stdin().as_raw_fd();
    // SAFETY: plain termios calls on our own stdin with a zeroed struct.
    unsafe {
        let mut t: libc::termios = std::mem::zeroed();
        if libc::tcgetattr(fd, &mut t) == 0 && t.c_lflag & (libc::ECHO | libc::ICANON) != 0 {
            libc::cfmakeraw(&mut t);
            libc::tcsetattr(fd, libc::TCSANOW, &t);
        }
    }
}

#[cfg(not(unix))]
fn ensure_raw_mode() {}

/// Helper to restore standard terminal mode safely.
pub fn restore_terminal() {
    let mut stdout = io::stdout();
    let _ = stdout.execute(DisableMouseCapture);
    let _ = disable_raw_mode();
    let _ = stdout.execute(LeaveAlternateScreen);
    let _ = stdout.execute(Show);
    let _ = stdout.execute(SetTitle(""));
}

impl Client {
    pub async fn connect() -> Result<Self> {
        let stream = connect().await?;
        let (read_half, write_half) = tokio::io::split(stream);

        // Detect terminal graphics protocol (must happen before alternate screen)
        let picker = Picker::from_query_stdio().unwrap_or_else(|_| Picker::halfblocks());

        let (image_tx, image_rx) = mpsc::unbounded_channel();
        let (palette_tx, palette_rx) = mpsc::unbounded_channel();

        let (server_tx, server_rx) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            let mut reader = BufReader::new(read_half);
            loop {
                match read_line::<ServerMessage, _>(&mut reader).await {
                    Ok(Some(msg)) => {
                        if server_tx.send(Ok(msg)).is_err() {
                            break;
                        }
                    }
                    Ok(None) => break, // EOF — daemon disconnected
                    Err(e) => {
                        let _ = server_tx.send(Err(e));
                        break;
                    }
                }
            }
        });

        Ok(Self {
            view: ViewState::from_snapshot(&DaemonSnapshot::default()),
            server_rx,
            writer: write_half,
            picker,
            image_tx,
            image_rx,
            palette_tx,
            palette_rx,
            image_cache: HashMap::new(),
            last_click: None,
            last_terminal_title: String::new(),
        })
    }

    async fn send_cmd(&mut self, cmd: &Command) -> std::io::Result<()> {
        use tokio::io::AsyncWriteExt;
        let mut json = serde_json::to_string(cmd)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        json.push('\n');
        self.writer.write_all(json.as_bytes()).await?;
        self.writer.flush().await
    }

    pub async fn run(&mut self, show_updated: bool) -> Result<()> {
        // Setup panic hook to ensure terminal is restored cleanly if a crash occurs
        let default_panic = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            restore_terminal();
            default_panic(info);
        }));

        // Load saved theme and opacity from config
        let config = Config::load();
        if let Some(ref theme_str) = config.theme {
            if let Some(id) = ThemeId::from_str(theme_str) {
                Theme::set(id);
            }
        }
        Theme::set_transparency(config.bg_transparency);

        // Setup terminal
        enable_raw_mode()?;
        io::stdout().execute(EnterAlternateScreen)?;
        io::stdout().execute(EnableMouseCapture)?;
        let backend = CrosstermBackend::new(io::stdout());
        let mut terminal = Terminal::new(backend)?;
        terminal.clear()?;
        self.update_terminal_title();

        // Spawn update check in background (non-blocking)
        let (update_tx, mut update_rx) = mpsc::unbounded_channel::<(String, String)>();
        if !config.skip_update_check {
            let tx = update_tx.clone();
            tokio::spawn(async move {
                if let Some(result) = check_for_update().await {
                    let _ = tx.send(result);
                }
            });
        }
        drop(update_tx); // Drop our copy so the channel closes when the task finishes

        // Wait for initial snapshot from daemon before drawing anything.
        // This avoids a brief flash of the Login screen when the user is already logged in.
        match tokio::time::timeout(Duration::from_secs(3), self.server_rx.recv()).await {
            Ok(Some(Ok(ServerMessage::Snapshot(snap)))) => {
                self.view.update_from_snapshot(snap);
                self.update_terminal_title();
            }
            _ => {
                // Timeout, disconnect, or error — proceed with default state
            }
        }

        // Reset login mode when starting on login screen
        if self.view.screen == Screen::Login {
            self.view.login_mode = LoginMode::Button;
        }

        // First launch of a new version (self-update with --updated, or any
        // other install): open the info modal on what changed since the last
        // version seen. Logged-out launches just record the version.
        let last_seen = release_notes::last_seen_version();
        let upgraded = last_seen.as_deref() != Some(env!("CARGO_PKG_VERSION"));
        if (show_updated || upgraded) && self.view.screen == Screen::Main {
            self.view.release_notes = release_notes::notes_since(last_seen.as_deref());
            self.view.overlay = Some(Overlay::Info { scroll: 0 });
        }
        if upgraded {
            release_notes::mark_seen();
        }

        // Main client loop
        let mut running = true;
        let mut send_shutdown = false;
        let mut update_check_done = config.skip_update_check;
        let mut prev_over_image = false;
        let mut needs_redraw = true;
        let mut prev_status_visible = false;
        let mut pulse_frame: Option<u128> = None;

        while running {
            ensure_raw_mode();

            // Clear expired toast
            if self.view.toast.as_ref().is_some_and(|t| t.is_expired()) {
                self.view.toast = None;
                needs_redraw = true;
            }

            // The status notification auto-hides after its TTL.
            let status_visible = self.view.visible_status_msg().is_some();
            if status_visible != prev_status_visible {
                prev_status_visible = status_visible;
                needs_redraw = true;
            }

            // Keep the playing-row pulse animated only while it is on screen.
            if pulse_frame.is_some_and(|prev| prev != ui::common::pulse_step()) {
                needs_redraw = true;
            }

            if needs_redraw {
                // On image-capable terminals (sixel/kitty), a modal drawn over the
                // cover image can leave remnants when it closes — the buffer diff
                // skips re-emitting the image. Force a full redraw on the frame right
                // after such a layer closes.
                // On detail pages `overlay` is the detail itself, so only count
                // layers drawn ON TOP of it: a popup, or a modal overlay that
                // replaces the detail (which then sits in `overlay_stack`).
                let over_image = self.view.cover_image.is_some()
                    && (self.view.popup.is_some()
                        || !matches!(
                            self.view.overlay,
                            Some(Overlay::AlbumDetail { .. }) | Some(Overlay::ArtistDetail)
                        ));
                if prev_over_image && !over_image {
                    terminal.clear()?;
                }
                prev_over_image = over_image;

                let mut pulse_active = false;
                terminal.draw(|frame| {
                    pulse_active = ui::draw(frame, &mut self.view);
                })?;
                pulse_frame = pulse_active.then(ui::common::pulse_step);
                needs_redraw = false;
            }

            // Poll for input events (non-blocking with short timeout)
            if event::poll(TICK_RATE)? {
                // Any input or terminal resize can change what is on screen.
                needs_redraw = true;
                let action = match event::read()? {
                    Event::Key(key) if key.kind == KeyEventKind::Press => self.handle_key(key),
                    Event::Mouse(mouse) => self.handle_mouse(mouse),
                    _ => KeyAction::Continue,
                };

                match action {
                    KeyAction::Continue => {}
                    KeyAction::Quit => {
                        send_shutdown = true;
                        running = false;
                    }
                    KeyAction::Detach => {
                        running = false;
                    }
                    KeyAction::SendCommand(cmd) => {
                        if let Err(e) = self.send_cmd(&cmd).await {
                            debug!("Send command error: {e}");
                            self.view
                                .set_status_msg(Some(t().daemon_disconnected.into()));
                            running = false;
                        }
                    }
                    KeyAction::MultiCommand(cmds) => {
                        for cmd in &cmds {
                            if let Err(e) = self.send_cmd(cmd).await {
                                debug!("Send command error: {e}");
                                self.view
                                    .set_status_msg(Some(t().daemon_disconnected.into()));
                                running = false;
                                break;
                            }
                        }
                    }
                    KeyAction::WebLogin => {
                        // Suspend TUI
                        restore_terminal();
                        drop(terminal);

                        // Run browser login (blocking)
                        let result = crate::web_login::login_via_browser();

                        // Resume TUI
                        enable_raw_mode()?;
                        io::stdout().execute(EnterAlternateScreen)?;
                        io::stdout().execute(EnableMouseCapture)?;
                        terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
                        terminal.clear()?;
                        self.update_terminal_title();

                        if let Ok(Some(arl)) = result {
                            self.view.login_loading = true;
                            self.send_cmd(&Command::Login { arl }).await?;
                        }
                    }
                    KeyAction::PerformUpdate {
                        version,
                        download_url,
                    } => {
                        // Show "Downloading..." overlay and redraw
                        self.view.overlay = Some(Overlay::Updating {
                            version: version.clone(),
                            progress_msg: t().update_downloading.into(),
                        });
                        terminal.draw(|frame| {
                            ui::draw(frame, &mut self.view);
                        })?;

                        // Suspend TUI so sudo can prompt for password if needed
                        restore_terminal();
                        drop(terminal);

                        let update_result = perform_update(&download_url).await;

                        // Always re-create terminal (borrow checker requires it)
                        enable_raw_mode()?;
                        io::stdout().execute(EnterAlternateScreen)?;
                        io::stdout().execute(EnableMouseCapture)?;
                        terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
                        terminal.clear()?;
                        self.update_terminal_title();

                        match update_result {
                            Ok(binary_path) => {
                                // Restore terminal before exec
                                restore_terminal();

                                // Shut down the daemon and wait for it to actually exit
                                let _ = self.send_cmd(&Command::Shutdown).await;
                                wait_for_daemon_exit().await;

                                // Try to exec into the new binary (replaces this process)
                                #[cfg(unix)]
                                {
                                    use std::os::unix::process::CommandExt;
                                    let err = std::process::Command::new(&binary_path)
                                        .arg("--updated")
                                        .exec();
                                    // exec() only returns on error
                                    eprintln!("Failed to restart: {err}");
                                    eprintln!("{}", t().update_restart_manually);
                                }

                                #[cfg(not(unix))]
                                {
                                    eprintln!("{}", t().update_restart_manually);
                                    let _ = binary_path;
                                }

                                running = false;
                            }
                            Err(e) => {
                                self.view.overlay = None;
                                self.view.toast = Some(Toast::error(
                                    format!("{}: {e}", t().update_failed),
                                    Duration::from_secs(5),
                                ));
                            }
                        }
                    }
                }

                // Check if overlay changed (may need new cover image)
                if self.maybe_fetch_cover_image() {
                    needs_redraw = true;
                }
            }

            // Send any queued navigation overlay commands to the daemon
            let nav_cmds: Vec<Command> = self.view.nav_commands.drain(..).collect();
            for cmd in &nav_cmds {
                if let Err(e) = self.send_cmd(cmd).await {
                    debug!("Send nav command error: {e}");
                    self.view
                        .set_status_msg(Some(t().daemon_disconnected.into()));
                    running = false;
                    break;
                }
            }

            if !running {
                break;
            }

            // Drain any messages from daemon (non-blocking; reading happens in
            // the dedicated task spawned in `connect`, never raced against a
            // timeout here).
            match self.server_rx.try_recv() {
                Ok(Ok(ServerMessage::Snapshot(snap))) => {
                    let changed = self.view.update_from_snapshot(snap);
                    if changed {
                        needs_redraw = true;
                        self.update_terminal_title();
                    }
                    if self.maybe_fetch_cover_image() {
                        needs_redraw = true;
                    }
                }
                Ok(Ok(ServerMessage::Error(err))) => {
                    self.view.set_status_msg(Some(format!("Error: {err}")));
                    needs_redraw = true;
                }
                Ok(Err(e)) => {
                    debug!("Read error from daemon: {e}");
                    self.view
                        .set_status_msg(Some(format!("Communication error: {e}")));
                    needs_redraw = true;
                }
                Err(mpsc::error::TryRecvError::Disconnected) => {
                    // Daemon disconnected
                    self.view
                        .set_status_msg(Some(t().daemon_disconnected.into()));
                    needs_redraw = true;
                    running = false;
                }
                Err(mpsc::error::TryRecvError::Empty) => {
                    // No data available, continue
                }
            }

            // Check for completed image fetches
            while let Ok((url, img)) = self.image_rx.try_recv() {
                self.image_cache.insert(url.clone(), img.clone());
                if url == self.view.cover_image_url {
                    let proto = self.picker.new_resize_protocol(img);
                    self.view.cover_image = Some(proto);
                    needs_redraw = true;
                }
            }

            // Check for completed adaptive-palette extractions (current track's
            // cover). Stale URLs (track changed mid-flight) are dropped.
            while let Ok((url, palette)) = self.palette_rx.try_recv() {
                if url == self.view.palette_url {
                    self.view.adaptive_palette = Some(palette);
                    Theme::set_adaptive_palette(Some(palette));
                    needs_redraw = true;
                }
            }

            // Refresh the adaptive palette for the current track: fetch +
            // extract at most once per cover URL, reset when no track is loaded.
            if self.maybe_fetch_track_palette() {
                needs_redraw = true;
            }

            // Check for update availability (background check result)
            if !update_check_done {
                if let Ok((version, download_url)) = update_rx.try_recv() {
                    if self.view.overlay.is_none() {
                        self.view.overlay = Some(Overlay::UpdateAvailable {
                            version,
                            download_url,
                            selected: 0,
                        });
                        needs_redraw = true;
                    }
                    update_check_done = true;
                }
            }
        }

        // Restore terminal
        restore_terminal();

        if send_shutdown {
            let _ = self.send_cmd(&Command::Shutdown).await;
        } else {
            eprintln!("{}", t().detach_message);
        }

        Ok(())
    }
}

fn jump_target(code: KeyCode, current: usize, len: usize, page: usize) -> usize {
    let page = page.max(1);
    let last = len - 1;
    match code {
        KeyCode::Home => 0,
        KeyCode::End => last,
        KeyCode::PageUp => current.saturating_sub(page).min(last),
        KeyCode::PageDown => (current + page).min(last),
        _ => current.min(last),
    }
}

/// Combine the command that syncs a clicked row's selection with the action the
/// synthesized key produced, so both reach the daemon in order.
fn with_selection(select: Option<Command>, action: KeyAction) -> KeyAction {
    match (select, action) {
        (Some(cmd), KeyAction::SendCommand(next)) => KeyAction::MultiCommand(vec![cmd, next]),
        (Some(cmd), KeyAction::MultiCommand(mut cmds)) => {
            cmds.insert(0, cmd);
            KeyAction::MultiCommand(cmds)
        }
        (Some(cmd), KeyAction::Continue) => KeyAction::SendCommand(cmd),
        (_, action) => action,
    }
}

// ── Update check & install ──────────────────────────────────────────

/// Simple semver comparison: returns true if `remote` > `current`.
fn version_is_newer(remote: &str, current: &str) -> bool {
    let parse = |s: &str| -> (u32, u32, u32) {
        let parts: Vec<u32> = s.split('.').filter_map(|p| p.parse().ok()).collect();
        (
            parts.first().copied().unwrap_or(0),
            parts.get(1).copied().unwrap_or(0),
            parts.get(2).copied().unwrap_or(0),
        )
    };
    parse(remote) > parse(current)
}

/// Signal a daemon that outlived its shutdown grace period.
#[cfg(unix)]
fn terminate_daemon_after_grace(iterations: usize, pid: Option<u32>) {
    if iterations == 10 {
        if let Some(pid) = pid {
            unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) };
        }
    }
}

#[cfg(not(unix))]
fn terminate_daemon_after_grace(_iterations: usize, _pid: Option<u32>) {}

/// Wait for the daemon to fully exit before launching the new binary.
/// Sends SIGTERM if the daemon is still alive after a grace period.
async fn wait_for_daemon_exit() {
    let pid_file = pid_path();

    // Read daemon PID for fallback kill
    let daemon_pid: Option<u32> = std::fs::read_to_string(&pid_file)
        .ok()
        .and_then(|s| s.trim().parse().ok());

    // Poll until the IPC endpoint stops accepting connections — up to 3 seconds.
    for i in 0..30 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        if !connect_sync() {
            return; // daemon exited cleanly
        }
        // After 1s with no clean exit, send SIGTERM to be sure
        terminate_daemon_after_grace(i, daemon_pid);
    }

    // Last resort: SIGKILL and remove stale files manually
    #[cfg(unix)]
    {
        if let Some(pid) = daemon_pid {
            unsafe { libc::kill(pid as libc::pid_t, libc::SIGKILL) };
        }
        let _ = std::fs::remove_file(crate::protocol::socket_path());
    }
    let _ = std::fs::remove_file(&pid_file);
}

/// Check GitHub for a newer release. Returns (version, download_url) if newer.
async fn check_for_update() -> Option<(String, String)> {
    let url = "https://api.github.com/repos/Tatayoyoh/deezer-tui/releases/latest";

    let client = reqwest::Client::builder()
        .user_agent("deezer-tui")
        .timeout(Duration::from_secs(5))
        .build()
        .ok()?;

    let resp = client.get(url).send().await.ok()?;
    let json: serde_json::Value = resp.json().await.ok()?;

    let tag = json["tag_name"].as_str()?;
    let remote_version = tag.strip_prefix('v').unwrap_or(tag);
    let current_version = env!("CARGO_PKG_VERSION");

    if !version_is_newer(remote_version, current_version) {
        return None;
    }

    // Select correct asset for this platform
    let asset_name = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => "deezer-tui-linux-x86_64",
        ("linux", "aarch64") => "deezer-tui-linux-aarch64",
        ("macos", _) => "deezer-tui-macos-universal",
        _ => return None,
    };

    let assets = json["assets"].as_array()?;
    let download_url = assets
        .iter()
        .find(|a| a["name"].as_str() == Some(asset_name))
        .and_then(|a| a["browser_download_url"].as_str())
        .map(String::from)?;

    Some((remote_version.to_string(), download_url))
}

/// Download the new binary and replace the current executable.
/// Returns the path of the installed binary.
async fn perform_update(download_url: &str) -> Result<std::path::PathBuf> {
    use std::io::Write;

    let current_exe = std::env::current_exe()
        .map_err(|e| anyhow::anyhow!("Cannot determine current binary path: {e}"))?;

    // Download the new binary
    let client = reqwest::Client::builder()
        .user_agent("deezer-tui")
        .timeout(Duration::from_secs(120))
        .build()?;

    let resp = client.get(download_url).send().await?;
    if !resp.status().is_success() {
        anyhow::bail!("Download failed: HTTP {}", resp.status());
    }

    let bytes = resp.bytes().await?;
    let tmp_path = std::env::temp_dir().join("deezer-tui-update.tmp");

    // Write to temp file
    {
        let mut f = std::fs::File::create(&tmp_path)?;
        f.write_all(&bytes)?;
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(0o755))?;
    }

    // Try direct rename first (works if same filesystem and writable)
    if std::fs::rename(&tmp_path, &current_exe).is_ok() {
        return Ok(current_exe);
    }

    // Rename failed — try sudo install (needed for e.g. /usr/local/bin)
    // Re-open /dev/tty so sudo can prompt for a password even if
    // stdin/stdout were redirected by the TUI or by tokio.
    eprintln!("{}", t().update_sudo_prompt);

    let tty_in = std::fs::File::open("/dev/tty")
        .map_err(|e| anyhow::anyhow!("Cannot open /dev/tty for sudo prompt: {e}"))?;
    let tty_out = std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/tty")
        .map_err(|e| anyhow::anyhow!("Cannot open /dev/tty for sudo output: {e}"))?;

    let status = std::process::Command::new("sudo")
        .args([
            "install",
            "-m",
            "755",
            tmp_path.to_str().unwrap_or("/tmp/deezer-tui-update.tmp"),
            current_exe
                .to_str()
                .ok_or_else(|| anyhow::anyhow!("Invalid binary path"))?,
        ])
        .stdin(std::process::Stdio::from(tty_in))
        .stdout(std::process::Stdio::from(tty_out.try_clone()?))
        .stderr(std::process::Stdio::from(tty_out))
        .status()?;

    let _ = std::fs::remove_file(&tmp_path);

    if !status.success() {
        anyhow::bail!("sudo install failed (exit code: {:?})", status.code());
    }

    Ok(current_exe)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::common::tab_rects;

    fn rows(y: u16, height: u16, offset: usize, len: usize) -> RowsArea {
        RowsArea {
            area: Rect {
                x: 0,
                y,
                width: 40,
                height,
            },
            offset,
            len,
            kind: RowsKind::Tab,
        }
    }

    fn title_track(title: &str, artist: &str) -> TrackData {
        serde_json::from_value(serde_json::json!({
            "SNG_ID": "42",
            "SNG_TITLE": title,
            "ART_NAME": artist,
        }))
        .expect("track fixture")
    }

    #[test]
    fn terminal_title_marks_favorites_with_a_heart() {
        let track = title_track("Song", "Artist");
        assert_eq!(
            Client::terminal_title("▶", &track, true),
            "deezer-tui: ▶ ♥ Song — Artist"
        );
        assert_eq!(
            Client::terminal_title("⏸", &track, false),
            "deezer-tui: ⏸ Song — Artist"
        );
    }

    /// A raw BEL in the metadata would terminate the OSC title string early.
    #[test]
    fn terminal_title_strips_control_characters() {
        let track = title_track("So\x07ng", "Art\nist");
        let title = Client::terminal_title("▶", &track, true);
        assert!(!title.contains('\x07') && !title.contains('\n'), "{title}");
    }

    #[test]
    fn row_index_accounts_for_scroll_offset() {
        let rows = rows(5, 4, 10, 20);
        assert_eq!(rows.index_at(0, 4), None, "above the first row");
        assert_eq!(rows.index_at(0, 5), Some(10));
        assert_eq!(rows.index_at(0, 8), Some(13));
        assert_eq!(rows.index_at(0, 9), None, "below the last visible row");
    }

    #[test]
    fn row_index_ignores_clicks_past_the_last_item() {
        // Three items drawn in a four-row area: the empty row is not clickable.
        let rows = rows(0, 4, 0, 3);
        assert_eq!(rows.index_at(0, 2), Some(2));
        assert_eq!(rows.index_at(0, 3), None);
    }

    #[test]
    fn tab_rects_match_ratatui_padding_and_dividers() {
        // Ratatui draws " Aa | Bbb | C ": one space each side, one-cell divider.
        let area = Rect {
            x: 0,
            y: 0,
            width: 40,
            height: 1,
        };
        let rects = tab_rects(area, &["Aa", "Bbb", "C"]);
        assert_eq!(rects.len(), 3);
        assert_eq!((rects[0].x, rects[0].width), (0, 4));
        assert_eq!((rects[1].x, rects[1].width), (5, 5));
        assert_eq!((rects[2].x, rects[2].width), (11, 3));
    }

    #[test]
    fn tab_rects_clip_the_last_visible_tab() {
        // " Aa " then "|", leaving 1 cell of " Bbb " on screen — still clickable.
        let area = Rect {
            x: 0,
            y: 0,
            width: 6,
            height: 1,
        };
        let rects = tab_rects(area, &["Aa", "Bbb", "C"]);
        assert_eq!(rects.len(), 2);
        assert_eq!((rects[1].x, rects[1].width), (5, 1));
    }

    #[test]
    fn every_filter_input_suppresses_single_letter_shortcuts() {
        // `i` and `?` are handled before the per-screen dispatch, so every
        // filter flag must be reported here — the offline playlist filter was
        // missing and swallowed `i` into the info modal (issue #28).
        let mut view = ViewState::from_snapshot(&DaemonSnapshot::default());
        assert!(!view.is_text_input_active());

        let flags: [fn(&mut ViewState, bool); 6] = [
            |v, b| v.radio_filter_typing = b,
            |v, b| v.genres_filter_typing = b,
            |v, b| v.favorites_filter_typing = b,
            |v, b| v.offline_filter_typing = b,
            |v, b| v.offline_detail_filter_typing = b,
            |v, b| v.playlist_detail_filter_typing = b,
        ];
        for set in flags {
            set(&mut view, true);
            assert!(view.is_text_input_active());
            set(&mut view, false);
            assert!(!view.is_text_input_active());
        }

        view.input_mode = InputMode::Typing;
        assert!(view.is_text_input_active());
    }

    #[test]
    fn playlist_detail_filter_maps_to_original_indices() {
        fn track(id: &str, title: &str, artist: &str) -> TrackData {
            serde_json::from_value(serde_json::json!({
                "SNG_ID": id,
                "SNG_TITLE": title,
                "ART_NAME": artist,
            }))
            .unwrap()
        }

        let mut view = ViewState::from_snapshot(&DaemonSnapshot::default());
        // The default sort comes from the machine's config.json; pin it here so
        // the indices below are the playlist's own.
        view.default_playlist_sort = PlaylistSort::Default;
        view.playlist_detail_sort = PlaylistSort::Default;
        view.playlist_detail = Some(PlaylistDetail {
            playlist_id: "1".into(),
            title: "Mix".into(),
            creator: "Me".into(),
            nb_tracks: 3,
            tracks: vec![
                track("10", "Alpha", "A"),
                track("20", "Beta", "B"),
                track("30", "Alfetta", "C"),
            ],
        });

        // No filter → every track, identity indices.
        let all = view.playlist_detail_tracks_filtered();
        assert_eq!(all.iter().map(|(i, _)| *i).collect::<Vec<_>>(), [0, 1, 2]);

        // A filter that matches a single title keeps that track's real index,
        // so playback targets the right position in the full playlist.
        view.playlist_detail_filter_input = "beta".into();
        let filtered = view.playlist_detail_tracks_filtered();
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].0, 1);
        assert_eq!(filtered[0].1.title, "Beta");
    }

    #[test]
    fn jump_target_moves_to_ends_and_by_page() {
        // 50 rows, 10 visible, cursor on row 12.
        assert_eq!(jump_target(KeyCode::Home, 12, 50, 10), 0);
        assert_eq!(jump_target(KeyCode::End, 12, 50, 10), 49);
        assert_eq!(jump_target(KeyCode::PageDown, 12, 50, 10), 22);
        assert_eq!(jump_target(KeyCode::PageUp, 12, 50, 10), 2);
        // Clamped at both ends.
        assert_eq!(jump_target(KeyCode::PageDown, 45, 50, 10), 49);
        assert_eq!(jump_target(KeyCode::PageUp, 3, 50, 10), 0);
        // A stale cursor past the end and a zero-height area stay in range.
        assert_eq!(jump_target(KeyCode::PageUp, 80, 50, 10), 49);
        assert_eq!(jump_target(KeyCode::PageDown, 0, 50, 0), 1);
    }

    #[test]
    fn playlist_sort_orders_and_breaks_ties_by_playlist_order() {
        fn track(title: &str, artist: &str, album: &str, dur: u64, added: u64) -> TrackData {
            serde_json::from_value(serde_json::json!({
                "SNG_ID": title,
                "SNG_TITLE": title,
                "ART_NAME": artist,
                "ALB_TITLE": album,
                "DURATION": dur.to_string(),
                "DATE_ADD": added,
            }))
            .unwrap()
        }
        let tracks = vec![
            track("beta", "Zed", "B-side", 200, 30),
            track("Alpha", "abba", "Gold", 100, 10),
            track("gamma", "Zed", "A-side", 300, 20),
            track("delta", "ABBA", "Gold", 150, 40),
        ];

        assert_eq!(PlaylistSort::Default.order(&tracks), [0, 1, 2, 3]);
        assert_eq!(PlaylistSort::RecentlyAdded.order(&tracks), [3, 0, 2, 1]);
        assert_eq!(PlaylistSort::OldestAdded.order(&tracks), [1, 2, 0, 3]);
        assert_eq!(PlaylistSort::Title.order(&tracks), [1, 0, 3, 2]);
        // Case-insensitive; same artist grouped by album, then playlist order.
        assert_eq!(PlaylistSort::Artist.order(&tracks), [1, 3, 2, 0]);
        assert_eq!(PlaylistSort::Album.order(&tracks), [2, 0, 1, 3]);
        assert_eq!(PlaylistSort::Duration.order(&tracks), [1, 3, 0, 2]);

        // No DATE_ADD at all → newest first means reverse playlist order.
        let undated: Vec<TrackData> = tracks
            .into_iter()
            .map(|mut t| {
                t.date_add = 0;
                t
            })
            .collect();
        assert_eq!(PlaylistSort::RecentlyAdded.order(&undated), [3, 2, 1, 0]);
        // Ascending already matches the playlist order: nothing moves.
        assert_eq!(PlaylistSort::OldestAdded.order(&undated), [0, 1, 2, 3]);

        // The cycle visits every mode and comes back.
        let mut sort = PlaylistSort::Default;
        for _ in 0..7 {
            sort = sort.next();
        }
        assert_eq!(sort, PlaylistSort::Default);
    }

    #[test]
    fn playlist_opens_in_the_configured_sort_order() {
        assert_eq!(
            PlaylistSort::from_config(SortOrder::DateDesc),
            PlaylistSort::RecentlyAdded
        );
        assert_eq!(
            PlaylistSort::from_config(SortOrder::DateAsc),
            PlaylistSort::OldestAdded
        );
        assert_eq!(
            PlaylistSort::from_config(SortOrder::Api),
            PlaylistSort::Default
        );

        // The default config opens playlists newest-first, like the Favorites
        // tab and Deezer's web player.
        assert_eq!(
            PlaylistSort::from_config(SortOrder::default()),
            PlaylistSort::RecentlyAdded
        );
    }

    #[test]
    fn playlist_detail_sort_applies_before_filter_and_drives_the_queue() {
        fn track(id: &str, title: &str) -> TrackData {
            serde_json::from_value(serde_json::json!({
                "SNG_ID": id,
                "SNG_TITLE": title,
                "ART_NAME": "A",
            }))
            .unwrap()
        }
        let mut view = ViewState::from_snapshot(&DaemonSnapshot::default());
        // The default sort comes from the machine's config.json; pin it here.
        view.default_playlist_sort = PlaylistSort::Default;
        view.playlist_detail_sort = PlaylistSort::Default;
        view.playlist_detail = Some(PlaylistDetail {
            playlist_id: "1".into(),
            title: "Mix".into(),
            creator: "Me".into(),
            nb_tracks: 3,
            tracks: vec![
                track("10", "Charlie"),
                track("20", "Alpha"),
                track("30", "Bravo"),
            ],
        });

        // Unsorted: the queue keeps the playlist order.
        match view.play_from_playlist(1) {
            Command::PlayFromPlaylist { index, order } => {
                assert_eq!(index, 1);
                assert!(order.is_empty());
            }
            other => panic!("unexpected {other:?}"),
        }

        view.playlist_detail_sort = PlaylistSort::Title;
        let shown: Vec<usize> = view
            .playlist_detail_tracks_filtered()
            .iter()
            .map(|(i, _)| *i)
            .collect();
        assert_eq!(shown, [1, 2, 0]);

        // The filter narrows the view, but the queue is the full sorted playlist.
        view.playlist_detail_filter_input = "br".into();
        let shown = view.playlist_detail_tracks_filtered();
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].0, 2);
        match view.play_from_playlist(2) {
            Command::PlayFromPlaylist { index, order } => {
                assert_eq!(index, 2);
                assert_eq!(order, [1, 2, 0]);
            }
            other => panic!("unexpected {other:?}"),
        }

        // Re-opening resets both: the sort returns to the configured default.
        view.reset_playlist_detail_filter();
        assert_eq!(view.playlist_detail_sort, view.default_playlist_sort);
        assert!(view.playlist_detail_filter_input.is_empty());
    }

    #[test]
    fn is_track_favorite_checks_favorite_ids_and_favorites_list() {
        let mut view = ViewState::from_snapshot(&DaemonSnapshot::default());
        assert!(!view.is_track_favorite("123"));

        view.favorite_track_ids.push("123".into());
        assert!(view.is_track_favorite("123"));
        assert!(!view.is_track_favorite("456"));

        let snap = DaemonSnapshot {
            favorite_track_ids: vec!["456".into()],
            ..DaemonSnapshot::default()
        };
        view.update_from_snapshot(snap);
        assert!(!view.is_track_favorite("123"));
        assert!(view.is_track_favorite("456"));
    }

    #[test]
    fn vim_keys_navigation_behavior() {
        use crossterm::event::KeyCode;

        let mut view = ViewState::from_snapshot(&DaemonSnapshot::default());
        assert!(!view.vim_keys);

        // Arrows always work
        assert!(view.is_nav_up(KeyCode::Up));
        assert!(view.is_nav_down(KeyCode::Down));
        assert!(view.is_nav_left(KeyCode::Left));
        assert!(view.is_nav_right(KeyCode::Right));

        // Vim keys disabled by default
        assert!(!view.is_nav_up(KeyCode::Char('k')));
        assert!(!view.is_nav_down(KeyCode::Char('j')));
        assert!(!view.is_nav_left(KeyCode::Char('h')));
        assert!(!view.is_nav_right(KeyCode::Char('l')));

        // Enable vim keys
        view.vim_keys = true;
        assert!(view.is_nav_up(KeyCode::Char('k')));
        assert!(view.is_nav_down(KeyCode::Char('j')));
        assert!(view.is_nav_left(KeyCode::Char('h')));
        assert!(view.is_nav_right(KeyCode::Char('l')));
        assert!(view.is_nav_up(KeyCode::Up));
    }

    #[test]
    fn confirm_remove_favorite_popup_structure() {
        let track: TrackData = serde_json::from_value(serde_json::json!({
            "SNG_ID": "999",
            "SNG_TITLE": "Test Track",
            "ART_NAME": "Test Artist",
        }))
        .unwrap();
        let popup = PopupMenu::confirm_remove_favorite(track);
        assert_eq!(popup.track().unwrap().track_id, "999");
        assert!(popup.is_favorite);
        match popup.sub_menu {
            Some(SubMenu::ConfirmRemoveFavorite { confirm_yes }) => {
                assert!(!confirm_yes);
            }
            _ => panic!("Expected ConfirmRemoveFavorite sub_menu"),
        }
    }
}
