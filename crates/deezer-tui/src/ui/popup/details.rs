use ratatui::prelude::*;
use ratatui::widgets::{Block, BorderType, Borders, Cell, Clear, Paragraph, Row, Table};

use crate::client::{RowsKind, ViewState};
use crate::i18n::t;
use crate::theme::Theme;
use crate::ui::common::{
    draw_list_scrollbar, shortcut_line, split_list_scrollbar, track_status, STATUS_WIDTH,
};

use super::*;

/// Draw the playlist detail modal.
/// Renders the tracks of a playlist, or the episodes of a podcast show when
/// `is_show` is set — both live in `view.playlist_detail`.
pub(super) fn draw_playlist_detail(
    frame: &mut Frame,
    view: &ViewState,
    selected: usize,
    is_show: bool,
) {
    let area = frame.area();

    let detail = match &view.playlist_detail {
        Some(d) => d,
        None => {
            // Loading state
            let popup_area = centered_rect(60, 5, area);
            frame.render_widget(Clear, popup_area);
            view.record_modal(popup_area);
            let block = Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Theme::border_focused())
                .style(Style::default().bg(Theme::surface()))
                .title(t().playlist)
                .title_style(Theme::title());
            let msg = Paragraph::new(Span::styled(t().loading, Theme::dim()))
                .alignment(Alignment::Center)
                .block(block);
            frame.render_widget(msg, popup_area);
            return;
        }
    };

    // Playlists gain a `/` title search box; a podcast show keeps its plain list.
    let show_filter = !is_show;
    // Filtered track list, each paired with its real index in the playlist.
    let tracks = view.playlist_detail_tracks_filtered();
    let selected = selected.min(tracks.len().saturating_sub(1));

    let reserve = if show_filter { 11 } else { 8 };
    let extra = if show_filter { 10 } else { 7 }; // + filter box (3) for playlists
                                                  // Size the modal from the full track count so it doesn't shrink as the
                                                  // filter narrows the visible rows.
    let total_tracks = detail.tracks.len();
    let visible_count = (total_tracks as u16).min(area.height.saturating_sub(reserve));
    let height = visible_count + extra;
    let popup_area = centered_rect(80, height, area);

    frame.render_widget(Clear, popup_area);

    view.record_modal(popup_area);

    let title = format!(" {} ", detail.title);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Theme::border_focused())
        .style(Style::default().bg(Theme::surface()))
        .title(title)
        .title_style(Theme::title());

    let inner = block.inner(popup_area);
    frame.render_widget(block, popup_area);

    let s = t();

    // Split inner: subtitle + [filter box] + list + footer
    let constraints: &[Constraint] = if show_filter {
        &[
            Constraint::Length(1), // subtitle
            Constraint::Length(3), // filter box
            Constraint::Min(1),    // track list
            Constraint::Length(1), // footer hints
        ]
    } else {
        &[
            Constraint::Length(1), // subtitle
            Constraint::Min(1),    // track list
            Constraint::Length(1), // footer hints
        ]
    };
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(inner);
    let (subtitle_area, list_area, footer_area) = if show_filter {
        (chunks[0], chunks[2], chunks[3])
    } else {
        (chunks[0], chunks[1], chunks[2])
    };

    // Subtitle: creator + track count (episode count for a show, which has no creator)
    let subtitle_text = if is_show {
        format!("{} {}", detail.nb_tracks, s.cat_episodes)
    } else {
        s.playlist_subtitle(&detail.creator, detail.nb_tracks)
    };
    let subtitle = Line::from(vec![Span::styled(subtitle_text, Theme::dim())]);
    frame.render_widget(
        Paragraph::new(subtitle).alignment(Alignment::Center),
        subtitle_area,
    );

    // Filter input box (playlists only).
    if show_filter {
        let is_typing = view.playlist_detail_filter_typing;
        let input_block = Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(if is_typing {
                Theme::border_focused()
            } else {
                Theme::border()
            })
            .title(shortcut_line(if is_typing {
                s.favorites_filter_typing
            } else {
                s.favorites_filter_normal
            }))
            .title_top(
                Line::from(vec![
                    Span::styled(format!(" {}: ", s.sort_label), Theme::dim()),
                    Span::styled(view.playlist_detail_sort.label(), Theme::title()),
                    Span::raw(" "),
                ])
                .right_aligned(),
            )
            .title_style(Theme::title());
        let input_text = if view.playlist_detail_filter_input.is_empty() && !is_typing {
            Span::styled(s.playlist_detail_filter_placeholder, Theme::dim())
        } else {
            Span::styled(&view.playlist_detail_filter_input, Theme::text())
        };
        frame.render_widget(Paragraph::new(input_text).block(input_block), chunks[1]);
        view.record_click(chunks[1], crate::client::ClickTarget::FilterInput);
        if is_typing {
            let cursor_x = chunks[1].x + 1 + view.playlist_detail_filter_input.len() as u16;
            frame.set_cursor_position(Position::new(cursor_x, chunks[1].y + 1));
        }
    }

    if tracks.is_empty() {
        let empty =
            Paragraph::new(Span::styled(s.no_tracks, Theme::dim())).alignment(Alignment::Center);
        frame.render_widget(empty, list_area);
        return;
    }

    // Table header
    let (col_title, col_author) = if is_show {
        (s.header_episode, s.header_podcast)
    } else {
        (s.header_title, s.header_artist)
    };
    let header = Row::new(vec![
        Cell::from(Span::raw("")),
        Cell::from(Span::styled(col_title, Theme::dim())),
        Cell::from(Span::styled(col_author, Theme::dim())),
        Cell::from(Span::styled(
            if is_show { "" } else { s.header_album },
            Theme::dim(),
        )),
        Cell::from(Span::styled(s.header_duration, Theme::dim())),
    ])
    .height(1);

    let rows: Vec<Row> = tracks
        .iter()
        .enumerate()
        .map(|(i, (_track_index, track))| {
            let dur = track.duration_secs();
            let is_selected = i == selected;
            let is_fav = if is_show {
                false
            } else {
                view.is_track_favorite(&track.track_id)
            };
            let is_current = view
                .current_track
                .as_ref()
                .is_some_and(|ct| ct.track_id == track.track_id);

            Row::new(vec![
                Cell::from(track_status(is_selected, is_current, is_fav, view.status)),
                Cell::from(Span::styled(&track.title, Theme::text())),
                Cell::from(Span::styled(
                    &track.artist,
                    Style::default().fg(Theme::primary()),
                )),
                Cell::from(Span::styled(&track.album, Theme::dim())),
                Cell::from(Span::styled(
                    format!("{}:{:02}", dur / 60, dur % 60),
                    Theme::dim(),
                )),
            ])
        })
        .collect();

    let widths = [
        Constraint::Length(STATUS_WIDTH),
        Constraint::Percentage(35),
        Constraint::Percentage(25),
        Constraint::Percentage(25),
        Constraint::Length(6),
    ];

    let table = Table::new(rows, widths)
        .header(header)
        .row_highlight_style(Theme::highlight())
        .highlight_symbol("");

    let (table_area, scrollbar_track) = split_list_scrollbar(list_area, 1, tracks.len());
    let mut table_state = view.table_state(RowsKind::PlaylistDetail, selected);
    frame.render_stateful_widget(table, table_area, &mut table_state);
    if let Some(track) = scrollbar_track {
        draw_list_scrollbar(frame, track, table_state.offset(), tracks.len());
    }
    view.record_rows(
        table_area,
        1, // header
        table_state.offset(),
        tracks.len(),
        RowsKind::PlaylistDetail,
    );

    // Footer hints — a show has no context menu and no offline download
    let mut hint_spans = vec![
        Span::styled("Enter", Theme::shortcut_key()),
        Span::styled(s.hint_play, Theme::dim()),
    ];
    if !is_show {
        hint_spans.extend([
            Span::styled("L / f", Theme::shortcut_key()),
            Span::styled(s.hint_favorite, Theme::dim()),
            Span::styled("/", Theme::shortcut_key()),
            Span::styled(s.hint_filter, Theme::dim()),
            Span::styled("o", Theme::shortcut_key()),
            Span::styled(s.hint_sort, Theme::dim()),
            Span::styled("x", Theme::shortcut_key()),
            Span::styled(s.hint_menu, Theme::dim()),
            Span::styled("d", Theme::shortcut_key()),
            Span::styled(s.hint_download_album, Theme::dim()),
        ]);
    }
    hint_spans.extend([
        Span::styled("Esc", Theme::shortcut_key()),
        Span::styled(s.hint_close, Theme::dim()),
    ]);
    let footer = Paragraph::new(Line::from(hint_spans)).alignment(Alignment::Center);
    frame.render_widget(footer, footer_area);
}

