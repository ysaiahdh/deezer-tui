//! Adaptive palette extraction from the current track's cover art.
//!
//! Used by the Liquid Glass theme only: a lightweight dominant-color analysis
//! (RGB bucket quantization + HSL clamping) turns a decoded cover into a few
//! terminal colors that keep the glass look readable on dark/transparent
//! backgrounds. No heavy dependency — the image is thumbnail-sized first.

use ratatui::style::Color;

/// Derived Liquid Glass colors for one cover art. All fields are terminal
/// colors, so the struct is `Copy` and can live in a `Cell`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AdaptivePalette {
    /// Main vivid accent: active row, current title, lyrics `▸` indicator.
    pub accent: Color,
    /// Softer companion accent, hue-shifted: progress bar, volume, badges.
    pub secondary: Color,
    /// Very dark, desaturated glass tint for panel backgrounds.
    pub surface: Color,
    /// Slightly lighter tint for selected rows, active pills, highlighted cards.
    pub surface_elevated: Color,
    /// Thin inactive border: muted tint of the dominant hue.
    pub border: Color,
    /// Bright "glass reflection" border for the focused area.
    pub border_focused: Color,
    /// Unfilled progress/volume track: dark tint of the dominant hue.
    pub progress_bg: Color,
}

/// Minimum/maximum lightness of the accent, keeping it readable on a dark or
/// transparent (terminal-default) background.
const ACCENT_L_MIN: f32 = 0.55;
const ACCENT_L_MAX: f32 = 0.78;
/// Saturation bounds of the accent: never fully gray, never neon.
const ACCENT_S_MIN: f32 = 0.35;
const ACCENT_S_MAX: f32 = 0.92;
/// Hue distance (degrees) the secondary accent must keep from the primary.
const SECONDARY_HUE_SHIFT: f32 = 40.0;

/// Extract the adaptive palette from a decoded cover image.
///
/// The image is downscaled to a ~48 px thumbnail, quantized into 8×8×8 RGB
/// buckets weighted by chroma (vivid pixels win over grays/blacks/whites),
/// then the dominant bucket is lifted into readable HSL bounds.
pub fn extract(img: &image::DynamicImage) -> AdaptivePalette {
    let thumb = img.thumbnail(THUMB_SIZE, THUMB_SIZE);
    let rgba = thumb.to_rgba8();

    // Bucket accumulation: chroma-weighted counts + per-bucket color sums.
    let mut weights = [0.0f32; BUCKETS];
    let mut sums = [(0u64, 0u64, 0u64, 0u64); BUCKETS]; // r, g, b, count

    for p in rgba.pixels() {
        if p[3] < 128 {
            continue; // skip fully transparent pixels
        }
        let (r, g, b) = (p[0] as u16, p[1] as u16, p[2] as u16);
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let chroma = (max - min) as f32 / 255.0; // 0 = gray, 1 = vivid
        let lum = (max + min) as f32 / 510.0; // 0..1

        // Near-black and near-white pixels carry no accent information.
        let mut w = chroma;
        if lum < 0.06 || lum > 0.94 {
            w *= 0.15;
        }
        if w <= 0.0 {
            continue;
        }

        let idx = (((r >> 5) << 6) | ((g >> 5) << 3) | (b >> 5)) as usize;
        weights[idx] += w;
        let s = &mut sums[idx];
        s.0 += r as u64;
        s.1 += g as u64;
        s.2 += b as u64;
        s.3 += 1;
    }

    // Best bucket = dominant vivid color.
    let best = weights
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(i, _)| i)
        .filter(|&i| sums[i].3 > 0 && weights[i] > 0.0);

    let (h, s, l) = match best {
        Some(idx) => {
            let (sr, sg, sb, n) = sums[idx];
            let n = n.max(1) as f32;
            rgb_to_hsl(
                (sr as f32 / n) as u8,
                (sg as f32 / n) as u8,
                (sb as f32 / n) as u8,
            )
        }
        // No colorful pixel at all (pure black/white/gray cover): neutral gray.
        None => (0.0, 0.0, 0.5),
    };

    // Accent: clamp into readable bounds. Neutral covers keep a slight tint
    // instead of being forced into a random vivid hue.
    let accent = if s < NEUTRAL_SATURATION {
        to_color(h, NEUTRAL_ACCENT_S, l.clamp(ACCENT_L_MIN, ACCENT_L_MAX))
    } else {
        to_color(
            h,
            s.clamp(ACCENT_S_MIN, ACCENT_S_MAX),
            l.clamp(ACCENT_L_MIN, ACCENT_L_MAX),
        )
    };
    let (ah, asat, al) = color_to_hsl(accent);

    // Secondary: first other dominant bucket far enough in hue, else a
    // gentle hue rotation of the accent.
    let secondary_hsl = best_bucket_hue(&weights, &sums, ah).map(|bh| {
        to_color(
            bh,
            (asat * 0.85).clamp(0.30, ACCENT_S_MAX),
            (al - 0.06).clamp(0.50, 0.72),
        )
    });
    let secondary = secondary_hsl.unwrap_or_else(|| {
        to_color(
            (ah + SECONDARY_HUE_SHIFT) % 360.0,
            (asat * 0.8).clamp(0.30, ACCENT_S_MAX),
            (al - 0.08).clamp(0.50, 0.72),
        )
    });

    // Glass surfaces: same hue family, very dark and desaturated.
    let surface_h = if s < NEUTRAL_SATURATION { ah } else { h };
    let surface = to_color(surface_h, 0.30, 0.07);
    let surface_elevated = to_color(surface_h, 0.32, 0.11);
    let progress_bg = to_color(surface_h, 0.30, 0.09);
    let border = to_color(ah, (asat * 0.45).max(0.18), 0.30);
    let border_focused = to_color(ah, asat.clamp(0.30, 0.60), 0.74);

    AdaptivePalette {
        accent,
        secondary,
        surface,
        surface_elevated,
        border,
        border_focused,
        progress_bg,
    }
}

