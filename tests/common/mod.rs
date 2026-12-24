//! A model terminal, shared by the tests that replay the renderer's bytes.

// Every test binary compiles its own copy of this and none uses all of it.
#![allow(dead_code)]

use rmatrix::{Rain, Rgb, Theme};

/// The subset of a terminal the renderer actually drives: absolute and relative
/// cursor moves, a foreground pen, printable glyphs, backspace and line feed.
///
/// Raw mode clears `OPOST`, so `\n` is a bare feed with no carriage return.
///
/// Line wrap is on, because we leave it as we found it (term.rs says why). A glyph
/// in the last column leaves the cursor waiting there, and the next one would wrap
/// and, on the bottom row, scroll. So only an absolute move may follow.
pub struct Term {
    w: usize,
    h: usize,
    pub cells: Vec<(char, Option<Rgb>)>,
    x: usize,
    y: usize,
    pen: Option<Rgb>,
    about_to_wrap: bool,
}

impl Term {
    pub fn new(w: usize, h: usize) -> Term {
        Term {
            w,
            h,
            cells: vec![(' ', None); w * h],
            x: 0,
            y: 0,
            pen: None,
            about_to_wrap: false,
        }
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        let s = std::str::from_utf8(bytes).expect("the renderer emits valid UTF-8");
        let mut it = s.chars().peekable();
        while let Some(c) = it.next() {
            match c {
                '\x1b' => {
                    assert_eq!(it.next(), Some('['), "only CSI sequences are emitted");
                    let mut params = String::new();
                    let final_byte = loop {
                        let p = it.next().expect("truncated CSI sequence");
                        if p.is_ascii_alphabetic() {
                            break p;
                        }
                        params.push(p);
                    };
                    self.csi(&params, final_byte);
                }
                _ if self.about_to_wrap => {
                    panic!(
                        "{c:?} followed a glyph in the last column of row {}",
                        self.y
                    )
                }
                '\x08' => self.x = self.x.saturating_sub(1),
                '\n' => {
                    self.y += 1;
                    assert!(self.y < self.h, "the renderer scrolled the screen");
                }
                '\r' => self.x = 0,
                ch => {
                    let idx = self.y * self.w + self.x;
                    self.cells[idx] = (ch, self.pen);
                    self.about_to_wrap = self.x + 1 == self.w;
                    self.x = (self.x + 1).min(self.w - 1);
                }
            }
        }
    }

    fn csi(&mut self, params: &str, final_byte: char) {
        let n: Vec<usize> = params
            .split(';')
            .map(|p| p.parse().unwrap_or(1))
            .collect::<Vec<_>>();
        match final_byte {
            'H' => {
                self.y = n.first().copied().unwrap_or(1).saturating_sub(1);
                self.x = n.get(1).copied().unwrap_or(1).saturating_sub(1);
                self.about_to_wrap = false;
                assert!(
                    self.x < self.w && self.y < self.h,
                    "cursor moved off screen"
                );
            }
            'C' => {
                assert!(!self.about_to_wrap, "a relative move from the last column");
                self.x = (self.x + n.first().copied().unwrap_or(1)).min(self.w - 1);
            }
            'm' => {
                // Only truecolor is exercised here, and only ever as a
                // foreground set; anything else would be a renderer change this
                // model has not been taught about.
                assert_eq!(
                    (n.first().copied(), n.get(1).copied()),
                    (Some(38), Some(2)),
                    "unexpected SGR {params:?}"
                );
                let c = |i: usize| u8::try_from(n.get(i).copied().unwrap_or(0)).unwrap_or(255);
                self.pen = Some((c(2), c(3), c(4)));
            }
            other => panic!("unexpected CSI final byte {other:?} (params {params:?})"),
        }
    }

    /// Every cell must match the simulation. Colour is only meaningful where a
    /// glyph is lit — a blank is a blank whatever pen drew it.
    pub fn assert_matches(&self, rain: &Rain, theme: &Theme, when: &str) {
        for y in 0..self.h {
            for x in 0..self.w {
                let want = rain.color_of(x as u16, y as u16, theme);
                let got = self.cells[y * self.w + x];
                match want {
                    Some((ch, rgb)) => assert_eq!(
                        got,
                        (ch, Some(rgb)),
                        "{when}: cell ({x},{y}) is stale — screen {got:?}, simulation {:?}",
                        (ch, rgb)
                    ),
                    None => assert_eq!(
                        got.0, ' ',
                        "{when}: cell ({x},{y}) kept the glyph {:?} after going dark",
                        got.0
                    ),
                }
            }
        }
    }

    /// Cells that never changed hands still carry whatever pen was current, so
    /// a raw comparison of two runs would flag a blank drawn in one shade of
    /// green against a blank drawn in another. Only what is visible counts.
    pub fn visible(&self) -> Vec<(char, Option<Rgb>)> {
        self.cells
            .iter()
            .map(|&(ch, col)| if ch == ' ' { (' ', None) } else { (ch, col) })
            .collect()
    }

    /// Cells whose contents disagree with the simulation.
    pub fn stale(&self, rain: &Rain, theme: &Theme) -> usize {
        (0..self.h)
            .flat_map(|y| (0..self.w).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let got = self.cells[y * self.w + x];
                match rain.color_of(x as u16, y as u16, theme) {
                    Some((ch, rgb)) => got != (ch, Some(rgb)),
                    None => got.0 != ' ',
                }
            })
            .count()
    }

    pub fn lit(&self) -> usize {
        self.cells.iter().filter(|c| c.0 != ' ').count()
    }
}
