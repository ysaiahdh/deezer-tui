use ratatui::prelude::*;
use ratatui::widgets::{Block, BorderType, Borders, Clear, List, ListItem, Paragraph};

use crate::client::{ClickTarget, RowsKind, ViewState};
use crate::i18n::t;
use crate::theme::{Theme, ThemeId};
use crate::ui::common::{shortcut_hint, spaced_title};

use super::*;

/// Draw the settings overlay with selectable entries.
pub(super) fn draw_settings_overlay(frame: &mut Frame, view: &ViewState, selected: usize) {
    let s = t();
    let vim_status = if view.vim_keys {
        "ON [ ●]"
    } else {
        "OFF [● ]"
    };
    let eq_status = if view.equalizer.enabled {
        "ON  [e]"
    } else {
        "OFF [e]"
    };
    let entries: &[(&str, &str)] = &[
        (s.settings_shortcuts, "?"),
        (s.settings_themes, ""),
        (s.settings_quality, ""),
        (s.settings_equalizer, eq_status),
        (s.settings_audio, ""),
        (s.settings_language, ""),
        (s.settings_vim_keys, vim_status),
        (s.settings_logout, ""),
        (s.settings_background, "Ctrl+Z"),
        (s.settings_quit, "q / Ctrl+Q"),
    ];

    let area = frame.area();
    let height = entries.len() as u16 + 4;
    let popup_area = centered_rect(42, height, area);

    frame.render_widget(Clear, popup_area);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Theme::border_focused())
        .style(Style::default().bg(Theme::surface()))
        .title(s.settings)
        .title_style(Theme::title());

    let inner = block.inner(popup_area);
    frame.render_widget(block, popup_area);

    view.record_modal(popup_area);
    view.record_rows(inner, 0, 0, entries.len(), RowsKind::Modal);

    let items: Vec<ListItem> = entries
        .iter()
        .enumerate()
        .map(|(i, (label, shortcut))| {
            let prefix = if i == selected { " > " } else { "   " };
            let style = if i == selected {
                Theme::highlight()
            } else {
                Theme::text()
            };
            if shortcut.is_empty() {
                ListItem::new(Line::from(Span::styled(format!("{prefix}{label}"), style)))
            } else {
                let text_part = format!("{prefix}{label}");
                // Count characters, not bytes: accented labels (e.g. "arrière")
                // are multi-byte in UTF-8 but one column wide.
                let used = (text_part.chars().count() + shortcut.chars().count()) as u16;
                let pad = inner.width.saturating_sub(used) as usize;
                let right_style = if i == selected {
                    style
                } else if i == 3 {
                    if view.equalizer.enabled {
                        Style::default().fg(Theme::primary())
                    } else {
                        Theme::dim()
                    }
                } else if i == 6 {
                    if view.vim_keys {
                        Style::default().fg(Theme::primary())
                    } else {
                        Theme::dim()
                    }
                } else {
                    Theme::shortcut_key()
                };
                ListItem::new(Line::from(vec![
                    Span::styled(text_part, style),
                    Span::styled(" ".repeat(pad), style),
                    Span::styled(*shortcut, right_style),
                ]))
            }
        })
        .collect();

    let list = List::new(items);
    frame.render_widget(list, inner);
}

