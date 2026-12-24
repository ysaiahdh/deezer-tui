use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, Clear, List, ListItem};

use crate::client::{fuzzy_match, CommandPalette, RowsKind, ViewState};
use crate::i18n::t;
use crate::theme::Theme;

use super::*;

/// Draw the Command Palette popup with fuzzy-filtered command list.
/// Shortcut is shown on the right of each entry (like Settings).
pub(super) fn draw_command_palette(frame: &mut Frame, view: &ViewState, palette: &CommandPalette) {
    let area = frame.area();
    let height = palette.items.len() as u16 + 4;
    let popup_area = centered_rect(50, height, area);

    frame.render_widget(Clear, popup_area);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Theme::border_focused())
        .style(Style::default().bg(Theme::surface()))
        .title(t().command_palette)
        .title_style(Theme::title());

    let inner = block.inner(popup_area);
    frame.render_widget(block, popup_area);
    view.record_modal(popup_area);
    view.record_rows(inner, 0, 0, palette.items.len(), RowsKind::Modal);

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

    let mut items: Vec<ListItem> = Vec::with_capacity(filtered.len());
    for &idx in &filtered {
        let item = &palette.items[idx];
        let style = if idx == palette.selected {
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

    let list = List::new(items);
    frame.render_widget(list, inner);
}
