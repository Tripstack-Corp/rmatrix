//! Colour ramps.
//!
//! The visual difference from cmatrix lives here: cmatrix has three brightness
//! levels (white head / bold / normal), so its tails step. We map a continuous
//! `glow` in [0,1] onto a 24-bit ramp, which is what makes the trail read as a
//! fade rather than as bands.

use crossterm::style::Color;
use std::str::FromStr;
use thiserror::Error;

pub type Rgb = (u8, u8, u8);

/// What `--color terminal` uses when the terminal will not say what its own
/// colours are: red, yellow, green, cyan, blue and magenta from VS Code's
/// default dark terminal theme, a palette most people have already seen.
pub const DEFAULT_TERMINAL_PALETTE: [Rgb; 6] = [
    (205, 49, 49),
    (229, 229, 16),
    (13, 188, 121),
    (17, 168, 205),
    (36, 114, 200),
    (188, 63, 188),
];

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ColorParseError {
    #[error("expected a colour name or #RRGGBB, got {0:?}")]
    Unrecognised(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    True,
    Ansi256,
    Ansi16,
}

impl Depth {
    /// Terminals advertise 24-bit support via `COLORTERM`; everything modern
    /// (iTerm2, kitty, WezTerm, Ghostty, Alacritty, VTE) sets it.
    #[must_use]
    pub fn detect() -> Depth {
        Depth::from_env(
            std::env::var("COLORTERM").ok().as_deref(),
            std::env::var("TERM").ok().as_deref(),
        )
    }

    /// Split out from [`Depth::detect`] so the decision table is testable
    /// without mutating process-global environment.
    #[must_use]
    pub fn from_env(colorterm: Option<&str>, term: Option<&str>) -> Depth {
        match colorterm {
            Some("truecolor" | "24bit") => Depth::True,
            _ => match term {
                None | Some("" | "dumb") => Depth::Ansi16,
                Some(t) if t.contains("256") => Depth::Ansi256,
                // Assume 256 rather than 16: every terminal emulator in use
                // this decade has it, and guessing low looks noticeably worse.
                Some(_) => Depth::Ansi256,
            },
        }
    }

    #[must_use]
    pub fn to_color(self, (r, g, b): Rgb) -> Color {
        match self {
            Depth::True => Color::Rgb { r, g, b },
            Depth::Ansi256 => Color::AnsiValue(rgb_to_256(r, g, b)),
            Depth::Ansi16 => Color::AnsiValue(rgb_to_16(r, g, b)),
        }
    }
}

/// Brightness steps in the ramp. This is a *performance* control as much as a
/// visual one: a cell only becomes damaged when it crosses a step, so halving
/// the count roughly halves the escape sequences we hand the terminal. 24 is
/// already eight times cmatrix's three levels and reads as continuous.
pub const DEFAULT_LEVELS: u16 = 24;

/// Never quantise coarser than this — below it the tails visibly band.
pub const MIN_AUTO_LEVELS: u16 = 6;

/// Fitted so that `levels * sqrt(cells)` is roughly constant.
///
/// Output volume scales with cell count, while bytes-per-cell scales
/// *sublinearly* with the level count, so holding this product fixed keeps the
/// terminal's workload roughly flat as the window grows. The constant is set so
/// the curve passes through the two points we arrived at by measurement: 24 at a
/// stock 80x24, and 8 at a full-screen vertical 204x175.
const AUTO_LEVELS_K: f32 = 1500.0;

/// How many brightness steps to use for a window of `cells` cells.
#[must_use]
pub fn auto_levels(cells: usize) -> u16 {
    if cells == 0 {
        return DEFAULT_LEVELS;
    }
    let raw = AUTO_LEVELS_K / (cells as f32).sqrt();
    // Round rather than truncate: a full-screen vertical window lands on 7.94,
    // and truncating would quietly give 7 for a curve fitted to produce 8.
    raw.clamp(f32::from(MIN_AUTO_LEVELS), f32::from(DEFAULT_LEVELS))
        .round() as u16
}

/// The `--levels` setting: a fixed count, or sized from the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Levels {
    /// Recomputed from the terminal size, including after a resize.
    Auto,
    /// Exactly this many steps; 0 disables quantisation.
    Fixed(u16),
}

