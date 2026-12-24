//! Greek, in terminals that disagree about how wide it is.
//!
//! Unicode leaves the width of Greek letters to the terminal, and most have a
//! setting that makes them two columns wide. The renderer cannot tell, so what it
//! emits has to work out either way.

// See coalescing.rs: an integration test is its own crate, and clippy does not
// count it as test code.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{COVERED, Term};
use rmatrix::{Charset, Config, Depth, Rain, Renderer, Theme};

const W: u16 = 60;
const H: u16 = 40;

/// Runs Greek rain for 20 seconds, checking the screen after every frame.
fn watch(mut term: Term, check: impl Fn(&Term, &Rain, &Theme)) {
    let mut rain = Rain::new(
        W,
        H,
        Config {
            seed: Some(5),
            density: 0.9,
            glyphs: Charset::Greek.glyphs(""),
            ..Config::default()
        },
    );
    let theme = Theme::from_base((0, 255, 65), false);
    let mut rr = Renderer::new(W, H);
    rr.set_color_tolerance(0);
    let mut buf = Vec::new();
    for _ in 0..600 {
        rain.step(1.0 / 30.0);
        buf.clear();
        rr.draw(&mut buf, &rain, &theme, Depth::True)
            .expect("a Vec cannot fail");
        term.feed(&buf);
        check(&term, &rain, &theme);
    }
    assert!(
        term.lit() > 200,
        "the scene was too empty to prove anything"
    );
}

#[test]
fn greek_two_columns_wide_stays_in_its_own_columns_and_never_scrolls() {
    // The renderer used to count every glyph as one column. Where Greek takes two,
    // each one pushed the rest of its row further right, so the columns broke up,
    // and with line wrap on the bottom row wrapped and scrolled the whole screen.
    //
    // A glyph may be missing, because its neighbour covers it. It may not be in the
    // wrong place. The model panics by itself if anything wraps.
    watch(
        Term::with_wide_greek(W as usize, H as usize),
        |term, rain, theme| {
            for (i, &(ch, _)) in term.cells.iter().enumerate() {
                if ch == ' ' || ch == COVERED {
                    continue;
                }
                let (x, y) = (i % W as usize, i / W as usize);
                let want = rain.color_of(x as u16, y as u16, theme).map(|(ch, _)| ch);
                assert_eq!(Some(ch), want, "a glyph at ({x},{y}) belongs elsewhere");
            }
        },
    );
}

#[test]
fn greek_one_column_wide_is_drawn_exactly() {
    // What nearly everyone has. Not knowing the width must not cost them a cell,
    // the last column included.
    watch(Term::new(W as usize, H as usize), |term, rain, theme| {
        term.assert_matches(rain, theme, "greek");
    });
}
