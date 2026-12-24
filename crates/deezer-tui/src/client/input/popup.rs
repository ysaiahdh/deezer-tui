use super::super::*;

impl Client {
    /// Handle key events when a popup menu is open.
    pub(super) fn handle_popup_key(&mut self, key: KeyEvent) -> KeyAction {
        let vim_keys = self.view.vim_keys;
        let popup = self.view.popup.as_mut().unwrap();

        // Pre-extract track_id for playlist picker (avoids borrow conflict)
        let track_id_for_playlist = popup.track().map(|t| t.track_id.clone());

        // Handle playlist picker sub-menu
        if let Some(ref mut sub) = popup.sub_menu {
            match sub {
                SubMenu::PlaylistPicker {
                    playlists,
                    selected,
                    loading,
                    filter_input,
                    filter_typing,
                } => {
                    if *loading {
                        if key.code == KeyCode::Esc {
                            popup.sub_menu = None;
                        }
                        return KeyAction::Continue;
                    }

                    // Playlists matching the current fuzzy filter (indices into `playlists`).
                    let filtered: Vec<usize> = if filter_input.is_empty() {
                        (0..playlists.len()).collect()
                    } else {
                        let query = filter_input.to_lowercase();
                        playlists
                            .iter()
                            .enumerate()
                            .filter(|(_, pl)| fuzzy_match(&query, &pl.title.to_lowercase()))
                            .map(|(i, _)| i)
                            .collect()
                    };
                    // Index 0 = "+ Create new playlist" entry; 1..=N = filtered playlists.
                    let total = filtered.len() + 1;

                    if *filter_typing {
                        match key.code {
                            KeyCode::Esc | KeyCode::Enter => {
                                *filter_typing = false;
                                return KeyAction::Continue;
                            }
                            KeyCode::Char(c) => {
                                filter_input.push(c);
                                *selected = (*selected).min(total.saturating_sub(1));
                                return KeyAction::Continue;
                            }
                            KeyCode::Backspace => {
                                filter_input.pop();
                                *selected = (*selected).min(total.saturating_sub(1));
                                return KeyAction::Continue;
                            }
                            _ => return KeyAction::Continue,
                        }
                    }

                    match key.code {
                        KeyCode::Esc => {
                            popup.sub_menu = None;
                            return KeyAction::Continue;
                        }
                        KeyCode::Char('/') => {
                            *filter_typing = true;
                            return KeyAction::Continue;
                        }
                        code if ViewState::nav_up(code, vim_keys) => {
                            *selected = selected.saturating_sub(1);
                            return KeyAction::Continue;
                        }
                        code if ViewState::nav_down(code, vim_keys) => {
                            *selected = (*selected + 1).min(total.saturating_sub(1));
                            return KeyAction::Continue;
                        }
                        KeyCode::Enter => {
                            if *selected == 0 {
                                popup.sub_menu = Some(SubMenu::CreatePlaylistInput {
                                    name: String::new(),
                                    cursor: 0,
                                });
                                return KeyAction::Continue;
                            }
                            if let Some(&idx) = filtered.get(*selected - 1) {
                                if let Some(pl) = playlists.get(idx) {
                                    if let Some(ref track_id) = track_id_for_playlist {
                                        let cmd = Command::AddToPlaylist {
                                            playlist_id: pl.playlist_id.clone(),
                                            track_id: track_id.clone(),
                                        };
                                        self.view.popup = None;
                                        return KeyAction::SendCommand(cmd);
                                    }
                                }
                            }
                            return KeyAction::Continue;
                        }
                        _ => return KeyAction::Continue,
                    }
                }
                SubMenu::TrackInfo => {
                    if matches!(key.code, KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q')) {
                        self.view.popup = None;
                    }
                    return KeyAction::Continue;
                }
                SubMenu::CreatePlaylistInput { name, cursor } => match key.code {
                    KeyCode::Esc => {
                        // Back to picker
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
                        return KeyAction::Continue;
                    }
                    KeyCode::Enter => {
                        let title = name.trim().to_string();
                        if title.is_empty() {
                            return KeyAction::Continue;
                        }
                        let Some(track_id) = track_id_for_playlist else {
                            return KeyAction::Continue;
                        };
                        self.view.popup = None;
                        return KeyAction::SendCommand(Command::CreatePlaylistAndAdd {
                            title,
                            track_id,
                        });
                    }
                    KeyCode::Backspace => {
                        if *cursor > 0 {
                            let mut chars: Vec<char> = name.chars().collect();
                            chars.remove(*cursor - 1);
                            *name = chars.into_iter().collect();
                            *cursor -= 1;
                        }
                        return KeyAction::Continue;
                    }
                    KeyCode::Left => {
                        *cursor = cursor.saturating_sub(1);
                        return KeyAction::Continue;
                    }
                    KeyCode::Right => {
                        *cursor = (*cursor + 1).min(name.chars().count());
                        return KeyAction::Continue;
                    }
                    KeyCode::Char(c) => {
                        let mut chars: Vec<char> = name.chars().collect();
                        chars.insert(*cursor, c);
                        *name = chars.into_iter().collect();
                        *cursor += 1;
                        return KeyAction::Continue;
                    }
                    _ => return KeyAction::Continue,
                },
                SubMenu::RenamePlaylistInput { name, cursor } => match key.code {
                    KeyCode::Esc => {
                        popup.sub_menu = None;
                        return KeyAction::Continue;
                    }
                    KeyCode::Enter => {
                        let new_title = name.trim().to_string();
                        if new_title.is_empty() {
                            return KeyAction::Continue;
                        }
                        let playlist_id = match &popup.target {
                            PopupTarget::Playlist { playlist_id, .. } => playlist_id.clone(),
                            _ => return KeyAction::Continue,
                        };
                        self.view.popup = None;
                        return KeyAction::SendCommand(Command::RenamePlaylist {
                            playlist_id,
                            new_title,
                        });
                    }
                    KeyCode::Backspace => {
                        if *cursor > 0 {
                            let mut chars: Vec<char> = name.chars().collect();
                            chars.remove(*cursor - 1);
                            *name = chars.into_iter().collect();
                            *cursor -= 1;
                        }
                        return KeyAction::Continue;
                    }
                    KeyCode::Left => {
                        *cursor = cursor.saturating_sub(1);
                        return KeyAction::Continue;
                    }
                    KeyCode::Right => {
                        *cursor = (*cursor + 1).min(name.chars().count());
                        return KeyAction::Continue;
                    }
                    KeyCode::Char(c) => {
                        let mut chars: Vec<char> = name.chars().collect();
                        chars.insert(*cursor, c);
                        *name = chars.into_iter().collect();
                        *cursor += 1;
                        return KeyAction::Continue;
                    }
                    _ => return KeyAction::Continue,
                },
                SubMenu::ConfirmDeletePlaylist { confirm_yes } => match key.code {
                    KeyCode::Esc | KeyCode::Char('n') | KeyCode::Char('N') => {
                        popup.sub_menu = None;
                        return KeyAction::Continue;
                    }
                    KeyCode::Char('y') | KeyCode::Char('Y') => {
                        let playlist_id = match &popup.target {
                            PopupTarget::Playlist { playlist_id, .. } => playlist_id.clone(),
                            _ => return KeyAction::Continue,
                        };
                        self.view.popup = None;
                        return KeyAction::SendCommand(Command::DeletePlaylist { playlist_id });
                    }
                    KeyCode::Tab
                    | KeyCode::Left
                    | KeyCode::Right
                    | KeyCode::Char('h')
                    | KeyCode::Char('l')
                        if matches!(key.code, KeyCode::Tab | KeyCode::Left | KeyCode::Right)
                            || vim_keys =>
                    {
                        *confirm_yes = !*confirm_yes;
                        return KeyAction::Continue;
                    }
                    KeyCode::Enter => {
                        if *confirm_yes {
                            let playlist_id = match &popup.target {
                                PopupTarget::Playlist { playlist_id, .. } => playlist_id.clone(),
                                _ => return KeyAction::Continue,
                            };
                            self.view.popup = None;
                            return KeyAction::SendCommand(Command::DeletePlaylist { playlist_id });
                        } else {
                            popup.sub_menu = None;
                            return KeyAction::Continue;
                        }
                    }
                    _ => return KeyAction::Continue,
                },
                SubMenu::ConfirmRemoveFavorite { confirm_yes } => match key.code {
                    KeyCode::Esc | KeyCode::Char('n') | KeyCode::Char('N') => {
                        self.view.popup = None;
                        return KeyAction::Continue;
                    }
                    KeyCode::Char('y') | KeyCode::Char('Y') => {
                        let track_id = match &popup.target {
                            PopupTarget::Track(track) => track.track_id.clone(),
                            _ => return KeyAction::Continue,
                        };
                        self.view.popup = None;
                        return KeyAction::SendCommand(Command::RemoveFavorite { track_id });
                    }
                    KeyCode::Tab
                    | KeyCode::Left
                    | KeyCode::Right
                    | KeyCode::Char('h')
                    | KeyCode::Char('l')
                        if matches!(key.code, KeyCode::Tab | KeyCode::Left | KeyCode::Right)
                            || vim_keys =>
                    {
                        *confirm_yes = !*confirm_yes;
                        return KeyAction::Continue;
                    }
                    KeyCode::Enter => {
                        if *confirm_yes {
                            let track_id = match &popup.target {
                                PopupTarget::Track(track) => track.track_id.clone(),
                                _ => return KeyAction::Continue,
                            };
                            self.view.popup = None;
                            return KeyAction::SendCommand(Command::RemoveFavorite { track_id });
                        } else {
                            self.view.popup = None;
                            return KeyAction::Continue;
                        }
                    }
                    _ => return KeyAction::Continue,
                },
                SubMenu::CommandPalette { .. } => {}
            }
        }

        // Command Palette sub-menu
        if let Some(SubMenu::CommandPalette {
            items,
            filter_input,
            filter_typing,
            selected,
        }) = popup.sub_menu.as_mut()
        {
            let query = filter_input.to_lowercase();
            let filtered: Vec<usize> = if query.is_empty() {
                (0..items.len()).collect()
            } else {
                items
                    .iter()
                    .enumerate()
                    .filter(|(_, item)| fuzzy_match(&query, &item.label.to_lowercase()))
                    .map(|(i, _)| i)
                    .collect()
            };

            if *filter_typing {
                match key.code {
                    KeyCode::Esc => {
                        *filter_typing = false;
                        return KeyAction::Continue;
                    }
                    KeyCode::Enter => {
                        *filter_typing = false;
                        return KeyAction::Continue;
                    }
                    KeyCode::Backspace => {
                        filter_input.pop();
                        *selected = (*selected).min(filtered.len().saturating_sub(1));
                        return KeyAction::Continue;
                    }
                    KeyCode::Char(c) => {
                        filter_input.push(c);
                        *selected = (*selected).min(filtered.len().saturating_sub(1));
                        return KeyAction::Continue;
                    }
                    _ => return KeyAction::Continue,
                }
            }

            return match key.code {
                KeyCode::Esc | KeyCode::Char('q') => {
                    self.view.popup = None;
                    KeyAction::Continue
                }
                code if ViewState::nav_up(code, vim_keys) => {
                    if !filtered.is_empty() {
                        *selected = (*selected).saturating_sub(1).min(filtered.len() - 1);
                    }
                    KeyAction::Continue
                }
                code if ViewState::nav_down(code, vim_keys) => {
                    if !filtered.is_empty() {
                        *selected = (*selected + 1).min(filtered.len() - 1);
                    }
                    KeyAction::Continue
                }
                KeyCode::Char('/') => {
                    *filter_typing = true;
                    KeyAction::Continue
                }
                KeyCode::Enter => {
                    if !filtered.is_empty() {
                        let idx = filtered[(*selected).min(filtered.len() - 1)];
                        let command = items[idx].command.clone();
                        self.view.popup = None;
                        if let Some(cmd) = command {
                            return KeyAction::SendCommand(cmd);
                        }
                    }
                    KeyAction::Continue
                }
                _ => KeyAction::Continue,
            };
        }

        // Main popup menu navigation
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {
                self.view.popup = None;
                KeyAction::Continue
            }
            code if ViewState::nav_up(code, vim_keys) => {
                popup.select_prev();
                KeyAction::Continue
            }
            code if ViewState::nav_down(code, vim_keys) => {
                popup.select_next();
                KeyAction::Continue
            }
            KeyCode::Enter => {
                let action = popup.items[popup.selected].action.clone();
                self.execute_popup_action(action)
            }
            _ => KeyAction::Continue,
        }
    }
}