impl Levels {
    #[must_use]
    pub fn resolve(self, w: u16, h: u16) -> u16 {
        match self {
            Levels::Fixed(n) => n,
            Levels::Auto => auto_levels(w as usize * h as usize),
        }
    }
}

impl FromStr for Levels {
    type Err = LevelsParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let t = s.trim();
        if t.eq_ignore_ascii_case("auto") {
            return Ok(Levels::Auto);
        }
        t.parse::<u16>()
            .map(Levels::Fixed)
            .map_err(|_| LevelsParseError(s.to_string()))
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
#[error("expected \"auto\" or a number of brightness steps, got {0:?}")]
pub struct LevelsParseError(String);

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    /// Leading glyph — near-white, tinted toward the body hue.
    pub head: Rgb,
    /// Full-intensity body colour just behind the head.
    pub bright: Rgb,
    /// The colour a trail decays toward before it is erased.
    pub dim: Rgb,
    pub rainbow: bool,
    /// The terminal's own chromatic colours, for `--color terminal`; each
    /// column takes one. `rainbow` wins when both are set, so the `r` key can
    /// toggle away from the palette and back again.
    pub terminal_palette: Option<[Rgb; 6]>,
    /// Quantisation steps; 0 disables quantisation entirely.
    pub levels: u16,
    /// How many cells behind the head the white bleeds back over, up to
    /// [`MAX_HEAD_FALLOFF`]. 0 leaves the head a single white cell.
    pub head_falloff: u8,
}

/// How far each cell behind the head is blended toward the head's own colour,
/// nearest first. By eye, from the film: over half way, then a trace.
const HEAD_FALLOFF: [f32; 2] = [0.55, 0.25];

/// The most cells [`Theme::head_falloff`] can cover.
pub const MAX_HEAD_FALLOFF: u8 = HEAD_FALLOFF.len() as u8;

/// Both cells, because it looks better, and in Ghostty it costs little.
///
/// It is not free in bytes. Every cell the head leaves behind is painted once
/// more per blended step, each time in a colour the pen is not already on:
/// +10.7% at 204x175 for one cell and +22.1% for two (8 levels, seeds averaged;
/// examples/perf.rs). But it repaints few extra cells, 6.9% of the screen going
/// to 7.7%, and what a terminal does with that was measured in Ghostty 1.4.0 at
/// 204x175, eight 60 s runs each way: 3.1% more instructions (+-1.6). CPU time was
/// 7.9 s with none and 8.5 s with two, too noisy to tell apart; a difference under
/// 1.5 s could have been missed. docs/performance.md has the details.
///
/// That is Ghostty's answer only. iTerm2 at this size was not tested.
pub const DEFAULT_HEAD_FALLOFF: u8 = 2;

impl Theme {
    #[must_use]
    pub fn from_base(base: Rgb, rainbow: bool) -> Theme {
        Theme {
            head: head_tint(base),
            bright: base,
            dim: scale(base, 0.18),
            rainbow,
            terminal_palette: None,
            levels: DEFAULT_LEVELS,
            head_falloff: DEFAULT_HEAD_FALLOFF,
        }
    }

    /// `glow` 1.0 is freshly written, 0.0 is about to be erased. `hue_shift`
    /// rotates the hue in rainbow mode, picks the column's entry from
    /// `terminal_palette`, and is ignored otherwise. Any value is safe, NaN
    /// and infinities included.
    #[must_use]
    pub fn color(&self, glow: f32, is_head: bool, hue_shift: f32) -> Rgb {
        let (bright, dim, head) = self.ramp(hue_shift);

        if is_head {
            return head;
        }
        // Gamma > 1 keeps the bright zone tight to the head and lets the rest of
        // the tail linger dim — closer to the film than a linear ramp.
        let t = if glow.is_finite() {
            glow.clamp(0.0, 1.0)
        } else {
            0.0
        };
        // Quantise *after* the gamma so the steps are evenly spaced in the
        // output colour rather than bunched at the dim end.
        lerp(dim, bright, self.quantise(t.powf(1.7)))
    }

