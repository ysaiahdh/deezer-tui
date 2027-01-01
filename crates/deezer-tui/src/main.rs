mod adaptive_color;
mod client;
mod completions;
mod daemon;
#[cfg(feature = "discord")]
mod discord;
mod favorites_cache;
mod i18n;
#[cfg(target_os = "linux")]
mod mpris;
mod protocol;
mod release_notes;
#[cfg(target_os = "windows")]
mod smtc;
mod terminal_text;
mod theme;
mod ui;
mod web_login;

use std::fs;

use anyhow::Result;
use tracing_subscriber::EnvFilter;

use deezer_core::SleepTimerMode;

use crate::protocol::{connect_sync, send_line, Command};
use crate::terminal_text::sanitize;

/// Initialize file-based logging (no-op if RUST_LOG is not set).
fn init_logging(path: &str) {
    if std::env::var("RUST_LOG").is_ok() {
        if let Ok(log_file) = fs::File::create(path) {
            let _ = tracing_subscriber::fmt()
                .with_env_filter(EnvFilter::from_default_env())
                .with_target(false)
                .with_file(true)
                .with_line_number(true)
                .with_writer(log_file)
                .with_ansi(false)
                .try_init();
        }
    }
}

/// Path of a log file in the app cache directory, falling back to the system
/// temp directory. Avoids hard-coding POSIX `/tmp` paths.
fn log_file(name: &str) -> String {
    let dir = deezer_core::Config::cache_dir().unwrap_or_else(std::env::temp_dir);
    let _ = std::fs::create_dir_all(&dir);
    dir.join(name).to_string_lossy().into_owned()
}

fn print_help() {
    println!("deezer-tui — Terminal-based Deezer player");
    println!();
    println!("Usage: deezer-tui [OPTIONS]");
    println!();
    println!("Options:");
    println!("  -p, --toggle              Toggle play/pause");
    println!("      --play                Resume playback");
    println!("      --pause               Pause playback");
    println!("      --stop                Stop playback");
    println!("  -n, --next                Skip to next track");
    println!("  -b, --prev                Go to previous track");
    println!("  -s, --status              Show current playback status");
    println!("      --json                Format status output as JSON");
    println!("      --volume <0-100>      Set volume percentage");
    println!("      --volume-up [STEP]    Increase volume (default: 5%)");
    println!("      --volume-down [STEP]  Decrease volume (default: 5%)");
    println!("      --seek <SECS>         Seek to absolute position in seconds");
    println!("      --seek-forward [SECS] Seek forward by seconds (default: 5s)");
    println!("      --seek-backward [SECS]Seek backward by seconds (default: 5s)");
    println!("      --shuffle             Toggle shuffle mode");
    println!("      --repeat              Cycle repeat mode (off -> queue -> track)");
    println!("      --like                Add currently playing track to favorites");
    println!("      --dislike             Dislike currently playing track");
    println!("      --completions <SHELL> Generate shell completions (bash, zsh, fish)");
    println!("      ctl <cmd>            Quick commands: play-pause, next, prev,");
    println!("                         vol (+5|-5|50), status --format json, sleep");
    println!("                         <N|end|off> (minutes / end of track / off)");
    println!("  -q, --quit                Stop the daemon");
    println!("  -v, --version             Show version info");
    println!("  -h, --help                Show this help message");
}

fn print_version() {
    println!(
        "deezer-tui {} ({}/{})",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
    );
    println!("License: WTFPL");
    println!("Author:  Tatayoyoh");
    println!("GitHub:  https://github.com/Tatayoyoh/deezer-tui");
}

