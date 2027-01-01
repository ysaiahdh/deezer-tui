use std::cell::Cell;

use ratatui::style::{Color, Modifier, Style};

use crate::adaptive_color::AdaptivePalette;

/// Available themes inspired by Deezer's official app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeId {
    Crimson,
    Emerald,
    Amber,
    Magenta,
    Halloween,
    DarkPurple,
    DarkOrange,
    DarkPink,
    DarkRed,
    DarkYellow,
    DarkBlue,
    LiquidGlass,
}

impl ThemeId {
    pub const ALL: &[ThemeId] = &[
        ThemeId::Crimson,
        ThemeId::Emerald,
        ThemeId::Amber,
        ThemeId::Magenta,
        ThemeId::Halloween,
        ThemeId::DarkPurple,
        ThemeId::DarkOrange,
        ThemeId::DarkPink,
        ThemeId::DarkRed,
        ThemeId::DarkYellow,
        ThemeId::DarkBlue,
        ThemeId::LiquidGlass,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ThemeId::Crimson => "Crimson",
            ThemeId::Emerald => "Emerald",
            ThemeId::Amber => "Amber",
            ThemeId::Magenta => "Magenta",
            ThemeId::Halloween => "Halloween",
            ThemeId::DarkPurple => "Dark Purple",
            ThemeId::DarkOrange => "Dark Orange",
            ThemeId::DarkPink => "Dark Pink",
            ThemeId::DarkRed => "Dark Red",
            ThemeId::DarkYellow => "Dark Yellow",
            ThemeId::DarkBlue => "Dark Blue",
            ThemeId::LiquidGlass => "Liquid Glass",
        }
    }

    /// Serialization key for config persistence.
    pub fn as_str(self) -> &'static str {
        match self {
            ThemeId::Crimson => "crimson",
            ThemeId::Emerald => "emerald",
            ThemeId::Amber => "amber",
            ThemeId::Magenta => "magenta",
            ThemeId::Halloween => "halloween",
            ThemeId::DarkPurple => "dark_purple",
            ThemeId::DarkOrange => "dark_orange",
            ThemeId::DarkPink => "dark_pink",
            ThemeId::DarkRed => "dark_red",
            ThemeId::DarkYellow => "dark_yellow",
            ThemeId::DarkBlue => "dark_blue",
            ThemeId::LiquidGlass => "liquid_glass",
        }
    }

    /// Parse from config string. Returns None for unknown values.
    pub fn from_str(s: &str) -> Option<ThemeId> {
        match s {
            "crimson" => Some(ThemeId::Crimson),
            "emerald" => Some(ThemeId::Emerald),
            "amber" => Some(ThemeId::Amber),
            "magenta" => Some(ThemeId::Magenta),
            "halloween" => Some(ThemeId::Halloween),
            "dark_purple" => Some(ThemeId::DarkPurple),
            "dark_orange" => Some(ThemeId::DarkOrange),
            "dark_pink" => Some(ThemeId::DarkPink),
            "dark_red" => Some(ThemeId::DarkRed),
            "dark_yellow" => Some(ThemeId::DarkYellow),
            "dark_blue" => Some(ThemeId::DarkBlue),
            "liquid_glass" => Some(ThemeId::LiquidGlass),
            _ => None,
        }
    }
}

thread_local! {
    static CURRENT_THEME: Cell<ThemeId> = const { Cell::new(ThemeId::DarkPurple) };
    /// Background transparency: 0 = fully opaque, 100 = fully transparent (terminal default bg).
    static BG_TRANSPARENCY: Cell<u8> = const { Cell::new(0) };
    /// Optional palette derived from the current track's cover art.
    /// Consulted by the Liquid Glass theme only; `None` falls back to the
    /// static glacier/lavender palette.
    static ADAPTIVE_PALETTE: Cell<Option<AdaptivePalette>> = const { Cell::new(None) };
}

