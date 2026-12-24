# Architecture

How rmatrix gets from a clock to a screen, and why it is built this way. The
file-by-file layout and the house rules are in [CLAUDE.md](CLAUDE.md), and the
performance figures are in [docs/performance.md](docs/performance.md). Constants and
their reasons are documented where they are defined.

Two facts shape most of it:

- **The terminal is the expensive process, not rmatrix.** The design goes to
  some length to change as little of the screen as possible.
- **Writing to a terminal can block.** Nothing that keeps time may wait for it.

## One frame

```
 main loop                                               writer thread
 ─────────                                               ─────────────
 input until the tick is due
        │
 Rain::step_while(dt)       cells: glyph, glow, head
        │
 writer idle? ── no ──▶ skip the draw, go round again
        │ yes
 Renderer::draw             diff against the last frame drawn
   Theme: glow ▶ colour     only cells that changed
        │
 one Vec<u8> ──────────────────────────────────────────▶ write to stdout
        ▲                                                      │
        └────────────── the same buffer, emptied ──────────────┘
```

Everything except the loop is in the library and needs no terminal. The
simulation takes time as an argument, the renderer writes to any `Write`, and
the writer owns any `Write` it is given. That is what lets the tests drive all
of it.

## The simulation

`rain.rs` knows nothing about colour or terminals. A drop falls down its column
and writes a glyph into each cell it passes. The trail behind it is not an
object: every cell remembers when it was written and how fast it fades, so
trails that overlap blend instead of overwriting each other.

**Time moves in fixed ticks** of 1/960 s of rain. `step` takes whatever time has
passed, runs the ticks that are due and carries the remainder. Which random
numbers are drawn, and in what order, depends only on the ticks, so `--seed`
gives the same rain at any frame rate. Changing how often anything draws from
the generator changes the animation for every seed.

**Glow is computed from a cell's age**, once per step, not decayed a little on
each tick. Ticks therefore only visit the columns, which is what makes 960 of
them a second affordable.

## Colour

`theme.rs` turns a glow into a colour. Glow is first rounded to one of
`--levels` steps, and that is the biggest saving in the program: a fading cell is
repainted only when it crosses a step. By default the number of steps comes
from the size of the window. `Depth` then maps the colour to what the terminal
can show.

## The renderer

`render.rs` is the only module that produces bytes for the rain. It keeps what
it last drew in each cell and emits only the differences, taking the cheapest
cursor move and changing the pen only when the new colour is visibly different.

Its record of the screen has to be true, and three rules keep it so:

- **A frame that was drawn is delivered.** Throwing one away leaves cells wrong
  until something happens to repaint them.
- **Error does not build up.** A colour may be slightly off, by an amount nobody
  can see. That is measured from the colour a cell was really painted in, so
  small errors cannot add up to a large one.
- **Anything else that writes to the screen says so.** The stats overlay calls
  `forget_cursor_and_color`, and `resize` forgets the whole screen, which is
  also how to force a full repaint.

## The writer

`writer.rs` gives stdout to a thread of its own, with exactly one frame buffer
passing back and forth. If the terminal is behind, the buffer has not come back,
so the loop keeps simulating and does not draw. The next frame is compared with
the last one *drawn*, so it covers everything that changed in between. The rain
stays on time and no change is lost.

## Taking and returning the terminal

`term.rs` enters raw mode and the alternate screen, and `restore_sequence` is
the one list of what has to be undone. On a normal exit the writer thread sends
it after the last frame, so the two cannot be interleaved. Errors and the panic
hook go through `restore`, which first stops the writer from sending more. Nothing
is sent if `setup` never got to the screen, because undoing what was not done
moves the cursor.

Ctrl-C is read as a key, because raw mode turns off the signal. When SIGHUP,
SIGINT or SIGTERM is sent from outside, as `kill` does, a thread in `signals.rs`
restores the terminal and then lets the signal end the process. It does not ask
the event loop to stop, because once the terminal has gone the loop may never
answer; `signals.rs` has the measurement. A terminal that has stopped reading
gets a second to take the restore sequence. SIGKILL cannot be caught, so
`kill -9` still leaves the terminal as it was.

`palette.rs` asks the terminal for its colours, once, before the loop starts
reading input. A reply that arrived later would be taken for typing.

## Tests

| Where | What it can show |
|---|---|
| `#[cfg(test)]` in each module | the rules of that module |
| `tests/coalescing.rs`, `tests/damage.rs` | that the bytes, replayed through a model terminal, give the screen the simulation describes |
| `tests/tui.rs` (opt-in) | what only a real terminal can: its state after exit, mouse reporting, its palette |
| `examples/perf.rs` | how much is sent: the output tables in `docs/performance.md` |

## Things that didn't work

Kept here because they look obviously correct and aren't. Read this before
optimising anything.

- **Column-major scanning.** A column is one drop's fade, so its colours are
  coherent and the pen should be reusable. It measured ~11% *worse*: at ~7%
  damage, lit cells are sparse in both axes, so neighbouring cells are rarely
  both damaged, and scanning by column trades cheap same-row `MoveRight` hops
  (4.7 bytes) for absolute moves (8.2 bytes).
- **Discarding whole frames under back-pressure.** The obvious way to bound a
  write queue, and it corrupts the screen: the damage tracker records every cell
  it emitted, so a discarded frame leaves those cells permanently stale. Busy
  rain usually scrubs the smear away within a second, which is what makes the bug
  so easy to ship — but pause it and the smear is there for good. Skipping the
  *draw* instead is free and exact. See `tests/coalescing.rs`.
- **Raising the `dt` clamp on its own.** With writes still on the simulation
  thread, a bigger clamp means bigger steps, which means bigger frames, which
  means longer blocking writes: tick p95 got ~3.7× worse (39 ms → 145 ms).
- **Polling the writer faster than the frame clock** (120 Hz instead of 30) to
  keep the pipe fed after a write completes. Worth ~10% more displayed frames
  against a steadily throttled reader, but ~10% *fewer* against a hitching one,
  and it makes the sim step at 120 Hz for no visible benefit. A wash; dropped.
- **Dropping glyph churn** (`-m 0`) saves only ~2%. Churn rewrites glyphs but
  those cells are usually already being repainted for their colour.
- **Shorter colour codes.** Colour changes are 64% of the output at 204×175, and
  about 16 bytes each. Loading the ramp into the terminal's palette (OSC 4) and
  selecting colours by index makes them 5 bytes, and a frame 44% smaller. The
  terminal's CPU did not move (all measured with `--head-falloff 0`):

  | CPU seconds over a 20 s run, two runs | spelled out | 16 slots |
  |---|---|---|
  | Ghostty 1.4.0, 213×171 | 4.80, 5.05 | 4.90, 4.84 |
  | iTerm2 3.7.10, 80×25 | 6.09, 6.16 | 6.15, 6.27 |

  That is about 24% of a core for Ghostty, and docs/performance.md measures the same
  at 204×175 over 60 s. (Both count the process's user and system time.)

  The same cells are repainted either way, and that appears to be what costs.
  Against that, it changes the user's palette, which `kill -9` leaves changed,
  and it needs signal handling to put it back in the other cases. Under tmux it
  saves nothing: tmux 3.8a keeps a palette per pane and sends truecolor on. A slow
  link such as ssh, where bytes matter for themselves, was not measured.

Reusing the pen for imperceptible colour deltas *did* pay, but modestly — 5%.
