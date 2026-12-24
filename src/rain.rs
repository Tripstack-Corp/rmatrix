//! The simulation.
//!
//! Model: every cell carries a `glow` that decays continuously. A drop writes
//! glyphs at glow 1.0 as its head descends; the fade behind it is emergent
//! rather than a fixed-length tail buffer, so overlapping drops in one column
//! blend instead of clobbering each other.
//!
//! All motion is expressed in rows/second, so the animation runs at the same
//! speed regardless of frame rate. Time is integrated in fixed ticks (see
//! [`TICK_RATE`]): [`Rain::step`] takes whatever span the caller measured, runs
//! the ticks that have come due and carries the remainder.
//!
//! The generator is owned by [`Rain`] and seeded by the caller, so a seed
//! replays an identical animation, however the time was divided into calls —
//! that is what makes the sim testable, and what `--seed` promises.

use crate::theme::{Rgb, Theme};
use rand::RngExt;
use rand::SeedableRng;
use rand::rngs::ChaCha12Rng;

/// The glow a trail ends on: a cell that has faded this far gets erased.
const EPS: f32 = 0.012;
/// Guards the `speed / tail` decay solve against a divide-by-nearly-zero.
const MIN_TAIL: f32 = 0.5;

/// Simulation ticks per second of rain.
///
/// Fixed, and not derived from the frame rate, because the grid is a function
/// of the tick sequence: how many random numbers are drawn, and in what order,
/// depends on where the ticks fall. Integrating the caller's own `dt` instead,
/// as this did through 0.4.0, meant 20 microseconds of loop jitter was enough
/// to give a different animation, so no two runs of the binary ever matched.
///
/// 960 for the sake of slow motion. A tick is a span of *rain*, so `-S 0.05`
/// spreads each one over 20 times as much real time: at 120 per second that is
/// 6 updates a second and 80% of frames at 30 fps carry no change at all, at
/// 480 it is still 20%, and here it is none. It costs nothing worth having
/// back, because a tick only visits the columns; the one pass over the cells is
/// in `fade`, once per step. A frame at 204x175 measures ~105 us at 240, 480
/// and 960 alike.
const TICK_RATE: f64 = 960.0;
const TICK: f32 = (1.0 / TICK_RATE) as f32;
/// How far short of due, in ticks, a tick may fall and still run.
///
/// Frame periods are whole numbers of ticks but not whole numbers of `f32`
/// seconds, so without this a run of 1/30 s steps would land a hair to one side
/// or the other of the boundary and the same span could differ by a tick.
const TICK_SLACK: f64 = 1e-2;
/// The most rain one step will simulate, in seconds; the rest is lost.
///
/// The same policy as the `dt` clamp in the binary, for the same reason, and
/// what keeps a span of `f32::MAX` from being an endless loop. Nothing that
/// means to be a frame gets near it.
const MAX_CATCH_UP: f64 = 60.0;

/// How fast the rainbow turns, in turns of the colour wheel per second.
const RAINBOW_RATE: f32 = 0.08;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub ch: char,
    pub glow: f32,
    /// Per-second multiplicative decay, captured from the drop that wrote it.
    pub decay: f32,
    pub head: bool,
    /// The tick it was written on, and how many ticks it stays lit. Both wrap
    /// together with the clock, which only ever compares differences.
    born: u32,
    life: u32,
}

impl Cell {
    fn is_lit(&self, now: u32) -> bool {
        now.wrapping_sub(self.born) < self.life
    }
}

impl Default for Cell {
    fn default() -> Self {
        Cell {
            ch: ' ',
            glow: 0.0,
            decay: 0.5,
            head: false,
            born: 0,
            life: 0,
        }
    }
}

#[derive(Debug)]
struct Drop {
    row: f32,
    speed: f32,
    tail: f32,
    /// Index of the cell currently rendered as the head, so we can un-head it.
    head_idx: Option<usize>,
}

#[derive(Debug)]
struct Column {
    drops: Vec<Drop>,
    cooldown: f32,
    /// Vertical gap to leave behind a drop before the next one starts.
    gap: f32,
    hue: f32,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub speed: f32,
    pub density: f32,
    pub tail_min: f32,
    pub tail_max: f32,
    pub mutate: f32,
    pub glyphs: Vec<char>,
    /// `None` draws a seed from the OS; `Some` replays deterministically.
    pub seed: Option<u64>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            speed: 1.0,
            density: 0.55,
            tail_min: 6.0,
            tail_max: 26.0,
            mutate: 0.35,
            glyphs: crate::charset::Charset::Classic.glyphs(""),
            seed: None,
        }
    }
}

