pub mod album_detail;
pub mod artist_detail;
pub mod categories;
pub mod common;
pub mod downloads;
pub mod explore;
pub mod favorites;
pub mod genre_detail;
pub mod login;
pub mod lyrics;
pub mod moods;
pub mod player;
pub mod popup;
pub mod radio;
pub mod search;
pub mod stats;
pub mod visualizer;

use ratatui::prelude::*;
use ratatui::widgets::{Block, BorderType, Borders, Clear, Padding, Paragraph, Tabs};

use crate::client::{ClickTarget, Overlay, ViewState};
use crate::i18n::t;
use crate::protocol::{ActiveTab, Screen};
use crate::theme::Theme;

/// Height in rows of the classic bottom player bar.
pub const PLAYER_BAR_HEIGHT: u16 = 4;

/// Height of the tab strip. Liquid Glass wraps it in a rounded card.
pub fn tab_bar_height() -> u16 {
    if Theme::rounded_ui() {
        3
    } else {
        2
    }
}

/// Height of the always-visible bottom player bar. Liquid Glass uses a taller
/// rounded card with a border all around.
pub fn player_bar_height() -> u16 {
    if Theme::rounded_ui() {
        5
    } else {
        PLAYER_BAR_HEIGHT
    }
}

/// Outer area after the floating-glass margin, when there is room for it.
fn main_inner_area(area: Rect) -> Rect {
    if Theme::rounded_ui() {
        if area.width >= 24 && area.height >= 16 {
            return Rect::new(
                area.x.saturating_add(1),
                area.y.saturating_add(1),
                area.width.saturating_sub(2),
                area.height.saturating_sub(2),
            );
        }
        if area.width >= 20 {
            return Rect::new(
                area.x.saturating_add(1),
                area.y,
                area.width.saturating_sub(2),
                area.height,
            );
        }
    }
    area
}

pub fn main_show_footer(area: Rect) -> bool {
    let inner = main_inner_area(area);
    inner.height >= if Theme::rounded_ui() { 15 } else { 12 }
}

pub fn main_section_gap(area: Rect) -> u16 {
    if Theme::rounded_ui() && main_inner_area(area).height >= 14 {
        1
    } else {
        0
    }
}

/// Main-screen layout chunks: tab bar, optional spacer, content, optional
/// footer, optional spacer, player bar.
fn main_layout(area: Rect) -> Vec<Rect> {
    let inner = main_inner_area(area);
    let gap = main_section_gap(area);
    let show_footer = main_show_footer(area);
    let mut constraints = vec![Constraint::Length(tab_bar_height())];
    if gap > 0 {
        constraints.push(Constraint::Length(gap));
    }
    constraints.push(Constraint::Min(3));
    if show_footer {
        constraints.push(Constraint::Length(1));
    }
    if gap > 0 {
        constraints.push(Constraint::Length(gap));
    }
    constraints.push(Constraint::Length(player_bar_height()));
    Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(inner)
        .to_vec()
}

/// Content rectangle used by full-content overlays (lyrics, visualizer).
pub fn main_content_rect(area: Rect) -> Rect {
    let idx = 1 + usize::from(main_section_gap(area) > 0);
    main_layout(area).get(idx).copied().unwrap_or(area)
}

/// Root draw function — dispatches to the correct screen. Returns true when
/// a continuous animation (the playing-row pulse) was actually rendered.
pub fn draw(frame: &mut Frame, view: &mut ViewState) -> bool {
    // Clickable regions are rebuilt by this pass.
    view.clear_click_areas();
    common::reset_pulse_drawn();
    match view.screen {
        Screen::Login => login::draw(frame, view),
        Screen::Main => draw_main(frame, view),
        Screen::Stats => stats::draw(frame, view),
    }
    // Toasts are drawn last so they are visible above any modal/popup, and
    // never register click areas or steal keyboard focus.
    popup::draw_toast_overlay(frame, view);
    common::pulse_drawn()
}

