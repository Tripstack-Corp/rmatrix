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

```sh
brew install Tripstack-Corp/tap/rmatrix   # prebuilt, macOS and Linux
cargo install rmatrix-reloaded            # from source, Rust 1.88 or later
```

The crate is `rmatrix-reloaded` because `rmatrix` on crates.io is an unrelated
project. The command is `rmatrix` either way.

- **Prebuilt binaries**, arm64 and x86_64, are on the
  [Releases](https://github.com/Tripstack-Corp/rmatrix/releases) page, with
  `SHA256SUMS` to check them against.
- **Fedora:** `sudo dnf copr enable shivanksharma12/rmatrix`, then
  `sudo dnf install rmatrix-reloaded`. Packaged independently by
  [@shivsdev2](https://github.com/shivsdev2), and not in the official repos.
- **The latest `main`:** add `--HEAD` to the brew command, or
  `cargo install --git https://github.com/Tripstack-Corp/rmatrix`.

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
# quantisation sizes itself to the window by default.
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

## Performance

Mostly there is nothing to set. In a full-screen terminal animation the terminal
does the expensive part, so rmatrix repaints only the cells that changed, and
picks the number of brightness steps from the size of your window.

| Window | Output |
|---|---|
| 80×24 | 0.14 MB/s |
| 200×50 | 0.62 MB/s |
| 204×175, a full-screen vertical monitor | 1.72 MB/s |

If your terminal still struggles, lower `--levels` first, then `--density` and
`--tail-max`. `--fps` helps less than you would think: half the frames saves 22%.
Press `f` to see what it is costing you.

The measurements, and what each setting costs: [docs/performance.md](docs/performance.md).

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

`-c ascii` because that font draws its Matrix glyphs in place of ASCII, and has no
katakana.

## Glow, in Ghostty

[Ghostty](https://ghostty.org) can add a real glow on the GPU, with the shader in
[`contrib/ghostty/bloom.glsl`](contrib/ghostty/bloom.glsl), which is also in the
release tarballs. It costs no extra output. On macOS, from a clone or an unpacked
release:

```sh
open -na Ghostty.app --args \
  --custom-shader="$PWD/contrib/ghostty/bloom.glsl" \
  --custom-shader-animation=false \
  --background=000000 \
  --window-save-state=never \
  -e "$(command -v rmatrix)"
```

That opens a window of its own. Linux, tuning, and what to do if nothing glows:
[docs/glow.md](docs/glow.md).

## Screensaver and hotkey

As a tmux screensaver, where a key, a click or moving the mouse brings you back:

```tmux
set -g lock-after-time 300
set -g lock-command "rmatrix -s"
```

Inside an ordinary tmux pane, `rmatrix -s` only sees the mouse with
`set -g mouse on`.

In iTerm2 it can drop down over whatever you are doing at the press of a key:
[docs/iterm2.md](docs/iterm2.md).

## Development

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

All three must pass. There is a second, opt-in suite that runs the real binary in a
real terminal; [CLAUDE.md](CLAUDE.md) has that and the house rules.

- [ARCHITECTURE.md](ARCHITECTURE.md): how it is put together, and what was tried
  and did not work.
- [CHANGELOG.md](CHANGELOG.md): what changed in each release.

## License

MIT — see [LICENSE](LICENSE).

Not affiliated with "The Matrix" or Warner Bros. Just fans.
