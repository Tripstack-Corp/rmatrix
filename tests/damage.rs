//! Which cells get repainted, and which must not be.
//!
//! In rainbow mode the hue drifts a little every frame, and the renderer lets a
//! cell stay as it is until the drift is worth a repaint. These tests hold it to
//! two promises: the screen is never further from the right colour than the pen
//! tolerance already allowed, and no other colour mode is touched.

// The crate denies these; clippy's `allow-expect-in-tests` only reaches
// `#[cfg(test)]` modules, and an integration test is its own crate. The rule
// they enforce is about production code paths, and none of this is one.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::Term;
use rmatrix::{
    Config, DEFAULT_COLOR_TOLERANCE, DEFAULT_TERMINAL_PALETTE, Depth, Rain, Renderer, Rgb, Theme,
};
use std::fmt::Write;

const W: u16 = 60;
const H: u16 = 40;

fn rain(seed: u64) -> Rain {
    Rain::new(
        W,
        H,
        Config {
            seed: Some(seed),
            density: 0.9,
            ..Config::default()
        },
    )
}

fn distance(a: Rgb, b: Rgb) -> u16 {
    u16::from(a.0.abs_diff(b.0)) + u16::from(a.1.abs_diff(b.1)) + u16::from(a.2.abs_diff(b.2))
}

/// Draw one frame into a string.
fn draw(rr: &mut Renderer, rain: &Rain, theme: &Theme) -> (String, usize) {
    let mut buf = Vec::new();
    let stats = rr
        .draw(&mut buf, rain, theme, Depth::True)
        .expect("a Vec cannot fail");
    let text = String::from_utf8(buf).expect("the renderer emits valid UTF-8");
    (text, stats.cells_damaged)
}

#[test]
fn a_drifting_hue_is_never_further_off_than_the_pen_tolerance() {
    // The tempting version compares the new colour with the one the cell last
    // *asked* for. The pen may already have been a tolerance away from that, so
    // the two errors stack to twice what `render.rs` promises.
    for levels in [0, 8, 24] {
        let mut rain = rain(3);
        let mut theme = Theme::from_base((0, 255, 65), true);
        theme.levels = levels;
        let mut rr = Renderer::new(W, H);
        let mut term = Term::new(W as usize, H as usize);
        let mut worst = 0;
        for frame in 0..900 {
            rain.step(1.0 / 30.0);
            term.feed(draw(&mut rr, &rain, &theme).0.as_bytes());
            for y in 0..H {
                for x in 0..W {
                    let shown = term.cells[y as usize * W as usize + x as usize];
                    let Some((ch, want)) = rain.color_of(x, y, &theme) else {
                        assert_eq!(shown.0, ' ', "({x},{y}) is dark but drawn");
                        continue;
                    };
                    assert_eq!(shown.0, ch, "({x},{y}) shows the wrong glyph");
                    let off = distance(shown.1.expect("a lit cell has a pen"), want);
                    assert!(
                        off <= DEFAULT_COLOR_TOLERANCE,
                        "at {levels} levels, frame {frame}, ({x},{y}) was {off} away from {want:?}"
                    );
                    worst = worst.max(off);
                }
            }
        }
        assert!(worst > 0, "nothing drifted, so this proved nothing");
    }
}

#[test]
fn a_rainbow_repaints_hardly_more_cells_than_plain_green() {
    // The bug: every lit cell changes hue by a hair every frame, and any
    // difference counted as damage, so rainbow repainted the whole of the rain
    // 30 times a second. At 204x175 that was three times the output of green.
    let repainted = |rainbow| {
        let mut rain = rain(5);
        let mut theme = Theme::from_base((0, 255, 65), rainbow);
        theme.levels = 8;
        let mut rr = Renderer::new(W, H);
        (0..600)
            .map(|_| {
                rain.step(1.0 / 30.0);
                draw(&mut rr, &rain, &theme).1
            })
            .sum::<usize>()
    };
    let (green, rainbow) = (repainted(false), repainted(true));
    assert!(
        rainbow * 4 < green * 5,
        "rainbow repainted {rainbow} cells against {green} for green"
    );
}

/// The renderer as it was before rainbow mode got a tolerance of its own: any
/// change of glyph or colour is damage. Written out in full, rather than
/// checking a recorded hash, because the brightness ramp goes through the
/// platform's `powf` and the last bit of that is not the same everywhere.
struct Reference {
    prev: Vec<Option<(char, Rgb)>>,
    pen: Option<Rgb>,
    at: Option<(u16, u16)>,
}

impl Reference {
    fn draw(&mut self, rain: &Rain, theme: &Theme) -> String {
        let mut out = String::new();
        for y in 0..H {
            for x in 0..W {
                let want = rain.color_of(x, y, theme);
                let slot = &mut self.prev[y as usize * W as usize + x as usize];
                if *slot == want {
                    continue;
                }
                *slot = want;
                match self.at {
                    Some(at) if at == (x, y) => {}
                    Some((cx, cy)) if cx == x + 1 && cy + 1 == y => out.push_str("\x08\n"),
                    Some((cx, cy)) if cy == y && x > cx => {
                        write!(out, "\x1b[{}C", x - cx).unwrap();
                    }
                    _ => write!(out, "\x1b[{};{}H", y + 1, x + 1).unwrap(),
                }
                if let Some((_, rgb)) = want
                    && self
                        .pen
                        .is_none_or(|pen| distance(pen, rgb) > DEFAULT_COLOR_TOLERANCE)
                {
                    write!(out, "\x1b[38;2;{};{};{}m", rgb.0, rgb.1, rgb.2).unwrap();
                    self.pen = Some(rgb);
                }
                out.push(want.map_or(' ', |(ch, _)| ch));
                self.at = (x + 1 < W).then_some((x + 1, y));
            }
        }
        out
    }
}

#[test]
fn outside_rainbow_mode_every_change_of_colour_is_painted() {
    // A tolerance on damage is only safe where the colour drifts. The green ramp
    // spans 262, so from about 22 levels a single brightness step is smaller
    // than the tolerance, and applying it here would quietly drop steps and
    // change what `--levels` means.
    let mut terminal = Theme::from_base((0, 255, 65), false);
    terminal.terminal_palette = Some(DEFAULT_TERMINAL_PALETTE);
    for (name, base) in [
        ("green", Theme::from_base((0, 255, 65), false)),
        ("terminal", terminal),
    ] {
        for levels in [0, 8, 24, 64] {
            let theme = Theme { levels, ..base };
            let mut rain = rain(7);
            let mut rr = Renderer::new(W, H);
            let mut reference = Reference {
                prev: vec![None; W as usize * H as usize],
                pen: None,
                at: None,
            };
            for frame in 0..300 {
                rain.step(1.0 / 30.0);
                assert!(
                    draw(&mut rr, &rain, &theme).0 == reference.draw(&rain, &theme),
                    "{name} at {levels} levels: frame {frame} is not the same bytes"
                );
            }
        }
    }
}