/// Draw the main screen with tabs + content + player bar.
fn draw_main(frame: &mut Frame, view: &mut ViewState) {
    let area = frame.area();

    // Reset each frame; the album/artist detail draw sets it when it renders a
    // real cover image, so overlays know whether an image needs protecting.
    view.cover_image_area = None;

    // Full-screen themed background
    frame.render_widget(Clear, area);
    frame.render_widget(
        Block::default().style(Style::default().bg(Theme::bg_with_opacity())),
        area,
    );

    // Layout: tabs | optional spacer | content (fill) | optional footer | optional spacer | player bar
    let show_footer = main_show_footer(area);
    let chunks = main_layout(area);
    let content_idx = 1 + usize::from(main_section_gap(area) > 0);
    let player_idx = chunks.len() - 1;
    let content_area = chunks.get(content_idx).copied().unwrap_or(area);

    // Content area: detail overlays replace tab content.
    // Show album/artist detail as background whenever it appears anywhere in the overlay chain
    // (current overlay or any stacked overlay). This handles cases where Help/Settings/Info
    // are pushed on top of a detail view.
    // When a full content modal (waiting list / playlist / show) sits on top of a
    // detail, keep showing the detail behind it, but render its cover art as the
    // (dimmable) placeholder instead of the real image, which can't be dimmed and
    // would otherwise show through as a bright island.
    let detail_as_background = matches!(
        view.overlay,
        Some(Overlay::WaitingList { .. })
            | Some(Overlay::PlaylistDetail { .. })
            | Some(Overlay::ShowDetail { .. })
    );
    let mut show_album = false;
    let mut show_artist = false;
    let mut show_genre = false;
    let all_overlays =
        std::iter::once(view.overlay.as_ref()).chain(view.overlay_stack.iter().rev().map(Some));
    for o in all_overlays {
        match o {
            Some(Overlay::AlbumDetail { .. }) => {
                show_album = true;
                break;
            }
            Some(Overlay::ArtistDetail) => {
                show_artist = true;
                break;
            }
            Some(Overlay::GenreDetail { .. }) => {
                show_genre = true;
                break;
            }
            _ => {}
        }
    }

    // Mini-player mode (toggled with `z`, `--mini` CLI flag, or very small terminal <= 8 rows)
    if view.mini_player || frame.area().height <= 8 {
        let player_area = frame.area();
        player::draw_mini(frame, view, player_area);
        popup::draw(frame, view);
        return;
    }

    // Tab bar (computed after show_album/show_artist/show_genre)
    draw_tabs(
        frame,
        view,
        chunks[0],
        show_album || show_artist || show_genre,
    );

    if show_album {
        album_detail::draw(frame, view, content_area, detail_as_background);
    } else if show_artist {
        artist_detail::draw(frame, view, content_area, detail_as_background);
    } else if show_genre {
        genre_detail::draw(frame, view, content_area);
    } else {
        match view.active_tab {
            ActiveTab::Search => search::draw(frame, view, content_area),
            ActiveTab::Favorites => favorites::draw(frame, view, content_area),
            ActiveTab::Explore => explore::draw(frame, view, content_area),
            ActiveTab::Downloads => downloads::draw(frame, view, content_area),
        }
    }

    // Player bar
    if show_footer {
        common::draw_adaptive_footer(frame, view, chunks[content_idx + 1]);
    }
    player::draw(frame, view, chunks[player_idx]);

    // Popup overlay (drawn on top of everything)
    popup::draw(frame, view);

    // Status notification: right-aligned on the player bar's top separator.
    // Drawn last so popups' backdrop dimming doesn't wash it out.
    draw_notification(frame, view, chunks[player_idx]);
}

/// Draw the transient status notification as a right-aligned chip on the
/// player bar's top separator line. Hidden once the message has expired.
fn draw_notification(frame: &mut Frame, view: &ViewState, player_area: Rect) {
    let Some(msg) = view.visible_status_msg() else {
        return;
    };
    let style = Theme::notification();
    let line = Line::from(vec![
        Span::styled(" ", style),
        Span::styled(msg, style),
        Span::styled(" ", style),
    ]);
    let width = (line.width() as u16).min(player_area.width);
    if width == 0 || player_area.height == 0 {
        return;
    }
    // Keep the chip off the rounded top-right corner in Liquid Glass.
    let right_pad = u16::from(Theme::rounded_ui());
    let x = player_area.x.saturating_add(
        player_area
            .width
            .saturating_sub(width)
            .saturating_sub(right_pad),
    );
    let notif_area = Rect {
        x,
        y: player_area.y,
        width: width.min(player_area.width.saturating_sub(right_pad)),
        height: 1,
    };
    frame.render_widget(Clear, notif_area);
    frame.render_widget(Paragraph::new(line), notif_area);
}

/// Where the header "Back" hint navigates to: the previous overlay's name (the
/// entry just below the current one on the stack), or the active tab when there
/// is nothing stacked underneath.
fn back_destination(view: &ViewState) -> String {
    let s = t();
    let name = match view.overlay_stack.last() {
        Some(Overlay::ArtistDetail) => view.artist_detail.as_ref().map(|a| a.name.as_str()),
        Some(Overlay::AlbumDetail { .. }) => view.album_detail.as_ref().map(|a| a.title.as_str()),
        Some(Overlay::PlaylistDetail { .. }) | Some(Overlay::ShowDetail { .. }) => {
            view.playlist_detail.as_ref().map(|p| p.title.as_str())
        }
        Some(Overlay::GenreDetail { .. }) => view.genre_detail.as_ref().map(|g| g.name.as_str()),
        _ => None,
    };
    let dest = match name {
        Some(n) if !n.is_empty() => n,
        _ => match view.active_tab {
            ActiveTab::Search => s.tab_search,
            ActiveTab::Favorites => s.tab_favorites,
            ActiveTab::Explore => s.tab_explore,
            ActiveTab::Downloads => s.tab_offline,
        }
        .trim(),
    };
    // Cap length so the header can't overflow the tab bar.
    const MAX: usize = 32;
    if dest.chars().count() > MAX {
        format!("{}…", dest.chars().take(MAX - 1).collect::<String>())
    } else {
        dest.to_string()
    }
}