fn main() -> Result<()> {
    // Initialize i18n: config override > system locale > English
    let config = deezer_core::Config::load();
    let locale = config
        .language
        .as_deref()
        .and_then(i18n::Locale::from_str)
        .unwrap_or_else(i18n::detect_locale);
    i18n::set(locale);

    // Check for flags
    let args: Vec<String> = std::env::args().collect();

    if args.iter().any(|a| a == "-h" || a == "--help") {
        print_help();
        return Ok(());
    }

    if args.iter().any(|a| a == "-v" || a == "--version") {
        print_version();
        return Ok(());
    }

    // Internal: run only the daemon. On Windows the TUI spawns itself with
    // this flag to get a background daemon (there is no fork()).
    if args.iter().any(|a| a == "--daemon") {
        init_logging(&log_file("deezer-daemon.log"));
        let rt = build_daemon_runtime()?;
        return rt.block_on(async {
            let mut d = daemon::Daemon::new()?;
            d.run().await
        });
    }

    // Quick CLI commands (`ctl`) — instant, no TUI.
    if args.iter().any(|a| a == "ctl") {
        return handle_ctl(&args);
    }

    // Shell completions generator
    if let Some(pos) = args.iter().position(|a| a == "--completions") {
        if let Some(shell) = args.get(pos + 1) {
            completions::generate_completions(shell);
            return Ok(());
        } else {
            eprintln!("Error: --completions requires a shell argument (bash, zsh, fish)");
            std::process::exit(1);
        }
    }

    if args.iter().any(|a| a == "-q" || a == "--quit") {
        return handle_quit();
    }

    // Status query
    if args
        .iter()
        .any(|a| a == "-s" || a == "--status" || a == "--current")
    {
        let json = args.iter().any(|a| a == "--json" || a == "-j");
        return handle_status(json);
    }

    // Volume controls
    if let Some(pos) = args.iter().position(|a| a == "--volume") {
        if let Some(val_str) = args.get(pos + 1) {
            if let Ok(val) = val_str.parse::<f32>() {
                let volume = (val / 100.0).clamp(0.0, 1.0);
                return send_command_to_daemon(Command::SetVolume { volume });
            } else {
                eprintln!("Error: --volume requires a number between 0 and 100");
                std::process::exit(1);
            }
        } else {
            eprintln!("Error: --volume requires a percentage value (0-100)");
            std::process::exit(1);
        }
    }

    if let Some(pos) = args.iter().position(|a| a == "--volume-up") {
        let step = args
            .get(pos + 1)
            .and_then(|s| s.parse::<f32>().ok())
            .unwrap_or(5.0)
            / 100.0;
        if let Ok(Some(s)) = fetch_daemon_snapshot() {
            let volume = (s.volume + step).clamp(0.0, 1.0);
            return send_command_to_daemon(Command::SetVolume { volume });
        } else {
            eprintln!("deezer-tui: no daemon running");
            return Ok(());
        }
    }

    if let Some(pos) = args.iter().position(|a| a == "--volume-down") {
        let step = args
            .get(pos + 1)
            .and_then(|s| s.parse::<f32>().ok())
            .unwrap_or(5.0)
            / 100.0;
        if let Ok(Some(s)) = fetch_daemon_snapshot() {
            let volume = (s.volume - step).clamp(0.0, 1.0);
            return send_command_to_daemon(Command::SetVolume { volume });
        } else {
            eprintln!("deezer-tui: no daemon running");
            return Ok(());
        }
    }

    // Seek controls
    if let Some(pos) = args.iter().position(|a| a == "--seek") {
        if let Some(secs_str) = args.get(pos + 1) {
            if let Ok(secs) = secs_str.parse::<u64>() {
                return send_command_to_daemon(Command::SeekAbsolute { secs });
            }
        }
        eprintln!("Error: --seek requires seconds as a positive integer");
        std::process::exit(1);
    }

    if let Some(pos) = args.iter().position(|a| a == "--seek-forward") {
        let secs = args
            .get(pos + 1)
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(5);
        return send_command_to_daemon(Command::SeekForward { secs });
    }

    if let Some(pos) = args.iter().position(|a| a == "--seek-backward") {
        let secs = args
            .get(pos + 1)
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(5);
        return send_command_to_daemon(Command::SeekBackward { secs });
    }

    // Playback controls
    if args.iter().any(|a| a == "--play") {
        if let Ok(Some(s)) = fetch_daemon_snapshot() {
            // Only Paused resumes: toggling while Loading would pause the
            // track that is still buffering.
            if s.status == deezer_core::player::state::PlaybackStatus::Paused {
                return send_command_to_daemon(Command::TogglePause);
            }
            return Ok(());
        } else {
            eprintln!("deezer-tui: no daemon running");
            return Ok(());
        }
    }

    if args.iter().any(|a| a == "--pause") {
        if let Ok(Some(s)) = fetch_daemon_snapshot() {
            if s.status == deezer_core::player::state::PlaybackStatus::Playing {
                return send_command_to_daemon(Command::TogglePause);
            }
            return Ok(());
        } else {
            eprintln!("deezer-tui: no daemon running");
            return Ok(());
        }
    }

    if args.iter().any(|a| a == "--stop") {
        return send_command_to_daemon(Command::Stop);
    }

    if args.iter().any(|a| a == "-n" || a == "--next") {
        return send_command_to_daemon(Command::NextTrack);
    }
    if args.iter().any(|a| a == "-b" || a == "--prev") {
        return send_command_to_daemon(Command::PrevTrack);
    }
    if args.iter().any(|a| a == "-p" || a == "--toggle") {
        return send_command_to_daemon(Command::TogglePause);
    }
    if args
        .iter()
        .any(|a| a == "--shuffle" || a == "--toggle-shuffle")
    {
        return send_command_to_daemon(Command::ToggleShuffle);
    }
    if args
        .iter()
        .any(|a| a == "--repeat" || a == "--cycle-repeat")
    {
        return send_command_to_daemon(Command::CycleRepeat);
    }

    if args.iter().any(|a| a == "--like") {
        if let Ok(Some(s)) = fetch_daemon_snapshot() {
            if let Some(track) = s.current_track {
                return send_command_to_daemon(Command::AddFavorite {
                    track_id: track.track_id,
                });
            } else {
                eprintln!("deezer-tui: no track is currently playing");
                return Ok(());
            }
        } else {
            eprintln!("deezer-tui: no daemon running");
            return Ok(());
        }
    }

    if args.iter().any(|a| a == "--dislike") {
        if let Ok(Some(s)) = fetch_daemon_snapshot() {
            if let Some(track) = s.current_track {
                return send_command_to_daemon(Command::DislikeTrack {
                    track_id: track.track_id,
                });
            } else {
                eprintln!("deezer-tui: no track is currently playing");
                return Ok(());
            }
        } else {
            eprintln!("deezer-tui: no daemon running");
            return Ok(());
        }
    }

    let show_updated = args.iter().any(|a| a == "--updated");

    // Try to connect to an existing daemon
    if connect_sync() {
        // Daemon is running — launch as client
        init_logging(&log_file("deezer-tui.log"));
        let rt = build_client_runtime()?;
        rt.block_on(async {
            #[cfg(feature = "discord")]
            crate::discord::DiscordRpc::init();
            let mut client = client::Client::connect().await?;
            client.run(show_updated).await
        })
    } else {
        // No daemon running — start one, then run as client.
        #[cfg(unix)]
        {
            start_with_fork(show_updated)
        }
        #[cfg(windows)]
        {
            start_with_daemon(show_updated)
        }
        #[cfg(not(any(unix, windows)))]
        {
            // No background-process support: run the daemon in-process.
            let rt = build_daemon_runtime()?;
            rt.block_on(async {
                let mut d = daemon::Daemon::new()?;
                d.run().await
            })
        }
    }
}

