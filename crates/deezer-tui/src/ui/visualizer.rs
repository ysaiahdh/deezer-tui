use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, Cell, Clear, Paragraph, Row, Table};

use crate::client::ViewState;
use crate::i18n::t;
use crate::theme::Theme;

use super::popup::centered_rect;

/// Draw the full-screen audio visualizer (FFT magnitude bars).
///
/// Uses Unicode block characters to render a lightweight CAVA-style spectrum.
/// The FFT computation is driven by `view.visualizer_active` — when the view
/// is closed, no samples are extracted and CPU usage drops to zero.
pub(super) fn draw_visualizer(frame: &mut Frame, view: &ViewState) {
    let s = t();
    let area = frame.area();

    if !view.visualizer_active {
        // Visualizer disabled — show a message with how to enable it.
        let popup_area = centered_rect(90, 7, area);
        frame.render_widget(Clear, popup_area);
        view.record_modal(popup_area);
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Theme::border_focused())
            .style(Style::default().bg(Theme::surface()))
            .title(t().visualizer_title);
        frame.render_widget(block, popup_area);
        let msg = Paragraph::new(Span::styled(s.visualizer_disabled_hint, Theme::dim()))
            .alignment(Alignment::Center);
        frame.render_widget(msg, popup_area);
        return;
    }

    // No data yet — fetch from the engine on first frame.
    let magnitudes: &[f32] = view.fft_magnitudes.as_slice();
    if magnitudes.is_empty() {
        let msg = Paragraph::new(Span::styled(s.visualizer_no_data, Theme::dim()))
            .alignment(Alignment::Center);
        frame.render_widget(msg, area);
        return;
    }

    // Draw the spectrum as Unicode bars.
    let bins = magnitudes;
    let max_bins_to_show = (area.height.saturating_sub(4)).max(4) as usize;
    let shown: Vec<f32> = bins.iter().take(max_bins_to_show).cloned().collect();

    // Find the max for scaling.
    let peak = shown.iter().copied().fold(0.0f32, f32::max);
    if peak <= 0.0 {
        return;
    }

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
    frame.render_widget(table, area);

    // Footer hints
    let hints = Line::from(vec![
        Span::styled("Esc", Theme::shortcut_key()),
        Span::styled(s.visualizer_enabled_hint, Theme::dim()),
    ]);
    frame.render_widget(
        Paragraph::new(hints).alignment(Alignment::Center),
        Rect::new(area.x, area.y + area.height - 1, area.width, 1),
    );
}