/// Draw the theme picker overlay.
pub(super) fn draw_theme_picker(frame: &mut Frame, view: &ViewState, selected: usize) {
    let s = t();
    let themes = ThemeId::ALL;
    let current = Theme::current();
    let transparent = Theme::is_transparent();

    let area = frame.area();
    // transparency (1) + blank (1) + header (1) + blank (1) + themes + blank (1) + hints (1) + borders (2)
    let height = themes.len() as u16 + 8;
    let popup_area = centered_rect(45, height, area);

    frame.render_widget(Clear, popup_area);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Theme::border_focused())
        .style(Style::default().bg(Theme::surface()))
        .title(s.themes)
        .title_style(Theme::title());

    let inner = block.inner(popup_area);
    frame.render_widget(block, popup_area);

    // Split inner: slider (1) | blank (1) | theme list (fill) | blank (1) | hints (1)
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // transparency slider row
            Constraint::Length(1), // blank separator
            Constraint::Min(0),    // theme list
            Constraint::Length(1), // blank before hints
            Constraint::Length(1), // shortcut hints
        ])
        .split(inner);

    // ── Transparency toggle ──────────────────────────────────────
    // "Transparency <status> <toggle>": ON/OFF (untranslated, left-padded to 3
    // so the knob stays put) then a knob switch (knob right = on, left = off).
    // Left/Right flip it. Indent matches the theme list below.
    let (status, switch, switch_style) = if transparent {
        (
            "ON",
            "[ ●]",
            Style::default()
                .fg(Theme::primary())
                .add_modifier(Modifier::BOLD),
        )
    } else {
        ("OFF", "[● ]", Theme::dim())
    };
    let toggle_line = Line::from(vec![
        Span::styled(format!("   {} ", s.transparency_label), Theme::text()),
        Span::styled(format!("{status:<3} "), switch_style),
        Span::styled(switch, switch_style),
    ]);
    frame.render_widget(Paragraph::new(toggle_line), chunks[0]);

    // ── Theme list ───────────────────────────────────────────────
    let mut items: Vec<ListItem> = Vec::with_capacity(themes.len() + 2);

    items.push(ListItem::new(Line::from(Span::styled(
        s.official_deezer_themes,
        Style::default()
            .fg(Theme::primary())
            .add_modifier(Modifier::BOLD),
    ))));
    items.push(ListItem::new(Line::from("")));

    for (i, &theme) in themes.iter().enumerate() {
        let prefix = if i == selected { " > " } else { "   " };
        let suffix = if theme == current { "  ●" } else { "" };
        let label = format!("{}{}{}", prefix, theme.label(), suffix);
        let style = if i == selected {
            Theme::highlight()
        } else if theme == current {
            Style::default()
                .fg(Theme::primary())
                .add_modifier(Modifier::BOLD)
        } else {
            Theme::text()
        };
        items.push(ListItem::new(Line::from(Span::styled(label, style))));
    }

    frame.render_widget(List::new(items), chunks[2]);
    view.record_modal(popup_area);
    view.record_rows(
        chunks[2],
        2, // section header + blank line
        0,
        themes.len(),
        RowsKind::Modal,
    );
    view.record_click(chunks[0], ClickTarget::TransparencyToggle);

    // ── Shortcut hints ───────────────────────────────────────────
    let mut hint_spans = shortcut_hint(s.theme_picker_hint_transparency).spans;
    hint_spans.push(Span::styled("  ", Theme::dim()));
    hint_spans.extend(shortcut_hint(s.theme_picker_hint_navigate).spans);
    let hint_line = Line::from(hint_spans);
    frame.render_widget(Paragraph::new(hint_line), chunks[4]);
}

/// Draw the language picker overlay.
pub(super) fn draw_language_picker(frame: &mut Frame, view: &ViewState, selected: usize) {
    use crate::i18n::{current_locale, Locale};

    let locales = Locale::ALL;
    let current = current_locale();

    let area = frame.area();
    let height = locales.len() as u16 + 4;
    let popup_area = centered_rect(45, height, area);

    frame.render_widget(Clear, popup_area);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Theme::border_focused())
        .style(Style::default().bg(Theme::surface()))
        .title(spaced_title(t().settings_language))
        .title_style(Theme::title());

    let inner = block.inner(popup_area);
    frame.render_widget(block, popup_area);

    view.record_modal(popup_area);
    view.record_rows(inner, 0, 0, locales.len(), RowsKind::Modal);

    let items: Vec<ListItem> = locales
        .iter()
        .enumerate()
        .map(|(i, &locale)| {
            let prefix = if i == selected { " > " } else { "   " };
            let suffix = if locale == current { "  ●" } else { "" };
            let label = format!("{}{}{}", prefix, locale.label(), suffix);
            let style = if i == selected {
                Theme::highlight()
            } else if locale == current {
                Style::default()
                    .fg(Theme::primary())
                    .add_modifier(Modifier::BOLD)
            } else {
                Theme::text()
            };
            ListItem::new(Line::from(Span::styled(label, style)))
        })
        .collect();

    let list = List::new(items);
    frame.render_widget(list, inner);
}

/// Draw the audio quality picker overlay.
pub(super) fn draw_quality_picker(frame: &mut Frame, view: &ViewState, selected: usize) {
    use deezer_core::api::models::AudioQuality;

    let qualities = AudioQuality::ALL;

    let area = frame.area();
    let height = qualities.len() as u16 + 4;
    let popup_area = centered_rect(50, height, area);

    frame.render_widget(Clear, popup_area);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Theme::border_focused())
        .style(Style::default().bg(Theme::surface()))
        .title(spaced_title(t().settings_quality))
        .title_style(Theme::title());

    let inner = block.inner(popup_area);
    frame.render_widget(block, popup_area);

    view.record_modal(popup_area);
    view.record_rows(inner, 0, 0, qualities.len(), RowsKind::Modal);

    let items: Vec<ListItem> = qualities
        .iter()
        .enumerate()
        .map(|(i, &q)| {
            let prefix = if i == selected { " > " } else { "   " };
            let label = format!("{}{}", prefix, q.label());
            let style = if i == selected {
                Theme::highlight()
            } else {
                Theme::text()
            };
            ListItem::new(Line::from(Span::styled(label, style)))
        })
        .collect();

    let list = List::new(items);
    frame.render_widget(list, inner);
}
