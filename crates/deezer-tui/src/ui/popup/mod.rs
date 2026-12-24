mod command_palette;
mod details;
mod dialogs;
mod eq;
mod help;
mod menu;
mod playlists;
mod settings;

use crate::client::CommandPalette;
use command_palette::draw_command_palette;
use details::{draw_offline_detail, draw_playlist_detail, draw_waiting_list};
use dialogs::{
    draw_confirm_remove_favorite, draw_text_input_modal, draw_track_info, draw_update_available,
    draw_updating,
};
use eq::draw_equalizer;
use help::{draw_help_overlay, draw_info_overlay};
use menu::draw_main_menu;
use playlists::{draw_confirm_delete_playlist, draw_playlist_picker};
use settings::{
    draw_language_picker, draw_quality_picker, draw_settings_overlay, draw_theme_picker,
};

use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, Clear, Paragraph};

use crate::client::{Overlay, SubMenu, ViewState};
use crate::i18n::t;
use crate::theme::Theme;

pub use help::RELEASE_NOTES_HEIGHT;

/// Draw the popup overlay if one is active.
pub fn draw(frame: &mut Frame, view: &mut ViewState) {
    // Draw toast notification (takes priority display but doesn't block popup)
    if let Some(ref toast) = view.toast {
        draw_toast(frame, &toast.message, toast.is_error);
    }

    // Overlays that render as background content (a sub-page: detail views,
    // waiting list) dim themselves once something is drawn on top, in the popup
    // section below. Everything else — returning modals (Settings, …) or a
    // popup over a tab — dims the background here.
    let is_bg_content_overlay = matches!(
        view.overlay,
        Some(Overlay::AlbumDetail { .. })
            | Some(Overlay::ArtistDetail)
            | Some(Overlay::GenreDetail { .. })
            | Some(Overlay::PlaylistDetail { .. })
            | Some(Overlay::ShowDetail { .. })
            | Some(Overlay::WaitingList { .. })
    );
    // Keep the cover image (if one was drawn this frame) out of the dim pass —
    // dimming sixel/kitty image cells corrupts the artwork. `cover_image_area`
    // is set only when the detail actually rendered a real image.
    let protect = view.cover_image_area;
    let has_modal = view.overlay.is_some() || view.popup.is_some();
    if has_modal && !is_bg_content_overlay {
        draw_backdrop(frame, protect);
    }

    // Clamp help scroll in-place so it doesn't exceed visible area
    if let Some(Overlay::Help { scroll }) = &view.overlay {
        let clamped = draw_help_overlay(frame, view, *scroll);
        if let Some(Overlay::Help { scroll }) = &mut view.overlay {
            *scroll = clamped;
        }
        return;
    }

    // Same for the release notes of the info modal.
    if let Some(Overlay::Info { scroll }) = &view.overlay {
        let clamped = draw_info_overlay(frame, view, *scroll);
        if let Some(Overlay::Info { scroll }) = &mut view.overlay {
            *scroll = clamped;
        }
        return;
    }

    // Overlays take priority over track popups
    match &view.overlay {
        Some(Overlay::Settings { selected }) => {
            draw_settings_overlay(frame, view, *selected);
            return;
        }
        Some(Overlay::ThemePicker { selected }) => {
            draw_theme_picker(frame, view, *selected);
            return;
        }
        Some(Overlay::LanguagePicker { selected }) => {
            draw_language_picker(frame, view, *selected);
            return;
        }
        Some(Overlay::QualityPicker { selected }) => {
            draw_quality_picker(frame, view, *selected);
            return;
        }
        Some(Overlay::Equalizer { column }) => {
            draw_equalizer(frame, view, *column);
            return;
        }
        Some(Overlay::UpdateAvailable {
            version,
            download_url: _,
            selected,
        }) => {
            draw_update_available(frame, view, version, *selected);
            return;
        }
        Some(Overlay::Updating {
            version,
            progress_msg,
        }) => {
            draw_updating(frame, version, progress_msg);
            return;
        }
        Some(Overlay::AlbumDetail { .. })
        | Some(Overlay::ArtistDetail)
        | Some(Overlay::GenreDetail { .. })
        | Some(Overlay::Audio { .. })
        | Some(Overlay::EqSaveName { .. }) => {
            // Detail views are rendered in the main content area
            // Don't return — let the popup (context menu) render on top if open
        }
        // A show's episode list uses the same modal as a playlist's tracks.
        Some(Overlay::PlaylistDetail { selected }) | Some(Overlay::ShowDetail { selected }) => {
            // Dim the tab behind this centered modal (like the waiting list).
            // With a popup on top, the popup section below dims once instead.
            if view.popup.is_none() {
                draw_backdrop(frame, protect);
            }
            let is_show = matches!(view.overlay, Some(Overlay::ShowDetail { .. }));
            draw_playlist_detail(frame, view, *selected, is_show);
            // Don't return — let the popup (context menu) render on top if open
        }
        Some(Overlay::WaitingList { selected }) => {
            // If a playlist or show detail is stacked underneath, render it as
            // background first
            let sel = *selected;
            let bg_ps = match view.overlay_stack.last() {
                Some(Overlay::PlaylistDetail { selected: ps }) => Some((*ps, false)),
                Some(Overlay::ShowDetail { selected: ps }) => Some((*ps, true)),
                _ => None,
            };
            if let Some((ps, is_show)) = bg_ps {
                draw_playlist_detail(frame, view, ps, is_show);
            }
            // Dim whatever is behind (the cover image, if any, is left untouched).
            // If a popup is also open, the popup section below applies a single
            // uniform dim over everything, so skip this one to avoid double-dim.
            if view.popup.is_none() {
                draw_backdrop(frame, protect);
            }
            draw_waiting_list(frame, view, sel);
            // Don't return — let the popup (context menu) render on top if open
        }
        Some(Overlay::OfflineDetail {
            playlist,
            index,
            selected,
        }) => {
            let (playlist, index, selected) = (*playlist, *index, *selected);
            if view.popup.is_none() {
                draw_backdrop(frame, protect);
            }
            draw_offline_detail(frame, view, playlist, index, selected);
            // Don't return — let the popup (context menu) render on top if open
        }
        Some(Overlay::Help { .. }) | Some(Overlay::Info { .. }) => unreachable!(),
        None => {}
    }

    let Some(ref popup) = view.popup else {
        return;
    };

    // A popup on top of a background-content overlay dims that overlay here
    // (the cover image, if any, is left untouched).
    if view.overlay.is_some() {
        draw_backdrop(frame, protect);
    }

    match &popup.sub_menu {
        Some(SubMenu::PlaylistPicker {
            playlists,
            selected,
            loading,
            filter_input,
            filter_typing,
        }) => {
            let picker_title = popup.track().map(|t| t.title.as_str()).unwrap_or("");
            draw_playlist_picker(
                frame,
                view,
                playlists,
                *selected,
                *loading,
                (filter_input, *filter_typing),
                picker_title,
            );
        }
        Some(SubMenu::TrackInfo) => {
            draw_track_info(frame, view, popup);
        }
        Some(SubMenu::CreatePlaylistInput { name, cursor }) => {
            draw_text_input_modal(frame, view, t().create_playlist_prompt, name, *cursor);
        }
        Some(SubMenu::RenamePlaylistInput { name, cursor }) => {
            draw_text_input_modal(frame, view, t().rename_playlist_prompt, name, *cursor);
        }
        Some(SubMenu::ConfirmDeletePlaylist { confirm_yes }) => {
            let (title, nb_songs) = match &popup.target {
                crate::client::PopupTarget::Playlist {
                    title, nb_songs, ..
                } => (title.as_str(), *nb_songs),
                _ => ("", 0),
            };
            draw_confirm_delete_playlist(frame, view, title, nb_songs, *confirm_yes);
        }
        Some(SubMenu::ConfirmRemoveFavorite { confirm_yes }) => {
            let (title, artist) = match &popup.target {
                crate::client::PopupTarget::Track(track) => {
                    (track.title.as_str(), track.artist.as_str())
                }
                _ => ("", ""),
            };
            draw_confirm_remove_favorite(frame, view, title, artist, *confirm_yes);
        }
        Some(SubMenu::CommandPalette {
            items,
            filter_input,
            filter_typing,
            selected,
        }) => {
            draw_command_palette(
                frame,
                view,
                &CommandPalette {
                    items: items.clone(),
                    filter_input: filter_input.clone(),
                    filter_typing: *filter_typing,
                    selected: *selected,
                },
            );
        }
        None => {
            draw_main_menu(frame, view, popup);
        }
    }
}

