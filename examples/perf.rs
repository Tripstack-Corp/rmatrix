//! Performance harness: `cargo run --release --example perf`
//!
//! Separates our two costs — simulating the rain, and the bytes we hand the
//! terminal. The second is the one that matters: a terminal emulator has to
//! parse and re-render every escape sequence we emit, so output volume shows up
//! as *its* CPU, not ours.

use rmatrix::{
    Config, DEFAULT_COLOR_TOLERANCE, DEFAULT_HEAD_FALLOFF, DEFAULT_TERMINAL_PALETTE, Depth,
    MAX_HEAD_FALLOFF, Rain, Renderer, Theme, auto_levels,
};
use std::time::{Duration, Instant};

/// The shipped default frame rate. Every scene steps at its own rate and
/// reports totals at that rate.
///
/// These MUST agree. An earlier version stepped at 1/60 s while labelling its
/// totals "at 30 fps", which undercounts by roughly 2x: a 30 fps frame carries
/// twice the motion of a 60 fps one, so it damages about twice as many cells.
const FPS: u16 = 30;
const FRAMES: usize = 600;

/// Every figure is the mean over seeds 1 to this.
///
/// One seed is one realisation, and at 204x175 they differ from each other by
/// several percent, which is as much as most of what gets compared here. Eight
/// land within 1% of thirty-two.
const SEEDS: u64 = 8;

/// Defaults everywhere, so a table only has to say what it changes.
#[derive(Clone, Copy, PartialEq)]
enum Colours {
    Green,
    Terminal,
    Rainbow,
}

#[derive(Clone, Copy)]
struct Scene {
    w: u16,
    h: u16,
    fps: u16,
    levels: u16,
    tolerance: u16,
    mutate: f32,
    density: f32,
    tail_max: f32,
    colours: Colours,
    head_falloff: u8,
}

impl Scene {
    fn new(w: u16, h: u16) -> Scene {
        Scene {
            w,
            h,
            fps: FPS,
            levels: 24,
            tolerance: DEFAULT_COLOR_TOLERANCE,
            mutate: 0.35,
            density: 0.55,
            tail_max: 26.0,
            colours: Colours::Green,
            head_falloff: DEFAULT_HEAD_FALLOFF,
        }
    }

    fn cells(&self) -> f64 {
        f64::from(self.w) * f64::from(self.h)
    }
}

/// What a scene costs per frame.
#[derive(Clone, Copy, Default)]
struct Cost {
    bytes: f64,
    damaged: f64,
    sgr_bytes: f64,
    sgr_count: f64,
    move_bytes: f64,
    move_count: f64,
    glyph_bytes: f64,
    sim: Duration,
    draw: Duration,
}

/// Frames needed before the screen is actually full.
///
/// This matters more than it looks: the slowest drops fall at 6 rows/sec, so a
/// 175-row window takes ~29 seconds of simulated time to reach steady state.
/// Warming up for a fixed 2 seconds measures a half-empty screen and flatters
/// every number by roughly 2x.
fn warmup_frames(s: &Scene) -> usize {
    // rows / slowest-speed, in frames, with headroom.
    (f32::from(s.h) / 6.0 * f32::from(s.fps) * 1.3) as usize
}

