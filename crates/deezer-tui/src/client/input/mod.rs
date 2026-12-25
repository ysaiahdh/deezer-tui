mod details;
mod main;
mod popup;

use super::*;

impl Client {
    /// Route a mouse event. The wheel reuses the arrow-key handlers, so it
    /// scrolls whatever list or panel has focus — except over a detail page's
    /// left column, which scrolls under the cursor whether focused or not.
    pub(super) fn handle_mouse(&mut self, mouse: MouseEvent) -> KeyAction {
        let (col, row) = (mouse.column, mouse.row);
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                self.view.progress_dragging = false;
                self.handle_left_click(col, row)
            }
            MouseEventKind::Down(MouseButton::Right) => {
                self.view.progress_dragging = false;
                self.handle_right_click(col, row)
            }
            MouseEventKind::Drag(MouseButton::Left) if self.view.progress_dragging => {
                self.seek_progress_at(col)
            }
            MouseEventKind::Up(MouseButton::Left) => {
                self.view.progress_dragging = false;
                KeyAction::Continue
            }
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                let up = mouse.kind == MouseEventKind::ScrollUp;
                if matches!(
                    self.view.click.borrow().hit(col, row),
                    Some(ClickTarget::VolumeBar)
                ) {
                    let delta = if up { 0.05 } else { -0.05 };
                    return KeyAction::SendCommand(Command::SetVolume {
                        volume: (self.view.volume + delta).clamp(0.0, 1.0),
                    });
                }
                if self.scroll_detail_left_panel(col, row, up) {
                    return KeyAction::Continue;
                }
                // A text input swallows the arrow keys, so let the wheel take
                // the focus out of it and move the list instead.
                self.view.blur_inputs();
                self.handle_key(KeyEvent::from(if up { KeyCode::Up } else { KeyCode::Down }))
            }
            _ => KeyAction::Continue,
        }
    }

    /// Hit-test a left click against the widgets the last draw pass recorded.
    /// A second click on the same row within [`DOUBLE_CLICK`] acts as `Enter`.
    fn handle_left_click(&mut self, col: u16, row: u16) -> KeyAction {
        if self.view.screen == Screen::Login {
            let on_button = self.view.login_button_area.get().is_some_and(|rect| {
                col >= rect.x && col < rect.right() && row >= rect.y && row < rect.bottom()
            });
            if on_button && self.view.login_mode == LoginMode::Button && !self.view.login_loading {
                return KeyAction::WebLogin;
            }
            return KeyAction::Continue;
        }

        let double = self.last_click.is_some_and(|(c, r, at)| {
            r == row && c.abs_diff(col) <= 2 && at.elapsed() < DOUBLE_CLICK
        });
        self.last_click = Some((col, row, Instant::now()));

        let (target, rows, modal) = {
            let click = self.view.click.borrow();
            (click.hit(col, row), click.rows, click.modal)
        };

        match modal {
            // Clicking the dimmed backdrop closes the modal on top.
            Some(modal) if !contains(modal, col, row) => {
                return self.handle_key(KeyEvent::from(KeyCode::Esc))
            }
            // A modal that records no outline (an update in progress) is inert.
            None if self.view.popup.is_some() || self.view.has_modal_overlay() => {
                return KeyAction::Continue
            }
            _ => {}
        }

        // Clicking anywhere but a text input takes the focus out of it, so the
        // click (and the Enter a double click sends) reaches the list, not the
        // input that was being typed in.
        if !matches!(
            target,
            Some(ClickTarget::FilterInput | ClickTarget::PlaylistFilterInput)
        ) {
            self.view.blur_inputs();
        }

        if let Some(target) = target {
            if let ClickTarget::ProgressBar(rect) = target {
                self.view.progress_dragging = true;
                self.view.progress_bar_rect.set(Some(rect));
                return self.seek_progress_at(col);
            }
            return self.activate_click_target(target);
        }

        let Some((rows, index)) = rows.and_then(|rows| Some((rows, rows.index_at(col, row)?)))
        else {
            return KeyAction::Continue;
        };
        // A modal's options act on a single click, like any menu.
        if rows.kind == RowsKind::Modal {
            return self.click_modal_row(index);
        }
        let select = self.select_row(rows.kind, index);
        if !double {
            return select.map_or(KeyAction::Continue, KeyAction::SendCommand);
        }
        // Double click: select, then act on the row as Enter would.
        let action = self.handle_key(KeyEvent::from(KeyCode::Enter));
        with_selection(select, action)
    }

    /// Map a click/drag column on the progress bar to an absolute seek.
    fn seek_progress_at(&mut self, col: u16) -> KeyAction {
        let Some(rect) = self.view.progress_bar_rect.get() else {
            return KeyAction::Continue;
        };
        let Some(ref track) = self.view.current_track else {
            return KeyAction::Continue;
        };
        let duration = track.duration_secs();
        if duration == 0 {
            return KeyAction::Continue;
        }
        let ratio = (col.saturating_sub(rect.x) as f64 / rect.width.max(1) as f64).clamp(0.0, 1.0);
        let secs = (ratio * duration as f64) as u64;
        KeyAction::SendCommand(Command::SeekAbsolute { secs })
    }

    /// Right click opens the context menu of whatever sits under the cursor: the
    /// playing track when clicked in the player bar, otherwise the clicked row.
    fn handle_right_click(&mut self, col: u16, row: u16) -> KeyAction {
        if self.view.screen != Screen::Main
            || self.view.popup.is_some()
            || self.view.has_modal_overlay()
        {
            return KeyAction::Continue;
        }

        let (target, rows) = {
            let click = self.view.click.borrow();
            (click.hit(col, row), click.rows)
        };

        if let Some(target) = target {
            // Same as Ctrl+Space: manage menu for the playing track.
            if matches!(target, ClickTarget::CurrentTrack) {
                self.view.blur_inputs();
                return self.handle_key(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL));
            }
            return KeyAction::Continue;
        }

        let Some((rows, index)) = rows.and_then(|rows| Some((rows, rows.index_at(col, row)?)))
        else {
            return KeyAction::Continue;
        };
        // Select the row, then open its menu as `x` would.
        let select = self.select_row(rows.kind, index);
        let action = self.handle_key(KeyEvent::from(KeyCode::Char('x')));
        with_selection(select, action)
    }
}