/// Deezer-inspired color palette with dynamic theme support.
pub struct Theme;

impl Theme {
    /// Set the active theme.
    pub fn set(id: ThemeId) {
        CURRENT_THEME.with(|c| c.set(id));
    }

    /// Get the active theme id.
    pub fn current() -> ThemeId {
        CURRENT_THEME.with(|c| c.get())
    }

    /// Set the stored transparency value (the toggle writes 0 or 100).
    /// Any 0–100 is accepted so configs saved by older (stepped) versions keep
    /// deserializing; the value is interpreted as a toggle by `is_transparent`.
    pub fn set_transparency(transparency: u8) {
        BG_TRANSPARENCY.with(|c| c.set(transparency.min(100)));
    }

    /// Get the stored transparency value (0–100).
    pub fn transparency() -> u8 {
        BG_TRANSPARENCY.with(|c| c.get())
    }

    /// Publish (or clear, with `None`) the palette derived from the current
    /// track's cover art. Only Liquid Glass consumes it.
    pub fn set_adaptive_palette(palette: Option<AdaptivePalette>) {
        ADAPTIVE_PALETTE.with(|c| c.set(palette));
    }

    /// The adaptive palette currently published, if any.
    pub fn adaptive_palette() -> Option<AdaptivePalette> {
        ADAPTIVE_PALETTE.with(|c| c.get())
    }

    /// `Some` when the active theme should use cover-derived colors.
    fn glass_palette() -> Option<AdaptivePalette> {
        if Self::current() == ThemeId::LiquidGlass {
            Self::adaptive_palette()
        } else {
            None
        }
    }

    /// Whether background transparency is on. Transparency is a toggle: only a
    /// fully transparent background (`Color::Reset`) actually reveals the
    /// terminal — intermediate values just dim, so they aren't offered.
    /// Any stored value ≥ 50 counts as on, mapping older stepped configs onto
    /// the toggle.
    pub fn is_transparent() -> bool {
        Self::transparency() >= 50
    }

    /// Effective background color for the transparency toggle.
    /// Off: solid `bg()`. On: `Color::Reset` (terminal transparent background).
    pub fn bg_with_opacity() -> Color {
        if Self::is_transparent() {
            Color::Reset
        } else {
            Self::bg()
        }
    }

    // ── Color accessors ──────────────────────────────────────────

    pub fn primary() -> Color {
        if let Some(p) = Self::glass_palette() {
            return p.accent;
        }
        match Self::current() {
            ThemeId::Crimson => Color::Rgb(220, 40, 60),
            ThemeId::Emerald => Color::Rgb(46, 204, 113),
            ThemeId::Amber => Color::Rgb(240, 165, 0),
            ThemeId::Magenta => Color::Rgb(255, 0, 200),
            // Halloween: orange-amber primary on purple background
            ThemeId::Halloween => Color::Rgb(255, 140, 0),
            ThemeId::DarkPurple => Color::Rgb(162, 0, 255),
            ThemeId::DarkOrange => Color::Rgb(255, 140, 0),
            ThemeId::DarkPink => Color::Rgb(255, 20, 147),
            ThemeId::DarkRed => Color::Rgb(220, 20, 60),
            ThemeId::DarkYellow => Color::Rgb(240, 200, 0),
            ThemeId::DarkBlue => Color::Rgb(60, 120, 255),
            // Liquid Glass: glacier blue accent.
            ThemeId::LiquidGlass => Color::Rgb(125, 211, 252),
        }
    }

