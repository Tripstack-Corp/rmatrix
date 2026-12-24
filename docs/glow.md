# Glow, in Ghostty

A terminal cell is one colour, so a glow around the heads cannot be drawn with
text. [Ghostty](https://ghostty.org) can add one on the GPU, from the finished
frame, for no extra output at all. The shader is
[`contrib/ghostty/bloom.glsl`](../contrib/ghostty/bloom.glsl), which is also in the
release tarballs.

The clip at the top of the [README](../README.md) is what it looks like. Run it in a window of its
own. On macOS:

```sh
open -na Ghostty.app --args \
  --custom-shader="$PWD/contrib/ghostty/bloom.glsl" \
  --custom-shader-animation=false \
  --background=000000 \
  --window-save-state=never \
  -e "$(command -v rmatrix)"
```

**It needs a dark background**, which is what `--background` is for. The shader
lights up whatever is bright, and on a light theme that is the whole window: the
rain all but disappears into it.

On Linux, `ghostty` takes the same options directly (not tried there; the macOS
form is tested with Ghostty 1.4.0). Both paths have to be absolute. The window
closes when rmatrix quits.

**Putting `custom-shader` in your Ghostty config instead applies it to every
Ghostty window**, not just the ones running rmatrix, and bright text in your
editor will glow too. Either way, leave `custom-shader-animation` off: the
default redraws continuously for shaders that move, and this one does not.

## What it costs

Nothing in output, no CPU that could be measured, but a good deal of GPU. This is
the command above with a default Ghostty config, full screen on a 3456×2234
display (16-inch MacBook Pro, M4 Pro, Ghostty 1.4.0), with the rain at its
defaults and 204×175 cells:

| | GPU power | GPU busy |
|---|---|---|
| no shader | 0.3 W | 17% |
| **32 samples, rotated** (as shipped) | **2.2 W** | **37%** |
| 48 samples, rotated | 4.8 W | 43% |
| 64 samples | 5.6 W | 44% |
| 64 samples, rotated | 8.4 W | 49% |
| 96 samples (as shipped in 0.5.0) | 14.6 W | 59% |

Go by the power. The busy figure hides most of the difference, because the GPU
also raises its clock as the work grows, and at 96 samples it runs at its highest.
On battery that matters. A smaller window should cost less, since the work goes
with the number of pixels, but only full screen was measured.

Rotated means `ROTATE` is on: each pixel takes its samples at a different angle,
so what too few of them miss turns into fine grain instead of speckle around
every glyph. It costs something itself, and it is what makes 32 samples enough.
Without it, 40 are visibly speckled. Next to 64 samples without it, on moving
rain, 32 with it could not be told apart.

Each row is the mean of four 45 s runs, interleaved, started once the screen had
filled. The first row comes from an earlier set, measured the same way, in which
64 and 96 samples came out within 0.1 W of the figures here. Power is the GPU's own energy counter, so it leaves out the rest of the
machine.

## Settings

The settings are named constants at the top of the file. `RADIUS` is in physical
pixels and is set for a Retina display, so on an ordinary one halve it and leave
`SAMPLES` alone. If nothing glows, Ghostty skipped the shader; it says why
only in its log.
