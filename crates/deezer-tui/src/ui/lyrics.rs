use deezer_core::player::lyrics::LyricsLine;
use ratatui::prelude::*;
use ratatui::widgets::{Block, BorderType, Borders, Clear, Padding, Paragraph, Wrap};

use crate::client::{Overlay, RowsKind, ViewState};
use crate::i18n::{t, Strings};
use crate::theme::Theme;
use crate::ui::common::draw_list_scrollbar;

/// Width of the fixed `mmm:ss` timestamp column (6 cells).
const TIMESTAMP_WIDTH: usize = 6;
/// Width of the `▸ ` playback/cursor indicator column.
const INDICATOR_WIDTH: usize = 2;

/// Lyrics fill the main content area between the tab bar and player bar,
/// leaving both visible.
fn lyrics_area(area: Rect) -> Rect {
    super::main_content_rect(area)
}

/// Card background: frosted panel in Liquid Glass, terminal background otherwise.
fn panel_bg() -> Color {
    if Theme::rounded_ui() {
        Theme::surface()
    } else {
        Theme::bg_with_opacity()
    }
}

/// Fixed-width `mmm:ss` timestamp, rounded to the nearest second so fractional
/// LRC timestamps are not truncated.
fn format_timestamp(start_secs: f64) -> String {
    let total = start_secs.max(0.0).round() as u64;
    format!("{:>3}:{:02}", total / 60, total % 60)
}

/// Timed LRC lyrics have strictly increasing timestamps (or a non-zero first
/// line); plain lyric sheets are laid out at 0.0 with no increasing gaps.
fn is_synced(tracks: &[LyricsLine]) -> bool {
    tracks.first().is_some_and(|line| line.start_secs > 0.0)
        || tracks
            .windows(2)
            .any(|window| window[1].start_secs > window[0].start_secs)
}

/// Last line whose timestamp is at or before the playback position.
fn current_line_index(tracks: &[LyricsLine], pos_secs: f64) -> Option<usize> {
    tracks
        .iter()
        .rposition(|line| line.start_secs <= pos_secs + 0.05)
}

/// Word-wrap a lyric line to `width` cells, splitting words that are longer
/// than the available width. Always returns at least one (possibly empty) row.
fn wrap_lyric_text(text: &str, width: usize) -> Vec<String> {
    if width == 0 {
        return vec![String::new()];
    }
    let text_width = |s: &str| Span::raw(s).width();
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut current_width = 0usize;

    for word in text.split_whitespace() {
        let word_width = text_width(word);
        if current_width > 0 {
            if current_width + 1 + word_width <= width {
                current.push(' ');
                current.push_str(word);
                current_width += 1 + word_width;
                continue;
            }
            out.push(std::mem::take(&mut current));
            current_width = 0;
        }
        if word_width <= width {
            current.push_str(word);
            current_width = word_width;
            continue;
        }
        // Long word: break it across rows by character width.
        for ch in word.chars() {
            let mut buf = [0u8; 4];
            let ch_str = ch.encode_utf8(&mut buf);
            let ch_width = text_width(ch_str);
            if current_width > 0 && current_width + ch_width > width {
                out.push(std::mem::take(&mut current));
                current_width = 0;
            }
            current.push(ch);
            current_width += ch_width;
        }
    }

    if current_width > 0 || out.is_empty() {
        out.push(current);
    }
    out
}

fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// Empty / error state: discreet centered message inside the lyrics frame.
fn draw_empty(frame: &mut Frame, view: &ViewState, area: Rect, s: &Strings) {
    frame.render_widget(Clear, area);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Theme::border())
        .style(Style::default().bg(panel_bg()))
        .title(s.lyrics_view_title)
        .title_style(Theme::title())
        .padding(Padding::new(2, 2, 1, 1));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    view.record_modal(area);
    if inner.width == 0 || inner.height == 0 {
        return;
    }

    let mut lines = vec![Line::from(Span::styled(s.lyrics_no_lyrics, Theme::dim()))];
    if let Some(err) = &view.lyrics_error {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(err.as_str(), Theme::dim())));
    }
    let content_height = if view.lyrics_error.is_some() { 3 } else { 1 };
    let height = content_height.min(inner.height);
    let y = inner.y + inner.height.saturating_sub(height) / 2;
    let msg_area = Rect::new(inner.x, y, inner.width, height);
    let msg = Paragraph::new(Text::from(lines))
        .alignment(Alignment::Center)
        .wrap(Wrap { trim: true });
    frame.render_widget(msg, msg_area);
}

