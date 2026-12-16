//! Procedural 16x16 block textures for the Emberfall software raycaster.
//!
//! This module is deliberately self-contained: it does not depend on the
//! `rustcraft` crate so it can be compiled and unit-tested on its own with
//! `rustc`. The block id constants below mirror `rustcraft::sim` exactly
//! (AIR=0 .. WIRE=9); the integrator passes those same u16 ids into [`texel`].
//!
//! Every texel is produced by a deterministic integer hash of
//! `(block, face, u, v)` plus a small per-block pattern, so there are no
//! allocations, no tables, and no unsafe.

/// Texture edge length in texels.
pub const TEX: u16 = 16;

// Block ids — must match `rustcraft::sim`.
pub const AIR: u16 = 0;
pub const TURF: u16 = 1;
pub const LOAM: u16 = 2;
pub const ROCK: u16 = 3;
pub const CORE: u16 = 4;
pub const BARK: u16 = 5;
pub const LEAF: u16 = 6;
pub const MOSS: u16 = 7;
pub const WATER: u16 = 8;
pub const WIRE: u16 = 9;

/// Map a surface normal to a face index (0=top, 1=bottom, 2..=5 sides).
/// `normal_axis` is the dominant axis (-1..1), `normal_sign` its sign.
pub fn face_of(normal_axis: i8, normal_sign: i8) -> u8 {
    match normal_axis {
        1 => 0,  // +Y -> top
        -1 => 1, // -Y -> bottom
        _ => 2 + ((normal_sign & 1) as u8), // sides
    }
}

/// Deterministic 32-bit hash. Mixes three u32 inputs into a well-scrambled u32.
fn hash3(a: u32, b: u32, c: u32) -> u32 {
    let mut h = 0x9e37_79b9u32
        ^ a.wrapping_mul(0x85eb_ca6b)
        ^ b.wrapping_mul(0xc2b2_ae35)
        ^ c.wrapping_mul(0x27d4_eb2f);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    h
}

/// Pseudo-random value in `0.0 ..= 1.0` for a given block/face/texel.
fn noise(block: u16, face: u8, u: u32, v: u32) -> f64 {
    (hash3(block as u32, face as u32, (u * 31 + v) * 131) >> 8) as f64 / 0x00ff_ffff as f64
}

/// Clamp a float into 0..=255 and cast to u8.
fn clamp255(x: f64) -> u8 {
    (x.clamp(0.0, 255.0)) as u8
}

/// Slightly darken a face that is not the top (face 0) for a cheap sense of
/// direction. Top stays full-bright, bottom is darkest.
fn face_shade(face: u8) -> f64 {
    match face {
        0 => 1.0,
        1 => 0.72,
        _ => 0.86,
    }
}

