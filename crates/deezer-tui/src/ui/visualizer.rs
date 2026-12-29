use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, Cell, Clear, Paragraph, Row, Table, Wrap};

use crate::client::ViewState;
use crate::i18n::t;
use crate::theme::Theme;

/// Draw the audio visualizer (FFT magnitude bars) inside the content area,
/// below the tab bar and above the player bar so neither is covered.
///
/// The FFT computation is driven by `view.visualizer_active` — when the view
/// is closed, no samples are extracted and CPU usage drops to zero.
pub(super) fn draw_visualizer(frame: &mut Frame, view: &ViewState) {
    let s = t();
    let area = frame.area();

    // Keep the 2-row tab bar visible at the top and the 4-row player bar at
    // the bottom; the visualizer lives in the content area between them.
    const TAB_BAR_HEIGHT: u16 = 2;
    let top = TAB_BAR_HEIGHT.min(area.height);
    let remaining = area.height.saturating_sub(top);
    let bottom = super::PLAYER_BAR_HEIGHT.min(remaining);
    let visible = Rect::new(
        area.x,
        area.y.saturating_add(top),
        area.width,
        remaining.saturating_sub(bottom),
    );
    if visible.width == 0 || visible.height == 0 {
        return;
    }

    if !view.visualizer_active {
        // Visualizer disabled — show a message with how to enable it.
        let popup_width = (visible.width * 90 / 100).max(1).min(visible.width);
        let popup_height = 7u16.min(visible.height);
        let popup_area = Rect::new(
            visible.x + (visible.width.saturating_sub(popup_width)) / 2,
            visible.y + (visible.height.saturating_sub(popup_height)) / 2,
            popup_width,
            popup_height,
        );
        frame.render_widget(Clear, popup_area);
        view.record_modal(popup_area);
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Theme::border_focused())
            .style(Style::default().bg(Theme::surface()))
            .title(t().visualizer_title);
        let inner = block.inner(popup_area);
        frame.render_widget(block, popup_area);
        let msg = Paragraph::new(Span::styled(s.visualizer_disabled_hint, Theme::dim()))
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true });
        frame.render_widget(msg, inner);
        return;
    }

    frame.render_widget(Clear, visible);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Theme::border_focused())
        .style(Style::default().bg(Theme::surface()))
        .title(t().visualizer_title);
    let inner = block.inner(visible);
    frame.render_widget(block, visible);
    if inner.width == 0 || inner.height == 0 {
        return;
    }

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(1)])
        .split(inner);
    let content_area = chunks[0];
    let footer_area = chunks[1];

    let magnitudes: &[f32] = view.fft_magnitudes.as_slice();
    if magnitudes.is_empty() {
        let msg = Paragraph::new(Span::styled(s.visualizer_no_data, Theme::dim()))
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true });
        frame.render_widget(msg, content_area);
    } else {
        let bins = magnitudes;
        let max_bins_to_show = content_area.height.max(1) as usize;
        let shown: Vec<f32> = bins.iter().take(max_bins_to_show).copied().collect();

        let peak = shown.iter().copied().fold(0.0f32, f32::max);
        if peak <= 0.0 {
            let msg = Paragraph::new(Span::styled(s.visualizer_no_data, Theme::dim()))
                .alignment(Alignment::Center);
            frame.render_widget(msg, content_area);
        } else {
            let chars = [" ", "▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];
            let rows: Vec<Row> = (0..shown.len())
                .map(|i| {
                    let v = shown[i];
                    let scaled = (v / peak.max(1e-6)) * (chars.len() - 1) as f32;
                    let idx = scaled.floor() as usize;
                    let ch = chars[idx.min(chars.len() - 1)];
                    Row::new(vec![
                        Cell::from(Span::raw(format!("{i:03} "))),
                        Cell::from(Span::raw(format!("{ch}{ch}{ch}{ch}{ch}"))),
                    ])
                })
                .collect();
            let table = Table::new(rows, [Constraint::Length(5), Constraint::Length(6)]);
            frame.render_widget(table, content_area);
        }
    }

    // Footer hints
    let hints = Line::from(vec![
        Span::styled("Esc", Theme::shortcut_key()),
        Span::styled(s.visualizer_enabled_hint, Theme::dim()),
    ]);
    frame.render_widget(
        Paragraph::new(hints).alignment(Alignment::Center),
        footer_area,
    );
}