    pub fn secondary() -> Color {
        if let Some(p) = Self::glass_palette() {
            return p.secondary;
        }
        match Self::current() {
            ThemeId::Crimson => Color::Rgb(255, 107, 107),
            ThemeId::Emerald => Color::Rgb(0, 210, 255),
            ThemeId::Amber => Color::Rgb(255, 209, 102),
            ThemeId::Magenta => Color::Rgb(255, 105, 180),
            // Halloween: purple secondary to complement the orange
            ThemeId::Halloween => Color::Rgb(162, 0, 255),
            ThemeId::DarkPurple => Color::Rgb(239, 84, 105),
            ThemeId::DarkOrange => Color::Rgb(255, 165, 0),
            ThemeId::DarkPink => Color::Rgb(255, 105, 180),
            ThemeId::DarkRed => Color::Rgb(255, 68, 68),
            ThemeId::DarkYellow => Color::Rgb(255, 230, 100),
            ThemeId::DarkBlue => Color::Rgb(100, 160, 255),
            // Liquid Glass: frosty lavender reflection.
            ThemeId::LiquidGlass => Color::Rgb(196, 181, 253),
        }
    }

    pub fn success() -> Color {
        match Self::current() {
            ThemeId::LiquidGlass => Color::Rgb(110, 231, 183),
            _ => Color::Rgb(0, 204, 0),
        }
    }

    pub fn error() -> Color {
        match Self::current() {
            ThemeId::LiquidGlass => Color::Rgb(253, 164, 175),
            _ => Color::Red,
        }
    }

    pub fn bg() -> Color {
        match Self::current() {
            ThemeId::Crimson => Color::Rgb(46, 10, 10),
            ThemeId::Emerald => Color::Rgb(10, 36, 24),
            ThemeId::Amber => Color::Rgb(36, 22, 8),
            ThemeId::Magenta => Color::Rgb(36, 10, 30),
            // Halloween: deep dark purple background
            ThemeId::Halloween => Color::Rgb(30, 10, 50),
            ThemeId::DarkPurple => Color::Rgb(18, 18, 18),
            ThemeId::DarkOrange => Color::Rgb(18, 18, 18),
            ThemeId::DarkPink => Color::Rgb(18, 18, 18),
            ThemeId::DarkRed => Color::Rgb(18, 18, 18),
            ThemeId::DarkYellow => Color::Rgb(18, 18, 18),
            ThemeId::DarkBlue => Color::Rgb(14, 16, 22),
            // Liquid Glass: let the terminal transparency/acrylic show through.
            ThemeId::LiquidGlass => Color::Reset,
        }
    }

    pub fn surface() -> Color {
        if let Some(p) = Self::glass_palette() {
            return p.surface;
        }
        match Self::current() {
            ThemeId::Crimson => Color::Rgb(58, 20, 20),
            ThemeId::Emerald => Color::Rgb(20, 48, 34),
            ThemeId::Amber => Color::Rgb(50, 34, 16),
            ThemeId::Magenta => Color::Rgb(50, 20, 42),
            // Halloween: slightly lighter purple surface
            ThemeId::Halloween => Color::Rgb(42, 18, 65),
            ThemeId::DarkPurple => Color::Rgb(30, 30, 30),
            ThemeId::DarkOrange => Color::Rgb(30, 30, 30),
            ThemeId::DarkPink => Color::Rgb(30, 30, 30),
            ThemeId::DarkRed => Color::Rgb(30, 30, 30),
            ThemeId::DarkYellow => Color::Rgb(30, 30, 30),
            ThemeId::DarkBlue => Color::Rgb(22, 26, 36),
            // Liquid Glass: frosted night-blue card surface.
            ThemeId::LiquidGlass => Color::Rgb(14, 22, 34),
        }
    }

    /// Raised surface used for selected rows, active pills and highlighted cards.
    pub fn surface_elevated() -> Color {
        if let Some(p) = Self::glass_palette() {
            return p.surface_elevated;
        }
        match Self::current() {
            ThemeId::LiquidGlass => Color::Rgb(26, 42, 64),
            _ => Self::surface(),
        }
    }

