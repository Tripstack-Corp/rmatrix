# Performance

Press `f` for a live readout: frame rate, the speed multiplier currently in
effect, bytes per frame, output rate, and the percentage of cells repainted. It
appears in two places — a bar across the top row, **and the window title**.

The title is not redundant. If you pair `-c ascii` with a font that remaps ASCII
to glyphs (see [Fonts](../README.md#fonts)), anything drawn into the terminal grid is remapped
too, so the on-screen bar comes out as Matrix glyphs. The title is rendered by
the OS in the UI font, so it stays readable whatever the terminal font is doing.

The thing to understand about a full-screen terminal animation is that **you are
not the expensive process — the terminal is.** Measured on an M4 Pro at 200×50,
rmatrix's own simulation costs ~40 µs/frame; the terminal emulator meanwhile has
to parse and re-render every escape sequence, and that showed up as 87% CPU in
iTerm2 against 8% for rmatrix.

So the tuning knobs are all about emitting fewer bytes:

| Setting | Effect |
|---|---|
| `--levels <N\|auto>` | Brightness steps; `auto` sizes them from the window. A cell only repaints when it crosses a step, so this is the biggest lever. `8` is ~2.3× less output than unquantised, and still nearly 3× cmatrix's three levels. |
| `--fps <N>` | A **weak** lever, despite appearances — see below. |
| `-d`, `--tail-max` | Fewer/shorter trails means fewer lit cells. |

Measured at 200×50, each row the mean of eight seeds at 600 frames each:

| `--levels` | bytes/frame | at 30 fps | cells repainted | vs unquantised |
|---|---|---|---|---|
| none | 38,092 | 1.14 MB/s | 22.0% | 1.00× |
| 64 | 30,839 | 0.93 MB/s | 16.1% | 1.24× |
| 32 | 26,262 | 0.79 MB/s | 13.1% | 1.45× |
| **24** (`auto` on a small window) | **23,766** | **0.71 MB/s** | **11.9%** | **1.60×** |
| 16 | 21,297 | 0.64 MB/s | 10.3% | 1.79× |
| 8 | 16,493 | 0.49 MB/s | 8.0% | 2.31× |

## Recommended settings

**`--levels` defaults to `auto`, so mostly there is nothing to set.** It sizes
the brightness steps from your terminal's cell count and re-picks whenever the
window is resized — go full screen and the quality drops to match; shrink back
and it returns.

The curve is `1500 / √cells`, clamped to 6..24. That is fitted, not guessed: it
passes through the two points reached by measurement — 24 steps at a stock 80×24,
and 8 at a full-screen vertical 204×175.

| Window | `auto` picks | Output |
|---|---|---|
| 80×24 | 24 | 0.14 MB/s |
| 120×40 | 22 | 0.33 MB/s |
| 200×50 | 15 | 0.62 MB/s |
| 204×175 | 8 | 1.72 MB/s |

Pass a number to pin it — `--levels 16` — or `--levels 0` to disable
quantisation entirely. Pin it higher if you see the tails step rather than fade;
long tails hide low level counts well, so at `--tail-max 40`, 8 levels puts a
step every five rows.

Density and tail length are not auto-scaled, because they are aesthetic choices
rather than quality/cost trade-offs. On a big screen `--tail-max 40 -d 0.75`
looks good and costs about a fifth more than the defaults.

If it still struggles, reach for density and tail length before `--fps`; see
[frame rate is a weak lever](#frame-rate-is-a-weak-lever).

## Big windows

Cost scales with cell count, and a full-screen vertical monitor is the worst
case — 204×175 is 35,700 cells, eighteen times a stock 80×24. Measured there, over
600 frames at steady state, eight seeds averaged:

| Settings | bytes/frame | at 30 fps |
|---|---|---|
| `-d 0.75 --tail-max 40` (dense, long), `--levels 24` | 107,748 | 3.23 MB/s |
| the same at `--levels 12` | 82,182 | 2.47 MB/s |
| the same at `--levels 8` | 68,856 | 2.07 MB/s |
| default density/tail, `--levels 12` | 65,875 | 1.98 MB/s |

Density and tail length set how many cells are lit at all, but `--levels` is the
stronger lever: at the same level count, dense and long costs a fifth to a third
more than the defaults (68,856 bytes/frame against 57,276 at 8 levels).

The colour mode matters much less. With everything else at its default:

| `--color` | 200×50 | cells repainted | 204×175 | cells repainted |
|---|---|---|---|---|
| `green`, or any single colour | 20,796 | 10.0% | 57,276 | 7.7% |
| `terminal` | 22,019 | 10.0% | 61,032 | 7.7% |
| `rainbow` | 21,556 | 10.0% | 63,180 | 8.1% |

Both of the others pay for neighbouring columns being different colours, so the
pen has to be set more often. Rainbow used to cost three times as much as green,
because its hue drifts a hair every frame and every lit cell was repainted for
it. Now a cell waits until the drift is large enough to see.

`--head-falloff` lets the white of each head bleed back over the next glyph or
two, which is closer to the film. Turning it down saves some output:

| `--head-falloff` | 200×50 | | 204×175 | |
|---|---|---|---|---|
| 0 | 19,166 | | 46,924 | |
| 1 | 19,919 | +3.9% | 51,930 | +10.7% |
| 2 (default) | 20,796 | +8.5% | 57,276 | +22.1% |

It is on because it looks better and costs Ghostty next to nothing. Few extra
cells are repainted (7.7% of the screen against 6.9% at 204×175), and this is what
Ghostty itself spent on 60 seconds of full-screen rain at that size:

| Ghostty 1.4.0, 204×175 | `--head-falloff 0` | `--head-falloff 2` | difference (95% interval) |
|---|---|---|---|
| CPU time, mean | 14.75 s | 14.38 s | −0.36 s (−0.99 to +0.27) |
| CPU time, lowest to highest | 14.10 to 15.85 s | 13.89 to 15.71 s | |
| Instructions, mean | 103.9 billion | 105.7 billion | +1.7% (+0.6 to +2.8) |

There is a little more work to do, but it does not show up as CPU time. A
difference of 0.9 s, or 6%, would have.

**This is Ghostty only. iTerm2 at this size was not tested**, and it is the
terminal that spends the most on parsing. There, or over a slow link where the
bytes themselves count, try 0.

Eight runs each way, interleaved, with the same `--seed`, no shader, and the clock
started 32 s in, once the screen had filled. MacBook Pro, M4 Pro, macOS 26.7.3.
Both figures are for the Ghostty process, from the kernel's own accounting
(`proc_pid_rusage`). The cells were stretched sideways to fit that grid to a
landscape screen.

There are two traps if you benchmark this yourself.

**A tall window takes half a minute to fill.** The slowest drops fall at 6
rows/sec, so a 175-row window needs ~29 *seconds* of simulated time before the
screen is full. Warming up for two seconds measures a half-empty screen and
flatters every number by about 2×.

**Ghostty's CPU time depends on how it was launched.** Opened normally, it takes
24% of a core here and does 93% of that on the efficiency cores. Started by
running its binary from a shell, it takes 14% for the same rain, because about
half runs on the performance cores. The instruction counts agree within 5%, so
instructions are the unit to compare. CPU seconds only compare between runs
launched the same way, as all of those in the table above were.

## Frame rate is a weak lever

`--fps` looks like it should scale output linearly. It does not, and the README
claimed it did until it was measured properly. A longer frame means more cells
changed, so halving the frame rate makes each frame half again to three quarters
bigger, and most of the saving is gone. At 204×175:

| `--fps` | bytes/frame | MB/s | if it were linear |
|---|---|---|---|
| 60 | 39,525 | 2.37 | 4.13 |
| **30** (default) | 68,856 | **2.07** | 2.07 |
| 24 | 80,499 | 1.93 | 1.65 |
| 15 | 106,814 | **1.60** | 1.03 |
| 10 | 130,164 | 1.30 | 0.69 |

Dropping 30 → 15 fps buys **22%**, not 50%, and costs you half your frames. Going
the other way is cheap: 60 fps costs only 15% more than 30. Spend your budget on
`--levels`, `-d` and `--tail-max` instead.

Measuring this also exposed a methodology bug worth repeating here: the harness
used to step the simulation at 1/60 s while labelling its totals "at 30 fps".
Every figure it produced was understated by roughly 1.7×. **If you benchmark a
frame-rate-dependent animation, the step you simulate and the rate you divide by
have to be the same number.**

## When the terminal can't keep up

Emitting fewer bytes is only half the problem. The other half is what happens
when the emulator falls behind anyway — during a window reflow, a font reload, a
Spaces switch, or just because the window is very large.

A terminal that is behind stops draining the pty, the kernel buffer fills, and
`write(2)` blocks. If that write is on the simulation thread, *everything* stops:
the clock, input, the rain. When it unblocks, the next `dt` covers the whole
stall, and rmatrix used to clamp `dt` at 0.1s — so the screen froze for 300 ms
and then advanced 100 ms worth of rain. Freeze, lurch, freeze, lurch. That is
what the jank was.

So the frame path never touches a file descriptor. The renderer draws into a
`Vec<u8>`, which cannot block, and a writer thread owns stdout. While that thread
is busy, the loop keeps simulating and simply **doesn't draw**. Nothing is lost:
the damage tracker diffs against what it last *emitted*, so the next frame
carries the union of everything that changed meanwhile, as one frame.

Two things follow, both measured against a pty drained at a fixed rate with
periodic reader hitches (204×175, 30 fps, 400 ticks):

|  | before | after |
|---|---|---|
| loop tick p50 | 33 ms | 33 ms |
| loop tick p95 | 114 ms | 34 ms |
| loop tick p99 | 291 ms | 34 ms |
| loop tick max | 489 ms | 34 ms |
| tick jitter | 22.5 ms | 0.5 ms |
| animation speed | 0.84× real time | 1.00× |
| bytes per second of animation | 2.04 MB | 1.88 MB |

Coalescing is the reason for that last row: a frame covering 200 ms of rain costs
barely more than one covering 100 ms, because a cell that changed five times is
still repainted once.

The `--fps` cap still bounds how often we draw. The terminal decides how many of
those draws it can actually take.

## Things that didn't work

Several obvious optimisations made things worse, or did nothing. They are written
up in [ARCHITECTURE.md](../ARCHITECTURE.md#things-that-didnt-work) so that nobody has
to try them twice.

Reproduce the output tables above with `cargo run --release --example perf`,
which also breaks output down by escape-sequence type. Single seeds differ from
each other by several percent, so every figure is the mean of eight.
