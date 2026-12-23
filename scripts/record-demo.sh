#!/usr/bin/env bash
# Record the clips in the README, in docs/. Run it again whenever a default
# changes how the rain looks.
#
#   demo  the defaults
#   font  the same program in Matrix Code NFI, which has to be installed
#   glow  the bloom shader, in Ghostty; macOS only
#
# All three are the real program in a real terminal. The first two use xterm.js,
# driven by vhs. The glow is drawn by Ghostty, so that one opens a window and
# records it, and the terminal you run this in needs the Screen Recording
# permission.
#
#   brew install vhs ffmpeg webp
#
# Usage: scripts/record-demo.sh [demo|font|glow]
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
ghostty=
trap '[[ -z $ghostty ]] || kill "$ghostty" 2>/dev/null; rm -rf "$work"' EXIT

cargo build --release --quiet
target=$(cargo metadata --format-version 1 --no-deps | sed -E 's/.*"target_directory":"([^"]*)".*/\1/')

# Every recording is seeded, so that doing it again gives the same rain. It starts
# once the screen has filled, and runs on a little so that there is a tail to blend.
fill=10
take=$((seconds + 2))

# in_vhs NAME FONT FONT_SIZE WIDTH HEIGHT ARGS
in_vhs() {
  local name=$1 font=$2 size=$3 width=$4 height=$5 args=$6
  local dir=$work/$name
  mkdir -p "$dir"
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
Sleep ${fill}s
Show
Sleep ${take}s
Hide
Type "q"
EOF
  (cd "$dir" && vhs --quiet clip.tape)
  echo "$name: $(cat "$dir/size") (rows columns)"
  encode "$name" "$dir/frames/frame-text-%05d.png" 32 "pad=iw+40:ih+40:20:20:black"
}

# in_ghostty NAME FONT_SIZE COLUMNS ROWS
in_ghostty() {
  local name=$1 size=$2 columns=$3 rows=$4
  local dir=$work/$name app=/Applications/Ghostty.app/Contents/MacOS/ghostty
  if [[ ! -x $app ]]; then
    echo "$name: needs Ghostty, on macOS" >&2
    exit 1
  fi
  mkdir -p "$dir/frames"
  swiftc -O -o "$dir/record-window" scripts/record-window.swift

  # None of the settings of whoever is recording. Black is spelled out because
  # Ghostty's own background is a dark grey.
  "$app" --config-default-files=false --window-save-state=never \
    --custom-shader="$root/contrib/ghostty/bloom.glsl" --custom-shader-animation=false \
    --background=000000 --background-opacity=1 --window-decoration=none \
    --window-padding-x=10 --window-padding-y=10 --window-padding-balance=true \
    --font-family=Menlo --font-size="$size" --window-width="$columns" --window-height="$rows" \
    -e "$target/release/rmatrix" --seed 1 > "$dir/log" 2>&1 &
  ghostty=$!
  sleep "$fill"
  echo "$name: $("$dir/record-window" "$ghostty" "$take" "$dir/take.mov") pixels"
  kill "$ghostty"
  wait "$ghostty" 2>/dev/null || true
  ghostty=

  ffmpeg -v error -i "$dir/take.mov" -vf "fps=$fps" "$dir/frames/%05d.png"
  encode "$name" "$dir/frames/%05d.png" webp null
}

# encode NAME FRAMES COLOURS|webp FILTER
encode() {
  local name=$1 pattern=$2 colours=$3 filter=$4
  local frames=$((fps * seconds)) got
  got=$(find "$(dirname "$pattern")" -name "$(basename "$pattern" | sed 's/%05d/*/')" | wc -l | tr -d ' ')
  if ((got < frames + blend)); then
    echo "$name: only $got frames recorded, need $((frames + blend))" >&2
    exit 1
  fi

  # The clip starts `blend` frames in. After its last frame, the ones that would
  # have come next fade out while the skipped ones fade in, which leads back to the
  # start. The square roots keep it from going dim halfway, as a plain mix does.
  local loop="split=3[a][b][c];
    [a]trim=start_frame=$frames:end_frame=$((frames + blend)),setpts=PTS-STARTPTS[after];
    [b]trim=end_frame=$blend,setpts=PTS-STARTPTS[before];
    [c]trim=start_frame=$blend:end_frame=$frames,setpts=PTS-STARTPTS[clip];
    [after][before]blend=all_expr='max(A*sqrt(1-(N+1)/($blend+1)),B*sqrt((N+1)/($blend+1)))'[seam];
    [clip][seam]concat=n=2:v=1:a=0"
  local in=(-v error -y -framerate "$fps" -i "$pattern")

  ffmpeg "${in[@]}" -filter_complex "format=gbrp,$loop,$filter,format=yuv420p" \
    -c:v libx264 -preset veryslow -crf 20 -movflags +faststart -an \
    "$root/docs/$name.mp4"
  if [[ $colours == webp ]]; then
    # For the glow. Halos are smooth gradients, which a GIF can only store at 14 MB
    # or with rings in them; this is 4.4. Without -sharp_yuv the dim greens go grey.
    mkdir -p "$work/loop"
    ffmpeg "${in[@]}" -filter_complex "format=gbrp,$loop,$filter" "$work/loop/%05d.png"
    img2webp -loop 0 -sharp_yuv -lossy -q 80 -m 4 -d $((1000 / fps)) \
      "$work"/loop/*.png -o "$root/docs/$name.webp" > /dev/null
    return
  fi
  # Full size, because scaling blurs the glyphs and saves little: they no longer
  # line up with the pixels, so no two are alike. No dithering, which on flat black
  # is only noise.
  ffmpeg "${in[@]}" -filter_complex "format=gbrp,$loop,$filter,split[x][y];
    [x]palettegen=max_colors=$colours:stats_mode=full[p];[y][p]paletteuse=dither=none:diff_mode=rectangle" \
    "$root/docs/$name.gif"
}

want=${1:-all}
if [[ $want == all || $want == demo ]]; then
  # 32 colours look the same as 64 without a glow, and take 14% less.
  in_vhs demo Menlo 26 1316 740 ""
fi
if [[ $want == all || $want == font ]]; then
  in_vhs font "Matrix Code NFI" 32 1316 620 "-c ascii --tail-max 40 -d 0.75"
fi
if [[ $want == all || $want == glow ]]; then
  in_ghostty glow 13 64 20
fi
ls -l docs
