use ratatui::prelude::*;
use ratatui::widgets::{Block, BorderType, Borders, Clear, List, ListItem, ListState};

use crate::client::{PopupMenu, RowsKind, ViewState};
use crate::theme::Theme;

use super::*;

pub(super) fn draw_main_menu(frame: &mut Frame, view: &ViewState, popup: &PopupMenu) {
    let area = frame.area();
    let popup_area = centered_rect(40, popup.items.len() as u16 + 4, area);

    // Clear background
    frame.render_widget(Clear, popup_area);

    // Build title
    let title = if let Some(ref t) = popup.title {
        format!(" {} ", t)
    } else {
        match &popup.target {
            crate::client::PopupTarget::Track(track) => {
                format!(" {} — {} ", track.title, track.artist)
            }
            crate::client::PopupTarget::Artist { name, .. } => {
                format!(" {} ", name)
            }
            crate::client::PopupTarget::Album { title, artist, .. } => {
                format!(" {} — {} ", title, artist)
            }
            crate::client::PopupTarget::Playlist { title, .. } => {
                format!(" {} ", title)
            }
        }
    };

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Theme::border_focused())
        .style(Style::default().bg(Theme::surface()))
        .title(title)
        .title_style(Theme::title());

    let inner = block.inner(popup_area);
    frame.render_widget(block, popup_area);
    view.record_modal(popup_area);
    view.record_rows(inner, 0, 0, popup.items.len(), RowsKind::Modal);

    // Build list items
    let items: Vec<ListItem> = popup
        .items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            if item.is_header {
                ListItem::new(Line::from(Span::styled(
                    &item.label,
                    Style::default()
                        .fg(Theme::primary())
                        .add_modifier(Modifier::BOLD),
                )))
            } else {
                let prefix = if i == popup.selected { " > " } else { "   " };
                ListItem::new(Line::from(Span::styled(
                    format!("{}{}", prefix, item.label),
                    if i == popup.selected {
                        Theme::highlight()
                    } else {
                        Theme::text()
                    },
                )))
            }
        })
        .collect();

    let list = List::new(items);

    let mut list_state = ListState::default();
    list_state.select(Some(popup.selected));

    frame.render_widget(list, inner);
}
