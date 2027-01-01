use ratatui::prelude::*;
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph, Scrollbar,
    ScrollbarOrientation, ScrollbarState,
};

use crate::client::ViewState;
use crate::i18n::t;
use crate::release_notes::NoteLine;
use crate::theme::Theme;
use crate::ui::common::{draw_list_scrollbar, split_list_scrollbar};

use super::*;

/// Draw the help overlay showing all keyboard shortcuts grouped by section.
pub(super) fn draw_help_overlay(frame: &mut Frame, view: &ViewState, scroll: usize) -> usize {
    let s = t();
    // (Option<key>, label) — None key = section header
    let shortcuts: Vec<(Option<&str>, &str)> = vec![
        // Navigation
        (None, s.help_section_navigation),
        (Some("Tab / Shift+Tab"), s.help_switch_tabs),
        (Some("Ctrl+F or /"), s.help_search),
        (Some("Enter"), s.help_play_submit),
        (Some("Esc"), s.help_settings_back),
        (
            Some(if view.vim_keys {
                "j/k or Up/Down"
            } else {
                "Up/Down"
            }),
            s.help_navigate_list,
        ),
        (Some("Home/End"), s.help_list_first_last),
        (Some("PgUp/PgDn"), s.help_list_page),
        (
            Some(if view.vim_keys {
                "h/l or Left/Right"
            } else {
                "Left/Right"
            }),
            s.help_navigate_categories,
        ),
        // Playback
        (None, s.help_section_playback),
        (Some("Space"), s.help_play_pause),
        (Some("n"), s.help_next_track),
        (Some("b"), s.help_prev_track),
        (Some("Ctrl+→"), s.help_seek_forward),
        (Some("Ctrl+←"), s.help_seek_backward),
        (Some("s"), s.help_toggle_shuffle),
        (Some("r"), s.help_cycle_repeat),
        (
            Some(if view.vim_keys {
                "L or Ctrl+L"
            } else {
                "l, L or Ctrl+L"
            }),
            s.help_like_track,
        ),
        (Some("+/-"), s.help_volume),
        // Menus
        (None, s.help_section_menus),
        (Some("a"), s.help_album_detail),
        (Some("t"), s.help_artist_detail),
        (Some("w"), s.help_waiting_list),
        (Some("J / K"), s.hint_reorder.trim()),
        (Some("x / m"), s.help_context_menu),
        (Some("Ctrl+K"), s.command_palette.trim()),
        (Some("Ctrl+Space"), s.help_playing_menu),
        (Some("?"), s.help_this_help),
        (Some("Ctrl+O"), s.help_settings),
        (Some("i"), s.help_info),
        (Some("e"), s.help_eq_bypass),
        (Some("E"), s.help_eq_editor),
        (Some("y"), s.lyrics_view_title.trim()),
        (Some("v"), s.visualizer_title.trim()),
        (Some("z"), s.mini_player),
        // Actions
        (None, s.help_section_actions),
        (Some("f"), s.help_start_flow),
        (Some("g"), s.help_shuffle_favorites),
        (Some("R"), s.refresh_favorites),
        (Some("c / C"), s.copy_url),
        (Some("Ctrl+Shift+S"), s.stats_title.trim()),
        (Some("q / Ctrl+Q"), s.help_quit),
        (Some("Ctrl+Z"), s.help_detach),
    ];

    let area = frame.area();
    let ideal_height = shortcuts.len() as u16 + 4;
    let popup_area = centered_rect(60, ideal_height, area);

    frame.render_widget(Clear, popup_area);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Theme::border_focused())
        .style(Style::default().bg(Theme::surface()))
        .title(s.keyboard_shortcuts)
        .title_style(Theme::title());

    let inner = block.inner(popup_area);
    frame.render_widget(block, popup_area);
    view.record_modal(popup_area);

    let items: Vec<ListItem> = shortcuts
        .iter()
        .map(|(key, desc)| match key {
            Some(k) => {
                // Chip only the key text (not the alignment padding). All keys
                // use the same style here — Flow's special chip is footer-only.
                let key_style = Theme::shortcut_key();
                let pad = 22usize.saturating_sub(k.chars().count());
                ListItem::new(Line::from(vec![
                    Span::raw("  "),
                    Span::styled(*k, key_style),
                    Span::raw(" ".repeat(pad)),
                    Span::styled(*desc, Theme::text()),
                ]))
            }
            None => ListItem::new(Line::from(Span::styled(
                format!("  {}", desc),
                Theme::dim(),
            ))),
        })
        .collect();

    let item_count = items.len();
    let max_scroll = item_count.saturating_sub(inner.height as usize);
    let scroll = scroll.min(max_scroll);
    let mut state = ListState::default().with_offset(scroll);
    let list = List::new(items);
    frame.render_stateful_widget(list, inner, &mut state);

    // Scrollbar (only when content overflows)
    if item_count as u16 > inner.height {
        let mut scrollbar_state = ScrollbarState::new(max_scroll).position(scroll);
        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .style(Style::default().fg(Theme::primary()));
        frame.render_stateful_widget(scrollbar, inner, &mut scrollbar_state);
    }

    scroll
}

