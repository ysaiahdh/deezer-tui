use ratatui::prelude::*;
use ratatui::widgets::{Block, BorderType, Borders, Gauge, Padding, Paragraph};

use deezer_core::player::state::{PlaybackStatus, RepeatMode};

use crate::client::{ClickTarget, ViewState};
use crate::i18n::t;
use crate::theme::Theme;

/// Draw a one-row progress/volume bar with a glacier-to-lavender fill.
/// The optional label is centered over the bar without disturbing the gradient.
fn draw_gradient_bar(frame: &mut Frame, area: Rect, ratio: f64, label: &str) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let ratio = ratio.clamp(0.0, 1.0);
    let filled = (f64::from(area.width) * ratio).round() as u16;
    let track = Theme::progress_bg();
    {
        let buf = frame.buffer_mut();
        for dx in 0..area.width {
            let Some(cell) = buf.cell_mut((area.x + dx, area.y)) else {
                continue;
            };
            cell.set_symbol(" ");
            let color = if dx < filled {
                // Spread the full glacier → lavender ramp across the filled
                // portion, so the accent stays visible at any level.
                let t = if filled <= 1 {
                    0.0
                } else {
                    f64::from(dx) / f64::from(filled - 1)
                };
                Theme::gradient_color(t)
            } else {
                track
            };
            cell.set_bg(color);
        }
    }
    if !label.is_empty() {
        let style = Style::default()
            .fg(Color::Rgb(255, 255, 255))
            .add_modifier(Modifier::BOLD);
        frame.render_widget(
            Paragraph::new(Span::styled(label.to_string(), style)).alignment(Alignment::Center),
            area,
        );
    }
}

