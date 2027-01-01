use ratatui::prelude::*;
use ratatui::widgets::{
    Block, BorderType, Borders, Cell, Clear, Paragraph, Row, Scrollbar, ScrollbarOrientation,
    ScrollbarState, Table,
};

use crate::client::{fuzzy_match, ClickTarget, RowsKind, ViewState};
use crate::i18n::t;
use crate::theme::Theme;
use crate::ui::common::shortcut_line;

use super::*;

pub(super) fn draw_playlist_picker(
    frame: &mut Frame,
    view: &ViewState,
    playlists: &[deezer_core::api::models::PlaylistData],
    selected: usize,
    loading: bool,
    filter: (&str, bool),
    track_title: &str,
) {
    let (filter_input, filter_typing) = filter;
    let area = frame.area();
    let max_height = area.height.saturating_sub(4).max(10);
    let filtered: Vec<&deezer_core::api::models::PlaylistData> = if filter_input.is_empty() {
        playlists.iter().collect()
    } else {
        let query = filter_input.to_lowercase();
        playlists
            .iter()
            .filter(|pl| fuzzy_match(&query, &pl.title.to_lowercase()))
            .collect()
    };
    // Height is based on the unfiltered count so the modal doesn't resize as the
    // user types — only the row list inside it shrinks/grows with the filter.
    let total_rows = (playlists.len() as u16) + 1; // +1 for "create" entry
    let height = if loading {
        5
    } else {
        (total_rows + 7).min(max_height) // +4 for borders/margins, +3 for filter box
    };
    let width = 70u16.min(area.width.saturating_sub(4));
    let popup_area = centered_rect_abs(width, height, area);

    frame.render_widget(Clear, popup_area);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Theme::border_focused())
        .style(Style::default().bg(Theme::surface()))
        .title(t().add_to_playlist_fmt(track_title))
        .title_style(Theme::title());

    let inner = block.inner(popup_area);
    frame.render_widget(block, popup_area);
    view.record_modal(popup_area);

    if loading {
        let loading_text = Paragraph::new(t().loading_playlists)
            .style(Theme::dim())
            .alignment(Alignment::Center);
        frame.render_widget(loading_text, inner);
        return;
    }

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(3)])
        .split(inner);

    draw_playlist_filter_input(frame, filter_input, filter_typing, chunks[0]);
    view.record_click(chunks[0], ClickTarget::PlaylistFilterInput);

    let s = t();
    let mut rows: Vec<Row> = Vec::with_capacity(filtered.len() + 1);
    // First row: "+ Create new playlist..." entry.
    rows.push(Row::new(vec![
        Cell::from(Span::styled(
            s.create_new_playlist,
            Style::default()
                .fg(Theme::primary())
                .add_modifier(Modifier::BOLD),
        )),
        Cell::from(Span::raw("")),
    ]));
    rows.extend(filtered.iter().map(|pl| {
        let kind = if pl.collaborative {
            s.playlist_kind_collaborative
        } else {
            s.playlist_kind_personal
        };
        Row::new(vec![
            Cell::from(Span::styled(
                s.playlist_item(&pl.title, pl.nb_songs),
                Theme::text(),
            )),
            Cell::from(Span::styled(kind, Theme::dim())),
        ])
    }));

    let widths = [Constraint::Min(20), Constraint::Length(16)];
    let table = Table::new(rows, widths)
        .row_highlight_style(Theme::highlight())
        .highlight_symbol(" > ");

    let mut table_state = view.table_state(RowsKind::Modal, selected);
    frame.render_stateful_widget(table, chunks[1], &mut table_state);
    view.record_rows(
        chunks[1],
        0,
        table_state.offset(),
        filtered.len() + 1,
        RowsKind::Modal,
    );

    let total = filtered.len() + 1;
    if total as u16 > chunks[1].height {
        let max_scroll = total.saturating_sub(chunks[1].height as usize);
        let mut scrollbar_state = ScrollbarState::new(max_scroll).position(selected);
        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .style(Style::default().fg(Theme::primary()));
        frame.render_stateful_widget(scrollbar, chunks[1], &mut scrollbar_state);
    }
}

fn draw_playlist_filter_input(frame: &mut Frame, filter_input: &str, is_typing: bool, area: Rect) {
    let s = t();
    let input_block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(if is_typing {
            Theme::border_focused()
        } else {
            Theme::border()
        })
        .title(shortcut_line(if is_typing {
            s.playlist_filter_typing
        } else {
            s.playlist_filter_normal
        }))
        .title_style(Theme::title());

    let input_text = if filter_input.is_empty() && !is_typing {
        Span::styled(s.playlist_filter_placeholder, Theme::dim())
    } else {
        Span::styled(filter_input, Theme::text())
    };

    let input = Paragraph::new(input_text).block(input_block);
    frame.render_widget(input, area);

    if is_typing {
        let cursor_x = area.x + 1 + filter_input.chars().count() as u16;
        let cursor_y = area.y + 1;
        frame.set_cursor_position(Position::new(cursor_x, cursor_y));
    }
}

/// Render a yes/no confirmation modal for deleting a non-empty playlist.
pub(super) fn draw_confirm_delete_playlist(
    frame: &mut Frame,
    view: &ViewState,
    title: &str,
    nb_songs: u64,
    confirm_yes: bool,
) {
    let s = t();
    let area = frame.area();
    let width = 60u16.min(area.width.saturating_sub(4));
    let popup_area = centered_rect_abs(width, 8, area);

    frame.render_widget(Clear, popup_area);
    view.record_modal(popup_area);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Theme::border_focused())
        .style(Style::default().bg(Theme::surface()))
        .title(s.confirm_delete_playlist_title)
        .title_style(Theme::title());

    let inner = block.inner(popup_area);
    frame.render_widget(block, popup_area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(1)])
        .split(inner);

    let prompt = s.confirm_delete_playlist_body(title, nb_songs);
    let para = Paragraph::new(prompt)
        .style(Theme::text())
        .wrap(ratatui::widgets::Wrap { trim: true })
        .alignment(Alignment::Center);
    frame.render_widget(para, chunks[0]);

    let yes_style = if confirm_yes {
        Theme::highlight()
    } else {
        Theme::dim()
    };
    let no_style = if !confirm_yes {
        Theme::highlight()
    } else {
        Theme::dim()
    };
    let yes_width = Span::raw(s.yes).width() as u16 + 8;
    let no_width = Span::raw(s.no).width() as u16 + 8;
    let buttons = Line::from(vec![
        Span::styled("  [ ", yes_style),
        Span::styled(s.yes, yes_style),
        Span::styled(" ]  ", yes_style),
        Span::styled("  [ ", no_style),
        Span::styled(s.no, no_style),
        Span::styled(" ]  ", no_style),
    ]);
    let para = Paragraph::new(buttons).alignment(Alignment::Center);
    frame.render_widget(para, chunks[1]);

    // Mirror the centering so each button is clickable where it was drawn.
    let total = yes_width + no_width;
    if total <= chunks[1].width {
        let x = chunks[1].x + (chunks[1].width - total) / 2;
        let button = |x: u16, width: u16| Rect {
            x,
            y: chunks[1].y,
            width,
            height: 1,
        };
        view.record_click(button(x, yes_width), ClickTarget::ConfirmChoice(true));
        view.record_click(
            button(x + yes_width, no_width),
            ClickTarget::ConfirmChoice(false),
        );
    }
}
