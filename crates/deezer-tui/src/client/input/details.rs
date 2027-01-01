use super::super::*;

impl Client {
    /// Handle key events when an overlay is open.
    pub(super) fn handle_overlay_key(&mut self, key: KeyEvent) -> KeyAction {
        // Backspace navigates the view history unless a text field active.
        if key.code == KeyCode::Backspace && !self.view.is_text_input_active() {
            return self.nav_history_back();
        }
        let vim_keys = self.view.vim_keys;
        let overlay = self.view.overlay.as_mut().unwrap();
        match overlay {
            Overlay::Help { scroll } => {
                match key.code {
                    KeyCode::Esc | KeyCode::Enter | KeyCode::Char('?') => {
                        self.view.pop_overlay();
                    }
                    code if ViewState::nav_down(code, vim_keys) => {
                        *scroll += 1;
                    }
                    code if ViewState::nav_up(code, vim_keys) => {
                        *scroll = scroll.saturating_sub(1);
                    }
                    _ => {}
                }
                KeyAction::Continue
            }
            Overlay::Info { scroll } => {
                // Scrolls the release notes; the draw pass clamps the offset.
                let page = crate::ui::popup::RELEASE_NOTES_HEIGHT as usize;
                match key.code {
                    KeyCode::Esc | KeyCode::Char('q') | KeyCode::Enter | KeyCode::Char('i') => {
                        self.view.pop_overlay();
                    }
                    code if ViewState::nav_down(code, vim_keys) => *scroll += 1,
                    code if ViewState::nav_up(code, vim_keys) => {
                        *scroll = scroll.saturating_sub(1);
                    }
                    KeyCode::PageDown => *scroll += page,
                    KeyCode::PageUp => *scroll = scroll.saturating_sub(page),
                    KeyCode::Home => *scroll = 0,
                    KeyCode::End => *scroll = usize::MAX,
                    _ => {}
                }
                KeyAction::Continue
            }
            Overlay::Settings { selected } => {
                const SETTINGS_COUNT: usize = 10;
                match key.code {
                    KeyCode::Esc | KeyCode::Char('q') => {
                        self.view.pop_overlay();
                    }
                    code if ViewState::nav_up(code, vim_keys) => {
                        *selected = selected.saturating_sub(1);
                    }
                    code if ViewState::nav_down(code, vim_keys) => {
                        *selected = (*selected + 1).min(SETTINGS_COUNT - 1);
                    }
                    KeyCode::Left | KeyCode::Right | KeyCode::Char(' ') if *selected == 6 => {
                        self.view.vim_keys = !self.view.vim_keys;
                        let _ = Config::update(|c| c.vim_keys = self.view.vim_keys);
                    }
                    KeyCode::Enter => {
                        match *selected {
                            0 => {
                                // Keyboard shortcuts
                                self.view.push_overlay(Overlay::Help { scroll: 0 });
                                return KeyAction::Continue;
                            }
                            1 => {
                                // Themes
                                let current = Theme::current();
                                self.view.prev_theme = Some(current);
                                let idx =
                                    ThemeId::ALL.iter().position(|&t| t == current).unwrap_or(0);
                                self.view
                                    .push_overlay(Overlay::ThemePicker { selected: idx });
                                return KeyAction::Continue;
                            }
                            2 => {
                                // Audio quality
                                let current = self.view.quality;
                                let idx = AudioQuality::ALL
                                    .iter()
                                    .position(|&q| q == current)
                                    .unwrap_or(1);
                                self.view
                                    .push_overlay(Overlay::QualityPicker { selected: idx });
                                return KeyAction::Continue;
                            }
                            3 => {
                                // Equalizer
                                self.view.push_overlay(Overlay::Equalizer { column: 1 });
                                return KeyAction::Continue;
                            }
                            4 => {
                                // Audio settings (speed, balance, crossfade, mono, normalize, device)
                                self.view.push_overlay(Overlay::Audio { selected: 0 });
                                return KeyAction::Continue;
                            }
                            5 => {
                                // Language
                                let current = i18n::current_locale();
                                let idx =
                                    Locale::ALL.iter().position(|&l| l == current).unwrap_or(0);
                                self.view
                                    .push_overlay(Overlay::LanguagePicker { selected: idx });
                                return KeyAction::Continue;
                            }
                            6 => {
                                // Vim navigation keys toggle
                                self.view.vim_keys = !self.view.vim_keys;
                                let _ = Config::update(|c| c.vim_keys = self.view.vim_keys);
                                return KeyAction::Continue;
                            }
                            7 => {
                                // Logout
                                self.view.pop_overlay();
                                return KeyAction::SendCommand(Command::Logout);
                            }
                            8 => {
                                // Send to background
                                return KeyAction::Detach;
                            }
                            9 => {
                                // Quit
                                return KeyAction::Quit;
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }
                // Also close on Ctrl+O
                if key.code == KeyCode::Char('o') && key.modifiers.contains(KeyModifiers::CONTROL) {
                    self.view.pop_overlay();
                }
                KeyAction::Continue
            }
            Overlay::LanguagePicker { selected } => {
                let count = Locale::ALL.len();
                match key.code {
                    KeyCode::Esc | KeyCode::Char('q') => {
                        self.view.pop_overlay();
                    }
                    code if ViewState::nav_up(code, vim_keys) => {
                        *selected = selected.saturating_sub(1);
                    }
                    code if ViewState::nav_down(code, vim_keys) => {
                        *selected = (*selected + 1).min(count - 1);
                    }
                    KeyCode::Enter => {
                        let locale = Locale::ALL[*selected];
                        i18n::set(locale);
                        let _ = Config::update(|c| c.language = Some(locale.as_str().to_string()));
                        self.view.pop_overlay();
                    }
                    _ => {}
                }
                KeyAction::Continue
            }
            Overlay::Equalizer { column } => {
                let col = *column;
                let mut eq = self.view.equalizer.clone();
                // Gain of the focused column, and a setter writing it back.
                let current = match col.checked_sub(1) {
                    Some(band) => eq.gains[band],
                    None => eq.preamp,
                }
                .round();
                let set = |eq: &mut EqSettings, db: f32| match col.checked_sub(1) {
                    Some(band) => eq.set_gain(band, db),
                    None => eq.set_preamp(db),
                };
                match key.code {
                    KeyCode::Esc | KeyCode::Char('q') => {
                        self.view.pop_overlay();
                        return KeyAction::Continue;
                    }
                    code if ViewState::nav_left(code, vim_keys) => {
                        *column = col.saturating_sub(1);
                        return KeyAction::Continue;
                    }
                    code if ViewState::nav_right(code, vim_keys) => {
                        *column = (col + 1).min(EQ_BAND_COUNT);
                        return KeyAction::Continue;
                    }
                    code if ViewState::nav_up(code, vim_keys) => {
                        set(&mut eq, current + 1.0);
                        eq.enabled = true;
                    }
                    code if ViewState::nav_down(code, vim_keys) => {
                        set(&mut eq, current - 1.0);
                        eq.enabled = true;
                    }
                    KeyCode::Char('0') => {
                        set(&mut eq, 0.0);
                    }
                    KeyCode::Char(' ') | KeyCode::Enter => {
                        eq.enabled = !eq.enabled;
                    }
                    KeyCode::Char('p') | KeyCode::Char('P') => {
                        let presets = EqPreset::ALL;
                        let n = presets.len();
                        // From `Custom` (not in the list), `p` starts at the first preset.
                        let next = match presets.iter().position(|&p| p == eq.preset) {
                            Some(i) if key.code == KeyCode::Char('P') => (i + n - 1) % n,
                            Some(i) => (i + 1) % n,
                            None => 0,
                        };
                        eq.apply_preset(presets[next]);
                        eq.enabled = true;
                    }
                    KeyCode::Char('s') => {
                        let input = eq.custom_name.clone().unwrap_or_default();
                        let cursor = input.len();
                        self.view
                            .push_overlay(Overlay::EqSaveName { input, cursor });
                        return KeyAction::Continue;
                    }
                    KeyCode::Char('c') => {
                        if eq.custom_presets.is_empty() {
                            return KeyAction::Continue;
                        }
                        let next = eq
                            .custom_name
                            .as_ref()
                            .and_then(|name| eq.custom_presets.iter().position(|c| &c.name == name))
                            .map(|i| (i + 1) % eq.custom_presets.len())
                            .unwrap_or(0);
                        let curve = eq.custom_presets[next].clone();
                        eq.apply_custom(&curve);
                        eq.enabled = true;
                    }
                    KeyCode::Char('y') => {
                        let curve = CustomEqCurve {
                            name: eq.custom_name.clone().unwrap_or_else(|| eq.active_label()),
                            gains: eq.gains,
                            preamp: eq.preamp,
                        };
                        let result = serde_json::to_string(&curve)
                            .map_err(|e| e.to_string())
                            .and_then(|json| {
                                arboard::Clipboard::new()
                                    .and_then(|mut cb| cb.set_text(json))
                                    .map_err(|e| e.to_string())
                            });
                        self.view.toast = Some(match result {
                            Ok(()) => Toast::new(t().eq_exported.into(), Duration::from_secs(2)),
                            Err(e) => Toast::error(
                                format!("Clipboard error: {e}"),
                                Duration::from_secs(3),
                            ),
                        });
                        return KeyAction::Continue;
                    }
                    KeyCode::Char('i') => {
                        let text = match arboard::Clipboard::new()
                            .and_then(|mut cb| cb.get_text())
                            .map_err(|e| e.to_string())
                        {
                            Ok(text) => text,
                            Err(_) => {
                                self.view.toast = Some(Toast::error(
                                    t().eq_import_error.into(),
                                    Duration::from_secs(3),
                                ));
                                return KeyAction::Continue;
                            }
                        };
                        let mut curve = match serde_json::from_str::<CustomEqCurve>(text.trim()) {
                            Ok(curve) => curve,
                            Err(_) => {
                                self.view.toast = Some(Toast::error(
                                    t().eq_import_error.into(),
                                    Duration::from_secs(3),
                                ));
                                return KeyAction::Continue;
                            }
                        };
                        let name = curve.name.trim().to_string();
                        if name.is_empty() {
                            self.view.toast = Some(Toast::error(
                                t().eq_import_error.into(),
                                Duration::from_secs(3),
                            ));
                            return KeyAction::Continue;
                        }
                        curve.name = name;
                        eq.custom_presets.retain(|c| c.name != curve.name);
                        eq.custom_presets.push(curve.clone());
                        eq.apply_custom(&curve);
                        eq.enabled = true;
                        self.view.toast =
                            Some(Toast::new(t().eq_imported.into(), Duration::from_secs(2)));
                    }
                    // Volume, next/prev, shuffle, repeat, like keep working
                    // (Space stays the EQ on/off toggle above).
                    code => {
                        return self
                            .player_control_action(code)
                            .unwrap_or(KeyAction::Continue)
                    }
                }
                // Optimistic update so the bars move before the daemon's snapshot.
                self.view.equalizer = eq.clone();
                KeyAction::SendCommand(Command::SetEqualizer { settings: eq })
            }
            Overlay::QualityPicker { selected } => {
                let count = AudioQuality::ALL.len();
                match key.code {
                    KeyCode::Esc | KeyCode::Char('q') => {
                        self.view.pop_overlay();
                    }
                    code if ViewState::nav_up(code, vim_keys) => {
                        *selected = selected.saturating_sub(1);
                    }
                    code if ViewState::nav_down(code, vim_keys) => {
                        *selected = (*selected + 1).min(count - 1);
                    }
                    KeyCode::Enter => {
                        let quality = AudioQuality::ALL[*selected];
                        self.view.pop_overlay();
                        return KeyAction::SendCommand(Command::SetQuality { quality });
                    }
                    _ => {}
                }
                KeyAction::Continue
            }
            Overlay::AlbumDetail { .. } => self.handle_album_detail_key(key),
            Overlay::ArtistDetail => self.handle_artist_detail_key(key),
            Overlay::PlaylistDetail { .. } => self.handle_playlist_detail_key(key),
            Overlay::ShowDetail { .. } => self.handle_show_detail_key(key),
            Overlay::GenreDetail { .. } => self.handle_genre_detail_key(key),
            Overlay::WaitingList { .. } => self.handle_waiting_list_key(key),
            Overlay::Lyrics { .. } => self.handle_lyrics_key(key),
            Overlay::Visualizer => self.handle_visualizer_key(key),
            Overlay::OfflineDetail { .. } => self.handle_offline_detail_key(key),
            Overlay::ThemePicker { selected } => {
                let count = ThemeId::ALL.len();
                match key.code {
                    KeyCode::Esc | KeyCode::Char('q') => {
                        // Restore previous theme if cancelled, save transparency, go back to settings
                        if let Some(prev) = self.view.prev_theme.take() {
                            Theme::set(prev);
                        }
                        let _ = Config::update(|c| c.bg_transparency = Theme::transparency());
                        self.view.pop_overlay();
                    }
                    code if ViewState::nav_up(code, vim_keys) => {
                        *selected = selected.saturating_sub(1);
                        Theme::set(ThemeId::ALL[*selected]);
                    }
                    code if ViewState::nav_down(code, vim_keys) => {
                        *selected = (*selected + 1).min(count - 1);
                        Theme::set(ThemeId::ALL[*selected]);
                    }
                    KeyCode::Left => {
                        // Transparency is a toggle: knob left = off.
                        Theme::set_transparency(0);
                    }
                    KeyCode::Right => {
                        // Transparency is a toggle: knob right = on.
                        Theme::set_transparency(100);
                    }
                    KeyCode::Enter => {
                        // Confirm selection, save theme + transparency to config, back to settings
                        self.view.prev_theme = None;
                        let theme_id = ThemeId::ALL[*selected];
                        let _ = Config::update(|c| {
                            c.theme = Some(theme_id.as_str().to_string());
                            c.bg_transparency = Theme::transparency();
                        });
                        self.view.pop_overlay();
                    }
                    _ => {}
                }
                KeyAction::Continue
            }
            Overlay::UpdateAvailable {
                version,
                download_url,
                selected,
            } => {
                const UPDATE_OPTIONS: usize = 3;
                match key.code {
                    KeyCode::Esc => {
                        self.view.pop_overlay();
                    }
                    code if ViewState::nav_up(code, vim_keys) => {
                        *selected = selected.saturating_sub(1);
                    }
                    code if ViewState::nav_down(code, vim_keys) => {
                        *selected = (*selected + 1).min(UPDATE_OPTIONS - 1);
                    }
                    KeyCode::Enter => match *selected {
                        0 => {
                            let ver = version.clone();
                            let url = download_url.clone();
                            return KeyAction::PerformUpdate {
                                version: ver,
                                download_url: url,
                            };
                        }
                        1 => {
                            // "Later" — dismiss for this session
                            self.view.pop_overlay();
                        }
                        2 => {
                            // "Never ask again" — persist to config
                            let _ = Config::update(|c| c.skip_update_check = true);
                            self.view.pop_overlay();
                        }
                        _ => {}
                    },
                    _ => {}
                }
                KeyAction::Continue
            }
            Overlay::Updating { .. } => {
                // Ignore all keys while update is in progress
                KeyAction::Continue
            }
            Overlay::Audio { selected } => {
                let sel = *selected;
                let mut audio = self.view.audio.clone();
                let devices_count = self.view.output_devices.len() + 1; // + system default
                match key.code {
                    KeyCode::Esc | KeyCode::Char('q') => {
                        self.view.pop_overlay();
                        return KeyAction::Continue;
                    }
                    code if ViewState::nav_up(code, vim_keys) => {
                        *selected = sel.saturating_sub(1);
                        return KeyAction::Continue;
                    }
                    code if ViewState::nav_down(code, vim_keys) => {
                        *selected = (sel + 1).min(10);
                        return KeyAction::Continue;
                    }
                    KeyCode::Left | KeyCode::Right if sel <= 2 || sel == 5 || sel >= 7 => {
                        let delta: f32 = if key.code == KeyCode::Right {
                            1.0
                        } else {
                            -1.0
                        };
                        match sel {
                            0 => {
                                audio.crossfade_secs =
                                    (audio.crossfade_secs + delta * 0.5).clamp(0.0, 12.0)
                            }
                            1 => {
                                audio.playback_speed =
                                    (audio.playback_speed + delta * 0.05).clamp(0.5, 2.0)
                            }
                            2 => audio.balance = (audio.balance + delta * 0.1).clamp(-1.0, 1.0),
                            5 => {
                                // Cycle output device: system default, then available devices
                                let current = self.view.output_device.clone();
                                let mut options: Vec<Option<String>> = vec![None];
                                options.extend(self.view.output_devices.iter().cloned().map(Some));
                                let idx = options.iter().position(|d| *d == current).unwrap_or(0);
                                let next = (idx + 1) % devices_count.max(1);
                                let device = options.get(next).cloned().flatten();
                                self.view.output_device = device.clone();
                                return KeyAction::SendCommand(Command::SetOutputDevice { device });
                            }
                            7 => {
                                let step = 30i64 * delta as i64;
                                audio.cache_ttl_secs =
                                    (audio.cache_ttl_secs as i64 + step).clamp(0, 24 * 3600) as u64;
                            }
                            8 => {
                                let step = 32 * 1024i64 * delta as i64;
                                audio.prebuffer_bytes = (audio.prebuffer_bytes as i64 + step)
                                    .clamp(16 * 1024, 4 * 1024 * 1024)
                                    as usize;
                            }
                            9 => {
                                let step = 5i64 * delta as i64;
                                audio.cdn_backoff_secs =
                                    (audio.cdn_backoff_secs as i64 + step).clamp(1, 300) as u64;
                            }
                            10 => {
                                let step = 256i64 * 1024 * 1024 * delta as i64;
                                audio.offline_max_bytes = (audio.offline_max_bytes as i64 + step)
                                    .clamp(1024 * 1024, 1024 * 1024 * 1024 * 1024)
                                    as u64;
                            }
                            _ => {}
                        }
                        self.view.audio = audio.clone();
                        return KeyAction::SendCommand(Command::SetAudioSettings {
                            settings: audio,
                        });
                    }
                    KeyCode::Left | KeyCode::Right | KeyCode::Enter | KeyCode::Char(' ')
                        if sel == 6 =>
                    {
                        audio.low_data = !audio.low_data;
                        self.view.audio = audio.clone();
                        return KeyAction::SendCommand(Command::SetAudioSettings {
                            settings: audio,
                        });
                    }
                    KeyCode::Enter | KeyCode::Char(' ') if sel == 3 => {
                        audio.mono = !audio.mono;
                        self.view.audio = audio.clone();
                        return KeyAction::SendCommand(Command::SetAudioSettings {
                            settings: audio,
                        });
                    }
                    KeyCode::Enter | KeyCode::Char(' ') if sel == 4 => {
                        audio.normalize_audio = !audio.normalize_audio;
                        self.view.audio = audio.clone();
                        return KeyAction::SendCommand(Command::SetAudioSettings {
                            settings: audio,
                        });
                    }
                    _ => {}
                }
                KeyAction::Continue
            }
            Overlay::SaveQueueName { input, cursor } => {
                match key.code {
                    KeyCode::Esc => self.view.pop_overlay(),
                    KeyCode::Backspace => {
                        if *cursor > 0 && *cursor <= input.len() {
                            input.remove(*cursor - 1);
                            *cursor -= 1;
                        }
                    }
                    KeyCode::Left => *cursor = cursor.saturating_sub(1),
                    KeyCode::Right => *cursor = (*cursor + 1).min(input.len()),
                    KeyCode::Char(c) => {
                        input.insert(*cursor, c);
                        *cursor += 1;
                    }
                    KeyCode::Enter => {
                        let title = input.trim().to_string();
                        if !title.is_empty() {
                            self.view.pop_overlay();
                            return KeyAction::SendCommand(Command::SaveQueueAsPlaylist { title });
                        }
                    }
                    _ => {}
                }
                KeyAction::Continue
            }
            Overlay::EqSaveName { input, cursor } => {
                match key.code {
                    KeyCode::Esc => self.view.pop_overlay(),
                    KeyCode::Enter => {
                        let name = input.trim().to_string();
                        if !name.is_empty() {
                            let mut eq = self.view.equalizer.clone();
                            eq.save_current_as_custom(name);
                            self.view.equalizer = eq.clone();
                            self.view.pop_overlay();
                            return KeyAction::SendCommand(Command::SetEqualizer { settings: eq });
                        }
                    }
                    KeyCode::Backspace => {
                        if *cursor > 0 && *cursor <= input.len() {
                            input.remove(*cursor - 1);
                            *cursor -= 1;
                        }
                    }
                    KeyCode::Left => *cursor = cursor.saturating_sub(1),
                    KeyCode::Right => *cursor = (*cursor + 1).min(input.len()),
                    KeyCode::Char(c) => {
                        input.insert(*cursor, c);
                        *cursor += 1;
                    }
                    _ => {}
                }
                KeyAction::Continue
            }
            Overlay::ImportPlaylistPath { input, cursor } => {
                match key.code {
                    KeyCode::Esc => self.view.pop_overlay(),
                    KeyCode::Backspace => {
                        if *cursor > 0 && *cursor <= input.len() {
                            input.remove(*cursor - 1);
                            *cursor -= 1;
                        }
                    }
                    KeyCode::Left => *cursor = cursor.saturating_sub(1),
                    KeyCode::Right => *cursor = (*cursor + 1).min(input.len()),
                    KeyCode::Char(c) => {
                        input.insert(*cursor, c);
                        *cursor += 1;
                    }
                    KeyCode::Enter => {
                        let path = input.trim().to_string();
                        if !path.is_empty() {
                            self.view.pop_overlay();
                            return KeyAction::SendCommand(Command::ImportPlaylistFile { path });
                        }
                    }
                    _ => {}
                }
                KeyAction::Continue
            }
        }
    }

    /// Handle key events in the offline album/playlist detail modal.
    fn handle_offline_detail_key(&mut self, key: KeyEvent) -> KeyAction {
        let (playlist, index, selected) = match self.view.overlay {
            Some(Overlay::OfflineDetail {
                playlist,
                index,
                selected,
            }) => (playlist, index, selected),
            _ => return KeyAction::Continue,
        };

        // Filter typing mode swallows most keys.
        if self.view.offline_detail_filter_typing {
            match key.code {
                KeyCode::Esc => {
                    self.view.offline_detail_filter_typing = false;
                    self.view.offline_detail_filter_input.clear();
                    self.set_offline_detail_selected(0);
                }
                KeyCode::Enter => self.view.offline_detail_filter_typing = false,
                KeyCode::Char(c) => {
                    self.view.offline_detail_filter_input.push(c);
                    self.set_offline_detail_selected(0);
                }
                KeyCode::Backspace => {
                    self.view.offline_detail_filter_input.pop();
                    self.set_offline_detail_selected(0);
                }
                _ => {}
            }
            return KeyAction::Continue;
        }

        let tracks: Vec<(usize, String)> = self
            .view
            .offline_detail_tracks(playlist, index)
            .iter()
            .map(|(i, t)| (*i, t.track_id.clone()))
            .collect();

        match key.code {
            KeyCode::Esc => {
                self.view.offline_detail_filter_input.clear();
                self.view.pop_overlay();
                KeyAction::Continue
            }
            KeyCode::Char('/') => {
                self.view.offline_detail_filter_typing = true;
                self.view.offline_detail_filter_input.clear();
                self.set_offline_detail_selected(0);
                KeyAction::Continue
            }
            code if self.view.is_nav_up(code) => {
                self.set_offline_detail_selected(selected.saturating_sub(1));
                KeyAction::Continue
            }
            code if self.view.is_nav_down(code) => {
                let max = tracks.len().saturating_sub(1);
                self.set_offline_detail_selected((selected + 1).min(max));
                KeyAction::Continue
            }
            KeyCode::Enter => {
                let Some((track_index, _)) = tracks.get(selected) else {
                    return KeyAction::Continue;
                };
                if playlist {
                    let Some(p) = self.view.offline_playlists.get(index) else {
                        return KeyAction::Continue;
                    };
                    KeyAction::SendCommand(Command::PlayOfflinePlaylist {
                        playlist_id: p.playlist_id.clone(),
                        track_index: *track_index,
                    })
                } else {
                    let Some(a) = self.view.offline_albums.get(index) else {
                        return KeyAction::Continue;
                    };
                    KeyAction::SendCommand(Command::PlayOfflineAlbum {
                        album_id: a.album_id.clone(),
                        track_index: *track_index,
                    })
                }
            }
            KeyCode::Char('x') => {
                if let Some((track_index, _)) = tracks.get(selected) {
                    let track = if playlist {
                        self.view
                            .offline_playlists
                            .get(index)
                            .and_then(|p| p.tracks.get(*track_index))
                    } else {
                        self.view
                            .offline_albums
                            .get(index)
                            .and_then(|a| a.tracks.get(*track_index))
                    };
                    if let Some(track) = track.cloned() {
                        self.view.popup = Some(PopupMenu::remove_offline_only(PopupTarget::Track(
                            Box::new(track),
                        )));
                    }
                }
                KeyAction::Continue
            }
            // Player controls (play/pause, prev/next, shuffle, repeat,
            // volume) stay active while this overlay is open.
            other => self
                .player_control_action(other)
                .unwrap_or(KeyAction::Continue),
        }
    }

    /// Handle key events in the album detail overlay.
    fn handle_album_detail_key(&mut self, key: KeyEvent) -> KeyAction {
        // x: context menu for focused track
        if key.code == KeyCode::Char('x') {
            if let Some(ref detail) = self.view.album_detail {
                if let Some(track) = detail.tracks.get(self.view.album_detail_selected).cloned() {
                    let is_fav = self.view.is_track_favorite(&track.track_id);
                    self.view.popup = Some(PopupMenu::full(track, is_fav));
                }
            }
            return KeyAction::Continue;
        }
        // f / L / l: toggle favorite for focused track
        if key.code == KeyCode::Char('f')
            || key.code == KeyCode::Char('L')
            || (key.code == KeyCode::Char('l') && !self.view.vim_keys)
        {
            if let Some(ref detail) = self.view.album_detail {
                if let Some(track) = detail.tracks.get(self.view.album_detail_selected) {
                    let track_id = track.track_id.clone();
                    return self.toggle_track_favorite(&track_id);
                }
            }
            return KeyAction::Continue;
        }
        match key.code {
            KeyCode::Esc => {
                self.view.pop_overlay();
                KeyAction::Continue
            }
            code if self.view.is_nav_left(code) => {
                if self.view.album_detail_left_scrollable {
                    self.view.album_detail_left_focused = true;
                }
                KeyAction::Continue
            }
            code if self.view.is_nav_right(code) => {
                self.view.album_detail_left_focused = false;
                KeyAction::Continue
            }
            code if self.view.is_nav_up(code) => {
                if self.view.album_detail_left_focused {
                    self.view.album_detail_left_scroll =
                        self.view.album_detail_left_scroll.saturating_sub(1);
                } else {
                    self.view.album_detail_selected =
                        self.view.album_detail_selected.saturating_sub(1);
                }
                KeyAction::Continue
            }
            code if self.view.is_nav_down(code) => {
                if self.view.album_detail_left_focused {
                    self.view.album_detail_left_scroll =
                        self.view.album_detail_left_scroll.saturating_add(1);
                } else if let Some(ref detail) = self.view.album_detail {
                    if !detail.tracks.is_empty() {
                        self.view.album_detail_selected =
                            (self.view.album_detail_selected + 1).min(detail.tracks.len() - 1);
                    }
                }
                KeyAction::Continue
            }
            KeyCode::Enter => {
                if self.view.album_detail_left_focused {
                    KeyAction::Continue
                } else {
                    let index = self.view.album_detail_selected;
                    KeyAction::SendCommand(Command::PlayFromAlbum { index })
                }
            }
            KeyCode::Char('t') => {
                if let Some(ref detail) = self.view.album_detail {
                    if let Some(track) = detail.tracks.get(self.view.album_detail_selected) {
                        if let Some(ref artist_id) = track.artist_id {
                            let artist_id = artist_id.clone();
                            self.view.push_overlay(Overlay::ArtistDetail);
                            self.view.artist_detail_selected = 0;
                            return KeyAction::SendCommand(Command::GetArtistDetail { artist_id });
                        }
                    }
                }
                KeyAction::Continue
            }
            KeyCode::Char('d') => {
                if let Some(ref detail) = self.view.album_detail {
                    let album_id = detail.album_id.clone();
                    KeyAction::SendCommand(Command::DownloadAlbumOffline { album_id })
                } else {
                    KeyAction::Continue
                }
            }
            // Open waiting list on top of album detail
            KeyCode::Char('w') => {
                self.view.push_overlay(Overlay::WaitingList { selected: 0 });
                KeyAction::Continue
            }
            // Reload this album from the API, bypassing caches.
            KeyCode::Char('r') => {
                if let Some(ref detail) = self.view.album_detail {
                    let album_id = detail.album_id.clone();
                    return KeyAction::SendCommand(Command::InvalidateCache {
                        target: crate::protocol::RefreshTarget::Album { album_id },
                    });
                }
                KeyAction::Continue
            }
            // Player controls (play/pause, prev/next, shuffle, repeat,
            // volume) stay active while this overlay is open.
            other => self
                .player_control_action(other)
                .unwrap_or(KeyAction::Continue),
        }
    }

    /// Handle key events in the artist detail overlay.
    fn handle_artist_detail_key(&mut self, key: KeyEvent) -> KeyAction {
        // x: context menu for focused track
        if key.code == KeyCode::Char('x') {
            if self.view.artist_detail_sub_tab == ArtistSubTab::TopTracks {
                if let Some(ref detail) = self.view.artist_detail {
                    if let Some(track) = detail
                        .top_tracks
                        .get(self.view.artist_detail_selected)
                        .cloned()
                    {
                        let is_fav = self.view.is_track_favorite(&track.track_id);
                        self.view.popup = Some(PopupMenu::full(track, is_fav));
                    }
                }
            }
            return KeyAction::Continue;
        }
        // f / L / l: toggle favorite for focused track or artist
        if key.code == KeyCode::Char('f')
            || key.code == KeyCode::Char('L')
            || (key.code == KeyCode::Char('l') && !self.view.vim_keys)
        {
            if self.view.artist_detail_sub_tab == ArtistSubTab::TopTracks {
                if let Some(ref detail) = self.view.artist_detail {
                    if let Some(track) = detail.top_tracks.get(self.view.artist_detail_selected) {
                        let track_id = track.track_id.clone();
                        return self.toggle_track_favorite(&track_id);
                    }
                }
            } else if self.view.artist_detail_sub_tab == ArtistSubTab::Similar {
                if let Some(ref detail) = self.view.artist_detail {
                    if let Some(artist) =
                        detail.similar_artists.get(self.view.artist_detail_selected)
                    {
                        let is_fav = self.view.is_artist_favorite(&artist.artist_id);
                        let cmd = if is_fav {
                            Command::RemoveFavoriteArtist {
                                artist_id: artist.artist_id.clone(),
                            }
                        } else {
                            Command::AddFavoriteArtist {
                                artist_id: artist.artist_id.clone(),
                            }
                        };
                        return KeyAction::SendCommand(cmd);
                    }
                }
            }
            return KeyAction::Continue;
        }
        match key.code {
            KeyCode::Esc => {
                self.view.pop_overlay();
                KeyAction::Continue
            }
            // Switch sub-tab with h/l; left panel is a virtual tab before TopTracks
            code if self.view.is_nav_left(code) => {
                if self.view.artist_detail_left_focused {
                    // Already on left panel, nothing to do
                } else if self.view.artist_detail_sub_tab == ArtistSubTab::TopTracks
                    && self.view.artist_detail_left_scrollable
                {
                    // Step into left panel only if it has scrollable content
                    self.view.artist_detail_left_focused = true;
                } else {
                    self.view.artist_detail_sub_tab = self.view.artist_detail_sub_tab.prev();
                    self.view.artist_detail_selected = 0;
                }
                KeyAction::Continue
            }
            code if self.view.is_nav_right(code) => {
                if self.view.artist_detail_left_focused {
                    // Step out of left panel into TopTracks
                    self.view.artist_detail_left_focused = false;
                    self.view.artist_detail_sub_tab = ArtistSubTab::TopTracks;
                    self.view.artist_detail_selected = 0;
                } else {
                    self.view.artist_detail_sub_tab = self.view.artist_detail_sub_tab.next();
                    self.view.artist_detail_selected = 0;
                }
                KeyAction::Continue
            }
            code if self.view.is_nav_up(code) => {
                if self.view.artist_detail_left_focused {
                    self.view.artist_detail_left_scroll =
                        self.view.artist_detail_left_scroll.saturating_sub(1);
                } else {
                    self.view.artist_detail_selected =
                        self.view.artist_detail_selected.saturating_sub(1);
                }
                KeyAction::Continue
            }
            code if self.view.is_nav_down(code) => {
                if self.view.artist_detail_left_focused {
                    self.view.artist_detail_left_scroll =
                        self.view.artist_detail_left_scroll.saturating_add(1);
                } else {
                    let count = self.artist_detail_list_len();
                    if count > 0 {
                        self.view.artist_detail_selected =
                            (self.view.artist_detail_selected + 1).min(count - 1);
                    }
                }
                KeyAction::Continue
            }
            KeyCode::Enter => {
                let sub_tab = self.view.artist_detail_sub_tab;
                let index = self.view.artist_detail_selected;
                if sub_tab == ArtistSubTab::TopTracks {
                    KeyAction::SendCommand(Command::PlayFromArtist { index })
                } else if sub_tab == ArtistSubTab::Similar {
                    // Open the artist detail for the selected similar artist
                    if let Some(ref detail) = self.view.artist_detail {
                        if let Some(artist) = detail.similar_artists.get(index) {
                            let artist_id = artist.artist_id.clone();
                            self.view.set_nav_overlay(Overlay::ArtistDetail);
                            self.view.artist_detail_selected = 0;
                            self.view.artist_detail_sub_tab = ArtistSubTab::TopTracks;
                            self.view.artist_detail_left_scroll = 0;
                            self.view.artist_detail_left_focused = false;
                            return KeyAction::SendCommand(Command::GetArtistDetail { artist_id });
                        }
                    }
                    KeyAction::Continue
                } else {
                    // Open the album detail for the selected album entry
                    if let Some(ref detail) = self.view.artist_detail {
                        let albums = detail.albums_for_tab(sub_tab);
                        if let Some(album) = albums.get(index) {
                            let album_id = album.album_id.clone();
                            self.view
                                .push_overlay(Overlay::AlbumDetail { from_artist: false });
                            self.view.album_detail_selected = 0;
                            return KeyAction::SendCommand(Command::GetAlbumDetail { album_id });
                        }
                    }
                    KeyAction::Continue
                }
            }
            // Open waiting list on top of artist detail
            KeyCode::Char('w') => {
                self.view.push_overlay(Overlay::WaitingList { selected: 0 });
                KeyAction::Continue
            }
            // Reload this artist from the API, bypassing caches.
            KeyCode::Char('r') => {
                if let Some(ref detail) = self.view.artist_detail {
                    let artist_id = detail.artist_id.clone();
                    return KeyAction::SendCommand(Command::InvalidateCache {
                        target: crate::protocol::RefreshTarget::Artist { artist_id },
                    });
                }
                KeyAction::Continue
            }
            // Player controls (play/pause, prev/next, shuffle, repeat,
            // volume) stay active while this overlay is open.
            other => self
                .player_control_action(other)
                .unwrap_or(KeyAction::Continue),
        }
    }

    /// Get the number of items in the current artist detail sub-tab list.
    fn artist_detail_list_len(&self) -> usize {
        if let Some(ref detail) = self.view.artist_detail {
            match self.view.artist_detail_sub_tab {
                ArtistSubTab::TopTracks => detail.top_tracks.len(),
                ArtistSubTab::Similar => detail.similar_artists.len(),
                other => detail.albums_for_tab(other).len(),
            }
        } else {
            0
        }
    }

    /// Handle key events in the playlist detail overlay.
    fn handle_playlist_detail_key(&mut self, key: KeyEvent) -> KeyAction {
        let selected = match self.view.overlay {
            Some(Overlay::PlaylistDetail { selected }) => selected,
            _ => return KeyAction::Continue,
        };

        // Filter typing mode swallows most keys (title/artist search via `/`).
        if self.view.playlist_detail_filter_typing {
            match key.code {
                KeyCode::Esc => {
                    self.view.playlist_detail_filter_typing = false;
                    self.view.playlist_detail_filter_input.clear();
                    self.set_playlist_detail_selected(0);
                }
                KeyCode::Enter => self.view.playlist_detail_filter_typing = false,
                KeyCode::Char(c) => {
                    self.view.playlist_detail_filter_input.push(c);
                    self.set_playlist_detail_selected(0);
                }
                KeyCode::Backspace => {
                    self.view.playlist_detail_filter_input.pop();
                    self.set_playlist_detail_selected(0);
                }
                _ => {}
            }
            return KeyAction::Continue;
        }

        // The cursor addresses the filtered view; resolve it to the track's real
        // index in the playlist (and a clone of that one track) up front, so the
        // borrow is released before mutating the view below.
        let filtered = self.view.playlist_detail_tracks_filtered();
        let filtered_len = filtered.len();
        let focused: Option<(usize, TrackData)> =
            filtered.get(selected).map(|(i, t)| (*i, (*t).clone()));
        drop(filtered);

        // x: context menu for focused track
        if key.code == KeyCode::Char('x') {
            if let (Some((_, track)), Some(playlist_id)) = (
                focused.as_ref(),
                self.view
                    .playlist_detail
                    .as_ref()
                    .map(|d| d.playlist_id.clone()),
            ) {
                let is_fav = self.view.is_track_favorite(&track.track_id);
                self.view.popup = Some(PopupMenu::full_in_playlist(
                    track.clone(),
                    is_fav,
                    playlist_id,
                ));
            }
            return KeyAction::Continue;
        }

        // f / L / l: toggle favorite for focused track
        if key.code == KeyCode::Char('f')
            || key.code == KeyCode::Char('L')
            || (key.code == KeyCode::Char('l') && !self.view.vim_keys)
        {
            if let Some((_, track)) = focused.as_ref() {
                let track_id = track.track_id.clone();
                return self.toggle_track_favorite(&track_id);
            }
            return KeyAction::Continue;
        }

        match key.code {
            KeyCode::Esc => {
                self.view.playlist_detail_filter_input.clear();
                self.view.pop_overlay();
                KeyAction::Continue
            }
            KeyCode::Char('/') => {
                self.view.playlist_detail_filter_typing = true;
                self.view.playlist_detail_filter_input.clear();
                self.set_playlist_detail_selected(0);
                KeyAction::Continue
            }
            code if self.view.is_nav_up(code) => {
                let new_sel = selected.saturating_sub(1);
                self.view.overlay = Some(Overlay::PlaylistDetail { selected: new_sel });
                KeyAction::Continue
            }
            code if self.view.is_nav_down(code) => {
                let max = filtered_len.saturating_sub(1);
                let new_sel = (selected + 1).min(max);
                self.view.overlay = Some(Overlay::PlaylistDetail { selected: new_sel });
                KeyAction::Continue
            }
            // Cycle the sort order. The cursor and the scroll stay on the same
            // row: only the tracks under them change.
            KeyCode::Char('o') => {
                self.view.playlist_detail_sort = self.view.playlist_detail_sort.next();
                KeyAction::Continue
            }
            KeyCode::Enter => match focused {
                Some((track_index, _)) => {
                    KeyAction::SendCommand(self.view.play_from_playlist(track_index))
                }
                None => KeyAction::Continue,
            },
            // Download the whole playlist for offline mode (same as `d` on an album)
            KeyCode::Char('d') => {
                if let Some(ref detail) = self.view.playlist_detail {
                    KeyAction::SendCommand(Command::DownloadPlaylistOffline {
                        playlist_id: detail.playlist_id.clone(),
                    })
                } else {
                    KeyAction::Continue
                }
            }
            // Open waiting list on top of playlist detail
            KeyCode::Char('w') => {
                self.view.push_overlay(Overlay::WaitingList { selected: 0 });
                KeyAction::Continue
            }
            // Reload this playlist from the API, bypassing caches.
            KeyCode::Char('r') => {
                if let Some(ref detail) = self.view.playlist_detail {
                    let playlist_id = detail.playlist_id.clone();
                    return KeyAction::SendCommand(Command::InvalidateCache {
                        target: crate::protocol::RefreshTarget::Playlist { playlist_id },
                    });
                }
                KeyAction::Continue
            }
            // Player controls (play/pause, prev/next, shuffle, repeat,
            // volume) stay active while this overlay is open.
            other => self
                .player_control_action(other)
                .unwrap_or(KeyAction::Continue),
        }
    }

    /// Handle key events in the podcast show overlay. Same navigation as the
    /// playlist detail, without the playlist-only actions (`x`, `d`).
    fn handle_show_detail_key(&mut self, key: KeyEvent) -> KeyAction {
        let selected = match self.view.overlay {
            Some(Overlay::ShowDetail { selected }) => selected,
            _ => return KeyAction::Continue,
        };

        let episode_count = self
            .view
            .playlist_detail
            .as_ref()
            .map(|d| d.tracks.len())
            .unwrap_or(0);

        match key.code {
            KeyCode::Esc => {
                self.view.pop_overlay();
                KeyAction::Continue
            }
            code if self.view.is_nav_up(code) => {
                let new_sel = selected.saturating_sub(1);
                self.view.overlay = Some(Overlay::ShowDetail { selected: new_sel });
                KeyAction::Continue
            }
            code if self.view.is_nav_down(code) => {
                let max = episode_count.saturating_sub(1);
                let new_sel = (selected + 1).min(max);
                self.view.overlay = Some(Overlay::ShowDetail { selected: new_sel });
                KeyAction::Continue
            }
            KeyCode::Enter => KeyAction::SendCommand(Command::PlayFromPlaylist {
                index: selected,
                order: Vec::new(),
            }),
            // Open waiting list on top of the show
            KeyCode::Char('w') => {
                self.view.push_overlay(Overlay::WaitingList { selected: 0 });
                KeyAction::Continue
            }
            // Player controls (play/pause, prev/next, shuffle, repeat,
            // volume) stay active while this overlay is open.
            other => self
                .player_control_action(other)
                .unwrap_or(KeyAction::Continue),
        }
    }

    /// Handle key events in the genre/category detail overlay.
    fn handle_genre_detail_key(&mut self, key: KeyEvent) -> KeyAction {
        let (sub_tab, selected) = match self.view.overlay {
            Some(Overlay::GenreDetail { sub_tab, selected }) => (sub_tab, selected),
            _ => return KeyAction::Continue,
        };

        let count = self
            .view
            .genre_detail
            .as_ref()
            .map(|d| match sub_tab {
                GenreDetailSubTab::Tracks => d.tracks.len(),
                GenreDetailSubTab::Albums => d.albums.len(),
                GenreDetailSubTab::Artists => d.artists.len(),
                GenreDetailSubTab::Playlists => d.playlists.len(),
                GenreDetailSubTab::Radios => d.radios.len(),
            })
            .unwrap_or(0);

        // f / L / l: toggle favorite for focused track
        if (key.code == KeyCode::Char('f')
            || key.code == KeyCode::Char('L')
            || (key.code == KeyCode::Char('l') && !self.view.vim_keys))
            && sub_tab == GenreDetailSubTab::Tracks
        {
            if let Some(ref detail) = self.view.genre_detail {
                if let Some(track) = detail.tracks.get(selected) {
                    let track_id = track.track_id.clone();
                    return self.toggle_track_favorite(&track_id);
                }
            }
            return KeyAction::Continue;
        }

        match key.code {
            KeyCode::Esc => {
                self.view.pop_overlay();
                KeyAction::Continue
            }
            code if self.view.is_nav_left(code) => {
                self.view.overlay = Some(Overlay::GenreDetail {
                    sub_tab: sub_tab.prev(),
                    selected: 0,
                });
                KeyAction::Continue
            }
            code if self.view.is_nav_right(code) => {
                self.view.overlay = Some(Overlay::GenreDetail {
                    sub_tab: sub_tab.next(),
                    selected: 0,
                });
                KeyAction::Continue
            }
            code if self.view.is_nav_up(code) => {
                let new_sel = selected.saturating_sub(1);
                self.view.overlay = Some(Overlay::GenreDetail {
                    sub_tab,
                    selected: new_sel,
                });
                KeyAction::Continue
            }
            code if self.view.is_nav_down(code) => {
                let max = count.saturating_sub(1);
                let new_sel = (selected + 1).min(max);
                self.view.overlay = Some(Overlay::GenreDetail {
                    sub_tab,
                    selected: new_sel,
                });
                KeyAction::Continue
            }
            KeyCode::Enter => {
                let Some(detail) = self.view.genre_detail.as_ref() else {
                    return KeyAction::Continue;
                };
                match sub_tab {
                    GenreDetailSubTab::Tracks => {
                        if selected < detail.tracks.len() {
                            KeyAction::SendCommand(Command::PlayFromGenreTrack { index: selected })
                        } else {
                            KeyAction::Continue
                        }
                    }
                    GenreDetailSubTab::Albums => {
                        if let Some(album) = detail.albums.get(selected) {
                            let album_id = album.album_id.clone();
                            self.view
                                .push_overlay(Overlay::AlbumDetail { from_artist: false });
                            self.view.album_detail_selected = 0;
                            self.view.album_detail_left_scroll = 0;
                            self.view.album_detail_left_focused = false;
                            KeyAction::SendCommand(Command::GetAlbumDetail { album_id })
                        } else {
                            KeyAction::Continue
                        }
                    }
                    GenreDetailSubTab::Artists => {
                        if let Some(artist) = detail.artists.get(selected) {
                            let artist_id = artist.artist_id.clone();
                            self.view.push_overlay(Overlay::ArtistDetail);
                            self.view.artist_detail_selected = 0;
                            self.view.artist_detail_left_scroll = 0;
                            self.view.artist_detail_left_focused = false;
                            KeyAction::SendCommand(Command::GetArtistDetail { artist_id })
                        } else {
                            KeyAction::Continue
                        }
                    }
                    GenreDetailSubTab::Playlists => {
                        if let Some(playlist) = detail.playlists.get(selected) {
                            let playlist_id = playlist.playlist_id.clone();
                            self.view.reset_playlist_detail_filter();
                            self.view
                                .push_overlay(Overlay::PlaylistDetail { selected: 0 });
                            KeyAction::SendCommand(Command::GetPlaylistDetail { playlist_id })
                        } else {
                            KeyAction::Continue
                        }
                    }
                    GenreDetailSubTab::Radios => {
                        if selected < detail.radios.len() {
                            KeyAction::SendCommand(Command::PlayFromGenreRadio { index: selected })
                        } else {
                            KeyAction::Continue
                        }
                    }
                }
            }
            // Reload this genre from the API, bypassing caches.
            KeyCode::Char('r') => {
                if let Some(ref detail) = self.view.genre_detail {
                    let genre_id = detail.genre_id;
                    let name = detail.name.clone();
                    return KeyAction::SendCommand(Command::InvalidateCache {
                        target: crate::protocol::RefreshTarget::Genre { genre_id, name },
                    });
                }
                KeyAction::Continue
            }
            // Player controls (play/pause, prev/next, shuffle, repeat,
            // volume) stay active while this overlay is open.
            other => self
                .player_control_action(other)
                .unwrap_or(KeyAction::Continue),
        }
    }

    /// Handle key events in the waiting list overlay.
    fn handle_waiting_list_key(&mut self, key: KeyEvent) -> KeyAction {
        let selected = match self.view.overlay {
            Some(Overlay::WaitingList { selected }) => selected,
            _ => return KeyAction::Continue,
        };

        // x: context menu for focused track
        if key.code == KeyCode::Char('x') {
            if let Some(track) = self.view.queue.get(selected).cloned() {
                let is_fav = self.view.is_track_favorite(&track.track_id);
                self.view.popup = Some(PopupMenu::full(track, is_fav));
            }
            return KeyAction::Continue;
        }

        match key.code {
            // Save current queue as a new playlist
            KeyCode::Char('S') => {
                self.view.push_overlay(Overlay::SaveQueueName {
                    input: String::new(),
                    cursor: 0,
                });
                KeyAction::Continue
            }
            // Reorder: K / Shift+Up moves the selected track up, J / Shift+Down down
            KeyCode::Char('K') if selected > 0 && selected < self.view.queue.len() => {
                self.move_queue_item(selected, selected - 1)
            }
            KeyCode::Up
                if key.modifiers.contains(KeyModifiers::SHIFT)
                    && selected > 0
                    && selected < self.view.queue.len() =>
            {
                self.move_queue_item(selected, selected - 1)
            }
            KeyCode::Char('J') if selected + 1 < self.view.queue.len() => {
                self.move_queue_item(selected, selected + 1)
            }
            KeyCode::Down
                if key.modifiers.contains(KeyModifiers::SHIFT)
                    && selected + 1 < self.view.queue.len() =>
            {
                self.move_queue_item(selected, selected + 1)
            }
            KeyCode::Enter => {
                if selected < self.view.queue.len() {
                    KeyAction::SendCommand(Command::PlayFromQueue { index: selected })
                } else {
                    KeyAction::Continue
                }
            }
            KeyCode::Esc | KeyCode::Char('w') => {
                self.view.pop_overlay();
                KeyAction::Continue
            }
            code if self.view.is_nav_up(code) => {
                let new_sel = selected.saturating_sub(1);
                self.view.overlay = Some(Overlay::WaitingList { selected: new_sel });
                KeyAction::Continue
            }
            code if self.view.is_nav_down(code) => {
                let max = self.view.queue.len().saturating_sub(1);
                let new_sel = (selected + 1).min(max);
                self.view.overlay = Some(Overlay::WaitingList { selected: new_sel });
                KeyAction::Continue
            }
            // Remove from queue (delete/backspace)
            KeyCode::Delete | KeyCode::Char('d') => {
                // Can't remove the currently playing track
                if selected != self.view.queue_index && selected < self.view.queue.len() {
                    let action =
                        KeyAction::SendCommand(Command::RemoveFromQueue { index: selected });
                    // Adjust selection if needed
                    let new_sel = if selected >= self.view.queue.len().saturating_sub(1) {
                        selected.saturating_sub(1)
                    } else {
                        selected
                    };
                    self.view.overlay = Some(Overlay::WaitingList { selected: new_sel });
                    return action;
                }
                KeyAction::Continue
            }
            // Toggle favorite
            KeyCode::Char('f') | KeyCode::Char('L') | KeyCode::Char('l')
                if key.code == KeyCode::Char('f')
                    || key.code == KeyCode::Char('L')
                    || !self.view.vim_keys =>
            {
                if let Some(track) = self.view.queue.get(selected) {
                    let track_id = track.track_id.clone();
                    return self.toggle_track_favorite(&track_id);
                }
                KeyAction::Continue
            }
            // Player controls (play/pause, prev/next, shuffle, repeat,
            // volume) stay active while this overlay is open.
            other => self
                .player_control_action(other)
                .unwrap_or(KeyAction::Continue),
        }
    }

    /// Optimistically swap two adjacent queue items and tell the daemon.
    fn move_queue_item(&mut self, from: usize, to: usize) -> KeyAction {
        if from >= self.view.queue.len() || to >= self.view.queue.len() || from == to {
            return KeyAction::Continue;
        }
        self.view.queue.swap(from, to);
        if self.view.queue_index == from {
            self.view.queue_index = to;
        } else if from < self.view.queue_index && to >= self.view.queue_index {
            self.view.queue_index = self.view.queue_index.saturating_sub(1);
        } else if from > self.view.queue_index && to <= self.view.queue_index {
            self.view.queue_index += 1;
        }
        self.view.overlay = Some(Overlay::WaitingList { selected: to });
        KeyAction::SendCommand(Command::MoveQueueItem { from, to })
    }

    /// Handle key events in the lyrics (LRC) overlay.
    fn handle_lyrics_key(&mut self, key: KeyEvent) -> KeyAction {
        let selected = match self.view.overlay {
            Some(Overlay::Lyrics { selected, .. }) => selected,
            _ => return KeyAction::Continue,
        };

        // Close keys must work even while lyrics are loading or unavailable.
        match key.code {
            KeyCode::Esc | KeyCode::Char('y') | KeyCode::Char('q') => {
                self.view.pop_overlay();
                return KeyAction::Continue;
            }
            _ => {}
        }

        let tracks = match &self.view.lyrics_data {
            Some(l) if !l.tracks.is_empty() => &l.tracks,
            _ => {
                return self
                    .player_control_action(key.code)
                    .unwrap_or(KeyAction::Continue);
            }
        };

        match key.code {
            // Enter: seek to the selected line's timestamp.
            KeyCode::Enter => {
                if let Some(line) = tracks.get(selected) {
                    let secs = line.start_secs as u64;
                    // Resume auto-follow once the seek lands.
                    if let Some(Overlay::Lyrics { manual, .. }) = self.view.overlay.as_mut() {
                        *manual = false;
                    }
                    return KeyAction::SendCommand(Command::SeekAbsolute { secs });
                }
                KeyAction::Continue
            }
            // j/k or Up/Down: move between lines and take manual control.
            code if self.view.is_nav_up(code) => {
                let new_sel = selected.saturating_sub(1);
                self.view.overlay = Some(Overlay::Lyrics {
                    selected: new_sel,
                    manual: true,
                });
                KeyAction::Continue
            }
            code if self.view.is_nav_down(code) => {
                let max = tracks.len().saturating_sub(1);
                let new_sel = (selected + 1).min(max);
                self.view.overlay = Some(Overlay::Lyrics {
                    selected: new_sel,
                    manual: true,
                });
                KeyAction::Continue
            }
            // Player controls stay active.
            other => self
                .player_control_action(other)
                .unwrap_or(KeyAction::Continue),
        }
    }

    /// Handle key events in the visualizer (FFT) overlay.
    fn handle_visualizer_key(&mut self, key: KeyEvent) -> KeyAction {
        match key.code {
            // Escape closes the visualizer and disables it.
            KeyCode::Esc | KeyCode::Char('v') => {
                self.view.pop_overlay();
                self.view.visualizer_active = false;
                return KeyAction::SendCommand(Command::ToggleVisualizer);
            }
            _ => {}
        }
        KeyAction::Continue
    }
}