/// Dim the background behind modals, btop-style: darken the colors of the cells
/// already drawn in the content area (excluding the bottom player bar) so the
/// background stays visible but grayed, instead of covering it with a layer.
/// With a transparent background the solid cells (text) dim while the terminal
/// still shows through the `Reset` cells. `protect` (e.g. a cover image) is
/// left untouched.
fn draw_backdrop(frame: &mut Frame, protect: Option<Rect>) {
    /// Percent of each RGB channel kept when dimming (lower = darker).
    const KEEP: u16 = 40;
    fn dim(c: Color) -> Color {
        match c {
            Color::Rgb(r, g, b) => Color::Rgb(
                (r as u16 * KEEP / 100) as u8,
                (g as u16 * KEEP / 100) as u8,
                (b as u16 * KEEP / 100) as u8,
            ),
            // Reset / indexed / named colors can't be scaled; leave them as-is.
            other => other,
        }
    }
    let full = frame.area();
    let y_end = full.bottom().saturating_sub(super::PLAYER_BAR_HEIGHT);
    let buf = frame.buffer_mut();
    for y in full.top()..y_end {
        for x in full.left()..full.right() {
            // Leave the cover image untouched — dimming its cells corrupts it.
            if protect.is_some_and(|p| p.contains(Position::new(x, y))) {
                continue;
            }
            if let Some(cell) = buf.cell_mut((x, y)) {
                cell.fg = dim(cell.fg);
                cell.bg = dim(cell.bg);
            }
        }
    }
}