fn draw_tabs(frame: &mut Frame, view: &ViewState, area: Rect, show_back: bool) {
    let s = t();
    let glass = Theme::rounded_ui();

    let block = if glass {
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Theme::border())
            .style(Style::default().bg(Theme::surface()))
            .padding(Padding::new(1, 1, 0, 0))
    } else {
        Block::default()
            .borders(Borders::BOTTOM)
            .border_style(Theme::border())
    };
    if glass {
        frame.render_widget(block.clone(), area);
    }
    let content_area = if glass { block.inner(area) } else { area };

    if show_back {
        // Replace tabs with an "Esc Back to <destination>" navigation hint.
        let dest = back_destination(view);
        let back_line = Line::from(vec![
            Span::raw(" "),
            Span::styled("Esc", Theme::shortcut_key()),
            Span::styled(format!(" {} {} ", s.back_to, dest), Theme::dim()),
        ]);
        let width = (back_line.width() as u16).min(content_area.width);
        let paragraph = if glass {
            Paragraph::new(back_line)
        } else {
            Paragraph::new(back_line).block(block)
        };
        frame.render_widget(paragraph, content_area);
        view.record_click(
            Rect {
                width,
                height: 1,
                ..content_area
            },
            ClickTarget::Back,
        );
        return;
    }

    let (titles, selected): (&[&str], usize) = if view.is_offline {
        (&[s.tab_offline_downloads], 0)
    } else {
        (
            &[s.tab_search, s.tab_favorites, s.tab_explore, s.tab_offline],
            match view.active_tab {
                ActiveTab::Search => 0,
                ActiveTab::Favorites => 1,
                ActiveTab::Explore => 2,
                ActiveTab::Downloads => 3,
            },
        )
    };

    if !view.is_offline {
        const TABS: [ActiveTab; 4] = [
            ActiveTab::Search,
            ActiveTab::Favorites,
            ActiveTab::Explore,
            ActiveTab::Downloads,
        ];
        for (rect, tab) in common::tab_rects(content_area, titles)
            .into_iter()
            .zip(TABS)
        {
            view.record_click(rect, ClickTarget::Tab(tab));
        }
    }

    let tab_titles: Vec<Line> = titles.iter().map(|t| Line::from(*t)).collect();
    let tabs = if glass {
        Tabs::new(tab_titles)
            .select(selected)
            .style(Theme::tab_inactive())
            .highlight_style(Theme::tab_active())
            .divider("│")
    } else {
        Tabs::new(tab_titles)
            .block(block)
            .select(selected)
            .style(Theme::tab_inactive())
            .highlight_style(Theme::tab_active())
            .divider("|")
    };

    frame.render_widget(tabs, content_area);

    // Draw hint on the same line as the tabs, aligned right.
    // In offline mode: show offline indicator instead of tab-switch hint.
    if view.is_offline {
        let text = s.offline_indicator;
        let text_len = text.chars().count() as u16;
        if content_area.width > text_len {
            let indicator_area = Rect {
                x: content_area.x + content_area.width - text_len,
                y: content_area.y,
                width: text_len,
                height: 1,
            };
            frame.render_widget(
                Paragraph::new(Span::styled(
                    text,
                    Style::default()
                        .fg(Theme::secondary())
                        .add_modifier(Modifier::BOLD),
                )),
                indicator_area,
            );
        }
    } else {
        let hint_len = "Tab".len() as u16 + 1 + s.help_switch_tabs.chars().count() as u16 + 1;
        if content_area.width > hint_len {
            let hint_area = Rect {
                x: content_area.x + content_area.width - hint_len,
                y: content_area.y,
                width: hint_len,
                height: 1,
            };
            let hint_line = Line::from(vec![
                Span::styled("Tab", Theme::shortcut_key()),
                Span::styled(" ", Theme::dim()),
                Span::styled(s.help_switch_tabs, Theme::dim()),
                Span::styled(" ", Theme::dim()),
            ]);
            frame.render_widget(Paragraph::new(hint_line), hint_area);
        }
    }
}
