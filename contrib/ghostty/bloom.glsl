// Bloom for rmatrix, as a Ghostty custom shader.
//
// Heads flare, the brightest glyphs behind them glow a little, dim tails stay
// as they are. The glow is drawn by the GPU from the finished frame, so it costs
// rmatrix and the terminal's parser nothing: not one extra byte is emitted.
//
// See docs/glow.md in the repository for how to run it in a window of its own.
// Set in the main config it applies to every Ghostty window.
//
// It assumes a dark background. A light one is brighter than the threshold
// everywhere, so the halo comes from the background and drowns the glyphs.
//
// It is a pure function of the frame: no time, no cursor, no previous frame. So
// it works with `custom-shader-animation = false`, and only iChannel0 and
// iResolution are used, which every Ghostty with custom shaders has.
//
// One pass, because a second custom-shader is handed the first one's output and
// not the original frame, which rules out the usual pair of 1-D blurs.

// How bright a pixel has to be to glow, as luminance from 0 to 1. This is the
// middle of the knee. On the default green a head is 0.95, the two glyphs its
// white bleeds back over at most 0.85 and 0.67, and the end of a tail 0.13.
const float THRESHOLD = 0.75;

// Half the width of the knee: nothing glows below THRESHOLD - KNEE, and
// everything fully above THRESHOLD + KNEE. Wider lets more of the body glow and
// makes the cut-off gentler. Too narrow and a fading glyph's halo snaps off.
const float KNEE = 0.25;

// How much light is added; 0 is off. This is the halo's brightness and nothing
// else, so it is the first thing to turn if the whole effect is too much. Set by
// eye on moving rain in Ghostty, where 1.80 was slightly too strong.
const float STRENGTH = 1.40;

// How far the glow reaches, in physical pixels. About one glyph's width reads
// as light; much more reads as fog. This suits a Retina display, where a glyph
// is some 17 pixels wide; halve it on an ordinary one. If you raise it, raise
// SAMPLES too.
const float RADIUS = 16.0;

// Texture reads per pixel, and so what this costs the GPU: full screen on an M4
// Pro, 2.2 W at 32 against 14.6 W at 96, which this used to be. A glyph's strokes
// are about 3 pixels wide, and samples further apart than that step over them, so
// 32 only works with ROTATE. Without it 40 is still visibly speckled. Chosen by
// eye on moving rain, side by side with 64 unrotated: no difference to be seen.
const int SAMPLES = 32;

// Starts the spiral at a different angle in each pixel, so that what too few
// samples miss shows as fine grain and not as speckle repeated around every
// glyph. The angle depends only on where the pixel is, so the grain holds still.
// It is not free, and only pays when samples are scarce: at 64 it takes 8.4 W
// against 5.6 W without, and the halo is no closer to a perfect one.
const bool ROTATE = true;

// Turning by the golden angle each step spreads the samples evenly over a disc
// with no rings or spokes.
const float GOLDEN_ANGLE = 2.39996323;

// Rec. 709, the same weights sRGB is defined with.
const vec3 LUMA = vec3(0.2126, 0.7152, 0.0722);

// What a pixel gives off: its own colour, scaled by where it falls on the knee.
vec3 emitted(vec2 uv) {
    vec3 c = texture(iChannel0, clamp(uv, 0.0, 1.0)).rgb;
    return c * smoothstep(THRESHOLD - KNEE, THRESHOLD + KNEE, dot(c, LUMA));
}

// An angle for a pixel, from its position: interleaved gradient noise (Jimenez,
// 2014). It leaves as much grain as the usual hash of a large sine, but does not
// depend on how a GPU rounds one.
float turn(vec2 pixel) {
    return 6.28318531 * fract(52.9829189 * fract(dot(pixel, vec2(0.06711056, 0.00583715))));
}

void mainImage(out vec4 fragColor, in vec2 fragCoord) {
    vec2 uv = fragCoord / iResolution.xy;
    vec4 frame = texture(iChannel0, uv);

    float start = ROTATE ? turn(fragCoord) : 0.0;
    vec3 glow = vec3(0.0);
    float total = 0.0;
    for (int i = 0; i < SAMPLES; i++) {
        // The square root makes the samples even by area, not bunched centrally.
        float reach = sqrt((float(i) + 0.5) / float(SAMPLES));
        float angle = start + float(i) * GOLDEN_ANGLE;
        vec2 offset = vec2(cos(angle), sin(angle)) * reach * RADIUS;
        // Gaussian, falling to 5% at the edge so the halo has no visible rim.
        float weight = exp(-3.0 * reach * reach);
        glow += emitted(uv + offset / iResolution.xy) * weight;
        total += weight;
    }

    // Added, as light is, and clamped. Alpha is left alone so a translucent
    // window stays as translucent as it was.
    fragColor = vec4(min(frame.rgb + glow / total * STRENGTH, 1.0), frame.a);
}