/// Draw the synchronized lyrics (LRC) view.
///
/// Shows the currently playing track's lyrics in a centered, Apple Music–style
/// layout. The active line follows playback unless the user moved the cursor
/// manually; pressing Enter seeks to the focused line's timestamp.
pub(super) fn draw_lyrics(frame: &mut Frame, view: &mut ViewState, selected: usize, manual: bool) {
    let s = t();
    let area = lyrics_area(frame.area());
    if area.width == 0 || area.height == 0 {
        return;
    }

    let lyrics = match &view.lyrics_data {
        Some(l) if !l.tracks.is_empty() => l,
        _ => {
            draw_empty(frame, view, area, s);
            return;
        }
    };
    let tracks = &lyrics.tracks;
    let synced = is_synced(tracks);
    let last = tracks.len() - 1;
    let selected = selected.min(last);

    let live_idx = if synced {
        current_line_index(tracks, view.position_secs as f64)
    } else {
        None
    };
    let follow_playback = synced && !manual;
    let focus_idx = if follow_playback {
        live_idx.unwrap_or(0).min(last)
    } else {
        selected
    };
    if follow_playback {
        if let Some(Overlay::Lyrics { selected: sel, .. }) = &mut view.overlay {
            *sel = focus_idx;
        }
    }
    let active_idx = if follow_playback {
        live_idx
    } else {
        Some(focus_idx)
    };

    let fallback_title = view
        .current_track
        .as_ref()
        .map(|track| track.title.trim())
        .unwrap_or("");
    let fallback_artist = view
        .current_track
        .as_ref()
        .map(|track| track.artist.trim())
        .unwrap_or("");
    let title = if lyrics.title.trim().is_empty() {
        if fallback_title.is_empty() {
            s.lyrics_view_title.trim()
        } else {
            fallback_title
        }
    } else {
        lyrics.title.trim()
    };
    let artist = if lyrics.artist.trim().is_empty() {
        fallback_artist
    } else {
        lyrics.artist.trim()
    };

    frame.render_widget(Clear, area);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Theme::border_focused())
        .style(Style::default().bg(panel_bg()))
        .padding(Padding::new(2, 2, 1, 1));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.width == 0 || inner.height == 0 {
        return;
    }

    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // header: title, artist, source badge
            Constraint::Length(1), // thin separator
            Constraint::Min(1),    // lyrics viewport
            Constraint::Length(1), // footer shortcut badges
        ])
        .split(inner);
    let (header, separator, viewport, footer) =
        (sections[0], sections[1], sections[2], sections[3]);

    // ── Header ───────────────────────────────────────────────────
    if header.width > 0 && header.height > 0 {
        let badge_text = if synced { "[SYNCED]" } else { "[PLAIN]" };
        let badge_style = if synced {
            Style::default()
                .fg(Theme::primary())
                .add_modifier(Modifier::BOLD)
        } else {
            Theme::dim()
        };
        let badge_width = badge_text.len() as u16;
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Min(0),
                Constraint::Length(1),
                Constraint::Length(badge_width.min(header.width)),
            ])
            .split(header);
        let mut spans = vec![Span::styled(title.to_string(), Theme::title())];
        if !artist.is_empty() {
            spans.push(Span::styled("  ·  ", Theme::dim()));
            spans.push(Span::styled(artist.to_string(), Theme::dim()));
        }
        frame.render_widget(Paragraph::new(Line::from(spans)), cols[0]);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(badge_text, badge_style)))
                .alignment(Alignment::Right),
            cols[2],
        );
    }

    // ── Thin separator ───────────────────────────────────────────
    if separator.width > 0 && separator.height > 0 {
        let rule = "─".repeat(separator.width as usize);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                rule,
                Style::default().fg(Theme::border_color()),
            ))),
            separator,
        );
    }

    // ── Footer shortcut badges ───────────────────────────────────
    if footer.width > 0 && footer.height > 0 {
        let badge_style = Style::default()
            .fg(Theme::secondary())
            .add_modifier(Modifier::BOLD);
        let label_style = Theme::dim();
        let separator_style = Theme::dim();
        let item = |key: &'static str, label: String| -> Vec<Span<'static>> {
            vec![
                Span::styled(key, badge_style),
                Span::styled(" ", label_style),
                Span::styled(label, label_style),
            ]
        };
        let mut spans = Vec::new();
        spans.extend(item("[Enter]", capitalize_first(s.lyrics_hint_seek)));
        spans.push(Span::styled("  •  ", separator_style));
        spans.extend(item("[Esc/y]", capitalize_first(s.hint_close.trim())));
        spans.push(Span::styled("  •  ", separator_style));
        spans.extend(item("[↑/↓]", capitalize_first(s.lyrics_hint_navigate)));
        frame.render_widget(
            Paragraph::new(Line::from(spans)).alignment(Alignment::Center),
            footer,
        );
    }

    if viewport.width == 0 || viewport.height == 0 {
        return;
    }

    // ── Build wrapped visual rows ────────────────────────────────
    let scrollbar_track = (viewport.width >= 2)
        .then(|| Rect::new(viewport.right() - 1, viewport.y, 1, viewport.height));
    let usable_width = viewport.width.saturating_sub(1);
    let prefix_width = INDICATOR_WIDTH as u16
        + if synced {
            TIMESTAMP_WIDTH as u16 + 1
        } else {
            0
        };
    let text_width = usable_width.saturating_sub(prefix_width) as usize;

    let active_style = Style::default()
        .fg(Theme::primary())
        .bg(Theme::surface())
        .add_modifier(Modifier::BOLD);
    let normal_style = Theme::text();
    let dim_style = Theme::dim();
    let mut visual_lines: Vec<Line<'static>> = Vec::new();
    let mut row_lyric: Vec<usize> = Vec::new();
    let mut line_start_row: Vec<usize> = Vec::with_capacity(tracks.len());

    for (index, line) in tracks.iter().enumerate() {
        line_start_row.push(visual_lines.len());
        let is_active = active_idx == Some(index);
        let already_sung = synced && live_idx.is_some_and(|live| index < live);
        let distance = index.abs_diff(focus_idx);
        let text_style = if is_active {
            active_style
        } else if synced && (already_sung || distance >= 3) {
            dim_style
        } else {
            normal_style
        };

        let wrapped = wrap_lyric_text(&line.text, text_width);
        for (segment_index, segment) in wrapped.iter().enumerate() {
            let first = segment_index == 0;
            let mut spans: Vec<Span<'static>> = Vec::new();

            let indicator = if first && is_active { "▸ " } else { "  " };
            spans.push(Span::styled(
                indicator,
                if is_active && first {
                    active_style
                } else {
                    Style::default()
                },
            ));

            if synced {
                if first {
                    let stamp = format!("{} ", format_timestamp(line.start_secs));
                    spans.push(Span::styled(
                        stamp,
                        if is_active { active_style } else { dim_style },
                    ));
                } else {
                    spans.push(Span::raw(" ".repeat(TIMESTAMP_WIDTH + 1)));
                }
            }

            let content = if is_active {
                format!("{segment} ")
            } else {
                segment.clone()
            };
            spans.push(Span::styled(content, text_style));
            visual_lines.push(Line::from(spans));
            row_lyric.push(index);
        }
    }

    // Keep the focused/playing line vertically centered, clamped to the list.
    let view_height = viewport.height as usize;
    let anchor_index = focus_idx.min(tracks.len() - 1);
    let anchor_start = line_start_row[anchor_index];
    let anchor_end = line_start_row
        .get(anchor_index + 1)
        .copied()
        .unwrap_or(visual_lines.len());
    let anchor_rows = anchor_end.saturating_sub(anchor_start).max(1);
    let anchor_center = anchor_start + anchor_rows / 2;
    let max_offset = visual_lines.len().saturating_sub(view_height);
    let offset = if max_offset == 0 {
        0
    } else {
        anchor_center
            .saturating_sub(view_height / 2)
            .min(max_offset)
    };

    let total_rows = visual_lines.len();
    let visible: Vec<Line<'static>> = visual_lines
        .into_iter()
        .skip(offset)
        .take(view_height)
        .collect();
    frame.render_widget(Paragraph::new(Text::from(visible)), viewport);
    if total_rows > view_height {
        if let Some(track) = scrollbar_track {
            draw_list_scrollbar(frame, track, offset, total_rows);
        }
    }

    let first_visible_lyric = row_lyric.get(offset).copied().unwrap_or(0);
    view.record_rows(
        viewport,
        0,
        first_visible_lyric,
        tracks.len(),
        RowsKind::Lyrics,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps_are_fixed_width_and_rounded() {
        assert_eq!(format_timestamp(1.9), "  0:02");
        assert_eq!(format_timestamp(65.2), "  1:05");
        assert_eq!(format_timestamp(600.0), " 10:00");
        for secs in [0.0, 9.4, 59.6, 3599.0] {
            assert_eq!(format_timestamp(secs).chars().count(), TIMESTAMP_WIDTH);
        }
    }

    #[test]
    fn wrap_keeps_words_aligned_and_splits_long_words() {
        assert_eq!(
            wrap_lyric_text("hello brave new world", 11),
            vec!["hello brave", "new world"]
        );
        assert_eq!(wrap_lyric_text("", 10), vec![""]);
        assert_eq!(
            wrap_lyric_text("supercalifragilistic", 8),
            vec!["supercal", "ifragili", "stic"]
        );
        assert_eq!(wrap_lyric_text("hello", 0), vec![""]);
    }

    #[test]
    fn detects_synced_versus_plain_lyrics() {
        let synced = vec![
            LyricsLine {
                start_secs: 0.0,
                text: "first".into(),
            },
            LyricsLine {
                start_secs: 2.5,
                text: "second".into(),
            },
        ];
        assert!(is_synced(&synced));

        let plain = vec![
            LyricsLine {
                start_secs: 0.0,
                text: "first".into(),
            },
            LyricsLine {
                start_secs: 0.0,
                text: "second".into(),
            },
        ];
        assert!(!is_synced(&plain));
    }
}