    pub fn border_color() -> Color {
        if let Some(p) = Self::glass_palette() {
            return p.border;
        }
        match Self::current() {
            ThemeId::Crimson => Color::Rgb(90, 58, 58),
            ThemeId::Emerald => Color::Rgb(58, 90, 74),
            ThemeId::Amber => Color::Rgb(90, 74, 58),
            ThemeId::Magenta => Color::Rgb(90, 58, 80),
            ThemeId::Halloween => Color::Rgb(80, 50, 90),
            ThemeId::DarkPurple
            | ThemeId::DarkOrange
            | ThemeId::DarkPink
            | ThemeId::DarkRed
            | ThemeId::DarkYellow => Color::Rgb(60, 60, 60),
            ThemeId::DarkBlue => Color::Rgb(50, 55, 75),
            // Liquid Glass: soft reflected-glass hairline.
            ThemeId::LiquidGlass => Color::Rgb(64, 86, 112),
        }
    }

    pub fn border_focused_color() -> Color {
        if let Some(p) = Self::glass_palette() {
            return p.border_focused;
        }
        match Self::current() {
            // Liquid Glass: bright frosted highlight.
            ThemeId::LiquidGlass => Color::Rgb(148, 226, 255),
            _ => Self::primary(),
        }
    }

    pub fn text_color() -> Color {
        match Self::current() {
            ThemeId::LiquidGlass => Color::Rgb(241, 245, 249),
            _ => Color::Rgb(230, 230, 230),
        }
    }

    pub fn text_dim_color() -> Color {
        match Self::current() {
            ThemeId::LiquidGlass => Color::Rgb(148, 163, 184),
            _ => Color::Rgb(140, 140, 140),
        }
    }

    pub fn progress_fill() -> Color {
        Self::primary()
    }

    pub fn progress_bg() -> Color {
        if let Some(p) = Self::glass_palette() {
            return p.progress_bg;
        }
        match Self::current() {
            ThemeId::LiquidGlass => Color::Rgb(22, 34, 52),
            _ => Color::Rgb(50, 50, 50),
        }
    }

    /// Whether panels should use glass cards: rounded borders, inner padding
    /// and breathing room between blocks.
    pub fn rounded_ui() -> bool {
        matches!(Self::current(), ThemeId::LiquidGlass)
    }

    /// Gradient position color: glacier cyan at the start, lavender at the end.
    /// Other themes keep a solid primary fill.
    pub fn gradient_color(ratio: f64) -> Color {
        if Self::current() != ThemeId::LiquidGlass {
            return Self::primary();
        }
        let t = ratio.clamp(0.0, 1.0);
        let (Color::Rgb(r1, g1, b1), Color::Rgb(r2, g2, b2)) = (Self::primary(), Self::secondary())
        else {
            return Self::primary();
        };
        let lerp = |a: u8, b: u8| -> u8 {
            (f64::from(a) + (f64::from(b) - f64::from(a)) * t).round() as u8
        };
        Color::Rgb(lerp(r1, r2), lerp(g1, g2), lerp(b1, b2))
    }

    pub fn tab_active_color() -> Color {
        if let Some(p) = Self::glass_palette() {
            return p.border_focused;
        }
        match Self::current() {
            ThemeId::LiquidGlass => Color::Rgb(148, 226, 255),
            _ => Self::primary(),
        }
    }

    pub fn tab_inactive_color() -> Color {
        Self::text_color()
    }

    // ── Style helpers (unchanged API) ────────────────────────────

    pub fn title() -> Style {
        Style::default()
            .fg(Self::text_color())
            .add_modifier(Modifier::BOLD)
    }

    pub fn text() -> Style {
        Style::default().fg(Self::text_color())
    }

    pub fn dim() -> Style {
        Style::default().fg(Self::text_dim_color())
    }

    pub fn highlight() -> Style {
        match Self::current() {
            // Raised glass row: pure white text over a lighter blue-glass band.
            ThemeId::LiquidGlass => Style::default()
                .fg(Color::Rgb(255, 255, 255))
                .bg(Self::surface_elevated())
                .add_modifier(Modifier::BOLD),
            _ => Style::default()
                .fg(Self::text_color())
                .bg(Self::primary())
                .add_modifier(Modifier::BOLD),
        }
    }

