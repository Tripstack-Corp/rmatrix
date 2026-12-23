# rmatrix

Digital rain for modern terminals. Written in Rust, no ncurses.

[![crates.io](https://img.shields.io/crates/v/rmatrix-reloaded.svg)](https://crates.io/crates/rmatrix-reloaded)
[![CI](https://github.com/Tripstack-Corp/rmatrix/actions/workflows/ci.yml/badge.svg)](https://github.com/Tripstack-Corp/rmatrix/actions/workflows/ci.yml)
[![license](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

![rmatrix in Ghostty, with the glow shader](https://raw.githubusercontent.com/Tripstack-Corp/rmatrix/main/docs/glow.webp)

<sub>Default settings, in Ghostty with the optional [glow shader](#glow-in-ghostty).
Other terminals show [the same rain without the halo](#usage). ([MP4](docs/glow.mp4))</sub>

```sh
rmatrix
```

## Why another one

[cmatrix](https://github.com/abishekvashok/cmatrix) is great and this owes it the
idea. But it was written against a 1999 terminal: it has three brightness levels
(white head / bold / normal), so its trails step rather than fade, and its
"original Matrix font" modes (`-l`, `-x`) depend on Linux console fonts or an X11
bitmap font and simply cannot work on macOS.

rmatrix targets what terminals can actually do now:

| | cmatrix | rmatrix |
|---|---|---|
| Trail shading | 3 brightness steps | a 24-bit ramp, 8–24 steps sized to your window (`--levels 0` for a fully continuous fade) |
| Glyphs | ASCII, or katakana via `-c` | halfwidth katakana by default, 8 built-in sets, `--custom` |
| Motion | fixed tick | rows/second, integrated against real time — same speed at any frame rate |
| Redraw | full screen | damage-tracked; an unchanged frame emits zero bytes |
| Under load | blocks the animation | writes are off the simulation thread; a slow terminal costs frames, never pacing |
| Terminal layer | ncurses | crossterm — no system library to install |
| Colour | 8 ANSI colours | any `#RRGGBB`, rainbow, or your terminal's own palette, with automatic truecolor/256/16 fallback |
| Reproducibility | — | `--seed` replays an identical animation, at any frame rate or speed |

## Install

macOS and Linux. Windows is not supported: the library compiles there but the
program does not, because `--color terminal` talks to `/dev/tty` directly.

### Homebrew

```sh
brew install Tripstack-Corp/tap/rmatrix
```

Prebuilt binaries for macOS and Linux, arm64 and x86_64 — no toolchain, nothing
to compile. Upgrade with `brew update && brew upgrade rmatrix`.

To track `main` instead of the latest release (this one does build from source,
so it needs Rust):

```sh
brew install --HEAD Tripstack-Corp/tap/rmatrix
```

### Prebuilt binary

Grab a tarball from [Releases](https://github.com/Tripstack-Corp/rmatrix/releases)
and put `rmatrix` somewhere on your `PATH`. Each release ships `SHA256SUMS`:

```sh
shasum -a 256 -c SHA256SUMS --ignore-missing
```

### Fedora (COPR)

Packaged by [@shivsdev2](https://github.com/shivsdev2) in their own COPR
repository, independently of this project and not in the official Fedora repos
(see [#18](https://github.com/Tripstack-Corp/rmatrix/issues/18)):

```sh
sudo dnf copr enable shivanksharma12/rmatrix
sudo dnf install rmatrix-reloaded
```

### With cargo

```sh
cargo install rmatrix-reloaded
```

> The crate is `rmatrix-reloaded` because `rmatrix` on crates.io is an unrelated
> project — so `cargo install rmatrix` gets you something else. The installed
> command is still `rmatrix`.

Building from source needs Rust 1.88 or later. For the rolling `main` rather than
the latest release:

```sh
cargo install --git https://github.com/Tripstack-Corp/rmatrix
```

### From a clone

```sh
cargo build --release && cp target/release/rmatrix ~/.local/bin/
```

## Usage

Run `rmatrix`, with no options, and any truecolor terminal shows this:

![rmatrix running in a terminal](https://raw.githubusercontent.com/Tripstack-Corp/rmatrix/main/docs/demo.gif)

<sub>Default settings, in an 80×24 terminal. ([MP4](docs/demo.mp4))</sub>

```
rmatrix [OPTIONS]

  -C, --color <COLOR>      Colour name, #RRGGBB, "rainbow", or
                           "terminal"                          [default: green]
  -c, --charset <SET>      classic | katakana | ascii | alnum | binary | hex |
                           greek | symbols | custom            [default: classic]
      --custom <GLYPHS>    Glyphs to use with `--charset custom`
  -S, --speed <MUL>        Speed multiplier; <1 is slow motion [default: 1]
  -d, --density <0..1>     Fraction of columns raining         [default: 0.55]
  -m, --mutate <RATE>      Glyph churn, screens/sec; 0 disables[default: 0.35]
      --tail-min <ROWS>    Shortest trail                      [default: 6]
      --tail-max <ROWS>    Longest trail                       [default: 26]
      --fps <N>            Frame rate cap                      [default: 30]
      --levels <N|auto>    Brightness steps, or size from the
                           terminal and re-pick on resize     [default: auto]
      --stats              Start with the stats overlay shown
      --head-falloff <N>   Glyphs behind the head the white bleeds
                           back over, 0-2                      [default: 2]
  -b, --bold               Bold glyphs
  -s, --screensaver        Exit on any keypress or mouse activity
      --seed <N>           Replay a specific animation
      --color-depth <D>    auto | truecolor | 256 | 16         [default: auto]
```

Keys while running: `q`/`Esc`/`Ctrl-C` quit, `space` pause, `1`–`9` speed
(`3` is normal, so `1` and `2` are slower than default), `r` rainbow,
`c` cycle charset, `b` bold, `f` stats overlay.

Some combinations worth knowing:

```sh
# The one to start with on a big screen: dense and long-tailed. Brightness
# quantisation sizes itself to the window by default. See Performance.
rmatrix --tail-max 40 -d 0.75

rmatrix -C '#00ff41' --tail-max 40 -d 0.8   # dense, long, film-green
rmatrix -c binary -C cyan                   # ones and zeroes
rmatrix -C terminal                         # your terminal's own colours, one per column
rmatrix -S 0.4                              # slow motion; -S 0.05 is a crawl
rmatrix -s                                  # screensaver, exits on a key or the mouse
rmatrix --seed 1337                         # same rain every time
```

`--color terminal` asks the terminal for its palette (OSC 4) and gives each
column one of its six chromatic colours. A terminal that does not answer gets VS
Code's defaults instead, so the colours may not match your theme; the fade works
either way.

Quality sizes itself to your terminal by default, including across resizes —
see [recommended settings](#recommended-settings). Density and tail length are
left to you, since they are taste rather than cost.

## Performance

Press `f` for a live readout: frame rate, the speed multiplier currently in
effect, bytes per frame, output rate, and the percentage of cells repainted. It
appears in two places — a bar across the top row, **and the window title**.

The title is not redundant. If you pair `-c ascii` with a font that remaps ASCII
to glyphs (see [Fonts](#fonts)), anything drawn into the terminal grid is remapped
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

### Recommended settings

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

### Big windows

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

It is on because the terminal hardly notices. Few extra cells are repainted (7.7%
of the screen against 6.9% at 204×175), and Ghostty's CPU use came out the same
with and without it. Over a slow link, where the bytes themselves count, use 0.

One measurement trap worth knowing if you benchmark this yourself: the slowest
drops fall at 6 rows/sec, so a 175-row window needs ~29 *seconds* of simulated
time before the screen is full. Warming up for two seconds measures a half-empty
screen and flatters every number by about 2×.

### Frame rate is a weak lever

`--fps` looks like it should scale output linearly. It does not, and this README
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

### When the terminal can't keep up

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

### Things that didn't work

Several obvious optimisations made things worse, or did nothing. They are written
up in [ARCHITECTURE.md](ARCHITECTURE.md#things-that-didnt-work) so that nobody has
to try them twice.

Reproduce the output tables above with `cargo run --release --example perf`,
which also breaks output down by escape-sequence type. Single seeds differ from
each other by several percent, so every figure is the mean of eight.

## Fonts

The default `classic` charset emits halfwidth katakana (U+FF66–FF9D). Your
terminal font needs coverage for those, or it will substitute another font —
still fine, just not the film's glyphs. macOS falls back to Hiragino Sans
automatically.

For the actual mirrored glyphs from the movie, install the free
[Matrix Code NFI](https://www.dafont.com/matrix-code-nfi.font) font, set it as
your terminal's font, and run:

```sh
rmatrix -c ascii --tail-max 40 -d 0.75
```

![rmatrix in the Matrix Code NFI font](https://raw.githubusercontent.com/Tripstack-Corp/rmatrix/main/docs/font.gif)

<sub>The same program as the clips above, in Matrix Code NFI. Note the
mirrored letterforms — that is the font, not the charset. ([MP4](docs/font.mp4))</sub>

That font is Basic Latin only — it maps ASCII to Matrix glyphs and has no
katakana — which is why `-c ascii` is the right pairing. `rmatrix`'s ASCII set is
`0x21..=0x7A`, entirely within the font's coverage, so no glyph falls back.

## Glow, in Ghostty

A terminal cell is one colour, so a glow around the heads cannot be drawn with
text. [Ghostty](https://ghostty.org) can add one on the GPU, from the finished
frame, for no extra output at all. The shader is
[`contrib/ghostty/bloom.glsl`](contrib/ghostty/bloom.glsl), which is also in the
release tarballs.

The clip at the top of this page is what it looks like. Run it in a window of its
own. On macOS:

```sh
open -na Ghostty.app --args \
  --custom-shader="$PWD/contrib/ghostty/bloom.glsl" \
  --custom-shader-animation=false \
  --window-save-state=never \
  -e "$(command -v rmatrix)"
```

On Linux, `ghostty` takes the same options directly (not tried there; the macOS
form is tested with Ghostty 1.4.0). Both paths have to be absolute. The window
closes when rmatrix quits.

**Putting `custom-shader` in your Ghostty config instead applies it to every
Ghostty window**, not just the ones running rmatrix, and bright text in your
editor will glow too. Either way, leave `custom-shader-animation` off: the
default redraws continuously for shaders that move, and this one does not.

The settings are named constants at the top of the file. `RADIUS` is in physical
pixels and is set for a Retina display, so on an ordinary one halve it and
quarter `SAMPLES`. If nothing glows, Ghostty skipped the shader; it says why
only in its log.

## Use it as a tmux screensaver

```tmux
set -g lock-after-time 300
set -g lock-command "rmatrix -s"
```

As a lock command it talks to your terminal directly, so a key, a click, a
scroll or just moving the mouse brings you back. Run `rmatrix -s` inside a
pane instead and tmux only passes the mouse along with `set -g mouse on`;
keys work either way. Input in the first quarter-second is ignored, so a
hand still on the trackpad doesn't dismiss it before it starts.

## Bind it to a hotkey (iTerm2)

iTerm2 reads *dynamic profiles* from a folder and picks up changes live — no
restart, and nothing in your existing preferences is touched. Drop this in
`~/Library/Application Support/iTerm2/DynamicProfiles/matrix.json`:

```json
{
  "Profiles": [
    {
      "Name": "Matrix",
      "Guid": "pick-any-stable-unique-string",

      "Custom Command": "Yes",
      "Command": "/absolute/path/to/rmatrix --tail-max 40 -d 0.75",

      "Has Hotkey": true,
      "HotKey Key Code": 46,
      "HotKey Modifier Flags": 1835008,
      "HotKey Window Reopens On Activation": true,
      "HotKey Window AutoHides": true,

      "Background Color": {
        "Color Space": "sRGB",
        "Red Component": 0.0, "Green Component": 0.0, "Blue Component": 0.0
      },
      "Minimum Contrast": 0,
      "Scrollback Lines": 0,
      "Silence Bell": true,
      "Close Sessions On End": true
    }
  ]
}
```

That binds **⌃⌥⌘M** to a drop-down window running rmatrix; press it again to
hide. `q` quits, which closes the session.

To choose a different key: `HotKey Key Code` is the macOS virtual key code
(`M` is 46, `Space` is 49, `J` is 38), and `HotKey Modifier Flags` is the sum of
shift `131072`, control `262144`, option `524288`, command `1048576` — so
⌃⌥⌘ is `1835008`. The key names above are the ones iTerm2 actually reads; note
it is `Has Hotkey`, not "Has Hotkey Window".

### The other kind of shortcut

iTerm2 has a second, unrelated binding — the per-profile `Shortcut`, which is
what fills the *Shortcut* column in the Profiles window:

```json
"Shortcut": "R"
```

That gives **⌃⌘R** to open the profile in a new tab, and **⌃⌥⌘R** to open it in
a new window. Two things worth knowing:

- The base modifier is control-command, *not* option-command.
- A single `Shortcut` claims **both** chords, because option is what switches it
  from tab to window. So `"Shortcut": "M"` alongside a ⌃⌥⌘M hotkey window is a
  silent conflict — pick letters that don't overlap.

The difference in practice: `Has Hotkey` is global and toggles, and works when
iTerm2 isn't focused; `Shortcut` only fires when iTerm2 is frontmost and always
opens something new.

Pair it with the movie font by using an absolute path to the binary, setting
`"Normal Font": "MatrixCodeNFI 14"`, and adding `-c ascii` to the command (see
[Fonts](#fonts) for why).

Delete the JSON file to remove the profile and its hotkey.

## Development

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

All three must pass; CI runs them on Linux and macOS. The simulation is seeded by
the caller rather than from a thread-local RNG and runs in fixed ticks rather
than on the caller's clock, so tests pin every input and assert on exact frames —
see `a_seed_replays_identically_however_the_time_is_split`.

A second suite runs the real binary in a real terminal emulator, for what a model
terminal cannot show: the state the terminal is left in after exit, mouse
reporting, and the terminal's own palette under `--color terminal`. It needs
tui-test, so it is opt-in:

```sh
brew tap microsoft/tui-test && brew install tui-test
cargo test --test tui -- --ignored
```

How it is put together, and why, is in [ARCHITECTURE.md](ARCHITECTURE.md).

What changed in each release is in [CHANGELOG.md](CHANGELOG.md).

## License

MIT — see [LICENSE](LICENSE).

Not affiliated with "The Matrix" or Warner Bros. Just fans.