pub struct Rain {
    w: u16,
    h: u16,
    cells: Vec<Cell>,
    cols: Vec<Column>,
    cfg: Config,
    /// By name, not as `StdRng`. That is this same generator today, but rand
    /// says any release may swap it for another, and then every seed would draw
    /// something else.
    rng: ChaCha12Rng,
    /// Ticks run so far. Wraps, after 50 days at normal speed.
    now: u32,
    /// Seconds of rain owed but not yet simulated, always under a tick.
    pending: f64,
    /// Glyph churn owed but not yet done, always under one glyph.
    churn_owed: f32,
    /// How far the rainbow has turned, in turns of the colour wheel. Kept in
    /// [0, 1), because it has to stay precise for as long as a screensaver runs.
    pub hue_turn: f32,
    /// Live speed control, multiplied on top of `cfg.speed`.
    pub speed_mul: f32,
}

impl Rain {
    #[must_use]
    pub fn new(w: u16, h: u16, cfg: Config) -> Rain {
        let rng = match cfg.seed {
            Some(s) => ChaCha12Rng::seed_from_u64(s),
            None => ChaCha12Rng::from_rng(&mut rand::rng()),
        };
        let mut r = Rain {
            w: 0,
            h: 0,
            cells: Vec::new(),
            cols: Vec::new(),
            cfg,
            rng,
            now: 0,
            pending: 0.0,
            churn_owed: 0.0,
            hue_turn: 0.0,
            speed_mul: 1.0,
        };
        r.resize(w, h);
        r
    }

    #[must_use]
    pub fn width(&self) -> u16 {
        self.w
    }

    #[must_use]
    pub fn height(&self) -> u16 {
        self.h
    }

    /// The multiplier actually applied to elapsed time: the configured
    /// `speed` and the live [`speed_mul`](Self::speed_mul) combined.
    ///
    /// `step` reads it from here rather than multiplying the two inline so a
    /// caller that *displays* the speed cannot disagree with the one that
    /// applies it. The stats overlay is such a caller.
    #[must_use]
    pub fn speed(&self) -> f32 {
        self.speed_mul * self.cfg.speed
    }

    pub fn set_glyphs(&mut self, glyphs: Vec<char>) {
        self.cfg.glyphs = glyphs;
    }

    /// Rebuilt from scratch — cheap, and it sidesteps the whole class of resize
    /// bugs that come from reindexing a live grid.
    pub fn resize(&mut self, w: u16, h: u16) {
        self.w = w;
        self.h = h;
        self.cells = vec![Cell::default(); w as usize * h as usize];
        self.cols = Vec::with_capacity(w as usize);
        for x in 0..w as usize {
            let hue = x as f32 / f32::from(w.max(1));
            self.cols.push(Column {
                drops: Vec::new(),
                // Stagger the start so the first frame isn't one flat wave.
                cooldown: self.rng.random_range(0.0..2.5),
                gap: self.rng.random_range(2.0..14.0),
                hue,
            });
        }
    }

    /// `None` when out of bounds, so a renderer that has drifted out of sync
    /// with the grid degrades to blank cells instead of panicking.
    #[must_use]
    pub fn cell(&self, x: u16, y: u16) -> Option<&Cell> {
        if x >= self.w || y >= self.h {
            return None;
        }
        self.cells.get(y as usize * self.w as usize + x as usize)
    }

    /// Advance by `dt` seconds of the caller's time.
    pub fn step(&mut self, dt: f32) {
        self.step_while(dt, || true);
    }