/// Draw the application info modal, with the release notes of a fresh
/// upgrade under it. Returns `scroll` clamped to the notes' length.
pub(super) fn draw_info_overlay(frame: &mut Frame, view: &ViewState, scroll: usize) -> usize {
    let s = t();

    let version = env!("CARGO_PKG_VERSION");
    let arch = std::env::consts::ARCH;
    let os = std::env::consts::OS;

    let github_url = "https://github.com/Tatayoyoh/deezer-tui";
    let changelog_url = "https://github.com/Tatayoyoh/deezer-tui/blob/main/CHANGELOG.md";
    let license_url = "https://en.wikipedia.org/wiki/WTFPL";

    let link_style = Style::default()
        .fg(Theme::primary())
        .add_modifier(Modifier::UNDERLINED);
    let label_style = Style::default()
        .fg(Theme::primary())
        .add_modifier(Modifier::BOLD);

    // (label, value, link). A link is printed whole: terminals find URLs in
    // the text on screen, so a truncated one opens a page that doesn't exist.
    let rows: [(&str, String, Option<&str>); 6] = [
        (s.about_version, version.to_string(), None),
        (s.about_architecture, format!("{os}/{arch}"), None),
        (s.about_author, "Tatayoyoh".to_string(), None),
        (s.about_github, String::new(), Some(github_url)),
        (s.about_changelog, String::new(), Some(changelog_url)),
        (s.about_license, "WTFPL".to_string(), Some(license_url)),
    ];
    const LABEL_W: usize = 2 + 16;
    let row_width = |value: &str, link: Option<&str>| {
        let gap = if value.is_empty() { 0 } else { 2 };
        LABEL_W + value.chars().count() + link.map_or(0, |l| gap + l.chars().count())
    };

    let area = frame.area();
    // 60% of the screen, widened so every row fits on one line when there is
    // room. The width does not depend on the height: wrap the notes to it,
    // then size the modal to fit them, up to RELEASE_NOTES_HEIGHT lines.
    let content_width = rows
        .iter()
        .map(|(_, value, link)| row_width(value, *link))
        .max()
        .unwrap_or(0) as u16
        + 4;
    let width = centered_rect(60, 0, area)
        .width
        .max(content_width)
        .min(area.width);

    // A row too wide for the modal moves its link to the next line.
    let inner_width = width.saturating_sub(2) as usize;
    let mut items: Vec<ListItem> = Vec::new();
    for (label, value, link) in &rows {
        let mut spans = vec![
            Span::styled(format!("  {label:<16}"), label_style),
            Span::styled(value.clone(), Theme::text()),
        ];
        match link {
            Some(url) if row_width(value, Some(url)) <= inner_width => {
                if !value.is_empty() {
                    spans.push(Span::raw("  "));
                }
                spans.push(Span::styled(*url, link_style));
                items.push(ListItem::new(Line::from(spans)));
            }
            Some(url) => {
                items.push(ListItem::new(Line::from(spans)));
                items.push(ListItem::new(Line::from(vec![
                    Span::raw("  "),
                    Span::styled(*url, link_style),
                ])));
            }
            None => items.push(ListItem::new(Line::from(spans))),
        }
    }
    let info_height = items.len() as u16;

    // Borders, left indent (under the title), gap + scrollbar, right margin.
    let text_width = width.saturating_sub(2 + 2 + 2 + 1) as usize;
    let notes = release_note_lines(&view.release_notes, text_width);
    // Borders and bottom padding: 2 blank lines alone, 1 under the notes.
    // Notes: gap, title, then up to RELEASE_NOTES_HEIGHT lines.
    let height = match notes.len() {
        0 => info_height + 4,
        n => info_height + 2 + (n as u16).min(RELEASE_NOTES_HEIGHT) + 3,
    };
    let popup_area = centered_rect_abs(width, height, area);

    frame.render_widget(Clear, popup_area);
    view.record_modal(popup_area);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Theme::border_focused())
        .style(Style::default().bg(Theme::surface()))
        .title(s.about_title)
        .title_style(Theme::title());

    let inner = block.inner(popup_area);
    frame.render_widget(block, popup_area);

    // The info lines keep their height on a short terminal; the notes take
    // what is left (gap and title above them, padding below).
    let info_area = Rect {
        height: info_height.min(inner.height),
        ..inner
    };
    frame.render_widget(List::new(items), info_area);
    let notes_top = info_area.bottom() + 2;
    if notes.is_empty() || notes_top + 1 >= inner.bottom() {
        return 0;
    }

    frame.render_widget(
        Paragraph::new(Span::styled(
            format!("  {}", s.about_whats_new),
            label_style,
        )),
        Rect::new(inner.x, notes_top - 1, inner.width, 1),
    );
    // Indented under the title; one column kept free on the right.
    let notes_area = Rect {
        x: inner.x + 2,
        y: notes_top,
        width: inner.width.saturating_sub(3),
        height: (inner.bottom() - notes_top - 1).min(RELEASE_NOTES_HEIGHT),
    };
    let visible = notes_area.height as usize;
    let total = notes.len();
    let scroll = scroll.min(total.saturating_sub(visible));
    let (mut text_area, track) = split_list_scrollbar(notes_area, 0, total);
    if track.is_some() {
        // Keep a gap between the text and the scrollbar.
        text_area.width = text_area.width.saturating_sub(1);
    }
    let shown: Vec<Line> = notes.into_iter().skip(scroll).take(visible).collect();
    frame.render_widget(Paragraph::new(shown), text_area);
    if let Some(track) = track {
        draw_list_scrollbar(frame, track, scroll, total);
    }
    scroll
}