pub(super) fn draw_waiting_list(frame: &mut Frame, view: &ViewState, selected: usize) {
    let s = t();
    let area = frame.area();
    let queue = &view.queue;

    let visible_count = (queue.len() as u16).min(area.height.saturating_sub(8));
    let height = if queue.is_empty() {
        8
    } else {
        visible_count + 6
    }; // min height for empty msg
    let popup_area = centered_rect(80, height, area);

    frame.render_widget(Clear, popup_area);

    view.record_modal(popup_area);

    let title = s.waiting_list_title(queue.len());
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Theme::border_focused())
        .style(Style::default().bg(Theme::surface()))
        .title(title)
        .title_style(Theme::title());

    let inner = block.inner(popup_area);
    frame.render_widget(block, popup_area);

    if queue.is_empty() {
        let empty = Paragraph::new(vec![
            Line::from(Span::styled(
                s.queue_empty_title,
                Style::default()
                    .fg(Theme::primary())
                    .add_modifier(Modifier::BOLD),
            )),
            Line::from(""),
            Line::from(Span::styled(s.queue_empty_subtitle, Theme::dim())),
        ])
        .alignment(Alignment::Center);
        // Vertically center the 3 lines within inner
        let top_pad = inner.height.saturating_sub(3) / 2;
        let centered = Rect {
            y: inner.y + top_pad,
            height: inner.height.saturating_sub(top_pad),
            ..inner
        };
        frame.render_widget(empty, centered);
        return;
    }

    // Split inner into table area + footer hint
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(1)])
        .split(inner);

    // Table header
    let header = Row::new(vec![
        Cell::from(Span::raw("")),
        Cell::from(Span::styled(s.header_title, Theme::dim())),
        Cell::from(Span::styled(s.header_artist, Theme::dim())),
        Cell::from(Span::styled(s.header_album, Theme::dim())),
        Cell::from(Span::styled(s.header_duration, Theme::dim())),
    ])
    .height(1);

    let rows: Vec<Row> = queue
        .iter()
        .enumerate()
        .map(|(i, track)| {
            let dur = track.duration_secs();
            let is_selected = i == selected;
            let is_current = i == view.queue_index;
            let is_fav = view.is_track_favorite(&track.track_id);

            Row::new(vec![
                Cell::from(track_status(is_selected, is_current, is_fav, view.status)),
                Cell::from(Span::styled(&track.title, Theme::text())),
                Cell::from(Span::styled(
                    &track.artist,
                    Style::default().fg(Theme::primary()),
                )),
                Cell::from(Span::styled(&track.album, Theme::dim())),
                Cell::from(Span::styled(
                    format!("{}:{:02}", dur / 60, dur % 60),
                    Theme::dim(),
                )),
            ])
        })
        .collect();

    let widths = [
        Constraint::Length(STATUS_WIDTH),
        Constraint::Percentage(35),
        Constraint::Percentage(25),
        Constraint::Percentage(25),
        Constraint::Length(6),
    ];

    let table = Table::new(rows, widths)
        .header(header)
        .row_highlight_style(Theme::highlight())
        .highlight_symbol("");

    let mut table_state = view.table_state(RowsKind::WaitingList, selected);
    frame.render_stateful_widget(table, chunks[0], &mut table_state);
    view.record_rows(
        chunks[0],
        1, // header
        table_state.offset(),
        queue.len(),
        RowsKind::WaitingList,
    );

    // Footer hints
    let hints = Line::from(vec![
        Span::styled("J / K", Theme::shortcut_key()),
        Span::styled(s.hint_reorder, Theme::dim()),
        Span::styled("S", Theme::shortcut_key()),
        Span::styled(s.hint_save_queue, Theme::dim()),
        Span::styled("d", Theme::shortcut_key()),
        Span::styled(s.hint_remove, Theme::dim()),
        Span::styled("L / f", Theme::shortcut_key()),
        Span::styled(s.hint_favorite, Theme::dim()),
        Span::styled("x", Theme::shortcut_key()),
        Span::styled(s.hint_menu, Theme::dim()),
        Span::styled("Esc", Theme::shortcut_key()),
        Span::styled(s.hint_close, Theme::dim()),
    ]);
    let footer = Paragraph::new(hints).alignment(Alignment::Center);
    frame.render_widget(footer, chunks[1]);
}

