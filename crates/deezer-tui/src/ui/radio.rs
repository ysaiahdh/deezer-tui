use ratatui::prelude::*;
use ratatui::widgets::{Cell, Paragraph, Row, Table};

use crate::client::{ClickTarget, RowsKind, ViewState};
use crate::i18n::t;
use crate::theme::Theme;
use crate::ui::common::{filter_block, shortcut_line, table_block, table_rows_top};

pub fn draw(frame: &mut Frame, view: &ViewState, area: Rect) {
    let gap = u16::from(Theme::rounded_ui());
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Filter input
            Constraint::Length(gap),
            Constraint::Min(3), // Radios table
        ])
        .split(area);

    // Filter input
    draw_filter_input(frame, view, chunks[0]);

    // Radios table
    draw_radios_table(frame, view, chunks[2]);
}

fn draw_filter_input(frame: &mut Frame, view: &ViewState, area: Rect) {
    let s = t();
    let is_typing = view.radio_filter_typing;
    let input_block = filter_block(
        shortcut_line(if is_typing {
            s.radios_filter_typing
        } else {
            s.radios_filter_normal
        }),
        is_typing,
    );
    let inner = input_block.inner(area);

    let input_text = if view.radio_filter_input.is_empty() && !is_typing {
        Span::styled(s.radios_filter_placeholder, Theme::dim())
    } else {
        Span::styled(&view.radio_filter_input, Theme::text())
    };

    let input = Paragraph::new(input_text).block(input_block);
    frame.render_widget(input, area);
    view.record_click(area, ClickTarget::FilterInput);

    if is_typing {
        let cursor_x = inner.x + view.radio_filter_input.len() as u16;
        let cursor_y = inner.y;
        frame.set_cursor_position(Position::new(cursor_x, cursor_y));
    }
}

fn draw_radios_table(frame: &mut Frame, view: &ViewState, area: Rect) {
    let s = t();
    if view.radios_loading {
        let loading = Paragraph::new(Span::styled(s.radios_loading, Theme::dim()))
            .alignment(Alignment::Center);
        frame.render_widget(loading, area);
        return;
    }

    let filtered = &view.radios_filtered;

    if filtered.is_empty() {
        let empty = Paragraph::new(Span::styled(s.radios_no_results, Theme::dim()))
            .alignment(Alignment::Center);
        frame.render_widget(empty, area);
        return;
    }

    let header = Row::new(vec![
        Cell::from(Span::styled("#", Theme::dim())),
        Cell::from(Span::styled(s.header_radio, Theme::dim())),
    ])
    .height(1);

    let rows: Vec<Row> = filtered
        .iter()
        .enumerate()
        .map(|(i, radio)| {
            Row::new(vec![
                Cell::from(Span::styled(format!("{:>3}", i + 1), Theme::dim())),
                Cell::from(Span::styled(&radio.title, Theme::text())),
            ])
        })
        .collect();

    let title = s.radios_count_title(filtered.len());
    let widths = [Constraint::Length(4), Constraint::Fill(1)];
    let block = table_block(title, None);
    let inner = block.inner(area);
    let table = Table::new(rows, widths)
        .header(header)
        .block(block)
        .row_highlight_style(Theme::highlight())
        .highlight_symbol("> ");

    let mut table_state = view.table_state(RowsKind::Tab, view.radios_selected);
    frame.render_stateful_widget(table, area, &mut table_state);
    view.record_rows(
        inner,
        table_rows_top(),
        table_state.offset(),
        filtered.len(),
        RowsKind::Tab,
    );
}