/// Draw a temporary toast notification at the bottom center of the screen.
fn draw_toast(frame: &mut Frame, message: &str, is_error: bool) {
    let area = frame.area();
    let width = (message.len() as u16 + 6).min(area.width.saturating_sub(4));
    let height = 3;
    let x = area.x + (area.width.saturating_sub(width)) / 2;
    let y = area.y + area.height.saturating_sub(height + 5); // Above the player bar

    let toast_area = Rect::new(x, y, width, height);
    frame.render_widget(Clear, toast_area);

    let border_color = if is_error {
        Color::Red
    } else {
        Theme::success()
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border_color))
        .style(Style::default().bg(Theme::surface()));

    let inner = block.inner(toast_area);
    frame.render_widget(block, toast_area);

    let text = Paragraph::new(message)
        .style(Theme::text())
        .alignment(Alignment::Center);
    frame.render_widget(text, inner);
}

/// Area available to modals: the screen minus the bottom player bar. Keeping
/// modals out of the player-bar rows keeps that bar visible below them, and
/// stops the dim pass (which excludes those rows) from leaving a modal's bottom
/// rows undimmed.
fn modal_area(area: Rect) -> Rect {
    Rect {
        height: area.height.saturating_sub(super::PLAYER_BAR_HEIGHT),
        ..area
    }
}

/// Create a centered rectangle with a given percentage width and fixed height.
fn centered_rect(percent_x: u16, height: u16, area: Rect) -> Rect {
    let area = modal_area(area);
    let popup_width = area.width * percent_x / 100;
    let popup_height = height.min(area.height.saturating_sub(2));

    let x = area.x + (area.width.saturating_sub(popup_width)) / 2;
    let y = area.y + (area.height.saturating_sub(popup_height)) / 2;

    Rect::new(x, y, popup_width, popup_height)
}

/// Create a centered rectangle with absolute width and height.
fn centered_rect_abs(width: u16, height: u16, area: Rect) -> Rect {
    let area = modal_area(area);
    let popup_width = width.min(area.width);
    let popup_height = height.min(area.height.saturating_sub(2));
    let x = area.x + (area.width.saturating_sub(popup_width)) / 2;
    let y = area.y + (area.height.saturating_sub(popup_height)) / 2;
    Rect::new(x, y, popup_width, popup_height)
}
