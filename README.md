# Deezer TUI

[![CircleCI](https://dl.circleci.com/status-badge/img/gh/Tatayoyoh/deezer-tui/tree/main.svg?style=shield)](https://dl.circleci.com/status-badge/redirect/gh/Tatayoyoh/deezer-tui/tree/main)
[![Rust](https://img.shields.io/badge/Rust-1.90%2B-orange.svg?logo=rust)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/Platform-Linux%20%7C%20macOS%20%7C%20Windows-blue.svg)]()
[![Built With Ratatui](https://ratatui.rs/built-with-ratatui/badge.svg)](https://ratatui.rs/)
[![Claude](https://img.shields.io/badge/Claude-D97757?logo=claude&logoColor=fff)](#)

<div align="center">
    <img src="assets/logo.png" alt="Deezer TUI logo"/>
    <br>
    <h3>Bored to use 300M of RAM to play music ?</h3>
    <div align="center">
        For developers ❤️<br>
        Easy account login<br>
        Low memory footprint<br>
        Play music in the background<br>
        Compliant with Deezer features<br>
    </div>
</div>

## Install

Linux / macOS (one-liner, installs the binary and shell completions)
```bash
curl -LsSf https://raw.githubusercontent.com/Tatayoyoh/deezer-tui/main/install.sh | sh
```

Or copy the binary yourself (Linux x86_64 example; Linux aarch64 and macOS universal builds are also published)
```bash
wget -qO deezer-tui "https://github.com/Tatayoyoh/deezer-tui/releases/latest/download/deezer-tui-linux-x86_64"
chmod +x deezer-tui
sudo mv deezer-tui /usr/local/bin/deezer-tui
```

Windows is supported natively (named-pipe daemon, media keys, volume overlay and "now playing" panel); build it from source with Rust, or use WSL2 with the Linux binary.

## Features

- ✅ Login through deezer.com (browser flow) or ARL token; multiple saved profiles (switch from the command palette)
- ✅ Mouse support: click transport buttons, drag the progress bar to seek, scroll lists and volume, double-click a track to play, right-click for the context menu
- ✅ Background daemon player: the TUI can detach and playback continues
- ✅ Browse Search (All, tracks, artists, albums, playlists, podcasts, episodes, profiles), Favorites (recently played, tracks, artists, albums, playlists, following) and Explore (moods, radios, genres)
- ✅ 11 built-in Deezer-inspired themes with live preview, background transparency, and vim-style navigation keys (optional)
- ✅ Audio quality selection: MP3 64 / 128 / 320 kbps and FLAC, with automatic fallback
- ✅ 10-band graphic equalizer (31 Hz – 16 kHz, ±12 dB, preamp): presets (Flat, Bass Boost, Bass Reducer, Treble Boost, Vocal, Rock, Pop, Electronic, Classical, Headphone), custom curves saved in settings and importable/exportable as JSON
- ✅ Audio controls in Settings → Audio: crossfade 0–12 s (0 = gapless), playback speed 0.5–2.0×, stereo balance, mono downmix, ReplayGain/loudness normalization, live output-device switching, low-data mode, cache TTL, prebuffer, CDN backoff and offline storage limit
- ✅ Synchronized lyrics (LRC): Deezer lyrics with LRCLIB fallback; `y` opens the lyrics view and `Enter` seeks to a line
- ✅ Real-time FFT audio visualizer (`v`), zero CPU when closed
- ✅ Mini-player (`z` or `--mini`, also automatic on terminals of 8 rows or less) for narrow tmux splits
- ✅ Multiple accounts/profiles: each ARL is saved per profile; switch or cycle profiles from the command palette (`Ctrl+K` or `:`)
- ✅ Local Flow blocklist (JSON): block a track or artist from Flow/Mix recommendations from the context menu
- ✅ Playlist tools: sort (`o`), title/artist filter (`/`), save the queue as a playlist (`S`), import/export playlists as M3U, CSV or JSON from the context menu
- ✅ Copy focused item to clipboard: Deezer URL (`c`) or Markdown link (`C`)
- ✅ Offline mode: download tracks, albums and playlists, automatic playlist sync at launch, LRU eviction within a configurable disk budget
- ✅ 5-minute API response cache persisted across restarts; `F5` clears it and refreshes the current view
- ✅ Local listening statistics / Mini Wrapped (`Ctrl+Shift+S`): total listening time, top artists and top tracks of the month
- ✅ Sleep timer via CLI (`ctl sleep <minutes|end|off>`) with 10-second fade-out; remaining time displayed in the player bar
- ✅ Discord Rich Presence (optional Cargo feature `discord`): title, artist, album, cover art and sleep-timer countdown
- ✅ MPRIS on Linux and SMTC on Windows: media keys and desktop now-playing controls
- ✅ Translations: English, Français, Español (México), Português (Brasil), Deutsch
- ✅ Album/artist artwork (Kitty graphics, Sixel or iTerm2; half-block fallback otherwise)
- ✅ Dynamic terminal window/tab title with the playing track (and a ♥ when liked)
- ✅ Silent daily update check, release notes on first launch of a new version, auto update
- ✅ CLI controls and status line integration (`--status`, `--json`, `--volume`, `ctl …`) for tmux, Waybar, Polybar and scripts
- ✅ Shell completions generator for Bash, Zsh and Fish (`--completions <shell>`)
- ✅ Compact corner toasts and a contextual footer with the most useful shortcuts for the active screen

## Useful shortcuts

Press `?` in the app for the full help overlay.

### Global

| Key | Action |
|-----|--------|
| `Tab` / `Shift+Tab` | Switch tabs |
| `h` / `l` or `←` / `→` | Previous / next category (`h`/`l` only when vim keys are enabled) |
| `j` / `k` or `↓` / `↑` | Navigate list (`j`/`k` only when vim keys are enabled) |
| `Home` / `End` | First / last item |
| `PgUp` / `PgDn` | Move one page up / down |
| `/` or `Ctrl+F` | Search / enter filter mode |
| `Enter` | Play / submit / open detail |
| `Esc` | Settings / back |
| `Space` | Play / pause |
| `n` / `b` | Next / previous track |
| `Ctrl+→` / `Ctrl+←` | Seek forward / backward 10 s |
| `s` / `r` | Toggle shuffle / cycle repeat mode |
| `+` / `=` / `-` | Volume up / down (5%) |
| `L`, `Ctrl+L` (and `l` when vim keys are off) | Like / favorite focused or playing track |
| `m` / `x` | Track context menu |
| `Ctrl+Space` | Context menu for the playing track |
| `a` / `t` | Album / artist detail page |
| `w` | Waiting list (queue) |
| `f` | Start Deezer Flow |
| `g` | Shuffle favorites (Favorites tab) |
| `R` | Refresh favorites (Favorites tab), otherwise start a mix/radio from the focused track or artist |
| `c` / `C` | Copy Deezer URL / Markdown link of the focused item |
| `y` | Synchronized lyrics |
| `v` | Toggle FFT visualizer |
| `z` | Toggle mini-player |
| `e` / `E` | Toggle equalizer bypass / open equalizer editor |
| `Ctrl+Shift+S` | Listening statistics (Mini Wrapped) |
| `i` | Application info and release notes |
| `?` | Keyboard shortcuts help |
| `Ctrl+O` | Settings |
| `Ctrl+K` or `:` | Command palette (also includes Audio settings, offline auto-sync and profiles) |
| `Alt+←` / `Backspace` / `Alt+→` | Navigation history back / forward |
| `F5` | Clear API cache and refresh current view |
| `Ctrl+C` / `Ctrl+Z` (Unix) | Detach the TUI, keep the daemon playing |
| `q` / `Ctrl+Q` | Quit (sends shutdown to the daemon) |

### Contextual

| Screen / overlay | Key | Action |
|------------------|-----|--------|
| Queue (`w`) | `Enter` | Play selected track |
| | `d` / `Delete` | Remove from queue |
| | `f` / `L` / `l` | Toggle favorite |
| | `J` / `K` or `Shift+↓` / `Shift+↑` | Move track down / up |
| | `S` | Save the queue as a new playlist |
| | `x` | Context menu |
| | `Esc` / `w` | Close |
| Album / artist / playlist / genre detail | `x` | Context menu |
| | `f` / `L` / `l` | Toggle favorite |
| | `/` | Filter tracks (playlist / offline views) |
| | `o` | Cycle playlist sort order |
| | `r` | Reload from Deezer |
| | `t` | Open artist page (album detail) |
| | `d` | Download album/playlist for offline use |
| | `w` | Open queue |
| | `Esc` | Back / close |
| Lyrics (`y`) | `j` / `k` or `↑` / `↓` | Move between lines |
| | `Enter` | Seek to the selected line |
| | `Esc` / `y` | Close |
| Visualizer (`v`) | `Esc` / `v` | Close and disable |
| Equalizer editor (`E`) | `←` / `→`, `↑` / `↓` | Select band / adjust gain |
| | `0` | Reset column |
| | `p` / `P` | Next / previous preset |
| | `Space` / `Enter` | Toggle equalizer |
| | `s` | Save current curve as a named custom preset |
| | `c` | Cycle custom presets |
| | `i` / `y` | Import / export curves as JSON |
| | `Esc` / `q` | Close |
| Settings (`Ctrl+O` or `Esc`) | `←` / `→` / `Space` | Change selected option (including vim keys toggle) |
| | `Esc` / `q` | Close |
| Theme picker | `↑` / `↓` | Preview themes live |
| | `←` / `→` | Toggle background transparency |
| | `Enter` | Save theme and transparency |
| | `Esc` | Restore previous theme |
| Popups / modals | `↑` / `↓` | Navigate |
| | `Enter` | Confirm / open |
| | `Esc` / `q` | Close |

### Mouse

- Left click on transport/player controls and buttons
- Click or drag the progress bar to seek
- Mouse wheel on the volume bar adjusts volume by 5%
- Mouse wheel scrolls lists and panels
- Double-click a track to play/open it
- Right-click a row for its context menu, or the player bar for the playing track menu
- Click the dimmed backdrop to close a modal

## CLI

The daemon runs in the background; CLI commands talk to it without opening the TUI.

### Quick commands (`ctl`)

```bash
deezer-tui ctl play-pause
deezer-tui ctl next
deezer-tui ctl prev
deezer-tui ctl vol +5       # increase by 5 percentage points
deezer-tui ctl vol -5       # decrease by 5 percentage points
deezer-tui ctl vol 50       # set to 50%
deezer-tui ctl status --format json
deezer-tui ctl sleep 30     # stop after 30 minutes (10 s fade-out)
deezer-tui ctl sleep end    # stop at the end of the current track
deezer-tui ctl sleep off    # disable the sleep timer
```

### Flags

| Flag | Action |
|------|--------|
| `-p`, `--toggle` | Toggle play/pause |
| `--play` / `--pause` | Resume / pause playback |
| `--stop` | Stop playback |
| `-n`, `--next` / `-b`, `--prev` | Next / previous track |
| `-s`, `--status`, `--current` | Print current playback status (exits non-zero if no daemon is running) |
| `--json`, `-j` | JSON output for status (`--status --json`) |
| `--volume <0-100>` | Set volume percentage |
| `--volume-up [STEP]` / `--volume-down [STEP]` | Adjust volume (default 5%) |
| `--seek <SECS>` | Seek to absolute position |
| `--seek-forward [SECS]` / `--seek-backward [SECS]` | Seek relative (default 5 s) |
| `--shuffle` | Toggle shuffle |
| `--repeat` | Cycle repeat mode (off → queue → track) |
| `--like` / `--dislike` | Like / dislike the currently playing track |
| `--mini` | Start the TUI in compact mini-player mode |
| `--completions <bash\|zsh\|fish>` | Generate shell completions |
| `-q`, `--quit` | Stop the daemon |
| `-v`, `--version` | Show version info |
| `-h`, `--help` | Show help |

## Configuration & files

Settings are stored as JSON in the platform config directory (Linux: `~/.config/deezer-tui/config.json`, Windows: `%APPDATA%\deezer-tui\deezer-tui\config\config.json`, using the `directories` crate on macOS).

| Option (`config.json`) | Purpose |
|------------------------|---------|
| `arl`, `profiles`, `active_profile` | Saved Deezer ARL token and multi-profile accounts |
| `quality` | Audio quality (`MP3_64`, `MP3_128`, `MP3_320`, `FLAC`) |
| `volume` | Playback volume (0.0–1.0, default 0.8) |
| `theme`, `bg_transparency`, `language` | Theme, transparency and UI language (`en`, `fr`, `es`, `pt`, `de`) |
| `vim_keys` | Enable vim-style `h`/`j`/`k`/`l` navigation keys (disabled by default) |
| `sort_order` | Default track order: `date_desc`, `date_asc` or `api` |
| `equalizer` | 10-band equalizer settings and custom curves |
| `crossfade_secs`, `playback_speed`, `balance`, `mono`, `normalize_audio` | Audio playback controls (crossfade 0–12 s, speed 0.5–2.0, balance −1..1) |
| `output_device`, `low_data` | Preferred output device and low-data mode |
| `cache_ttl_secs`, `prebuffer_bytes`, `cdn_backoff_secs` | API cache TTL, prebuffer size and network retry backoff |
| `sleep_timer` | Active sleep timer (set with `ctl sleep`) |
| `offline_auto_sync`, `offline_max_bytes` | Playlist auto-sync at launch and offline storage budget (default 2 GiB) |
| `skip_update_check`, `last_update_check` | Update-check preferences and timestamp |

Data files:

- **Config directory**: `config.json`, `background_state.json` (last playback state)
- **Data directory**: `offline/` (downloaded tracks and `index.json`), `blocked.json` (local Flow blocklist), `stats.jsonl` (local listening statistics)
- **Cache directory**: `api_cache.json` (API response cache), temporary stream files, and logs (`deezer-daemon.log`, `deezer-tui.log`) when `RUST_LOG` is set

## In action

Simple search
![search](assets/search.gif)

Theme selection
![themes](assets/themes.gif)

Artist page
![artist](assets/artist.gif)

## Build on your system

First install (Debian/Ubuntu example)
```bash
sudo apt install pkg-config
sudo apt install libasound2-dev
curl https://sh.rustup.rs -sSf | sh
source ~/.bashrc
```

On macOS install Rust via rustup; on Windows install Rust via rustup and build natively (or use WSL2).

Build
```bash
cargo build --release
```

### Cargo features

| Feature | Default | Description |
|---------|---------|-------------|
| *(none)* | yes | Standard build (daemon, TUI, MPRIS on Linux, SMTC on Windows) |
| `discord` | no | Discord Rich Presence. Set the client ID in `DEEZER_DISCORD_CLIENT_ID` before launching; without it Discord Rich Presence stays disabled |

Build with Discord Rich Presence:
```bash
cargo build --release --features discord
```

## Made with our brave Claude Code

And drived by human goods ideas.

To be honest, I am not a Rust developer :p. Rust was a good match for this project 👍.

[Caveman](https://github.com/juliusbrussee/caveman) is used to compress CLAUDE.md prompt, saving some session tokens.

## Other goods projects

Deezer players
* https://github.com/aunetx/deezer-linux - Deezer desktop app packaged into a webview
* https://github.com/yne/dzr - Deezer music from command line
* https://github.com/Minuga-RC/deezer-tui - another good TUI for Deezer
* https://gitlab.com/ColinDuquesnoy/MellowPlayer - Deezer desktop app packaged into a webview

Terminal audio players
* https://github.com/tramhao/termusic
* https://musikcube.com/
* https://github.com/timdubbins/tap
* https://github.com/ravachol/kew
* https://www.kariliq.nl/siren/
* https://github.com/raziman18/gomu
* https://github.com/dhulihan/grump
* https://github.com/Kingtous/RustPlayer

## License

WTFPL — see the `license` field in `Cargo.toml`.