/// Most lines the info modal gives its release notes before they scroll.
pub const RELEASE_NOTES_HEIGHT: u16 = 14;

/// Release notes as display lines, word-wrapped to `width` columns with a
/// hanging indent under each bullet.
fn release_note_lines(notes: &[NoteLine], width: usize) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    for note in notes {
        match note {
            NoteLine::Version { version, date } => {
                let mut spans = vec![Span::styled(
                    format!("v{version}"),
                    Style::default()
                        .fg(Theme::primary())
                        .add_modifier(Modifier::BOLD),
                )];
                if !date.is_empty() {
                    spans.push(Span::styled(format!("  {date}"), Theme::dim()));
                }
                lines.push(Line::from(spans));
            }
            NoteLine::Section(title) => lines.push(Line::from(Span::styled(
                title.clone(),
                Style::default()
                    .fg(Theme::text_color())
                    .add_modifier(Modifier::BOLD),
            ))),
            NoteLine::Item { depth, text } => {
                let (bullet, indent) = if *depth == 0 {
                    ("• ", "  ")
                } else {
                    ("  ◦ ", "    ")
                };
                let wrapped = wrap_words(text, width.saturating_sub(indent.len()).max(10));
                for (i, chunk) in wrapped.into_iter().enumerate() {
                    let lead = if i == 0 { bullet } else { indent };
                    lines.push(Line::from(vec![
                        Span::styled(lead, Theme::dim()),
                        Span::styled(chunk, Theme::text()),
                    ]));
                }
            }
            NoteLine::Blank => lines.push(Line::from("")),
        }
    }
    lines
}

/// Greedy word wrap on `width` columns (counted in chars); a word longer than
/// a line is split.
fn wrap_words(text: &str, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let mut word: Vec<char> = word.chars().collect();
        while word.len() > width {
            if !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            out.push(word.drain(..width).collect());
        }
        let word: String = word.into_iter().collect();
        let len = line.chars().count();
        if len > 0 && len + 1 + word.chars().count() > width {
            out.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(&word);
    }
    if !line.is_empty() || out.is_empty() {
        out.push(line);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::wrap_words;

    #[test]
    fn wrap_words_fills_lines_up_to_the_width() {
        assert_eq!(
            wrap_words("one two three four five", 9),
            ["one two", "three", "four five"]
        );
        assert_eq!(wrap_words("fits", 9), ["fits"]);
        assert_eq!(wrap_words("", 9), [""]);
    }

    #[test]
    fn wrap_words_splits_a_word_longer_than_a_line() {
        assert_eq!(
            wrap_words("a abcdefghij b", 4),
            ["a", "abcd", "efgh", "ij b"]
        );
        // Width counts chars, not bytes.
        assert_eq!(wrap_words("éééé ééé", 4), ["éééé", "ééé"]);
    }
}