    pub fn border() -> Style {
        Style::default().fg(Self::border_color())
    }

    pub fn border_focused() -> Style {
        Style::default().fg(Self::border_focused_color())
    }

    pub fn tab_active() -> Style {
        match Self::current() {
            ThemeId::LiquidGlass => Style::default()
                .fg(Self::tab_active_color())
                .bg(Self::surface_elevated())
                .add_modifier(Modifier::BOLD),
            _ => Style::default()
                .fg(Self::tab_active_color())
                .add_modifier(Modifier::BOLD),
        }
    }

    pub fn tab_inactive() -> Style {
        Style::default().fg(Self::tab_inactive_color())
    }

    /// Shortcut-key "chip": secondary-colored text on a white pad (no brackets).
    pub fn shortcut_key() -> Style {
        Style::default()
            .fg(Self::secondary())
            // .bg(Color::Rgb(10, 10, 10))
            .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
    }

    /// Transient status notification: white text on the theme's primary color,
    /// rendered on the last row of the content area, above the player bar.
    pub fn notification() -> Style {
        let fg = match Self::current() {
            ThemeId::LiquidGlass => Color::Rgb(15, 23, 42),
            _ => Color::White,
        };
        Style::default()
            .fg(fg)
            .bg(Self::primary())
            .add_modifier(Modifier::BOLD)
    }

    /// Flow's chip: white text on a secondary background, covering both the key
    /// and its label, so the feature stands out.
    pub fn shortcut_flow_chip() -> Style {
        // Black text on themes whose secondary (the chip bg) is light; white
        // otherwise, for readable contrast.
        let fg = match Self::current() {
            ThemeId::Emerald
            | ThemeId::Amber
            | ThemeId::DarkOrange
            | ThemeId::DarkYellow
            | ThemeId::LiquidGlass => Color::Rgb(30, 30, 30),
            _ => Self::text_color(),
        };
        Style::default()
            .fg(fg)
            .bg(Self::secondary())
            .add_modifier(Modifier::BOLD)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_list_is_complete_and_round_trips() {
        assert_eq!(ThemeId::ALL.len(), 12);
        assert!(ThemeId::ALL.contains(&ThemeId::LiquidGlass));

        let mut labels: Vec<_> = ThemeId::ALL.iter().map(|t| t.label()).collect();
        labels.sort_unstable();
        labels.dedup();
        assert_eq!(labels.len(), ThemeId::ALL.len());

        let mut keys: Vec<_> = ThemeId::ALL.iter().map(|t| t.as_str()).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), ThemeId::ALL.len());

