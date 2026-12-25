use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, Cell, Clear, Paragraph, Row, Table};

use crate::client::{RowsKind, ViewState};
use crate::i18n::t;
use crate::theme::Theme;
use crate::ui::common::{draw_list_scrollbar, split_list_scrollbar};

use super::popup::centered_rect;

/// Draw the synchronized lyrics (LRC) view.
///
/// Shows the currently playing track's lyrics with the active line
/// highlighted. Pressing Enter on a line seeks to that line's timestamp.
pub(super) fn draw_lyrics(frame: &mut Frame, view: &ViewState, selected: usize) {
    let s = t();
    let area = frame.area();

    let lyrics = match &view.lyrics_data {
        Some(l) => l,
        None => {
            // No lyrics loaded — show a message.
            let popup_area = centered_rect(80, 7, area);
            frame.render_widget(Clear, popup_area);
            view.record_modal(popup_area);
            let block = Block::default()
                .borders(Borders::ALL)
                .border_style(Theme::border_focused())
                .style(Style::default().bg(Theme::surface()))
                .title(t().lyrics_view_title);
            frame.render_widget(block, popup_area);
            let msg = Paragraph::new(Span::styled(s.lyrics_no_lyrics, Theme::dim()))
                .alignment(Alignment::Center);
            frame.render_widget(msg, popup_area);
            return;
        }
    };

    let tracks = &lyrics.tracks;
    if tracks.is_empty() {
        let popup_area = centered_rect(80, 7, area);
        frame.render_widget(Clear, popup_area);
        view.record_modal(popup_area);
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(Theme::border_focused())
            .style(Style::default().bg(Theme::surface()))
            .title(t().lyrics_view_title);
        frame.render_widget(block, popup_area);
        let msg = Paragraph::new(Span::styled(s.lyrics_no_lyrics, Theme::dim()))
            .alignment(Alignment::Center);
        frame.render_widget(msg, popup_area);
        return;
    }

    // Clamp selection.
    let selected = selected.min(tracks.len() - 1);

    let title = format!(" {} — {} ", lyrics.title, lyrics.artist);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Theme::border_focused())
        .style(Style::default().bg(Theme::surface()))
        .title(title)
        .title_style(Theme::title());

    let inner = block.inner(area);
    frame.render_widget(block, area);

    // Layout: title line + table
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // title
            Constraint::Min(1),    // lyrics list
        ])
        .split(inner);
    let (title_line, list_area) = (chunks[0], chunks[1]);

    // Highlight the active line.
    let rows: Vec<Row> = tracks
        .iter()
        .enumerate()
        .map(|(i, line)| {
            let is_active = i == selected;
            let pos = view.position_secs as f64;
            let is_current_line =
                pos >= line.start_secs && (i + 1 == tracks.len() || pos < tracks[i + 1].start_secs);

            let start_str = format!(
                "{}:{:02}",
                (line.start_secs / 60.0) as u64,
                (line.start_secs % 60.0) as u64
            );
            Row::new(vec![
                Cell::from(Span::raw(start_str)),
                Cell::from(Span::styled(
                    if is_active {
                        format!("> {}", line.text)
                    } else {
                        line.text.clone()
                    },
                    if is_active {
                        Theme::highlight()
                    } else if is_current_line {
                        Theme::text()
                    } else {
                        Theme::dim()
                    },
                )),
            ])
        })
        .collect();

    let table = Table::new(rows, [Constraint::Length(6), Constraint::Percentage(100)])
        .header(
            Row::new(vec![
                Cell::from(Span::raw("Time")),
                Cell::from(Span::styled(s.header_title, Theme::dim())),
            ])
            .height(1),
        )
        .row_highlight_style(Theme::highlight())
        .highlight_symbol("");

    let (table_area, scrollbar_track) = split_list_scrollbar(list_area, 1, tracks.len());
    let mut table_state = view.table_state(RowsKind::Lyrics, selected);
    frame.render_stateful_widget(table, table_area, &mut table_state);
    if let Some(track) = scrollbar_track {
        draw_list_scrollbar(frame, track, table_state.offset(), tracks.len());
    }
    view.record_rows(
        table_area,
        1, // header
        table_state.offset(),
        tracks.len(),
        RowsKind::Lyrics,
    );

    // Footer hints
    let hints = Line::from(vec![
        Span::styled("Enter", Theme::shortcut_key()),
        Span::styled(s.lyrics_seeking_hint, Theme::dim()),
        Span::styled("Esc", Theme::shortcut_key()),
        Span::styled(s.hint_close, Theme::dim()),
    ]);
    frame.render_widget(
        Paragraph::new(hints).alignment(Alignment::Center),
        title_line,
    );
}
