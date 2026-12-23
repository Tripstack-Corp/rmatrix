#!/usr/bin/env bash
# Compile every shader in contrib/ghostty the way Ghostty will.
#
#   scripts/check-shaders.sh            needs glslangValidator (package: glslang)
#
# Ghostty wraps a custom shader in a preamble of its own, compiles that to
# SPIR-V, and on macOS converts it again to Metal. One that does not compile is
# skipped with nothing but a log line to say so, and one that is wrong can turn
# the window black, so a mistake here reaches people as "it does nothing".
#
# Checked twice, because the two targets reject different things: once as OpenGL
# GLSL and once with -V as the SPIR-V that Metal is generated from. The approach
# is from the check script in AlexArrufat/ghostty-lantern-cursor.
set -euo pipefail
cd "$(dirname "$0")/.."

validator="${GLSLANG:-glslangValidator}"
command -v "$validator" >/dev/null || {
  echo "check-shaders: $validator not found; install glslang" >&2
  exit 1
}

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# Laid out as in Ghostty's shadertoy_prefix.glsl, but declaring only the two
# inputs our shaders are allowed. Using any other (iTime, the cursor, a uniform
# only recent Ghosttys have) is then a compile error here instead of a shader
# that does not run on someone's older version.
preamble='#version 430 core
layout(binding = 1, std140) uniform Globals { uniform vec3 iResolution; };
layout(binding = 0) uniform sampler2D iChannel0;
layout(location = 0) out vec4 _fragColor;
void mainImage(out vec4 fragColor, in vec2 fragCoord);
void main() { mainImage(_fragColor, gl_FragCoord.xy); }
#line 1'

found=0
for shader in contrib/ghostty/*.glsl; do
  [ -e "$shader" ] || continue
  found=1
  wrapped="$work/$(basename "$shader" .glsl).frag"
  { echo "$preamble"; cat "$shader"; } >"$wrapped"
  "$validator" -S frag "$wrapped"
  "$validator" -S frag -V -o "$work/out.spv" "$wrapped"
  echo "ok: $shader"
done
# An empty glob would otherwise pass forever after a rename.
[ "$found" = 1 ] || { echo "check-shaders: no shaders found" >&2; exit 1; }