pub fn draw(frame: &mut Frame, view: &ViewState, area: Rect) {
    let glass = Theme::rounded_ui();
    let block = if glass {
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Theme::border_focused())
            .style(Style::default().bg(Theme::surface()))
            .padding(Padding::new(1, 1, 0, 0))
    } else {
        Block::default()
            .borders(Borders::TOP)
            .border_style(Theme::border())
            .style(Style::default().bg(Theme::surface()))
    };

    let inner = block.inner(area);
    frame.render_widget(block, area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // Track info
            Constraint::Length(1), // Progress bar + volume
            Constraint::Length(1), // Controls + Flow button
        ])
        .split(inner);

    // Track info line
    let status_icon = match view.status {
        PlaybackStatus::Playing => Span::styled("  >> ", Style::default().fg(Color::Green)),
        PlaybackStatus::Paused => Span::styled("  || ", Style::default().fg(Color::Yellow)),
        PlaybackStatus::Loading => Span::styled("  .. ", Style::default().fg(Color::Cyan)),
        PlaybackStatus::Stopped => Span::styled("  [] ", Theme::dim()),
    };

    let (track_left, track_right, heart_click_offset) = if let Some(ref track) = view.current_track
    {
        let is_fav = view.is_track_favorite(&track.track_id);
        let heart_span = if is_fav {
            Span::styled(
                "♥",
                Style::default()
                    .fg(Color::Rgb(255, 75, 100))
                    .add_modifier(Modifier::BOLD),
            )
        } else {
            Span::styled("♡", Theme::dim())
        };
        // Status icon (5) + Title (chars) + " " (1)
        let heart_x = 5 + track.title.chars().count() as u16 + 1;
        (
            Line::from(vec![
                status_icon,
                Span::styled(
                    &track.title,
                    Style::default()
                        .fg(Theme::text_color())
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(" "),
                heart_span,
                Span::raw(" "),
                Span::styled("L", Theme::shortcut_key()),
                Span::styled(" - ", Theme::dim()),
                Span::styled(&track.artist, Style::default().fg(Theme::primary())),
                Span::styled(format!("  ({})", &track.album), Theme::dim()),
            ]),
            Line::from(vec![
                Span::styled("[", Theme::dim()),
                Span::styled(view.quality.as_api_format(), Theme::dim()),
                Span::styled("] ", Theme::dim()),
            ]),
            Some(heart_x),
        )
    } else {
        (
            Line::from(vec![
                status_icon,
                Span::styled(t().no_track_loaded, Theme::dim()),
            ]),
            Line::default(),
            None,
        )
    };
    let quality_width = track_right.width() as u16;
    let track_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Min(1), Constraint::Length(quality_width)])
        .split(chunks[0]);
    frame.render_widget(Paragraph::new(track_left), track_chunks[0]);
    view.record_click(track_chunks[0], ClickTarget::CurrentTrack);
    if let Some(x_off) = heart_click_offset {
        let heart_start = track_chunks[0].x + x_off;
        if heart_start < track_chunks[0].right() {
            let click_x = heart_start.saturating_sub(1);
            let click_w = 4.min(track_chunks[0].right().saturating_sub(click_x));
            let heart_rect = Rect {
                x: click_x,
                y: track_chunks[0].y,
                width: click_w,
                height: 1,
            };
            view.record_click(heart_rect, ClickTarget::ToggleLikeCurrentTrack);
        }
    }
    frame.render_widget(
        Paragraph::new(track_right).alignment(Alignment::Right),
        track_chunks[1],
    );

    // Progress bar + volume (right)
    let s = t();
    let vol_pct = (view.volume * 100.0) as u8;
    let pct_text = format!("{vol_pct}%");
    let vol_bar_width: u16 = 8;
    let vol_width = if glass {
        1 + 3 + 1 + vol_bar_width + 1 + pct_text.len() as u16 + 1
    } else {
        let vol_rest = format!(" {}: {vol_pct}% ", s.vol);
        (1 + 3 + vol_rest.len()) as u16 // " " + "+/-" chip + rest
    };

    let progress_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Min(1), Constraint::Length(vol_width)])
        .split(chunks[1]);

    let ratio = view.progress_percent().min(1.0);
    // Sleep timer: show remaining seconds discreetly in the time label.
    let mut time_label = view.format_position();
    if let Some(rem) = view.sleep_timer_remaining_secs {
        let m = rem / 60;
        let s = rem % 60;
        time_label.push_str(&format!(" ⏱ {m:02}:{s:02}"));
    }
    let progress_rect = progress_chunks[0];
    if glass {
        draw_gradient_bar(frame, progress_rect, ratio, &time_label);
    } else {
        let progress = Gauge::default()
            .gauge_style(
                Style::default()
                    .fg(Theme::progress_fill())
                    .bg(Theme::progress_bg()),
            )
            .ratio(ratio)
            .label(time_label);
        frame.render_widget(progress, progress_rect);
    }
    view.progress_bar_rect.set(Some(progress_rect));
    view.record_click(progress_rect, ClickTarget::ProgressBar(progress_rect));

    if glass {
        let vol_chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Length(1),
                Constraint::Length(3),
                Constraint::Length(1),
                Constraint::Length(vol_bar_width.min(progress_chunks[1].width)),
                Constraint::Length(1),
                Constraint::Length(pct_text.len() as u16),
                Constraint::Length(1),
            ])
            .split(progress_chunks[1]);
        frame.render_widget(
            Paragraph::new(Span::styled("+/-", Theme::shortcut_key())),
            vol_chunks[1],
        );
        draw_gradient_bar(frame, vol_chunks[3], f64::from(view.volume), "");
        frame.render_widget(
            Paragraph::new(Span::styled(
                pct_text,
                Style::default()
                    .fg(Theme::text_color())
                    .add_modifier(Modifier::BOLD),
            )),
            vol_chunks[5],
        );
    } else {
        let vol_rest = format!(" {}: {vol_pct}% ", s.vol);
        let vol_line = Line::from(vec![
            Span::raw(" "),
            Span::styled("+/-", Theme::shortcut_key()),
            Span::styled(vol_rest, Theme::dim()),
        ]);
        frame.render_widget(
            Paragraph::new(vol_line).alignment(Alignment::Right),
            progress_chunks[1],
        );
    }
    view.record_click(progress_chunks[1], ClickTarget::VolumeBar);

    // Controls line + Flow button (right)
    let shuffle_style = if view.shuffle {
        Style::default()
            .fg(Theme::primary())
            .add_modifier(Modifier::BOLD)
    } else {
        Theme::dim()
    };
    let (repeat_label, repeat_style) = match view.repeat {
        RepeatMode::Off => (s.repeat, Theme::dim()),
        RepeatMode::Queue => (
            s.repeat_all,
            Style::default()
                .fg(Theme::primary())
                .add_modifier(Modifier::BOLD),
        ),
        RepeatMode::Track => (
            s.repeat_one,
            Style::default()
                .fg(Theme::primary())
                .add_modifier(Modifier::BOLD),
        ),
    };

    // Shortcut keys render as a white "chip" (no brackets, no padding); labels
    // have no bg.
    let key = Theme::shortcut_key();
    let dim = Theme::dim();
    let play_glyph = if view.status == PlaybackStatus::Playing {
        "‖"
    } else {
        "▶"
    };
    let controls_left = Line::from(vec![
        Span::styled("  ", dim),
        Span::styled("◀◀", key),
        Span::styled(" ", dim),
        Span::styled(play_glyph, key),
        Span::styled(" ", dim),
        Span::styled("▶▶", key),
        Span::styled("  ", dim),
        Span::styled("?", key),
        Span::styled(" ", dim),
        Span::styled(s.help, dim),
        Span::styled("  ", dim),
        Span::styled("Space", key),
        Span::styled(" ", dim),
        Span::styled(s.play_pause, dim),
        Span::styled("  ", dim),
        Span::styled("n", key),
        Span::styled(" ", dim),
        Span::styled(s.next, dim),
        Span::styled("  ", dim),
        Span::styled("b", key),
        Span::styled(" ", dim),
        Span::styled(s.prev, dim),
        Span::styled("  ", dim),
        Span::styled("s", key),
        Span::styled(" ", shuffle_style),
        Span::styled(s.shuffle, shuffle_style),
        Span::styled("  ", shuffle_style),
        Span::styled("r", key),
        Span::styled(" ", repeat_style),
        Span::styled(repeat_label, repeat_style),
        Span::styled("  ", repeat_style),
    ]);

    // Flow is special: the whole "f Flow" chip is white on a secondary bg,
    // with only the "f" key underlined.
    let flow_style = Theme::shortcut_flow_chip();
    let flow_width = s.flow.chars().count() as u16 + 4; // " f " + flow + " "
    let controls_right = Line::from(vec![
        Span::styled(" ", flow_style),
        Span::styled("f", flow_style.add_modifier(Modifier::UNDERLINED)),
        Span::styled(" ", flow_style),
        Span::styled(s.flow, flow_style),
        Span::styled(" ", flow_style),
    ]);

    let ctrl_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Min(1), Constraint::Length(flow_width)])
        .split(chunks[2]);
    frame.render_widget(Paragraph::new(controls_left), ctrl_chunks[0]);
    // Transport button hit areas, matching the spans drawn above:
    // "  ◀◀ ▶ ▶▶" starts at offset 2 in ctrl_chunks[0].
    let ctrl_area = ctrl_chunks[0];
    let btn = |offset: u16, width: u16| Rect {
        x: ctrl_area.x + offset,
        y: ctrl_area.y,
        width: width.min(ctrl_area.width.saturating_sub(offset)),
        height: 1,
    };
    if ctrl_area.width > 2 {
        view.record_click(btn(2, 2), ClickTarget::PrevTrack);
        view.record_click(btn(5, 1), ClickTarget::PlayPause);
        view.record_click(btn(7, 2), ClickTarget::NextTrack);
    }
    frame.render_widget(
        Paragraph::new(controls_right).alignment(Alignment::Right),
        ctrl_chunks[1],
    );
    view.record_click(ctrl_chunks[1], ClickTarget::FlowChip);
}

