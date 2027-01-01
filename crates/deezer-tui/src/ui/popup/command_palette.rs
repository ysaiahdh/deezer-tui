use ratatui::prelude::*;
use ratatui::widgets::{Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph};

use crate::client::{fuzzy_match, CommandPalette, RowsKind, ViewState};
use crate::i18n::t;
use crate::theme::Theme;

use super::*;

/// Draw the Command Palette popup with a direct filter input and fuzzy-filtered list.
/// Shortcut is shown on the right of each entry (like Settings).
pub(super) fn draw_command_palette(frame: &mut Frame, view: &ViewState, palette: &CommandPalette) {
    let area = frame.area();
    let max_rows = area.height.saturating_sub(6).clamp(1, 20);
    let rows = palette.items.len().min(max_rows as usize) as u16;
    let height = rows + 5;
    let popup_area = centered_rect(50, height, area);

    frame.render_widget(Clear, popup_area);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Theme::border_focused())
        .style(Style::default().bg(Theme::surface()))
        .title(t().command_palette)
        .title_style(Theme::title());

    let inner = block.inner(popup_area);
    frame.render_widget(block, popup_area);
    view.record_modal(popup_area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Min(1)])
        .split(inner);

    let s = t();
    let filter_line = if palette.filter_input.is_empty() {
        Line::from(vec![
            Span::styled("/ ", Theme::shortcut_key()),
            Span::styled(s.search_placeholder, Theme::dim()),
        ])
    } else {
        Line::from(vec![
            Span::styled("/ ", Theme::shortcut_key()),
            Span::styled(palette.filter_input.as_str(), Theme::text()),
        ])
    };
    frame.render_widget(Paragraph::new(filter_line), chunks[0]);

    // Fuzzy filter the items
    let query = palette.filter_input.to_lowercase();
    let filtered: Vec<usize> = if query.is_empty() {
        (0..palette.items.len()).collect()
    } else {
        palette
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| fuzzy_match(&query, &item.label.to_lowercase()))
            .map(|(i, _)| i)
            .collect()
    };

    view.record_rows(chunks[1], 0, 0, filtered.len(), RowsKind::Modal);

    let mut items: Vec<ListItem> = Vec::with_capacity(filtered.len());
    for (pos, &idx) in filtered.iter().enumerate() {
        let item = &palette.items[idx];
        let style = if pos == palette.selected {
            Theme::highlight()
        } else {
            Theme::text()
        };
        let line = Line::from(vec![
            Span::raw("  "),
            Span::styled(item.label.as_str(), style),
            Span::raw(" ".repeat(
                (inner.width as usize).saturating_sub(item.label.chars().count().saturating_add(4)),
            )),
            Span::styled(item.shortcut.as_str(), Theme::shortcut_key()),
        ]);
        items.push(ListItem::new(line));
    }

    let mut state = ListState::default();
    if !filtered.is_empty() {
        state.select(Some(palette.selected.min(filtered.len() - 1)));
    }
    let list = List::new(items);
    frame.render_stateful_widget(list, chunks[1], &mut state);
}