/// Thumbnail edge (px) used for palette sampling.
const THUMB_SIZE: u32 = 48;
/// RGB quantization levels per channel (buckets = LEVELS³).
const LEVELS: u16 = 8;
const BUCKETS: usize = (LEVELS as usize) * (LEVELS as usize) * (LEVELS as usize);
/// Below this source saturation the cover is considered neutral (gray).
const NEUTRAL_SATURATION: f32 = 0.08;
/// Slight tint kept for neutral covers instead of a random vivid hue.
const NEUTRAL_ACCENT_S: f32 = 0.18;

/// Hue of the second-best bucket sufficiently far from `exclude_h`, if any.
fn best_bucket_hue(
    weights: &[f32; BUCKETS],
    sums: &[(u64, u64, u64, u64); BUCKETS],
    exclude_h: f32,
) -> Option<f32> {
    let mut order: Vec<usize> = (0..BUCKETS).filter(|&i| weights[i] > 0.0).collect();
    order.sort_by(|a, b| {
        weights[*b]
            .partial_cmp(&weights[*a])
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let best_w = weights[order.first().copied()?];
    for idx in order {
        // Buckets too weak to matter are ignored; the primary bucket itself is
        // filtered out by the hue-distance check below (distance 0).
        if weights[idx] < best_w * 0.10 {
            continue;
        }
        let (sr, sg, sb, n) = sums[idx];
        if n == 0 {
            continue;
        }
        let (h, s, _) = rgb_to_hsl(
            (sr as f32 / n as f32) as u8,
            (sg as f32 / n as f32) as u8,
            (sb as f32 / n as f32) as u8,
        );
        if s < NEUTRAL_SATURATION {
            continue;
        }
        let dist = (h - exclude_h).abs().min(360.0 - (h - exclude_h).abs());
        if dist >= SECONDARY_HUE_SHIFT {
            return Some(h);
        }
    }
    None
}

/// Convert RGB (0..255) to HSL. Returns hue in degrees [0, 360), s and l in [0, 1].
fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = f32::from(r) / 255.0;
    let gf = f32::from(g) / 255.0;
    let bf = f32::from(b) / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let l = (max + min) / 2.0;
    if (max - min).abs() < f32::EPSILON {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - rf).abs() < f32::EPSILON {
        (gf - bf) / d
    } else if (max - gf).abs() < f32::EPSILON {
        2.0 + (bf - rf) / d
    } else {
        4.0 + (rf - gf) / d
    };
    let mut h = h * 60.0;
    if h < 0.0 {
        h += 360.0;
    }
    (h, s, l)
}

/// Convert HSL (h degrees, s/l in [0, 1]) to RGB (0..255).
fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (u8, u8, u8) {
    let h = h.rem_euclid(360.0) / 60.0;
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h % 2.0) - 1.0).abs());
    let (r1, g1, b1) = if h < 1.0 {
        (c, x, 0.0)
    } else if h < 2.0 {
        (x, c, 0.0)
    } else if h < 3.0 {
        (0.0, c, x)
    } else if h < 4.0 {
        (0.0, x, c)
    } else if h < 5.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    let m = l - c / 2.0;
    let q = |v: f32| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    (q(r1), q(g1), q(b1))
}

/// HSL → terminal `Color::Rgb`.
fn to_color(h: f32, s: f32, l: f32) -> Color {
    let (r, g, b) = hsl_to_rgb(h, s.clamp(0.0, 1.0), l.clamp(0.0, 1.0));
    Color::Rgb(r, g, b)
}