    /// The brightest body colour, the dimmest, and the head's, at this hue.
    fn ramp(&self, hue_shift: f32) -> (Rgb, Rgb, Rgb) {
        if self.rainbow {
            let b = hsv_to_rgb(hue_shift.rem_euclid(1.0), 0.85, 1.0);
            (b, scale(b, 0.18), head_tint(b))
        } else if let Some(palette) = self.terminal_palette {
            let b = palette[palette_slot(hue_shift, palette.len())];
            (b, scale(b, 0.18), head_tint(b))
        } else {
            (self.bright, self.dim, self.head)
        }
    }

    /// `body` as it looks `rows` behind a head, 1 being the next cell up.
    #[must_use]
    pub fn behind_head(&self, body: Rgb, rows: u16, hue_shift: f32) -> Rgb {
        if rows == 0 || rows > u16::from(self.head_falloff) {
            return body;
        }
        match HEAD_FALLOFF.get(usize::from(rows) - 1) {
            Some(&t) => lerp(body, self.ramp(hue_shift).2, t),
            None => body,
        }
    }

    /// Snap to the nearest of `levels` steps. Holding a cell's colour steady
    /// across frames is what stops it generating damage every single frame.
    fn quantise(&self, t: f32) -> f32 {
        if self.levels == 0 {
            return t;
        }
        let n = f32::from(self.levels);
        (t * n).round() / n
    }
}

/// Which palette entry a column with this hue takes.
///
/// Column hues are `x / width`, so neighbours differ by a hair. Cutting [0, 1)
/// into six bands would paint the screen in six stripes, so the hue is hashed
/// instead: each column gets a colour that looks random but is a pure function
/// of where it is, so it holds still from frame to frame and nothing is drawn
/// from the RNG, which would change what `--seed` replays. A single multiply
/// was tried first and left 57% of neighbouring columns the same colour at
/// 80 wide; this mixer (Chris Wellons' `lowbias32`) leaves 11-15% across 40 to
/// 400 columns, against 17% for a fair die.
///
/// `rem_euclid` can return exactly 1.0 for a hue a hair below zero, which is
/// why this reduces modulo `len` rather than scaling into it: the first version
/// indexed with `hue * 6` and panicked on `-1e-9`.
fn palette_slot(hue: f32, len: usize) -> usize {
    // 2^16 steps tells apart every column of any terminal that exists. NaN
    // casts to 0, which is as good a column as any.
    let mut x = (hue.rem_euclid(1.0) * 65536.0) as u32;
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x as usize % len.max(1)
}

fn head_tint(base: Rgb) -> Rgb {
    lerp(base, (255, 255, 255), 0.80)
}

fn lerp((r1, g1, b1): Rgb, (r2, g2, b2): Rgb, t: f32) -> Rgb {
    let f = |a: u8, b: u8| {
        (f32::from(a) + (f32::from(b) - f32::from(a)) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    (f(r1, r2), f(g1, g2), f(b1, b2))
}

fn scale((r, g, b): Rgb, t: f32) -> Rgb {
    let f = |c: u8| (f32::from(c) * t).round().clamp(0.0, 255.0) as u8;
    (f(r), f(g), f(b))
}

#[must_use]
pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> Rgb {
    let i = (h * 6.0).floor();
    let f = h * 6.0 - i;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match (i as i32).rem_euclid(6) {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    ((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)
}

/// A parsed base colour plus whether the user asked for rainbow mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BaseColor {
    Rgb(Rgb),
    Rainbow,
    Terminal,
}

impl FromStr for BaseColor {
    type Err = ColorParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let key = s.trim().to_ascii_lowercase();
        let rgb = match key.as_str() {
            "green" => (0, 255, 65), // the canonical Matrix green
            "red" => (255, 40, 40),
            "blue" => (60, 120, 255),
            "cyan" => (0, 230, 230),
            "magenta" => (230, 60, 230),
            "yellow" => (240, 220, 60),
            "orange" => (255, 140, 30),
            "purple" => (170, 90, 255),
            "white" => (220, 220, 220),
            "rainbow" => return Ok(BaseColor::Rainbow),
            "terminal" => return Ok(BaseColor::Terminal),
            hex => {
                let hex = hex.strip_prefix('#').unwrap_or(hex);
                if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
                    return Err(ColorParseError::Unrecognised(s.to_string()));
                }
                // Safe: the guard above proved all six chars are hex digits.
                let p = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0);
                (p(0), p(2), p(4))
            }
        };
        Ok(BaseColor::Rgb(rgb))
    }
}

