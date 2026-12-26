//! "Mini Wrapped" — local listening statistics (Top artists, Top songs of the
//! month, total listening time). Rendered on its own screen, reached with
//! Ctrl+Shift+S.

use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, Cell, Paragraph, Row, Table, TableState};

use crate::client::ViewState;
use crate::i18n::t;
use crate::theme::Theme;

use deezer_core::stats::StatsSummary;

fn fmt_duration(secs: u64) -> String {
    let m = secs / 60;
    let s = secs % 60;
    format!("{}:{:02}", m, s)
}

pub fn draw(frame: &mut Frame, view: &ViewState) {
    let s = t();
    let summary = view.stats_summary.clone();

    let area = frame.area();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // Title
            Constraint::Length(3), // Total listening time
            Constraint::Min(0),    // Content (tables)
        ])
        .split(area);

    // Title line
    let title = Line::from(vec![
        Span::raw(" "),
        Span::styled(s.stats_title, Theme::title()),
        Span::raw(" "),
    ]);
    frame.render_widget(
        Block::default().borders(Borders::NONE).title(title),
        chunks[0],
    );

    // Total listening time
    let total = Paragraph::new(Span::styled(
        format!(
            "{} {}",
            fmt_duration(summary.total_secs),
            s.stats_total_ecoute
        ),
        Theme::text(),
    ));
    frame.render_widget(total, chunks[1]);

    // Two tables side by side when there is room, stacked otherwise.
    let content = chunks[2];
    if content.width >= 40 {
        let inner = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(30), Constraint::Min(0)])
            .split(content);
        draw_artists(frame, view, inner[0], &summary);
        draw_month_songs(frame, view, inner[1], &summary);
    } else {
        let inner = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(3), Constraint::Min(0)])
            .split(content);
        draw_artists(frame, view, inner[0], &summary);
        draw_month_songs(frame, view, inner[1], &summary);
    }
    // No continuous animation on this screen.
}

fn draw_artists(frame: &mut Frame, _view: &ViewState, area: Rect, summary: &StatsSummary) {
    let s = t();
    let title = format!(" {} ({}) ", s.stats_top_artistes, summary.top_artists.len());
    if summary.top_artists.is_empty() {
        let empty =
            Paragraph::new(Span::styled(s.stats_empty, Theme::dim())).alignment(Alignment::Center);
        frame.render_widget(empty, area);
        return;
    }
    let header = Row::new(vec![
        Cell::from(Span::raw("")),
        Cell::from(Span::styled(s.header_artist, Theme::dim())),
        Cell::from(Span::raw(" ")),
        Cell::from(Span::raw(" ")),
        Cell::from(Span::styled(s.header_tracks, Theme::dim())),
    ])
    .height(1);

    let rows: Vec<Row> = summary
        .top_artists
        .iter()
        .take(50)
        .map(|(artist, count)| {
            Row::new(vec![
                Cell::from(Span::raw("")),
                Cell::from(Span::styled(artist, Theme::text())),
                Cell::from(Span::raw(" ")),
                Cell::from(Span::raw(" ")),
                Cell::from(Span::styled(format!("{count}"), Theme::dim())),
            ])
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Length(2),
            Constraint::Percentage(45),
            Constraint::Length(2),
            Constraint::Length(2),
            Constraint::Length(6),
        ],
    )
    .header(header)
    .block(
        Block::default()
            .borders(Borders::NONE)
            .title(title)
            .title_style(Theme::title()),
    )
    .row_highlight_style(Theme::highlight())
    .highlight_symbol("");
    let mut state = TableState::default();
    frame.render_stateful_widget(table, area, &mut state);
}

fn draw_month_songs(frame: &mut Frame, _view: &ViewState, area: Rect, summary: &StatsSummary) {
    let s = t();
    let title = format!(
        " {} ({}) ",
        s.stats_top_titres_mois,
        summary.top_songs_month.len()
    );
    if summary.top_songs_month.is_empty() {
        let empty =
            Paragraph::new(Span::styled(s.stats_empty, Theme::dim())).alignment(Alignment::Center);
        frame.render_widget(empty, area);
        return;
    }
    let header = Row::new(vec![
        Cell::from(Span::raw("")),
        Cell::from(Span::styled(s.header_title, Theme::dim())),
        Cell::from(Span::raw(" ")),
        Cell::from(Span::raw(" ")),
        Cell::from(Span::styled(s.header_duration, Theme::dim())),
    ])
    .height(1);

    let rows: Vec<Row> = summary
        .top_songs_month
        .iter()
        .take(50)
        .map(|(song, count)| {
            Row::new(vec![
                Cell::from(Span::raw("")),
                Cell::from(Span::styled(song, Theme::text())),
                Cell::from(Span::raw(" ")),
                Cell::from(Span::raw(" ")),
                Cell::from(Span::styled(format!("{count}"), Theme::dim())),
            ])
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Length(2),
            Constraint::Percentage(45),
            Constraint::Length(2),
            Constraint::Length(2),
            Constraint::Length(6),
        ],
    )
    .header(header)
    .block(
        Block::default()
            .borders(Borders::NONE)
            .title(title)
            .title_style(Theme::title()),
    )
    .row_highlight_style(Theme::highlight())
    .highlight_symbol("");
    let mut state = TableState::default();
    frame.render_stateful_widget(table, area, &mut state);
}
