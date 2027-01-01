use ratatui::prelude::*;
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};

use crate::client::{ClickTarget, PopupMenu, RowsKind, ViewState};
use crate::i18n::t;
use crate::theme::Theme;
use crate::ui::common::spaced_title;

use super::*;

/// Render a small modal with a single-line text input and a title.
pub(super) fn draw_text_input_modal(
    frame: &mut Frame,
    view: &ViewState,
    title: &str,
    value: &str,
    _cursor: usize,
) {
    let area = frame.area();
    let width = 60u16.min(area.width.saturating_sub(4));
    let popup_area = centered_rect_abs(width, 5, area);

    frame.render_widget(Clear, popup_area);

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

    // Rough cursor representation: append "│" at end of input.
    let display = format!(" {}│", value);
    let para = Paragraph::new(display).style(Theme::text());
    frame.render_widget(para, inner);
}

pub(super) fn draw_confirm_remove_favorite(
    frame: &mut Frame,
    view: &ViewState,
    title: &str,
    artist: &str,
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
        .title(s.confirm_remove_favorite_title)
        .title_style(Theme::title());

    let inner = block.inner(popup_area);
    frame.render_widget(block, popup_area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(1)])
        .split(inner);

    let prompt = s.confirm_remove_favorite_body(title, artist);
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

pub(super) fn draw_track_info(frame: &mut Frame, view: &ViewState, popup: &PopupMenu) {
    let area = frame.area();
    let popup_area = centered_rect(50, 12, area);

    frame.render_widget(Clear, popup_area);
    view.record_modal(popup_area);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Theme::border_focused())
        .style(Style::default().bg(Theme::surface()))
        .title(spaced_title(t().track_info))
        .title_style(Theme::title());

    let inner = block.inner(popup_area);
    frame.render_widget(block, popup_area);

    let s = t();
    let Some(track) = popup.track() else {
        return;
    };
    let dur = track.duration_secs();

    let info_lines = vec![
        Line::from(vec![
            Span::styled(s.info_title, Style::default().fg(Theme::text_dim_color())),
            Span::styled(&track.title, Theme::text()),
        ]),
        Line::from(vec![
            Span::styled(s.info_artist, Style::default().fg(Theme::text_dim_color())),
            Span::styled(&track.artist, Theme::text()),
        ]),
        Line::from(vec![
            Span::styled(s.info_album, Style::default().fg(Theme::text_dim_color())),
            Span::styled(&track.album, Theme::text()),
        ]),
        Line::from(vec![
            Span::styled(
                s.info_duration,
                Style::default().fg(Theme::text_dim_color()),
            ),
            Span::styled(format!("{}:{:02}", dur / 60, dur % 60), Theme::text()),
        ]),
        Line::from(vec![
            Span::styled(
                s.info_track_id,
                Style::default().fg(Theme::text_dim_color()),
            ),
            Span::styled(&track.track_id, Theme::text()),
        ]),
        Line::from(""),
        Line::from(vec![
            Span::styled("Esc", Theme::shortcut_key()),
            Span::styled(s.hint_close, Theme::dim()),
        ]),
    ];

    let paragraph = Paragraph::new(info_lines);
    frame.render_widget(paragraph, inner);
}

/// Draw the "Update Available" overlay with version info and 3 options.
pub(super) fn draw_update_available(
    frame: &mut Frame,
    view: &ViewState,
    version: &str,
    selected: usize,
) {
    let s = t();
    let area = frame.area();
    let popup_area = centered_rect(50, 10, area);

    frame.render_widget(Clear, popup_area);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Theme::border_focused())
        .style(Style::default().bg(Theme::surface()))
        .title(s.update_available_title)
        .title_style(Theme::title());

    let inner = block.inner(popup_area);
    frame.render_widget(block, popup_area);

    let current = env!("CARGO_PKG_VERSION");
    let options = [s.update_now, s.update_later, s.update_never];

    view.record_modal(popup_area);
    view.record_rows(
        inner,
        3, // two version lines + separator
        0,
        options.len(),
        RowsKind::Modal,
    );

    let mut lines: Vec<Line> = Vec::new();

    // Version info
    lines.push(Line::from(Span::styled(
        s.fmt_update_new_version(version),
        Style::default()
            .fg(Theme::success())
            .add_modifier(Modifier::BOLD),
    )));
    lines.push(Line::from(Span::styled(
        s.fmt_update_current_version(current),
        Theme::dim(),
    )));
    lines.push(Line::from("")); // separator

    // Options
    for (i, &option) in options.iter().enumerate() {
        let prefix = if i == selected { " > " } else { "   " };
        let style = if i == selected {
            Theme::highlight()
        } else {
            Theme::text()
        };
        lines.push(Line::from(Span::styled(format!("{prefix}{option}"), style)));
    }

    let paragraph = Paragraph::new(lines);
    frame.render_widget(paragraph, inner);
}

/// Draw the "Updating..." progress overlay.
pub(super) fn draw_updating(frame: &mut Frame, version: &str, progress_msg: &str) {
    let s = t();
    let area = frame.area();
    let popup_area = centered_rect(50, 5, area);

    frame.render_widget(Clear, popup_area);

    let title = format!(" {} v{} ", s.update_available_title.trim(), version);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Theme::border_focused())
        .style(Style::default().bg(Theme::surface()))
        .title(title)
        .title_style(Theme::title());

    let inner = block.inner(popup_area);
    frame.render_widget(block, popup_area);

    let text = Paragraph::new(progress_msg)
        .style(Style::default().fg(Theme::primary()))
        .alignment(Alignment::Center);
    frame.render_widget(text, inner);
}