fn rgb_to_256(r: u8, g: u8, b: u8) -> u8 {
    // Greys have their own ramp and quantise much better there.
    if r.abs_diff(g) < 8 && g.abs_diff(b) < 8 {
        let level = (u16::from(r) + u16::from(g) + u16::from(b)) / 3;
        if level < 8 {
            return 16;
        }
        if level > 248 {
            return 231;
        }
        // The grey ramp is 232..=255 — 24 slots, so the index must top out at
        // 23. Scaling by 24 here reaches 24 at level 248 and overflows u8.
        return 232 + ((level - 8) * 23 / 240) as u8;
    }
    let q = |c: u8| u16::from(c) * 5 / 255;
    (16 + 36 * q(r) + 6 * q(g) + q(b)) as u8
}

fn rgb_to_16(r: u8, g: u8, b: u8) -> u8 {
    let bright = r.max(g).max(b) > 128;
    let bit = |c: u8| u8::from(c > 96);
    let base = bit(r) | (bit(g) << 1) | (bit(b) << 2);
    if bright { base + 8 } else { base }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luma((r, g, b): Rgb) -> f32 {
        0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b)
    }

    #[test]
    fn named_colors_parse() {
        assert_eq!(
            BaseColor::from_str("green"),
            Ok(BaseColor::Rgb((0, 255, 65)))
        );
        assert_eq!(
            BaseColor::from_str("  GREEN  "),
            Ok(BaseColor::Rgb((0, 255, 65)))
        );
        assert_eq!(BaseColor::from_str("rainbow"), Ok(BaseColor::Rainbow));
        assert_eq!(BaseColor::from_str("terminal"), Ok(BaseColor::Terminal));
    }

    #[test]
    fn hex_colors_parse_with_and_without_hash() {
        assert_eq!(
            BaseColor::from_str("#ff8800"),
            Ok(BaseColor::Rgb((255, 136, 0)))
        );
        assert_eq!(
            BaseColor::from_str("FF8800"),
            Ok(BaseColor::Rgb((255, 136, 0)))
        );
    }

    #[test]
    fn bad_colors_are_rejected_not_panicked() {
        for bad in ["", "#ff88", "#gggggg", "chartreuse", "#ff88000", "##ffffff"] {
            assert!(
                BaseColor::from_str(bad).is_err(),
                "{bad:?} should not parse"
            );
        }
    }

    #[test]
    fn ramp_is_monotonic_in_glow() {
        let t = Theme::from_base((0, 255, 65), false);
        let mut prev = -1.0;
        for i in 0..=20 {
            let l = luma(t.color(i as f32 / 20.0, false, 0.0));
            assert!(l >= prev, "ramp dipped at glow {}", i as f32 / 20.0);
            prev = l;
        }
    }

    #[test]
    fn head_is_the_brightest_thing_on_screen() {
        let t = Theme::from_base((0, 255, 65), false);
        assert!(luma(t.color(1.0, true, 0.0)) > luma(t.color(1.0, false, 0.0)));
        assert!(luma(t.color(1.0, false, 0.0)) > luma(t.color(0.0, false, 0.0)));
    }

    #[test]
    fn out_of_range_glow_is_clamped() {
        let t = Theme::from_base((0, 255, 65), false);
        assert_eq!(t.color(5.0, false, 0.0), t.color(1.0, false, 0.0));
        assert_eq!(t.color(-5.0, false, 0.0), t.color(0.0, false, 0.0));
        assert_eq!(t.color(f32::NAN, false, 0.0), t.color(0.0, false, 0.0));
    }

    #[test]
    fn rainbow_hue_rotates_and_wraps() {
        let t = Theme::from_base((0, 255, 65), true);
        assert_ne!(t.color(1.0, false, 0.0), t.color(1.0, false, 0.33));
        // Negative and >1 shifts must wrap rather than saturate.
        assert_eq!(t.color(1.0, false, 0.25), t.color(1.0, false, 1.25));
        assert_eq!(t.color(1.0, false, 0.25), t.color(1.0, false, -0.75));
    }

    #[test]
    fn no_hue_can_crash_terminal_mode() {
        // The first version indexed the palette with `hue * 6`, and
        // `(-1e-9f32).rem_euclid(1.0)` is exactly 1.0, so a library caller
        // passing a hue a hair below zero got an index-out-of-bounds panic.
        let mut t = Theme::from_base((0, 255, 65), false);
        t.terminal_palette = Some(DEFAULT_TERMINAL_PALETTE);
        for hue in [
            -1e-9,
            -0.0,
            1.0,
            0.999_999_9,
            -1e9,
            1e30,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            let c = t.color(1.0, false, hue);
            assert!(DEFAULT_TERMINAL_PALETTE.contains(&c), "{hue}: {c:?}");
        }
    }

    #[test]
    fn rainbow_wins_over_the_terminal_palette_so_r_can_toggle_back() {
        // `r` flips `rainbow` and nothing else. If the palette won, `r` would do
        // nothing in terminal mode; if `r` cleared the palette, as it first
        // did, there would be no way back to it.
        let mut t = Theme::from_base((0, 255, 65), false);
        t.terminal_palette = Some(DEFAULT_TERMINAL_PALETTE);
        let hue = 0.3;
        let palette = t.color(1.0, false, hue);
        t.rainbow = true;
        assert_eq!(t.color(1.0, false, hue), hsv_to_rgb(hue, 0.85, 1.0));
        t.rainbow = false;
        assert_eq!(t.color(1.0, false, hue), palette);
    }

    #[test]
    fn neighbouring_columns_are_scattered_across_the_palette() {
        // Column hues are x / width. Banding them into six would paint six
        // stripes; the hash should look like a fair die instead, which matches
        // a neighbour one time in six.
        let mut t = Theme::from_base((0, 255, 65), false);
        t.terminal_palette = Some(DEFAULT_TERMINAL_PALETTE);
        for w in [40u16, 80, 120, 204, 400] {
            let colors: Vec<Rgb> = (0..w)
                .map(|x| t.color(1.0, false, f32::from(x) / f32::from(w)))
                .collect();
            for base in DEFAULT_TERMINAL_PALETTE {
                assert!(colors.contains(&base), "{w} wide never used {base:?}");
            }
            let same = colors.windows(2).filter(|p| p[0] == p[1]).count();
            let share = same as f32 / f32::from(w - 1);
            assert!(share < 0.25, "{w} wide: {share:.2} of neighbours match");
        }
    }

    #[test]
    fn terminal_mode_uses_each_palette_color_with_the_normal_continuous_ramp() {
        let mut t = Theme::from_base((0, 255, 65), false);
        t.terminal_palette = Some(DEFAULT_TERMINAL_PALETTE);
        for (i, base) in DEFAULT_TERMINAL_PALETTE.iter().enumerate() {
            // Columns are hashed onto the palette, so find one that lands here.
            let hue = (0..1000)
                .map(|n| n as f32 / 1000.0)
                .find(|h| t.color(1.0, false, *h) == *base)
                .expect("some column takes every palette entry");
            assert_eq!(t.color(1.0, true, hue), head_tint(*base));

            let mut previous = -1.0;
            let mut distinct = std::collections::BTreeSet::new();
            for step in 0..=20 {
                let color = t.color(step as f32 / 20.0, false, hue);
                assert!(
                    luma(color) >= previous,
                    "palette ramp dipped at step {step}"
                );
                previous = luma(color);
                distinct.insert(color);
            }
            assert!(
                distinct.len() >= 8,
                "palette color {i} only produced {distinct:?}"
            );
        }
    }

    #[test]
    fn depth_detection_table() {
        assert_eq!(
            Depth::from_env(Some("truecolor"), Some("xterm")),
            Depth::True
        );
        assert_eq!(Depth::from_env(Some("24bit"), Some("xterm")), Depth::True);
        assert_eq!(
            Depth::from_env(None, Some("xterm-256color")),
            Depth::Ansi256
        );
        assert_eq!(Depth::from_env(None, Some("xterm")), Depth::Ansi256);
        assert_eq!(Depth::from_env(None, Some("dumb")), Depth::Ansi16);
        assert_eq!(Depth::from_env(None, None), Depth::Ansi16);
        assert_eq!(
            Depth::from_env(Some("something-else"), Some("")),
            Depth::Ansi16
        );
    }

    #[test]
    fn every_depth_maps_every_color_without_panicking() {
        for depth in [Depth::True, Depth::Ansi256, Depth::Ansi16] {
            for c in [
                (0, 0, 0),
                (255, 255, 255),
                (0, 255, 65),
                (7, 7, 7),
                (250, 250, 250),
            ] {
                let _ = depth.to_color(c);
            }
        }
    }

    #[test]
    fn greyscale_quantisation_stays_in_the_256_ramp() {
        for level in 0..=255u8 {
            let v = rgb_to_256(level, level, level);
            assert!(
                v == 16 || v == 231 || (232..=255).contains(&v),
                "grey {level} -> {v}"
            );
        }
    }

    #[test]
    fn auto_levels_matches_the_sizes_we_tuned_by_hand() {
        // These two are the anchors the curve was fitted to; if either moves,
        // the constant is wrong.
        assert_eq!(
            auto_levels(80 * 24),
            24,
            "a stock terminal should stay at the default"
        );
        assert_eq!(
            auto_levels(204 * 175),
            8,
            "full-screen vertical should land on 8"
        );
        // And the middle should land between, monotonically.
        let mid = auto_levels(200 * 50);
        assert!((10..=18).contains(&mid), "200x50 picked {mid}");
    }

    #[test]
    fn auto_levels_is_monotonic_and_bounded() {
        let mut prev = u16::MAX;
        for cells in [1, 500, 1920, 4800, 10_000, 35_700, 100_000, 5_000_000] {
            let l = auto_levels(cells);
            assert!(l <= prev, "levels rose with cell count at {cells}");
            assert!(
                (MIN_AUTO_LEVELS..=DEFAULT_LEVELS).contains(&l),
                "{cells} cells gave {l}, outside the clamp"
            );
            prev = l;
        }
    }

    #[test]
    fn auto_levels_handles_a_zero_sized_window() {
        assert_eq!(auto_levels(0), DEFAULT_LEVELS);
    }

    #[test]
    fn levels_setting_parses() {
        assert_eq!(Levels::from_str("auto"), Ok(Levels::Auto));
        assert_eq!(Levels::from_str("  AUTO "), Ok(Levels::Auto));
        assert_eq!(Levels::from_str("12"), Ok(Levels::Fixed(12)));
        // 0 is the documented "no quantisation" escape hatch.
        assert_eq!(Levels::from_str("0"), Ok(Levels::Fixed(0)));
        for bad in ["", "-1", "auto8", "twelve", "1.5"] {
            assert!(Levels::from_str(bad).is_err(), "{bad:?} should not parse");
        }
    }

    #[test]
    fn fixed_levels_ignore_the_window_but_auto_tracks_it() {
        assert_eq!(Levels::Fixed(9).resolve(80, 24), 9);
        assert_eq!(Levels::Fixed(9).resolve(204, 175), 9);
        // Auto must actually change when the window does — this is what makes
        // a resize adapt rather than keep a stale setting.
        assert_ne!(Levels::Auto.resolve(80, 24), Levels::Auto.resolve(204, 175));
        assert_eq!(Levels::Auto.resolve(204, 175), auto_levels(204 * 175));
    }

    #[test]
    fn hsv_primaries() {
        assert_eq!(hsv_to_rgb(0.0, 1.0, 1.0), (255, 0, 0));
        assert_eq!(hsv_to_rgb(1.0 / 3.0, 1.0, 1.0), (0, 255, 0));
        assert_eq!(hsv_to_rgb(2.0 / 3.0, 1.0, 1.0), (0, 0, 255));
        assert_eq!(hsv_to_rgb(0.0, 0.0, 1.0), (255, 255, 255));
    }
}