/// Parse a `ctl vol` argument: `+5` / `-5` adjust by a percentage point
/// step (default 5), a bare number sets an absolute percentage.
fn parse_ctl_volume(val_str: &str, current: f32) -> f32 {
    if let Some(rest) = val_str.strip_prefix('+') {
        let step: f32 = rest.parse().unwrap_or(5.0) / 100.0;
        (current + step).clamp(0.0, 1.0)
    } else if let Some(rest) = val_str.strip_prefix('-') {
        let step: f32 = rest.parse().unwrap_or(5.0) / 100.0;
        (current - step).clamp(0.0, 1.0)
    } else {
        let pct: f32 = val_str.parse().unwrap_or(50.0);
        pct.clamp(0.0, 100.0) / 100.0
    }
}

/// Handle `deezer-tui ctl <subcommand>`: instant commands that talk to the
/// daemon over the existing IPC protocol without opening the TUI.
fn handle_ctl(args: &[String]) -> Result<()> {
    let pos = args.iter().position(|a| a == "ctl").unwrap();
    let sub = args.get(pos + 1).map(String::as_str).unwrap_or("");

    match sub {
        "play-pause" => send_command_to_daemon(Command::TogglePause),
        "next" => send_command_to_daemon(Command::NextTrack),
        "prev" => send_command_to_daemon(Command::PrevTrack),
        "vol" => {
            let val_str = args.get(pos + 2).map(String::as_str).unwrap_or("");
            if val_str.starts_with('+') || val_str.starts_with('-') {
                match fetch_daemon_snapshot() {
                    Ok(Some(s)) => {
                        let volume = parse_ctl_volume(val_str, s.volume);
                        send_command_to_daemon(Command::SetVolume { volume })
                    }
                    _ => {
                        eprintln!("deezer-tui: no daemon running");
                        return Ok(());
                    }
                }
            } else {
                let pct: f32 = val_str.parse().unwrap_or(50.0);
                send_command_to_daemon(Command::SetVolume {
                    volume: pct.clamp(0.0, 100.0) / 100.0,
                })
            }
        }
        "status" => {
            let json = args[pos + 2..].iter().any(|a| a == "--format" || a == "-j");
            handle_status(json)
        }
        "sleep" => {
            let mode_arg = args.get(pos + 2).map(String::as_str).unwrap_or("");
            match mode_arg {
                "" | "off" | "disable" | "none" => {
                    send_command_to_daemon(Command::SetSleepTimer { mode: None })
                }
                "end" => send_command_to_daemon(Command::SetSleepTimer {
                    mode: Some(SleepTimerMode::EndOfTrack),
                }),
                n if let Ok(n) = n.parse::<u64>() => {
                    let secs = n.saturating_mul(60);
                    send_command_to_daemon(Command::SetSleepTimer {
                        mode: Some(SleepTimerMode::Countdown { seconds: secs }),
                    })
                }
                _ => {
                    eprintln!("Error: ctl sleep expects a minute count, 'end', or 'off'");
                    std::process::exit(1);
                }
            }
        }
        _ => {
            eprintln!("Error: unknown ctl subcommand '{sub}'");
            std::process::exit(1);
        }
    }
}