/// Return the RGB texel for `block` on `face` at integer coords `u`,`v`
/// (each expected in `0..TEX`). Out-of-range coords wrap. Pure and total:
/// always returns three in-range bytes.
pub fn texel(block: u16, face: u8, u: u32, v: u32) -> (u8, u8, u8) {
    let u = u % TEX as u32;
    let v = v % TEX as u32;
    let shade = face_shade(face);
    let n = noise(block, face, u, v); // 0..1
    let n2 = noise(block, face ^ 0x55, u, v); // second independent channel

    let (mut r, mut g, mut b) = match block {
        TURF => {
            // Grass: layered greens with darker speckles and a few bright blades.
            let base = 0.55 + 0.45 * n;
            let speck = if n2 > 0.82 { 0.7 } else { 1.0 };
            (
                70.0 * base * speck,
                (120.0 + 40.0 * n) * speck,
                55.0 * base * speck,
            )
        }
        LOAM => {
            // Dirt: warm browns, granular.
            let base = 0.6 + 0.4 * n;
            (112.0 * base, 84.0 * base, 58.0 * base)
        }
        ROCK => {
            // Stone: grey with darker crack lines where the hash is low.
            let crack = if n < 0.18 { 0.6 } else { 1.0 };
            let base = (0.62 + 0.38 * n) * crack;
            (112.0 * base, 112.0 * base, 118.0 * base)
        }
        CORE => {
            // Ember core: deep orange with bright glowing veins.
            let vein = if n2 > 0.78 { 1.0 } else { 0.0 };
            let base = 0.6 + 0.4 * n;
            (
                150.0 * base + 105.0 * vein,
                70.0 * base + 90.0 * vein,
                30.0 * base + 20.0 * vein,
            )
        }
        BARK => {
            // Bark: brown with strong vertical grain (varies mostly with u).
            let grain = noise(block, face, u, 0) * 0.6 + n * 0.4;
            let base = 0.55 + 0.45 * grain;
            (96.0 * base, 68.0 * base, 44.0 * base)
        }
        LEAF => {
            // Leaves: greens with darker holes where the hash is very low.
            let hole = if n < 0.14 { 0.55 } else { 1.0 };
            let base = (0.6 + 0.4 * n) * hole;
            (58.0 * base, (140.0 + 40.0 * n2) * base, 78.0 * base)
        }
        MOSS => {
            // Moss: bright saturated green, soft mottling.
            let base = 0.65 + 0.35 * n;
            (95.0 * base, 190.0 * base, 105.0 * base)
        }
        WATER => {
            // Water: blues with horizontal ripples driven by v.
            let ripple = 0.5 + 0.5 * ((v as f64) * 0.9 + n * 2.0).sin();
            let base = 0.6 + 0.4 * ripple;
            (40.0 * base, (95.0 + 35.0 * n) * base, 190.0 * base)
        }
        WIRE => {
            // Wire: red with a bright filament line down the middle column.
            let filament = if u == TEX as u32 / 2 { 1.0 } else { 0.0 };
            let base = 0.6 + 0.4 * n;
            (150.0 * base + 100.0 * filament, 45.0 * base, 45.0 * base)
        }
        _ => {
            // Unknown/air: neutral magenta placeholder.
            (200.0, 60.0, 200.0)
        }
    };

    r *= shade;
    g *= shade;
    b *= shade;
    (clamp255(r), clamp255(g), clamp255(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texels_are_total_and_in_range() {
        // u8 is always in 0..=255, so the real guarantee is totality: every
        // (block, face, u, v) must produce a texel without panicking, and the
        // solid blocks must not collapse to pure black.
        for block in [TURF, LOAM, ROCK, CORE, BARK, LEAF, MOSS, WATER, WIRE, AIR] {
            for face in 0..6u8 {
                for u in 0..TEX as u32 {
                    for v in 0..TEX as u32 {
                        let (_r, _g, _b) = texel(block, face, u, v);
                    }
                }
            }
        }
        // A lit block face should not be entirely black.
        let (r, g, b) = texel(TURF, 0, 0, 0);
        assert!(r as u32 + g as u32 + b as u32 > 0, "turf top texel is pure black");
    }

    #[test]
    fn different_blocks_differ() {
        // Sample a few texels; at least one pair of distinct blocks must differ.
        let a = texel(TURF, 0, 3, 5);
        let b = texel(ROCK, 0, 3, 5);
        let c = texel(CORE, 0, 3, 5);
        assert!(a != b || b != c || a != c);
    }

    #[test]
    fn texture_is_not_flat() {
        // A single block face should have more than one distinct color across
        // its 16x16 area (i.e. it is textured, not a solid fill).
        let mut seen = std::collections::HashSet::new();
        for u in 0..TEX as u32 {
            for v in 0..TEX as u32 {
                seen.insert(texel(TURF, 0, u, v));
            }
        }
        assert!(seen.len() > 4, "turf texture collapsed to {} colors", seen.len());
    }

    #[test]
    fn deterministic() {
        assert_eq!(texel(BARK, 2, 7, 9), texel(BARK, 2, 7, 9));
    }

    #[test]
    fn face_helper() {
        assert_eq!(face_of(1, 1), 0);
        assert_eq!(face_of(-1, -1), 1);
        assert!((2..6).contains(&face_of(0, 1)));
    }
}