/// `Color::Rgb` → (h, s, l), for tests and derived colors.
fn color_to_hsl(c: Color) -> (f32, f32, f32) {
    match c {
        Color::Rgb(r, g, b) => rgb_to_hsl(r, g, b),
        _ => (0.0, 0.0, 0.5),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: u32, h: u32, rgb: [u8; 3]) -> image::DynamicImage {
        let mut bytes = Vec::with_capacity((w * h) as usize * 3);
        for _ in 0..(w * h) {
            bytes.extend_from_slice(&rgb);
        }
        let buf = image::RgbImage::from_raw(w, h, bytes).expect("valid buffer");
        image::DynamicImage::ImageRgb8(buf)
    }

    fn split_image(left: [u8; 3], right: [u8; 3]) -> image::DynamicImage {
        // 60% left / 40% right: left dominates, right is the companion hue.
        let mut bytes = Vec::new();
        for _y in 0..64u32 {
            for x in 0..64u32 {
                let c = if x < 38 { left } else { right };
                bytes.extend_from_slice(&c);
            }
        }
        let buf = image::RgbImage::from_raw(64, 64, bytes).expect("valid buffer");
        image::DynamicImage::ImageRgb8(buf)
    }

    fn assert_rgb(c: Color) -> (u8, u8, u8) {
        match c {
            Color::Rgb(r, g, b) => (r, g, b),
            other => panic!("expected Rgb, got {other:?}"),
        }
    }

    #[test]
    fn solid_vivid_image_yields_readability_clamped_accent() {
        let p = extract(&solid(64, 64, [200, 30, 30]));
        let (h, s, l) = color_to_hsl(p.accent);
        // Hue stays in the red family.
        assert!(h < 25.0 || h > 335.0, "hue drifted: {h}");
        // Lightness was lifted into the readable band (±0.01: 8-bit RGB
        // quantization shifts the round-tripped HSL slightly).
        assert!(
            (ACCENT_L_MIN - 0.01..=ACCENT_L_MAX + 0.01).contains(&l),
            "l out of band: {l}"
        );
        assert!((ACCENT_S_MIN - 0.01..=ACCENT_S_MAX + 0.01).contains(&s));
    }

    #[test]
    fn very_dark_image_still_produces_readable_accent() {
        let p = extract(&solid(32, 32, [5, 5, 5]));
        let (_, _, l) = color_to_hsl(p.accent);
        assert!(l >= ACCENT_L_MIN - 0.01, "accent too dark: {l}");
        // Surfaces stay glass-dark.
        let (_, _, sl) = color_to_hsl(p.surface);
        assert!((0.04..=0.14).contains(&sl));
        let (_, _, el) = color_to_hsl(p.surface_elevated);
        assert!(el > sl);
    }

    #[test]
    fn neutral_gray_image_produces_valid_desaturated_palette() {
        let p = extract(&solid(32, 32, [128, 128, 128]));
        let (_, s, _) = color_to_hsl(p.accent);
        // Neutral covers keep a slight tint, never forced vivid.
        assert!(s <= NEUTRAL_ACCENT_S + f32::EPSILON);
        // Every derived color is a valid RGB within sane bounds.
        for c in [
            p.accent,
            p.secondary,
            p.surface,
            p.surface_elevated,
            p.border,
            p.border_focused,
            p.progress_bg,
        ] {
            let (_, _, l) = color_to_hsl(c);
            assert!((0.0..=1.0).contains(&l));
            assert_rgb(c);
        }
        // Hierarchy: focused border brighter than inactive border.
        let (_, _, bf) = color_to_hsl(p.border_focused);
        let (_, _, b) = color_to_hsl(p.border);
        assert!(bf > b);
    }

    #[test]
    fn secondary_accent_is_hue_shifted_from_primary() {
        let p = extract(&split_image([200, 40, 40], [40, 90, 220]));
        let (h1, _, _) = color_to_hsl(p.accent);
        let (h2, _, _) = color_to_hsl(p.secondary);
        let dist = (h1 - h2).abs().min(360.0 - (h1 - h2).abs());
        assert!(dist >= SECONDARY_HUE_SHIFT - 5.0, "h1={h1} h2={h2}");
    }

    #[test]
    fn contrast_bounds_hold_on_extreme_inputs() {
        for img in [
            solid(16, 16, [255, 255, 255]),
            solid(16, 16, [0, 0, 0]),
            solid(16, 16, [10, 240, 10]),
        ] {
            let p = extract(&img);
            let (_, s, l) = color_to_hsl(p.accent);
            assert!((0.0..=1.0).contains(&s));
            assert!(l >= 0.50, "accent unreadable: {l}");
            let (_, _, sl) = color_to_hsl(p.surface);
            assert!(sl <= 0.15, "surface not glass-dark: {sl}");
        }
    }

    #[test]
    fn hsl_round_trip_is_stable() {
        for (r, g, b) in [(200, 30, 30), (40, 90, 220), (128, 128, 128), (10, 240, 10)] {
            let (h, s, l) = rgb_to_hsl(r, g, b);
            let (r2, g2, b2) = hsl_to_rgb(h, s, l);
            // Allow ±2 per channel from 8-bit rounding.
            assert!((i16::from(r) - i16::from(r2)).abs() <= 2);
            assert!((i16::from(g) - i16::from(g2)).abs() <= 2);
            assert!((i16::from(b) - i16::from(b2)).abs() <= 2);
        }
    }
}
