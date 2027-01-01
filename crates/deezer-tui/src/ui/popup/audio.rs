use ratatui::prelude::*;
use ratatui::widgets::{Block, BorderType, Borders, Clear, List, ListItem, Paragraph};

use crate::client::{RowsKind, ViewState};
use crate::i18n::t;
use crate::theme::Theme;
use crate::ui::common::{shortcut_hint, spaced_title};

use super::*;

fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;
    let n = bytes as f64;
    if n >= GIB {
        format!("{:.2} GiB", n / GIB)
    } else if n >= MIB {
        format!("{:.1} MiB", n / MIB)
    } else {
        format!("{:.0} KiB", n / KIB)
    }
}

/// Draw the Audio settings popup: playback, device and network/storage controls.
pub(super) fn draw_audio(frame: &mut Frame, view: &ViewState, selected: usize) {
    let s = t();
    let on_off = |b: bool| if b { "ON" } else { "OFF" };
    let device = view
        .output_device
        .clone()
        .unwrap_or_else(|| s.audio_system_default.to_string());

    let entries: Vec<(&str, String)> = vec![
        (
            s.audio_crossfade,
            format!("{:.1} s", view.audio.crossfade_secs),
        ),
        (s.audio_speed, format!("{:.2}x", view.audio.playback_speed)),
        (s.audio_balance, format!("{:+.2}", view.audio.balance)),
        (s.audio_mono, on_off(view.audio.mono).to_string()),
        (
            s.audio_normalize,
            on_off(view.audio.normalize_audio).to_string(),
        ),
        (s.audio_output_device, device),
        (s.audio_low_data, on_off(view.audio.low_data).to_string()),
        (
            s.audio_cache_ttl,
            format!("{} s", view.audio.cache_ttl_secs),
        ),
        (
            s.audio_prebuffer,
            format_bytes(view.audio.prebuffer_bytes as u64),
        ),
        (
            s.audio_cdn_backoff,
            format!("{} s", view.audio.cdn_backoff_secs),
        ),
        (
            s.audio_offline_limit,
            format_bytes(view.audio.offline_max_bytes),
        ),
    ];

    let area = frame.area();
    // rows + blank (1) + hints (1) + borders (2)
    let height = entries.len() as u16 + 4;
    let popup_area = centered_rect(60, height, area);

    frame.render_widget(Clear, popup_area);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Theme::border_focused())
        .style(Style::default().bg(Theme::surface()))
        .title(spaced_title(s.settings_audio))
        .title_style(Theme::title());

    let inner = block.inner(popup_area);
    frame.render_widget(block, popup_area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(entries.len() as u16),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .split(inner);

    view.record_modal(popup_area);
    view.record_rows(chunks[0], 0, 0, entries.len(), RowsKind::Modal);

    let items: Vec<ListItem> = entries
        .iter()
        .enumerate()
        .map(|(i, (label, value))| {
            let prefix = if i == selected { " > " } else { "   " };
            let style = if i == selected {
                Theme::highlight()
            } else {
                Theme::text()
            };
            let text_part = format!("{prefix}{label}");
            let used = (text_part.chars().count() + value.chars().count()) as u16;
            let pad = chunks[0].width.saturating_sub(used) as usize;
            let value_style = if i == selected {
                style
            } else if i == 5 {
                Theme::shortcut_key()
            } else {
                Theme::text()
            };
            ListItem::new(Line::from(vec![
                Span::styled(text_part, style),
                Span::styled(" ".repeat(pad), style),
                Span::styled(value.clone(), value_style),
            ]))
        })
        .collect();
    frame.render_widget(List::new(items), chunks[0]);

    let hint = shortcut_hint(s.audio_hint);
    frame.render_widget(Paragraph::new(hint), chunks[2]);
}