fn run(s: &Scene, seed: u64) -> Cost {
    let dt = 1.0 / f32::from(s.fps);
    let mut rain = Rain::new(
        s.w,
        s.h,
        Config {
            seed: Some(seed),
            mutate: s.mutate,
            density: s.density,
            tail_max: s.tail_max,
            ..Config::default()
        },
    );
    let mut theme = Theme::from_base((0, 255, 65), s.colours == Colours::Rainbow);
    theme.terminal_palette = (s.colours == Colours::Terminal).then_some(DEFAULT_TERMINAL_PALETTE);
    theme.levels = s.levels;
    theme.head_falloff = s.head_falloff;
    let mut rr = Renderer::new(s.w, s.h);
    rr.set_color_tolerance(s.tolerance);

    // Warm up so we measure steady state, not an empty screen.
    for _ in 0..warmup_frames(s) {
        rain.step(dt);
    }
    let mut sink = Vec::with_capacity(1 << 23);
    let _ = rr.draw(&mut sink, &rain, &theme, Depth::True);

    let mut cost = Cost::default();
    for _ in 0..FRAMES {
        let t = Instant::now();
        rain.step(dt);
        cost.sim += t.elapsed();
        sink.clear();
        let t = Instant::now();
        let stats = rr.draw(&mut sink, &rain, &theme, Depth::True);
        cost.draw += t.elapsed();
        if let Ok(stats) = stats {
            cost.bytes += stats.bytes as f64;
            cost.damaged += stats.cells_damaged as f64;
        }
        tally(&sink, &mut cost);
    }
    cost
}

/// What are those bytes actually made of?
fn tally(frame: &[u8], cost: &mut Cost) {
    let mut i = 0;
    while i < frame.len() {
        if frame[i] != 0x1b {
            cost.glyph_bytes += 1.0;
            i += 1;
            continue;
        }
        let end = frame[i..]
            .iter()
            .position(u8::is_ascii_alphabetic)
            .unwrap_or(1);
        let len = (end + 1) as f64;
        if frame.get(i + end) == Some(&b'm') {
            cost.sgr_bytes += len;
            cost.sgr_count += 1.0;
        } else {
            cost.move_bytes += len;
            cost.move_count += 1.0;
        }
        i += end + 1;
    }
}

fn mean(costs: &[Cost]) -> Cost {
    let frames = (costs.len() * FRAMES) as f64;
    let avg = |f: fn(&Cost) -> f64| costs.iter().map(f).sum::<f64>() / frames;
    let each = |f: fn(&Cost) -> Duration| costs.iter().map(f).sum::<Duration>().div_f64(frames);
    Cost {
        bytes: avg(|c| c.bytes),
        damaged: avg(|c| c.damaged),
        sgr_bytes: avg(|c| c.sgr_bytes),
        sgr_count: avg(|c| c.sgr_count),
        move_bytes: avg(|c| c.move_bytes),
        move_count: avg(|c| c.move_count),
        glyph_bytes: avg(|c| c.glyph_bytes),
        sim: each(|c| c.sim),
        draw: each(|c| c.draw),
    }
}

/// One seed at a time, for the table that prints timings.
fn measure_alone(s: &Scene) -> Cost {
    mean(&(1..=SEEDS).map(|seed| run(s, seed)).collect::<Vec<_>>())
}

/// A thread per seed. The byte counts are exact either way; the timings are not
/// worth reading, because the threads compete.
fn measure(s: &Scene) -> Cost {
    let costs: Vec<Cost> = std::thread::scope(|scope| {
        let seeds: Vec<_> = (1..=SEEDS)
            .map(|seed| scope.spawn(move || run(s, seed)))
            .collect();
        seeds.into_iter().filter_map(|t| t.join().ok()).collect()
    });
    mean(&costs)
}

fn mb_per_s(cost: &Cost, fps: u16) -> f64 {
    cost.bytes * f64::from(fps) / 1e6
}

fn main() {
    println!("every figure is the mean of {SEEDS} seeds, {FRAMES} frames each at steady state\n");
    sizes();
    println!();
    levels_sweep();
    println!();
    breakdown();
    println!();
    auto();
    println!();
    ab();
    println!();
    colour_modes();
    println!();
    head_falloff();
    println!();
    fps_sweep();
}

