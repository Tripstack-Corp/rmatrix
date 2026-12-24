# Changelog

What changed for people who run rmatrix or build on the library. The reasoning and
the measurements are in `ARCHITECTURE.md`, `docs/performance.md` and the comments
next to the code they explain. While the version starts with 0, a minor bump may
break the library's API; the notes say when it does.

## 0.5.1 (2026-12-24)

### Fixed

- Stopping rmatrix with `kill` or `pkill` puts the terminal back. It used to
  leave the alternate screen on, the cursor hidden and typing invisible, and
  after `--screensaver` the mouse typed escape codes into the shell. `kill -9`
  still does, because no program can catch it. (#28)
- When rmatrix cannot start, it leaves the screen alone. In Ghostty the cursor
  used to jump to the top left, and the shell carried on over what was there.
- Ending a tmux lock with rmatrix as the `lock-command` could leave line wrap off
  in the terminal tmux runs in, and long lines then printed on top of
  themselves. rmatrix no longer runs with line wrap off.
- `-c greek` keeps its columns in terminals set to draw Greek two columns wide.
  Each letter used to push the rest of its row to the right. A letter can still
  cover the one next to it. The same goes for `--custom` with letters like these.
- The command for the Ghostty glow sets a black background. On a light theme the
  shader washed the rain out almost completely.

### Changed

- The Ghostty glow takes far less power: 2.2 W of GPU at full screen on an M4 Pro,
  where it took 14.6 W. It samples 32 points around each pixel instead of 96, at a
  different angle in each one, which keeps the halo from going speckled.

## 0.5.0 (2026-12-23)

**A seed now gives a different animation than it did in 0.4.0.** From here on it
gives the same one every time: across runs, frame rates and speeds.

### Fixed

- `--seed` replays the same rain in the real program. It never had, because the
  animation depended on the exact timing of every frame and no two runs share
  that. The simulation now moves in fixed steps of 1/960 s.
- `--speed` is exactly the same rain, slower or faster. A speed too high to
  simulate in time tops out instead of dragging the frame rate down.
- The rainbow no longer slows down after a day and stops after twelve.
- `--help` said output scales linearly with `--fps`. It does not, and several
  figures in the README were wrong or out of date.

### Changed

- The white of each head now bleeds back over the two glyphs behind it, which is
  closer to the film. `--head-falloff 0` brings back the single white glyph, and
  1 is in between. With it, output is 3 to 4% higher than 0.4.0 in windows up to
  200x50 and 16% higher at 204x175; with 0 it is 2 to 7% lower.
- `--color rainbow` sends less than half of what it did, and now costs about the
  same as `--color terminal`.

### Added

- `--head-falloff`, for the above.
- An optional bloom shader for Ghostty, in `contrib/ghostty/` and in the release
  tarballs.
- The minimum Rust version is declared, and tested: 1.88.

### Library

- `Rain::elapsed` is gone. `Rain::hue_turn` replaces it: the rainbow's rotation
  in turns of the colour wheel, from 0 to 1.
- `Rain::step` runs whole ticks and carries the remainder, so a very short step
  may change nothing until the next one. It simulates at most a minute per call.
- New: `Rain::step_while`, `Theme::head_falloff`, `Theme::behind_head`,
  `DEFAULT_HEAD_FALLOFF` and `MAX_HEAD_FALLOFF`. Code that builds a `Theme` field
  by field needs the new one, and `Cell` can no longer be built by hand.

## 0.4.0 (2026-10-15)

### Added

- `--color terminal` draws the rain in your terminal's own palette, one colour
  per column. By andy7415.
- `--screensaver` ends on mouse activity as well as a key, which makes it work as
  a tmux `lock-command`. By Doug Melton. The first quarter-second of input is
  ignored, so a hand still on the trackpad does not dismiss it.

### Library

- `BaseColor` is now an enum and `Theme` has a `terminal_palette` field. Both
  break code that constructs them.

## 0.3.3 (2026-08-09)

### Added

- The stats readout shows the speed multiplier in effect.
- `Rain::speed()` in the library.

### Changed

- The help and README say that `--speed` takes fractions, and that `3` is the
  normal speed on the `1`-`9` keys.

## 0.3.2 (2026-08-08)

README only: recordings of it running. The program is the same as 0.3.1.

## 0.3.1 (2026-08-08)

### Fixed

- Holding down a key no longer flips its setting back and forth. Holding space
  froze the rain about half the time and left it frozen.

## 0.3.0 (2026-08-08)

The crate is now called `rmatrix-reloaded`, because `rmatrix` on crates.io is
someone else's. The command is still `rmatrix`.

### Fixed

- A head that falls off the bottom fades out with its trail. It used to stay
  white on the last row for up to several seconds.
- `--custom` rejects control characters and glyphs that are not exactly one column
  wide. They used to be accepted and garble the screen.

### Library

- New: `charset::is_wide` and `charset::is_zero_width`.

## 0.2.0 (2026-08-08)

### Changed

- A terminal that falls behind no longer freezes the rain. Output is written from
  its own thread, and frames the terminal has no time for are merged into the next.

### Fixed

- `--fps` below 10 no longer runs in slow motion.
- The published benchmark figures, which were understated by about 1.7x.
- `SHA256SUMS` can be read by checksum tools.

## 0.1.0 (2026-08-08)

First release: rain with a 24-bit fade, repainting only what changes. Nine glyph
sets, any colour or a rainbow, density, speed and trail length to taste,
brightness steps that size themselves to the window, a live stats readout, a
screensaver mode, and prebuilt binaries for macOS and Linux.