    /// [`step`](Self::step), but stop early once `keep_going` says no.
    ///
    /// It is asked after every tick, so at least one always runs. What was still
    /// due is dropped rather than carried: a caller that could not afford it now
    /// would only owe more next time. The ticks that do run are the same ones in
    /// the same order, so cutting a step short makes the rain late, never
    /// different.
    pub fn step_while(&mut self, dt: f32, mut keep_going: impl FnMut() -> bool) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        // The caller's time, not the rain's: the colours turn at the same rate
        // whatever `--speed` says.
        //
        // Wrapped as it goes. This was a count of seconds since launch, and an
        // `f32` that has counted a day of them can only just resolve a frame:
        // the rainbow ran 6% slow, and stopped dead after 12 days.
        self.hue_turn = (self.hue_turn + dt * RAINBOW_RATE).rem_euclid(1.0);
        let owed = f64::from(dt) * f64::from(self.speed());
        // Also false for NaN, which is what an infinite speed times a zero
        // `speed_mul` gives.
        if owed > 0.0 {
            self.pending += owed.min(MAX_CATCH_UP);
        }
        let due = (self.pending * TICK_RATE + TICK_SLACK).floor();
        if due < 1.0 {
            return;
        }
        self.pending -= due / TICK_RATE;
        for _ in 0..due as u32 {
            self.now = self.now.wrapping_add(1);
            self.advance();
            self.spawn();
            self.churn();
            if !keep_going() {
                break;
            }
        }
        self.fade();
    }

    /// Bring every cell's glow up to date.
    fn fade(&mut self) {
        for c in &mut self.cells {
            if c.life == 0 {
                continue;
            }
            if c.is_lit(self.now) {
                let age = self.now.wrapping_sub(c.born) as f32 * TICK;
                c.glow = c.decay.powf(age);
            } else {
                *c = Cell::default();
            }
        }
    }

    fn advance(&mut self) {
        let Rain {
            w,
            h,
            cells,
            cols,
            cfg,
            rng,
            now,
            ..
        } = self;
        let (w, h) = (*w as usize, *h);
        for (x, col) in cols.iter_mut().enumerate() {
            for d in col.drops.iter_mut() {
                let prev = d.row;
                d.row += d.speed * TICK;
                for r in (prev.floor() as i32 + 1)..=(d.row.floor() as i32) {
                    // Un-head before the bounds test, not after it. Skipping
                    // this when the new row is off the bottom left the last
                    // on-screen cell flagged `head: true`, and `Theme::color`
                    // returns full head-white whenever that flag is set, whatever
                    // the glow — so a white glyph sat parked on the bottom row
                    // until decay dragged it under EPS, up to `tail / speed`
                    // seconds later.
                    if let Some(p) = d.head_idx.take()
                        && let Some(c) = cells.get_mut(p)
                    {
                        c.head = false;
                    }
                    if r < 0 || r >= i32::from(h) {
                        continue;
                    }
                    let idx = r as usize * w + x;
                    let ch = pick(rng, &cfg.glyphs);
                    let tail = d.tail.max(MIN_TAIL);
                    if let Some(c) = cells.get_mut(idx) {
                        *c = Cell {
                            ch,
                            glow: 1.0,
                            // Solved so glow reaches EPS exactly `tail` rows
                            // behind the head, given this drop's speed.
                            decay: EPS.powf(d.speed / tail),
                            head: true,
                            born: *now,
                            life: (tail / d.speed / TICK).ceil() as u32,
                        };
                        d.head_idx = Some(idx);
                    }
                }
            }
            // By the time a drop is this far gone its trail has already decayed
            // below EPS, so nothing on screen still refers to it. Its head is
            // gone too, and strictly earlier: `tail` is at least MIN_TAIL, so a
            // drop only becomes removable well after its row passed `h`, and the
            // loop above clears `head_idx` on the crossing itself. Dropping a
            // `Drop` therefore cannot strand a flagged cell — which it would,
            // permanently, since nothing else ever clears the flag.
            col.drops.retain(|d| d.row - d.tail < f32::from(h));
        }
    }

    fn spawn(&mut self) {
        let Rain { cols, cfg, rng, .. } = self;
        for col in cols.iter_mut() {
            col.cooldown -= TICK;
            let ready = col.drops.last().is_none_or(|d| d.row > d.tail + col.gap);
            if !ready || col.cooldown > 0.0 {
                continue;
            }
            if rng.random::<f32>() > cfg.density {
                // Column sits this one out — keeps the field from filling in.
                col.cooldown = rng.random_range(0.4..3.0);
                continue;
            }
            let hi = cfg.tail_max.max(cfg.tail_min + 0.1);
            col.drops.push(Drop {
                row: -rng.random_range(0.0..6.0),
                speed: rng.random_range(6.0..26.0),
                tail: rng.random_range(cfg.tail_min..hi),
                head_idx: None,
            });
            col.gap = rng.random_range(2.0..14.0);
            col.cooldown = rng.random_range(0.0..0.6);
        }
    }

    /// Churn glyphs in place, budgeted by area.
    ///
    /// The budget for one tick is a fraction of a glyph on a small pane — 0.04
    /// at 10x5 — so what is left after rounding down is carried. Dropping it, as
    /// this did when a step was a whole frame, stops the churn altogether.
    fn churn(&mut self) {
        let Rain {
            cells,
            cfg,
            rng,
            now,
            churn_owed,
            ..
        } = self;
        if cfg.mutate <= 0.0 || cells.is_empty() {
            return;
        }
        let area = cells.len() as f32;
        *churn_owed = (*churn_owed + area * cfg.mutate * TICK).min(area);
        let budget = churn_owed.floor();
        *churn_owed -= budget;
        for _ in 0..budget as usize {
            let i = rng.random_range(0..cells.len());
            // Leave the head alone; re-rolling it reads as a stutter.
            if cells[i].is_lit(*now) && !cells[i].head {
                cells[i].ch = pick(rng, &cfg.glyphs);
            }
        }
    }

    /// The glyph and colour to draw at `(x, y)`, or `None` if the cell is dark.
    #[must_use]
    pub fn color_of(&self, x: u16, y: u16, theme: &Theme) -> Option<(char, Rgb)> {
        let c = self.cell(x, y)?;
        if c.glow <= 0.0 {
            return None;
        }
        // Only the rainbow turns. In terminal-palette mode the hue picks the
        // column's colour, and a turning hue would re-pick it every frame.
        let hue = self.cols.get(x as usize).map_or(0.0, |c| c.hue)
            + if theme.rainbow { self.hue_turn } else { 0.0 };
        let mut rgb = theme.color(c.glow, c.head, hue);
        if theme.head_falloff > 0
            && !c.head
            && let Some(rows) = self.rows_behind_head(x, y)
        {
            rgb = theme.behind_head(rgb, rows, hue);
        }
        Some((c.ch, rgb))
    }

    /// How far above the nearest head below it a cell is.
    ///
    /// Asked of the drops rather than the cells' `head` flags, which are gone
    /// once the head has fallen off the bottom: the white would vanish from the
    /// last rows all at once instead of following it out.
    fn rows_behind_head(&self, x: u16, y: u16) -> Option<u16> {
        self.cols
            .get(x as usize)?
            .drops
            .iter()
            .filter_map(|d| u16::try_from(d.row.floor() as i32 - i32::from(y)).ok())
            .filter(|rows| *rows > 0)
            .min()
    }
}