/// Build a runtime for the TUI client and one-shot commands.
/// Needs a real worker thread: the main loop blocks the thread it runs on
/// inside crossterm's synchronous `event::poll`, which would otherwise starve
/// the background daemon-socket reader task on a current-thread runtime.
fn build_client_runtime() -> Result<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()?)
}

/// Build a multi-thread runtime for the daemon with a limited worker pool.
/// 2 workers is enough for concurrent API calls + background tasks.
fn build_daemon_runtime() -> Result<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?)
}

/// Fetch a single snapshot from the daemon (if alive).
pub(crate) fn fetch_daemon_snapshot() -> Result<Option<crate::protocol::DaemonSnapshot>> {
    let rt = build_client_runtime()?;
    rt.block_on(async { Ok(crate::protocol::fetch_snapshot().await) })
}

fn format_time(secs: u64) -> String {
    let m = secs / 60;
    let s = secs % 60;
    format!("{m:02}:{s:02}")
}

/// Handle `deezer-tui -s` / `--status`: query daemon and format now-playing status.
fn handle_status(json: bool) -> Result<()> {
    match fetch_daemon_snapshot()? {
        Some(s) => {
            if json {
                let json_val = serde_json::json!({
                    "status": match s.status {
                        deezer_core::player::state::PlaybackStatus::Playing => "playing",
                        deezer_core::player::state::PlaybackStatus::Paused => "paused",
                        deezer_core::player::state::PlaybackStatus::Stopped => "stopped",
                        deezer_core::player::state::PlaybackStatus::Loading => "loading",
                    },
                    "track": s.current_track.as_ref().map(|t| serde_json::json!({
                        "id": t.track_id,
                        "title": t.title,
                        "artist": t.artist,
                        "album": t.album,
                        "duration": t.duration,
                    })),
                    "position_secs": s.position_secs,
                    "duration_secs": s.duration_secs,
                    "volume": s.volume,
                    "volume_percent": (s.volume * 100.0).round() as u32,
                    "shuffle": s.shuffle,
                    "repeat": match s.repeat {
                        deezer_core::player::state::RepeatMode::Off => "off",
                        deezer_core::player::state::RepeatMode::Queue => "queue",
                        deezer_core::player::state::RepeatMode::Track => "track",
                    },
                    "quality": s.quality.as_api_format(),
                });
                println!("{}", serde_json::to_string_pretty(&json_val)?);
            } else {
                // Track metadata comes from the API and is printed raw into
                // status bars — strip control characters first.
                let meta = s
                    .current_track
                    .as_ref()
                    .map(|t| (sanitize(&t.title), sanitize(&t.artist)));
                match (&s.status, meta) {
                    (
                        deezer_core::player::state::PlaybackStatus::Playing,
                        Some((title, artist)),
                    ) => {
                        let pos = format_time(s.position_secs);
                        let dur = format_time(s.duration_secs);
                        println!("▶ {title} — {artist} [{pos}/{dur}]");
                    }
                    (deezer_core::player::state::PlaybackStatus::Paused, Some((title, artist))) => {
                        let pos = format_time(s.position_secs);
                        let dur = format_time(s.duration_secs);
                        println!("⏸ {title} — {artist} [{pos}/{dur}]");
                    }
                    (
                        deezer_core::player::state::PlaybackStatus::Loading,
                        Some((title, artist)),
                    ) => {
                        println!("⏳ {title} — {artist}");
                    }
                    _ => {
                        println!("⏹ Stopped");
                    }
                }
            }
        }
        None => {
            if json {
                println!(
                    "{}",
                    serde_json::json!({ "status": "offline", "error": "no daemon running" })
                );
            } else {
                eprintln!("deezer-tui: no daemon running");
            }
            // Non-zero exit so scripts can tell "offline" from "stopped".
            std::process::exit(1);
        }
    }
    Ok(())
}

