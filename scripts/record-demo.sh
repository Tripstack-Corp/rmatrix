#!/usr/bin/env bash
# Record the clips in the README: docs/demo.{gif,mp4} and docs/font.{gif,mp4}.
#
# Both are the real program in a real terminal (xterm.js, driven by vhs), so run
# this again whenever a default changes how the rain looks. Needs vhs, ffmpeg,
# and the Matrix Code NFI font for the second clip:
#
#   brew install vhs ffmpeg
#
# Usage: scripts/record-demo.sh [demo|font]
set -euo pipefail

cd "$(dirname "$0")/.."
root=$PWD

# 25 because a GIF counts time in hundredths of a second and cannot say 30.
fps=25
seconds=6
# How much of the end is faded into the start. Rain never repeats, so a plain
# cut jumps, and the jump is the one thing everybody sees.
blend=20

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

cargo build --release --quiet
target=$(cargo metadata --format-version 1 --no-deps | sed -E 's/.*"target_directory":"([^"]*)".*/\1/')

# record NAME FONT FONT_SIZE WIDTH HEIGHT ARGS
record() {
  local name=$1 font=$2 size=$3 width=$4 height=$5 args=$6
  local dir=$work/$name frames=$((fps * seconds))
  mkdir -p "$dir"

  # Seeded, so that recording again gives the same rain. Hidden until the screen
  # has filled, and a little longer than needed so that there is a tail to blend.
  cat > "$dir/clip.tape" <<EOF
Output frames/
Set Shell "bash"
Set FontFamily "$font"
Set FontSize $size
Set LineHeight 1.0
Set Width $width
Set Height $height
Set Padding 0
Set Framerate $fps
Set Theme { "background": "#000000", "foreground": "#00ff41" }
Env COLORTERM "truecolor"
Hide
Type "stty size > size; '$target/release/rmatrix' --seed 1 $args"
Enter
Sleep 10s
Show
Sleep $((seconds + 2))s
Hide
Type "q"
EOF
  (cd "$dir" && vhs --quiet clip.tape)

  local got
  got=$(find "$dir/frames" -name 'frame-text-*' | wc -l | tr -d ' ')
  if ((got < frames + blend)); then
    echo "$name: only $got frames recorded, need $((frames + blend))" >&2
    exit 1
  fi
  echo "$name: $(cat "$dir/size") (rows columns), $got frames"

  # The clip starts `blend` frames in. After its last frame, the ones that would
  # have come next fade out while the skipped ones fade in, which leads back to the
  # start. The square roots keep it from going dim halfway, as a plain mix does.
  local loop="split=3[a][b][c];
    [a]trim=start_frame=$frames:end_frame=$((frames + blend)),setpts=PTS-STARTPTS[after];
    [b]trim=end_frame=$blend,setpts=PTS-STARTPTS[before];
    [c]trim=start_frame=$blend:end_frame=$frames,setpts=PTS-STARTPTS[clip];
    [after][before]blend=all_expr='max(A*sqrt(1-(N+1)/($blend+1)),B*sqrt((N+1)/($blend+1)))'[seam];
    [clip][seam]concat=n=2:v=1:a=0"
  local pad="pad=iw+40:ih+40:20:20:black"
  local in=(-v error -y -framerate "$fps" -i "$dir/frames/frame-text-%05d.png")

  ffmpeg "${in[@]}" -filter_complex "format=gbrp,$loop,$pad,format=yuv420p" \
    -c:v libx264 -preset veryslow -crf 20 -movflags +faststart -an \
    "$root/docs/$name.mp4"
  # Full size, because scaling blurs the glyphs and saves little: they no longer
  # line up with the pixels, so no two are alike. 32 colours look the same as 64
  # here and take 14% less. No dithering, which on flat black is only noise.
  ffmpeg "${in[@]}" -filter_complex "format=gbrp,$loop,$pad,split[x][y];
    [x]palettegen=max_colors=32:stats_mode=full[p];[y][p]paletteuse=dither=none:diff_mode=rectangle" \
    "$root/docs/$name.gif"
}

want=${1:-all}
if [[ $want == all || $want == demo ]]; then
  record demo Menlo 26 1316 740 ""
fi
if [[ $want == all || $want == font ]]; then
  record font "Matrix Code NFI" 32 1316 620 "-c ascii --tail-max 40 -d 0.75"
fi
ls -l docs