/// Draw the track list of a downloaded album or playlist, with its own filter.
pub(super) fn draw_offline_detail(
    frame: &mut Frame,
    view: &ViewState,
    playlist: bool,
    index: usize,
    selected: usize,
) {
    let s = t();
    let area = frame.area();
    let tracks = view.offline_detail_tracks(playlist, index);

    let visible_count = (tracks.len() as u16).min(area.height.saturating_sub(11));
    let height = visible_count + 9; // borders + title + filter box + header + footer
    let popup_area = centered_rect(80, height, area);

    frame.render_widget(Clear, popup_area);
    view.record_modal(popup_area);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Theme::border_focused())
        .style(Style::default().bg(Theme::surface()))
        .title(view.offline_detail_title(playlist, index))
        .title_style(Theme::title());

    let inner = block.inner(popup_area);
    frame.render_widget(block, popup_area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Filter input
            Constraint::Min(1),    // Track table
            Constraint::Length(1), // Footer hints
        ])
        .split(inner);

    // Filter input
    let is_typing = view.offline_detail_filter_typing;
    let input_block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(if is_typing {
            Theme::border_focused()
        } else {
            Theme::border()
        })
        .title(shortcut_line(if is_typing {
            s.favorites_filter_typing
        } else {
            s.favorites_filter_normal
        }))
        .title_style(Theme::title());
    let input_text = if view.offline_detail_filter_input.is_empty() && !is_typing {
        Span::styled(s.offline_filter_placeholder, Theme::dim())
    } else {
        Span::styled(&view.offline_detail_filter_input, Theme::text())
    };
    frame.render_widget(Paragraph::new(input_text).block(input_block), chunks[0]);
    view.record_click(chunks[0], crate::client::ClickTarget::FilterInput);
    if is_typing {
        let cursor_x = chunks[0].x + 1 + view.offline_detail_filter_input.len() as u16;
        frame.set_cursor_position(Position::new(cursor_x, chunks[0].y + 1));
    }

    if tracks.is_empty() {
        let empty = Paragraph::new(Span::styled(s.offline_empty, Theme::dim()))
            .alignment(Alignment::Center);
        frame.render_widget(empty, chunks[1]);
        return;
    }

    let header = Row::new(vec![
        Cell::from(Span::raw("")),
        Cell::from(Span::styled(s.header_title, Theme::dim())),
        Cell::from(Span::styled(s.header_artist, Theme::dim())),
        Cell::from(Span::styled(s.header_duration, Theme::dim())),
    ])
    .height(1);

    let rows: Vec<Row> = tracks
        .iter()
        .enumerate()
        .map(|(i, (_track_index, track))| {
            let dur = track.duration_secs();
            let is_selected = i == selected;
            let is_current = view
                .current_track
                .as_ref()
                .is_some_and(|ct| ct.track_id == track.track_id);
            let is_fav = view.is_track_favorite(&track.track_id);
            Row::new(vec![
                Cell::from(track_status(is_selected, is_current, is_fav, view.status)),
                Cell::from(Span::styled(&track.title, Theme::text())),
                Cell::from(Span::styled(
                    &track.artist,
                    Style::default().fg(Theme::primary()),
                )),
                Cell::from(Span::styled(
                    format!("{}:{:02}", dur / 60, dur % 60),
                    Theme::dim(),
                )),
            ])
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Length(STATUS_WIDTH),
            Constraint::Percentage(45),
            Constraint::Percentage(35),
            Constraint::Length(6),
        ],
    )
    .header(header)
    .row_highlight_style(Theme::highlight())
    .highlight_symbol("");

    let mut table_state = view.table_state(RowsKind::OfflineDetail, selected);
    frame.render_stateful_widget(table, chunks[1], &mut table_state);
    view.record_rows(
        chunks[1],
        1, // header
        table_state.offset(),
        tracks.len(),
        RowsKind::OfflineDetail,
    );

    let hints = Line::from(vec![
        Span::styled("Enter", Theme::shortcut_key()),
        Span::styled(s.hint_play, Theme::dim()),
        Span::styled("/", Theme::shortcut_key()),
        Span::styled(s.hint_filter, Theme::dim()),
        Span::styled("x", Theme::shortcut_key()),
        Span::styled(s.hint_menu, Theme::dim()),
        Span::styled("Esc", Theme::shortcut_key()),
        Span::styled(s.hint_close, Theme::dim()),
    ]);
    frame.render_widget(
        Paragraph::new(hints).alignment(Alignment::Center),
        chunks[2],
    );
}