fn sizes() {
    println!(
        "{:>10} {:>8} {:>9} {:>9} {:>10} {:>9} {:>8}",
        "size", "cells", "sim/f", "draw/f", "bytes/f", "MB/s@30", "dmg%"
    );
    println!("{}", "-".repeat(70));
    for (w, h) in [(80u16, 24u16), (120, 40), (200, 50), (280, 70), (400, 100)] {
        let s = Scene::new(w, h);
        let c = measure_alone(&s);
        println!(
            "{:>10} {:>8} {:>7.0}µs {:>7.0}µs {:>10.0} {:>8.2}M {:>7.1}%",
            format!("{w}x{h}"),
            s.cells(),
            c.sim.as_secs_f64() * 1e6,
            c.draw.as_secs_f64() * 1e6,
            c.bytes,
            mb_per_s(&c, s.fps),
            c.damaged / s.cells() * 100.0,
        );
    }
}

/// `levels = 0` is the unquantised ramp, i.e. the original behaviour.
fn levels_sweep() {
    let base = Scene::new(200, 50);
    println!("brightness levels vs output, at {}x{}:", base.w, base.h);
    println!(
        "{:>8} {:>11} {:>10} {:>9} {:>10}",
        "levels", "bytes/f", "MB/s@30", "dmg%", "vs none"
    );
    let mut unquantised = 0.0f64;
    for levels in [0u16, 64, 32, 24, 16, 8] {
        let s = Scene { levels, ..base };
        let c = measure(&s);
        if levels == 0 {
            unquantised = c.bytes;
        }
        println!(
            "{:>8} {:>11.0} {:>9.2}M {:>8.1}% {:>9.2}x",
            if levels == 0 {
                "none".to_string()
            } else {
                levels.to_string()
            },
            c.bytes,
            mb_per_s(&c, s.fps),
            c.damaged / s.cells() * 100.0,
            unquantised / c.bytes,
        );
    }
}

fn breakdown() {
    let s = Scene::new(200, 50);
    let c = measure(&s);
    println!("byte breakdown per frame at {}x{}:", s.w, s.h);
    for (what, bytes, count) in [
        ("colour SGR ", c.sgr_bytes, Some(c.sgr_count)),
        ("cursor move", c.move_bytes, Some(c.move_count)),
        ("glyphs     ", c.glyph_bytes, None),
    ] {
        print!(
            "  {what}: {bytes:>7.0} bytes ({:>4.1}%)",
            bytes / c.bytes * 100.0
        );
        match count {
            Some(n) => println!("  {n:>5.0} sequences, {:.1} B each", bytes / n.max(1.0)),
            None => println!(),
        }
    }
}

/// The defaults, untouched, at the sizes docs/performance.md recommends settings for.
fn auto() {
    println!("defaults, at the levels auto picks:");
    println!(
        "{:>10} {:>8} {:>11} {:>10}",
        "size", "levels", "bytes/f", "MB/s@30"
    );
    for (w, h) in [(80u16, 24u16), (120, 40), (200, 50), (204, 175)] {
        let levels = auto_levels(usize::from(w) * usize::from(h));
        let s = Scene {
            levels,
            ..Scene::new(w, h)
        };
        let c = measure(&s);
        println!(
            "{:>10} {levels:>8} {:>11.0} {:>9.2}M",
            format!("{w}x{h}"),
            c.bytes,
            mb_per_s(&c, s.fps)
        );
    }
}

/// Isolates two things I guessed at and had to measure: whether reusing the pen
/// for imperceptible colour deltas pays, and what glyph churn costs.
fn ab() {
    let base = Scene::new(204, 175); // a full-screen vertical window
    let dense = Scene {
        density: 0.75,
        tail_max: 40.0,
        ..base
    };
    println!("at {}x{} (full-screen vertical):", base.w, base.h);
    println!("{:>34} {:>11} {:>10}", "variant", "bytes/f", "MB/s@30");
    for (label, s) in [
        ("dense and long, levels 24", dense),
        (
            "  + no pen tolerance",
            Scene {
                tolerance: 0,
                ..dense
            },
        ),
        (
            "  + no glyph churn (-m 0)",
            Scene {
                mutate: 0.0,
                ..dense
            },
        ),
        (
            "same look, levels 12",
            Scene {
                levels: 12,
                ..dense
            },
        ),
        ("same look, levels 8", Scene { levels: 8, ..dense }),
        ("default density/tail", base),
        ("  + levels 12", Scene { levels: 12, ..base }),
        (
            "  + levels 12, -m 0.1",
            Scene {
                levels: 12,
                mutate: 0.1,
                ..base
            },
        ),
    ] {
        let c = measure(&s);
        println!(
            "{label:>34} {:>11.0} {:>9.2}M",
            c.bytes,
            mb_per_s(&c, s.fps)
        );
    }
}