/// Send a single command to the daemon and exit.
fn send_command_to_daemon(cmd: Command) -> Result<()> {
    let rt = build_client_runtime()?;
    rt.block_on(async {
        match crate::protocol::connect().await {
            Ok(mut stream) => {
                if let Err(e) = send_line(&mut stream, &cmd).await {
                    eprintln!("deezer-tui: failed to send command: {e}");
                }
            }
            Err(_) => {
                eprintln!("deezer-tui: no daemon running");
            }
        }
        Ok(())
    })
}

/// Handle `deezer-tui -q` / `--quit`: connect to daemon and send shutdown.
fn handle_quit() -> Result<()> {
    let rt = build_client_runtime()?;
    rt.block_on(async {
        use tokio::io::AsyncReadExt;
        match crate::protocol::connect().await {
            Ok(mut stream) => {
                if let Err(e) = send_line(&mut stream, &Command::Shutdown).await {
                    eprintln!("deezer-tui: failed to send shutdown: {e}");
                    return Ok(());
                }
                // Drain all data until EOF (daemon sends snapshots before closing)
                let _ = tokio::time::timeout(std::time::Duration::from_secs(3), async {
                    let mut buf = [0u8; 4096];
                    loop {
                        match stream.read(&mut buf).await {
                            Ok(0) => break, // EOF — daemon closed
                            Ok(_) => continue,
                            Err(_) => break,
                        }
                    }
                })
                .await;
                eprintln!("deezer-tui: daemon stopped");
            }
            Err(_) => {
                eprintln!("deezer-tui: no daemon running");
            }
        }
        Ok(())
    })
}