        for &theme in ThemeId::ALL {
            assert_eq!(ThemeId::from_str(theme.as_str()), Some(theme));
        }
        assert_eq!(ThemeId::from_str("unknown"), None);
    }

    #[test]
    fn liquid_glass_uses_transparent_frosted_palette() {
        Theme::set(ThemeId::LiquidGlass);
        assert_eq!(ThemeId::LiquidGlass.label(), "Liquid Glass");
        assert_eq!(ThemeId::LiquidGlass.as_str(), "liquid_glass");
        assert_eq!(
            ThemeId::from_str("liquid_glass"),
            Some(ThemeId::LiquidGlass)
        );

        assert_eq!(Theme::bg(), Color::Reset);
        assert_eq!(Theme::primary(), Color::Rgb(125, 211, 252));
        assert_eq!(Theme::secondary(), Color::Rgb(196, 181, 253));
        assert_eq!(Theme::surface(), Color::Rgb(14, 22, 34));
        assert_eq!(Theme::surface_elevated(), Color::Rgb(26, 42, 64));
        assert_eq!(Theme::text_color(), Color::Rgb(241, 245, 249));
        assert_eq!(Theme::text_dim_color(), Color::Rgb(148, 163, 184));
        assert_eq!(Theme::border_color(), Color::Rgb(64, 86, 112));
        assert_eq!(Theme::border_focused_color(), Color::Rgb(148, 226, 255));
        assert_eq!(Theme::success(), Color::Rgb(110, 231, 183));
        assert_eq!(Theme::error(), Color::Rgb(253, 164, 175));
        assert_eq!(Theme::progress_bg(), Color::Rgb(22, 34, 52));
        assert!(Theme::rounded_ui());
        assert_eq!(
            Theme::highlight(),
            Style::default()
                .fg(Color::Rgb(255, 255, 255))
                .bg(Color::Rgb(26, 42, 64))
                .add_modifier(Modifier::BOLD)
        );
    }

    #[test]
    fn gradient_runs_from_glacier_to_lavender() {
        Theme::set(ThemeId::LiquidGlass);
        assert_eq!(Theme::gradient_color(0.0), Color::Rgb(125, 211, 252));
        assert_eq!(Theme::gradient_color(1.0), Color::Rgb(196, 181, 253));
        assert_eq!(Theme::gradient_color(0.5), Color::Rgb(161, 196, 253));

        Theme::set(ThemeId::DarkPurple);
        assert!(!Theme::rounded_ui());
        assert_eq!(Theme::surface_elevated(), Theme::surface());
        assert_eq!(Theme::gradient_color(0.5), Theme::primary());
    }

    #[test]
    fn liquid_glass_adaptive_palette_overrides_glass_colors() {
        Theme::set(ThemeId::LiquidGlass);
        Theme::set_adaptive_palette(None);

        let palette = AdaptivePalette {
            accent: Color::Rgb(255, 100, 80),
            secondary: Color::Rgb(120, 200, 255),
            surface: Color::Rgb(18, 8, 6),
            surface_elevated: Color::Rgb(28, 12, 10),
            border: Color::Rgb(90, 40, 30),
            border_focused: Color::Rgb(255, 190, 175),
            progress_bg: Color::Rgb(24, 10, 8),
        };
        Theme::set_adaptive_palette(Some(palette));

        assert_eq!(Theme::primary(), Color::Rgb(255, 100, 80));
        assert_eq!(Theme::secondary(), Color::Rgb(120, 200, 255));
        assert_eq!(Theme::surface(), Color::Rgb(18, 8, 6));
        assert_eq!(Theme::surface_elevated(), Color::Rgb(28, 12, 10));
        assert_eq!(Theme::border_color(), Color::Rgb(90, 40, 30));
        assert_eq!(Theme::border_focused_color(), Color::Rgb(255, 190, 175));
        assert_eq!(Theme::tab_active_color(), Color::Rgb(255, 190, 175));
        assert_eq!(Theme::progress_bg(), Color::Rgb(24, 10, 8));
        // Gradient interpolates accent → secondary.
        assert_eq!(Theme::gradient_color(0.0), Color::Rgb(255, 100, 80));
        assert_eq!(Theme::gradient_color(1.0), Color::Rgb(120, 200, 255));
        // The global background stays transparent (terminal acrylic).
        assert_eq!(Theme::bg(), Color::Reset);

        // Other themes ignore the adaptive palette.
        Theme::set(ThemeId::DarkPurple);
        assert_eq!(Theme::primary(), Color::Rgb(162, 0, 255));
        assert_eq!(Theme::surface(), Color::Rgb(30, 30, 30));

        // Clearing falls back to the default glacier/lavender palette.
        Theme::set(ThemeId::LiquidGlass);
        Theme::set_adaptive_palette(None);
        assert_eq!(Theme::primary(), Color::Rgb(125, 211, 252));
        assert_eq!(Theme::secondary(), Color::Rgb(196, 181, 253));
        assert_eq!(Theme::surface(), Color::Rgb(14, 22, 34));
    }
}