/// Compact mini-player for small terminals / tmux splits (`z` or `--mini`).
/// Adapts to heights 1..=8 without panicking; shows title/artist, progress
/// bar and clickable transport controls.
pub fn draw_mini(frame: &mut Frame, view: &ViewState, area: Rect) {
    if area.height == 0 || area.width == 0 {
        return;
    }
    frame.render_widget(
        Block::default().style(Style::default().bg(Theme::surface())),
        area,
    );
    let s = t();
    let status_icon = match view.status {
        PlaybackStatus::Playing => Span::styled(">> ", Style::default().fg(Color::Green)),
        PlaybackStatus::Paused => Span::styled("|| ", Style::default().fg(Color::Yellow)),
        PlaybackStatus::Loading => Span::styled(".. ", Style::default().fg(Color::Cyan)),
        PlaybackStatus::Stopped => Span::styled("[] ", Theme::dim()),
    };
    let info_rect = Rect { height: 1, ..area };
    let info_line = if let Some(ref track) = view.current_track {
        Line::from(vec![
            status_icon,
            Span::styled(
                &track.title,
                Style::default()
                    .fg(Theme::text_color())
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" - ", Theme::dim()),
            Span::styled(&track.artist, Style::default().fg(Theme::primary())),
        ])
    } else {
        Line::from(vec![
            status_icon,
            Span::styled(s.no_track_loaded, Theme::dim()),
        ])
    };
    frame.render_widget(Paragraph::new(info_line), info_rect);
    view.record_click(info_rect, ClickTarget::CurrentTrack);

    if area.height < 2 {
        return;
    }
    let progress_rect = Rect {
        x: area.x,
        y: area.y + 1,
        width: area.width,
        height: 1,
    };
    let ratio = view.progress_percent().min(1.0);
    if Theme::rounded_ui() {
        draw_gradient_bar(frame, progress_rect, ratio, &view.format_position());
    } else {
        let progress = Gauge::default()
            .gauge_style(
                Style::default()
                    .fg(Theme::progress_fill())
                    .bg(Theme::progress_bg()),
            )
            .ratio(ratio)
            .label(view.format_position());
        frame.render_widget(progress, progress_rect);
    }
    view.progress_bar_rect.set(Some(progress_rect));
    view.record_click(progress_rect, ClickTarget::ProgressBar(progress_rect));

    if area.height < 3 {
        return;
    }
    let ctrl_rect = Rect {
        x: area.x,
        y: area.y + 2,
        width: area.width,
        height: 1,
    };
    let key = Theme::shortcut_key();
    let dim = Theme::dim();
    let play_glyph = if view.status == PlaybackStatus::Playing {
        "‖"
    } else {
        "▶"
    };
    let controls = Line::from(vec![
        Span::styled("  ", dim),
        Span::styled("◀◀", key),
        Span::styled(" ", dim),
        Span::styled(play_glyph, key),
        Span::styled(" ", dim),
        Span::styled("▶▶", key),
        Span::styled("  ", dim),
        Span::styled("Space", key),
        Span::styled(" ", dim),
        Span::styled(s.play_pause, dim),
    ]);
    frame.render_widget(Paragraph::new(controls), ctrl_rect);
    let btn = |offset: u16, width: u16| Rect {
        x: ctrl_rect.x + offset,
        y: ctrl_rect.y,
        width: width.min(ctrl_rect.width.saturating_sub(offset)),
        height: 1,
    };
    if ctrl_rect.width > 2 {
        view.record_click(btn(2, 2), ClickTarget::PrevTrack);
        view.record_click(btn(5, 1), ClickTarget::PlayPause);
        view.record_click(btn(7, 2), ClickTarget::NextTrack);
    }
}