/// Windows: spawn a background daemon process, wait for its named pipe, then
/// run this process as the TUI client.
#[cfg(windows)]
fn start_with_daemon(show_updated: bool) -> Result<()> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command as ProcessCommand, Stdio};

    /// Don't inherit the console: the daemon runs without a window.
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let exe = std::env::current_exe()?;
    ProcessCommand::new(exe)
        .arg("--daemon")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW)
        .spawn()?;

    // Wait for the daemon to create its pipe (up to 3 seconds).
    let mut ready = false;
    for _ in 0..60 {
        std::thread::sleep(std::time::Duration::from_millis(50));
        if connect_sync() {
            ready = true;
            break;
        }
    }
    if !ready {
        anyhow::bail!("Daemon failed to start (pipe not available)");
    }

    init_logging(&log_file("deezer-tui.log"));
    let rt = build_client_runtime()?;
    rt.block_on(async {
        #[cfg(feature = "discord")]
        crate::discord::DiscordRpc::init();
        let mut client = client::Client::connect().await?;
        client.run(show_updated).await
    })
}

/// Fork: child becomes daemon, parent waits then launches as client.
#[cfg(unix)]
fn start_with_fork(show_updated: bool) -> Result<()> {
    match unsafe { libc::fork() } {
        -1 => {
            anyhow::bail!("fork() failed");
        }
        0 => {
            // === CHILD: become daemon ===
            unsafe { libc::setsid() };

            // Redirect stdin/stdout/stderr to /dev/null
            let devnull = std::fs::File::open("/dev/null")?;
            use std::os::unix::io::AsRawFd;
            unsafe {
                libc::dup2(devnull.as_raw_fd(), 0); // stdin
                libc::dup2(devnull.as_raw_fd(), 1); // stdout
                libc::dup2(devnull.as_raw_fd(), 2); // stderr
            }

            // Initialize daemon logging to its own file (after fork)
            init_logging(&log_file("deezer-daemon.log"));

            // Build tokio runtime AFTER fork (no inherited threads)
            let rt = build_daemon_runtime()?;
            rt.block_on(async {
                match daemon::Daemon::new() {
                    Ok(mut d) => {
                        if let Err(e) = d.run().await {
                            // Can't print, we redirected stderr — just exit
                            let _ = e;
                        }
                    }
                    Err(_) => {}
                }
            });

            // Clean exit
            std::process::exit(0);
        }
        _child_pid => {
            // === PARENT: wait for daemon socket, then run as client ===
            init_logging(&log_file("deezer-tui.log"));

            // Wait for the daemon to start listening (up to 3 seconds)
            for _ in 0..60 {
                std::thread::sleep(std::time::Duration::from_millis(50));
                if connect_sync() {
                    break;
                }
            }

            if !connect_sync() {
                anyhow::bail!("Daemon failed to start (socket not available)");
            }

            // Run as client
            let rt = build_client_runtime()?;
            rt.block_on(async {
                #[cfg(feature = "discord")]
                crate::discord::DiscordRpc::init();
                let mut client = client::Client::connect().await?;
                client.run(show_updated).await
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_ctl_volume_deltas_and_absolute() {
        assert!((parse_ctl_volume("+5", 0.8) - 0.85).abs() < 1e-6);
        assert!((parse_ctl_volume("-5", 0.8) - 0.75).abs() < 1e-6);
        assert!((parse_ctl_volume("50", 0.8) - 0.5).abs() < 1e-6);
        assert_eq!(parse_ctl_volume("", 0.8), 0.5);
        assert_eq!(parse_ctl_volume("+95", 0.8), 1.0);
    }

    #[test]
    fn test_format_time() {
        assert_eq!(format_time(0), "00:00");
        assert_eq!(format_time(9), "00:09");
        assert_eq!(format_time(59), "00:59");
        assert_eq!(format_time(60), "01:00");
        assert_eq!(format_time(65), "01:05");
        assert_eq!(format_time(3600), "60:00");
    }
}