/// What each kind of `--color` costs with every other setting left alone.
fn colour_modes() {
    println!("colour mode vs output, at the levels auto picks:");
    println!(
        "{:>10} {:>10} {:>11} {:>10} {:>9}",
        "size", "colour", "bytes/f", "MB/s@30", "dmg%"
    );
    for (w, h) in [(200u16, 50u16), (204, 175)] {
        for (name, colours) in [
            ("green", Colours::Green),
            ("terminal", Colours::Terminal),
            ("rainbow", Colours::Rainbow),
        ] {
            let s = Scene {
                levels: auto_levels(usize::from(w) * usize::from(h)),
                colours,
                ..Scene::new(w, h)
            };
            let c = measure(&s);
            println!(
                "{:>10} {name:>10} {:>11.0} {:>9.2}M {:>8.1}%",
                format!("{w}x{h}"),
                c.bytes,
                mb_per_s(&c, s.fps),
                c.damaged / s.cells() * 100.0,
            );
        }
    }
}

/// What `--head-falloff` costs. The default is the most expensive setting.
fn head_falloff() {
    println!("head falloff vs output, at the levels auto picks:");
    println!(
        "{:>10} {:>8} {:>11} {:>10} {:>9} {:>9}",
        "size", "falloff", "bytes/f", "MB/s@30", "dmg%", "vs none"
    );
    for (w, h) in [(200u16, 50u16), (204, 175)] {
        let mut none = 0.0f64;
        for head_falloff in 0..=MAX_HEAD_FALLOFF {
            let s = Scene {
                levels: auto_levels(usize::from(w) * usize::from(h)),
                head_falloff,
                ..Scene::new(w, h)
            };
            let c = measure(&s);
            if head_falloff == 0 {
                none = c.bytes;
            }
            println!(
                "{:>10} {head_falloff:>8} {:>11.0} {:>9.2}M {:>8.1}% {:>+8.1}%",
                format!("{w}x{h}"),
                c.bytes,
                mb_per_s(&c, s.fps),
                c.damaged / s.cells() * 100.0,
                (c.bytes / none - 1.0) * 100.0,
            );
        }
    }
}

/// Output vs frame rate, measured honestly.
///
/// The rest of this harness historically stepped the simulation at 1/60 s while
/// labelling its totals "at 30 fps". That undercounts: a 30 fps frame carries
/// twice the motion of a 60 fps one, so it damages more cells. Here each row
/// steps at its own frame period, which is the only way the MB/s column means
/// anything.
fn fps_sweep() {
    let base = Scene {
        density: 0.75,
        tail_max: 40.0,
        levels: 8,
        ..Scene::new(204, 175)
    };
    println!(
        "output vs frame rate at {}x{}, stepping at each rate's own dt:",
        base.w, base.h
    );
    println!(
        "{:>6} {:>11} {:>10} {:>10} {:>12}",
        "fps", "bytes/f", "MB/s", "vs 30fps", "if linear"
    );
    let mut at30 = 0.0f64;
    for fps in [30u16, 60, 24, 15, 10] {
        let s = Scene { fps, ..base };
        let c = measure(&s);
        let mbs = mb_per_s(&c, fps);
        if fps == 30 {
            at30 = mbs;
        }
        println!(
            "{:>6} {:>11.0} {:>9.2}M {:>9.2}x {:>11.2}M",
            fps,
            c.bytes,
            mbs,
            mbs / at30,
            at30 * f64::from(fps) / 30.0
        );
    }
}