fn pick(rng: &mut ChaCha12Rng, glyphs: &[char]) -> char {
    if glyphs.is_empty() {
        return ' ';
    }
    glyphs[rng.random_range(0..glyphs.len())]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn cfg(seed: u64) -> Config {
        Config {
            seed: Some(seed),
            ..Config::default()
        }
    }

    /// A comparable snapshot of every cell.
    fn snapshot(r: &Rain) -> Vec<Cell> {
        (0..r.height())
            .flat_map(|y| (0..r.width()).map(move |x| (x, y)))
            .map(|(x, y)| *r.cell(x, y).expect("in bounds by construction"))
            .collect()
    }

    /// The hue of a colour, in turns of the wheel.
    fn hue((r, g, b): Rgb) -> f32 {
        let (r, g, b) = (f32::from(r), f32::from(g), f32::from(b));
        let max = r.max(g).max(b);
        let d = max - r.min(g).min(b);
        let h = if d == 0.0 {
            0.0
        } else if max == r {
            ((g - b) / d).rem_euclid(6.0)
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };
        h / 6.0
    }

    /// Advance a grid and return a comparable snapshot of every cell.
    fn run(w: u16, h: u16, cfg: Config, frames: usize) -> Vec<Cell> {
        let mut r = Rain::new(w, h, cfg);
        for _ in 0..frames {
            r.step(1.0 / 60.0);
        }
        snapshot(&r)
    }

    #[test]
    fn same_seed_replays_identically() {
        let a = run(40, 20, cfg(7), 120);
        let b = run(40, 20, cfg(7), 120);
        assert_eq!(a, b);
    }

    #[test]
    fn different_seeds_diverge() {
        let a = run(40, 20, cfg(7), 120);
        let b = run(40, 20, cfg(8), 120);
        assert_ne!(a, b);
    }

    #[test]
    fn rainbow_mode_sweeps_the_hue_across_the_screen() {
        // The rainbow is a gradient: each column's hue is a step round the
        // wheel from its neighbour's. The first cut of `--color terminal` gave
        // every column a random hue instead, which turned the rainbow into
        // noise, and the extra draws from the RNG changed what --seed replays.
        let w = 120;
        let mut r = Rain::new(
            w,
            30,
            Config {
                density: 1.0,
                ..cfg(7)
            },
        );
        for _ in 0..300 {
            r.step(1.0 / 60.0);
        }
        let theme = Theme::from_base((0, 255, 65), true);
        // The brightest body cell in each column carries its hue most cleanly.
        let hues: Vec<f32> = (0..w)
            .filter_map(|x| {
                (0..r.height())
                    .filter_map(|y| r.cell(x, y).filter(|c| !c.head).map(|c| (c.glow, y)))
                    .max_by(|a, b| a.0.total_cmp(&b.0))
                    .and_then(|(_, y)| r.color_of(x, y, &theme))
                    .map(|(_, c)| hue(c))
            })
            .collect();
        assert!(hues.len() > 100, "only {} columns lit", hues.len());
        let smooth = hues
            .windows(2)
            .filter(|p| {
                let step = (p[1] - p[0]).rem_euclid(1.0);
                step.min(1.0 - step) < 0.05
            })
            .count();
        assert!(
            smooth * 10 >= (hues.len() - 1) * 9,
            "only {smooth} of {} neighbouring columns were close in hue",
            hues.len() - 1
        );
    }

    #[test]
    fn the_head_bleeds_back_over_the_cells_behind_it_unless_told_not_to() {
        fn luma((r, g, b): Rgb) -> f32 {
            0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b)
        }
        let bleeding = Theme::from_base((0, 255, 65), false);
        let plain = Theme {
            head_falloff: 0,
            ..bleeding
        };
        let mut r = Rain::new(
            1,
            30,
            Config {
                density: 1.0,
                tail_min: 12.0,
                ..cfg(7)
            },
        );
        let (mut on_screen, mut fallen_off) = (0, 0);
        for _ in 0..1800 {
            r.step(1.0 / 60.0);
            let Some(head) = r.cols[0].drops.first().map(|d| d.row.floor() as i32) else {
                continue;
            };
            let at = |rows: i32, theme: &Theme| {
                let y = u16::try_from(head - rows).ok()?;
                Some(luma(r.color_of(0, y, theme)?.1))
            };
            for rows in [1, 2] {
                let (Some(with), Some(without)) = (at(rows, &bleeding), at(rows, &plain)) else {
                    continue;
                };
                assert!(with > without, "{rows} behind the head was not lightened");
                if let Some(nearer) = at(rows - 1, &bleeding) {
                    assert!(nearer > with, "{rows} behind outshone the cell below it");
                }
                if head < 30 {
                    on_screen += 1;
                } else {
                    // The head has left the bottom of the screen; the white
                    // still has to follow it out rather than blink off.
                    fallen_off += 1;
                }
            }
            assert_eq!(at(3, &bleeding), at(3, &plain), "it reached too far back");
            assert_eq!(at(0, &bleeding), at(0, &plain), "the head itself changed");
        }
        assert!(on_screen > 0 && fallen_off > 0, "{on_screen} {fallen_off}");
    }

    #[test]
    fn terminal_colors_are_stable_per_column_and_vary_across_columns() {
        let mut r = Rain::new(
            40,
            20,
            Config {
                density: 1.0,
                ..cfg(7)
            },
        );
        let mut theme = Theme::from_base((0, 255, 65), false);
        theme.terminal_palette = Some(crate::theme::DEFAULT_TERMINAL_PALETTE);
        for _ in 0..300 {
            r.step(1.0 / 60.0);
        }

        let colors: std::collections::BTreeSet<String> = (0..r.width())
            .filter_map(|x| {
                (0..r.height()).find_map(|y| {
                    r.color_of(x, y, &theme)
                        .map(|(_, color)| format!("{color:?}"))
                })
            })
            .collect();
        assert!(colors.len() >= 4, "columns only used {colors:?}");

        let before: Vec<_> = (0..r.width())
            .map(|x| (0..r.height()).find_map(|y| r.color_of(x, y, &theme).map(|v| v.1)))
            .collect();
        r.hue_turn = 0.5;
        let after: Vec<_> = (0..r.width())
            .map(|x| (0..r.height()).find_map(|y| r.color_of(x, y, &theme).map(|v| v.1)))
            .collect();
        assert_eq!(before, after, "terminal colors rotated over time");
    }

    #[test]
    fn the_reported_speed_is_the_one_step_applies() {
        // The stats overlay prints `Rain::speed`. The moment that stops
        // agreeing with the multiplier inside `step`, the readout becomes a
        // plausible lie — the worst kind, because nothing looks broken. Both
        // now read the same accessor; this pins that they keep doing so.
        let mut r = Rain::new(
            40,
            20,
            Config {
                speed: 0.5,
                ..cfg(7)
            },
        );
        r.speed_mul = 0.5;
        assert!((r.speed() - 0.25).abs() < 1e-6, "speed() was {}", r.speed());

        // Driven, not merely read: at zero effective speed the grid must not
        // move, while the rainbow keeps turning because it runs on real time.
        r.speed_mul = 0.0;
        let before = snapshot(&r);
        r.step(1.0);
        assert_eq!(snapshot(&r), before, "zero speed must freeze the rain");
        assert!(
            (r.hue_turn - RAINBOW_RATE).abs() < 1e-6,
            "the rainbow turned {}",
            r.hue_turn
        );
    }

    #[test]
    fn the_rainbow_turns_as_fast_after_two_weeks_as_it_did_at_launch() {
        // The bug: the rotation was driven by an `f32` of seconds since launch.
        // From 2^20 seconds, 12 days, adding a 30 fps frame to it rounds to
        // nothing and the rainbow freezes. A screensaver runs that long.
        let theme = Theme::from_base((0, 255, 65), true);
        for uptime in [1.0, 86_400.0, 1_209_600.0] {
            let mut r = Rain::new(40, 20, cfg(7));
            for _ in 0..300 {
                r.step(1.0 / 30.0);
            }
            // Hold the rain still, so the one thing that can change is the hue.
            r.speed_mul = 0.0;
            r.step(uptime);
            let (x, y) = (0..40)
                .flat_map(|x| (0..20).map(move |y| (x, y)))
                .find(|&(x, y)| r.cell(x, y).is_some_and(|c| c.glow > 0.8 && !c.head))
                .expect("something is lit");
            let mut turned = 0.0;
            let mut was = hue(r.color_of(x, y, &theme).expect("still lit").1);
            for _ in 0..300 {
                r.step(1.0 / 30.0);
                let is = hue(r.color_of(x, y, &theme).expect("still lit").1);
                // The shortest way round, since 8-bit colour can step back a hair.
                turned += (is - was + 0.5).rem_euclid(1.0) - 0.5;
                was = is;
            }
            let want = 10.0 * RAINBOW_RATE;
            assert!(
                (turned - want).abs() < 0.02,
                "ten seconds after {uptime} s the rainbow turned {turned}, not {want}"
            );
        }
    }

    #[test]
    fn speed_only_ever_scales_the_clock() {
        // Half speed for twice as long lands exactly where full speed for half
        // the time does. That equivalence is what lets `--speed 0.4` be sold as
        // "the same rain, slower" rather than a different animation.
        //
        // Through 0.4.0 this could only take one step per run, because the
        // number of steps decided the number of draws from the RNG and so which
        // animation you got.
        let mut slow = Rain::new(
            40,
            20,
            Config {
                speed: 0.5,
                ..cfg(11)
            },
        );
        let mut fast = Rain::new(40, 20, cfg(11));
        for _ in 0..600 {
            slow.step(1.0 / 30.0);
        }
        for _ in 0..300 {
            fast.step(1.0 / 30.0);
        }
        assert_eq!(snapshot(&slow), snapshot(&fast));
    }

    #[test]
    fn a_seed_replays_identically_however_the_time_is_split() {
        // The bug: `step` integrated whatever dt it was given, and the RNG was
        // drawn from per step, so the animation depended on how time had been
        // divided. The binary passes wall-clock dt, which never divides the same
        // way twice, so `--seed` replayed nothing. 20 microseconds of jitter on
        // a 30 fps step was enough to flip 910 of these 1,920 cells after ten
        // seconds.
        let frames = |dt: f32, n: usize| vec![dt; n];
        let mut wild = Vec::new();
        let mut left = 10.0f32;
        let mut state = 0x5eedu32;
        while left > 0.1 {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let dt = 0.001 + (state >> 16) as f32 / 65536.0 * 0.09;
            wild.push(dt);
            left -= dt;
        }
        wild.push(left);

        let after = |split: &[f32]| {
            let mut r = Rain::new(80, 24, cfg(1337));
            for &dt in split {
                r.step(dt);
            }
            snapshot(&r)
        };
        let want = after(&frames(1.0 / 30.0, 300));
        assert!(want.iter().filter(|c| c.glow > 0.0).count() > 200);
        let jittered: Vec<f32> = (0..300)
            .map(|i| 1.0 / 30.0 + if i % 2 == 0 { 2e-5 } else { -2e-5 })
            .collect();
        for (split, what) in [
            (jittered, "30 fps with 20 us of jitter"),
            (wild, "steps of 1 to 91 ms"),
            (frames(1.0 / 60.0, 600), "60 fps"),
            (frames(1.0 / 24.0, 240), "24 fps"),
            (frames(1.0 / 240.0, 2400), "240 fps"),
            (frames(10.0, 1), "one step"),
        ] {
            assert_eq!(after(&split), want, "{what} gave a different animation");
        }
    }

    #[test]
    fn a_step_cut_short_makes_the_rain_late_but_never_different() {
        // The binary cuts a step short when `--speed` asks for more rain than
        // fits in a frame. That may cost time; it must not cost the seed.
        let mut hurried = Rain::new(40, 20, cfg(5));
        for _ in 0..100 {
            let mut left = 48;
            hurried.step_while(1.0, || {
                left -= 1;
                left > 0
            });
        }
        let mut steady = Rain::new(40, 20, cfg(5));
        steady.step((4800.0 / TICK_RATE) as f32);
        assert_eq!(snapshot(&hurried), snapshot(&steady));
    }

    #[test]
    fn glyph_churn_keeps_its_rate_on_a_small_pane() {
        // One tick's budget on a pane this size is a fiftieth of a glyph.
        // Truncating it, which was harmless when a step was a whole frame,
        // rounds every tick to zero and the glyphs freeze.
        let (w, h) = (10u16, 6u16);
        let mut r = Rain::new(
            w,
            h,
            Config {
                density: 1.0,
                tail_min: 20.0,
                ..cfg(19)
            },
        );
        let rate = r.cfg.mutate * TICK;
        let (mut changed, mut expected) = (0u32, 0.0f32);
        let mut before = snapshot(&r);
        for _ in 0..(120.0 * TICK_RATE) as u32 {
            r.step(TICK);
            let after = snapshot(&r);
            for (a, b) in before.iter().zip(&after) {
                // The same writing of the same cell, so only churn can have
                // touched the glyph.
                if a.life > 0 && b.life > 0 && a.born == b.born && !b.head {
                    expected += rate;
                    changed += u32::from(a.ch != b.ch);
                }
            }
            before = after;
        }
        let got = changed as f32 / expected;
        assert!(
            (0.85..1.15).contains(&got),
            "{changed} glyphs churned, expected about {expected:.0}"
        );
    }

    #[test]
    fn the_rain_does_not_notice_the_tick_counter_wrapping() {
        // 52 days in, at normal speed. A screensaver gets there.
        let mut fresh = Rain::new(40, 20, cfg(3));
        let mut old = Rain::new(40, 20, cfg(3));
        old.now = u32::MAX - 2000;
        let look = |r: &Rain| -> Vec<(char, f32, bool)> {
            snapshot(r).iter().map(|c| (c.ch, c.glow, c.head)).collect()
        };
        for _ in 0..300 {
            fresh.step(1.0 / 30.0);
            old.step(1.0 / 30.0);
            assert_eq!(look(&old), look(&fresh));
        }
        assert!(old.now < u32::MAX / 2, "the counter never wrapped");
    }

    #[test]
    fn no_span_or_speed_can_make_a_step_endless() {
        for (dt, speed) in [
            (f32::MAX, 1.0),
            (1.0, f32::MAX),
            (f32::MAX, f32::MAX),
            (1.0, f32::INFINITY),
        ] {
            let mut r = Rain::new(10, 10, cfg(4));
            r.speed_mul = speed;
            r.step(dt);
            assert!(
                f64::from(r.now) <= MAX_CATCH_UP * TICK_RATE + 1.0,
                "{dt} s at speed {speed} ran {} ticks",
                r.now
            );
        }
    }

    #[test]
    fn rain_actually_lights_cells() {
        let lit = run(40, 20, cfg(1), 120)
            .iter()
            .filter(|c| c.glow > 0.0)
            .count();
        assert!(lit > 0, "nothing was drawn");
    }

    #[test]
    fn glyph_selection_is_uniform() {
        // Guards the sampler: a biased pick makes the rain look repetitive.
        let mut rng = ChaCha12Rng::seed_from_u64(99);
        let glyphs = crate::charset::Charset::Katakana.glyphs("");
        let mut counts: HashMap<char, usize> = HashMap::new();
        let n = 56_000;
        for _ in 0..n {
            *counts.entry(pick(&mut rng, &glyphs)).or_default() += 1;
        }
        assert_eq!(counts.len(), glyphs.len(), "some glyphs never appeared");
        let expected = n as f64 / glyphs.len() as f64;
        for (g, c) in &counts {
            let dev = (*c as f64 - expected).abs() / expected;
            assert!(
                dev < 0.20,
                "glyph {g:?} deviates {:.1}% from uniform",
                dev * 100.0
            );
        }
    }

    #[test]
    fn a_dark_cell_never_keeps_a_stale_glyph() {
        // The renderer blanks cells by glow alone, so a dark cell that kept its
        // glyph would leave a permanent smudge on screen.
        let (w, h) = (20u16, 20u16);
        let mut r = Rain::new(
            w,
            h,
            Config {
                density: 1.0,
                ..cfg(3)
            },
        );
        let mut ever_lit = false;
        for _ in 0..600 {
            r.step(1.0 / 60.0);
            for y in 0..h {
                for x in 0..w {
                    let c = r.cell(x, y).expect("in bounds");
                    if c.glow > 0.0 {
                        ever_lit = true;
                    } else {
                        assert_eq!(c.ch, ' ', "dark cell at ({x},{y}) kept {:?}", c.ch);
                        assert!(!c.head, "dark cell at ({x},{y}) is still a head");
                    }
                }
            }
        }
        assert!(ever_lit, "nothing ever rendered");
    }

    #[test]
    fn a_trail_fades_through_many_levels() {
        // This is the whole visual premise: cmatrix has 3 brightness steps, we
        // want a continuum. A trail collapsing to one level would still "work".
        let mut r = Rain::new(
            1,
            60,
            Config {
                density: 1.0,
                mutate: 0.0,
                ..cfg(21)
            },
        );
        let mut best = 0usize;
        for _ in 0..600 {
            r.step(1.0 / 60.0);
            let levels: std::collections::BTreeSet<u32> = (0..60)
                .filter_map(|y| r.cell(0, y))
                .filter(|c| c.glow > 0.0)
                .map(|c| (c.glow * 1000.0) as u32)
                .collect();
            best = best.max(levels.len());
        }
        assert!(
            best >= 5,
            "trail only reached {best} distinct brightness levels"
        );
    }

    /// Longest run of consecutive frames for which `cell` was flagged as a head.
    ///
    /// A head legitimately occupies one cell only until its drop crosses into
    /// the next row. The slowest drop falls 6 rows/s, so at 60 fps that is ten
    /// frames of stepping plus the frame it was written in — eleven. Anything
    /// beyond that is a flag nobody is going to clear.
    fn longest_head_run(w: u16, h: u16, cfg: Config, frames: usize) -> u32 {
        let mut r = Rain::new(w, h, cfg);
        let mut run = vec![0u32; w as usize * h as usize];
        let mut worst = 0u32;
        for _ in 0..frames {
            r.step(1.0 / 60.0);
            for y in 0..h {
                for x in 0..w {
                    let i = y as usize * w as usize + x as usize;
                    if r.cell(x, y).expect("in bounds by construction").head {
                        run[i] += 1;
                        worst = worst.max(run[i]);
                    } else {
                        run[i] = 0;
                    }
                }
            }
        }
        worst
    }

    #[test]
    fn a_head_that_falls_off_screen_stops_being_a_head() {
        // The bug: `advance` hit `continue` on the out-of-bounds row and skipped
        // the un-heading branch, so the last on-screen cell kept `head: true`.
        // `Theme::color` paints a head full white regardless of glow, leaving a
        // white glyph parked on the bottom row until decay finished — with the
        // 40-row tail used here, several hundred frames.
        let h = 20u16;
        let worst = longest_head_run(
            1,
            h,
            Config {
                density: 1.0,
                mutate: 0.0,
                tail_min: 40.0,
                tail_max: 40.5,
                ..cfg(13)
            },
            1800,
        );
        assert!(worst > 0, "no head ever reached the grid");
        assert!(
            worst <= 12,
            "a cell stayed flagged as the head for {worst} frames"
        );
    }

    #[test]
    fn no_head_outlives_the_drop_that_wrote_it() {
        // The other way a flag could be stranded: `advance` retires a drop once
        // its trail is off screen, and a drop retired while `head_idx` still
        // pointed at a live cell would leave that cell white forever. It cannot
        // happen — the head is cleared on the crossing, which is strictly
        // earlier — and this pins the ordering across a busy grid rather than
        // one contrived column.
        let worst = longest_head_run(
            40,
            30,
            Config {
                density: 1.0,
                tail_min: 40.0,
                tail_max: 41.0,
                ..cfg(17)
            },
            1200,
        );
        assert!(worst > 0, "nothing ever rendered");
        assert!(
            worst <= 12,
            "a cell stayed flagged as the head for {worst} frames"
        );
    }

    #[test]
    fn zero_density_never_spawns() {
        let lit = run(
            30,
            15,
            Config {
                density: 0.0,
                ..cfg(5)
            },
            300,
        )
        .iter()
        .filter(|c| c.glow > 0.0)
        .count();
        assert_eq!(lit, 0);
    }

    #[test]
    fn degenerate_sizes_do_not_panic() {
        for (w, h) in [(0, 0), (1, 1), (0, 20), (20, 0)] {
            let mut r = Rain::new(w, h, cfg(2));
            for _ in 0..30 {
                r.step(1.0 / 60.0);
            }
            assert!(r.cell(w, h).is_none());
        }
    }

    #[test]
    fn out_of_bounds_reads_are_none_not_panics() {
        let r = Rain::new(4, 4, cfg(2));
        assert!(r.cell(4, 0).is_none());
        assert!(r.cell(0, 4).is_none());
        assert!(r.cell(u16::MAX, u16::MAX).is_none());
    }

    #[test]
    fn hostile_dt_values_are_ignored() {
        let mut r = Rain::new(20, 10, cfg(4));
        for dt in [f32::NAN, f32::INFINITY, -1.0, 0.0, -f32::INFINITY] {
            r.step(dt);
        }
        assert_eq!(r.hue_turn, 0.0, "a bogus dt advanced the clock");
        r.step(1.0);
        assert!(r.hue_turn > 0.0);
    }

    #[test]
    fn a_long_stall_does_not_panic() {
        let mut r = Rain::new(60, 30, cfg(6));
        r.step(600.0); // e.g. the machine slept
        assert_eq!(r.width(), 60);
    }

    #[test]
    fn resize_clears_and_reshapes() {
        let mut r = Rain::new(40, 20, cfg(9));
        for _ in 0..120 {
            r.step(1.0 / 60.0);
        }
        r.resize(15, 7);
        assert_eq!((r.width(), r.height()), (15, 7));
        for y in 0..7 {
            for x in 0..15 {
                assert_eq!(r.cell(x, y).expect("in bounds").glow, 0.0);
            }
        }
        // And it keeps running afterwards.
        for _ in 0..120 {
            r.step(1.0 / 60.0);
        }
        assert!((0..7).any(|y| (0..15).any(|x| r.cell(x, y).is_some_and(|c| c.glow > 0.0))));
    }

    #[test]
    fn empty_glyph_set_falls_back_to_blank_not_panic() {
        let mut r = Rain::new(
            10,
            10,
            Config {
                glyphs: vec![],
                density: 1.0,
                ..cfg(11)
            },
        );
        for _ in 0..120 {
            r.step(1.0 / 60.0);
        }
        assert!((0..10).all(|y| (0..10).all(|x| r.cell(x, y).expect("in bounds").ch == ' ')));
    }

    /// Longest unbroken run of lit cells in a one-column grid. A column can hold
    /// several drops at once, so total-lit would conflate them; the contiguous
    /// run is the thing a viewer actually perceives as "the tail".
    fn longest_trail(tail_min: f32, tail_max: f32, seed: u64) -> usize {
        let h = 80u16;
        let mut r = Rain::new(
            1,
            h,
            Config {
                density: 1.0,
                mutate: 0.0,
                tail_min,
                tail_max,
                ..cfg(seed)
            },
        );
        let mut best = 0usize;
        for _ in 0..900 {
            r.step(1.0 / 60.0);
            let mut run = 0usize;
            for y in 0..h {
                if r.cell(0, y).is_some_and(|c| c.glow > 0.0) {
                    run += 1;
                    best = best.max(run);
                } else {
                    run = 0;
                }
            }
        }
        best
    }

    #[test]
    fn tail_config_controls_trail_length() {
        let short = longest_trail(3.0, 3.5, 12);
        let long = longest_trail(30.0, 32.0, 12);
        assert!(
            short > 0 && long > 0,
            "nothing rendered (short={short}, long={long})"
        );
        assert!(
            long > short * 2,
            "--tail had little effect: short={short} rows, long={long} rows"
        );
    }
}
