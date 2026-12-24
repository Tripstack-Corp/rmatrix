//! What a seed draws, pinned across versions.
//!
//! The unit tests in `rain.rs` show that a seed replays within one build. The
//! changelog promises more: from 0.5.0 on, the same seed gives the same rain in
//! the next version too. Two things can break that without a line of the
//! simulation looking wrong. The generator is `ChaCha12Rng` by name, but rand may
//! still change how it turns that generator's output into a number in a range, and
//! any edit that adds, drops or reorders a draw shifts every draw after it.

use rmatrix::{Config, Rain};

const W: u16 = 60;
const H: u16 = 40;

/// 64-bit FNV-1a. Written out because std's hasher makes no promise to give the
/// same answer in the next release, which is the one thing needed of it here.
fn fnv1a(hash: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(hash, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// The grid reduced to what is the same on every machine: each cell's glyph,
/// whether it is lit, and whether it is a head.
///
/// Not the brightness, nor any colour. Those go through the platform's `powf`,
/// whose last bit differs between macOS and Linux. Nothing that decides where a
/// drop goes, what it draws or how long a cell stays lit reads a `powf` result:
/// that is all counted in ticks. Whether `glow` is above zero is safe to ask, as
/// a lit cell never fades below 0.012.
fn fingerprint(rain: &Rain) -> (u64, usize, usize) {
    let (mut hash, mut lit, mut heads) = (0xcbf2_9ce4_8422_2325, 0, 0);
    for y in 0..H {
        for x in 0..W {
            let Some(c) = rain.cell(x, y) else { continue };
            let on = c.glow > 0.0;
            hash = fnv1a(hash, &u32::from(c.ch).to_le_bytes());
            hash = fnv1a(hash, &[u8::from(on), u8::from(c.head)]);
            lit += usize::from(on);
            heads += usize::from(c.head);
        }
    }
    (hash, lit, heads)
}

#[test]
fn a_seed_still_draws_what_it_drew_in_0_5_0() {
    // If this fails, every seed anyone has kept now draws something else. That
    // is a breaking change: undo it, or say so in the changelog the way 0.5.0
    // did and record the new values. A rand bump is the likeliest cause.
    //
    // The default config on purpose, glyphs and all, because changing a default
    // changes what `--seed` shows just as surely as reordering a draw.
    let mut rain = Rain::new(
        W,
        H,
        Config {
            seed: Some(1999),
            ..Config::default()
        },
    );
    let mut seen = Vec::new();
    for _ in 0..3 {
        for _ in 0..300 {
            rain.step(1.0 / 30.0);
        }
        seen.push(fingerprint(&rain));
    }
    // (fingerprint, lit cells, heads) after 10, 20 and 30 seconds of rain.
    assert_eq!(
        seen,
        [
            (0x1d56_98ed_6fd6_d47d, 804, 53),
            (0xf13d_3f49_89ff_629c, 812, 48),
            (0x7911_1e29_5068_8c4a, 850, 51),
        ]
    );
}
