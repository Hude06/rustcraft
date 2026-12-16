//! Procedural 16x16 block textures for the Emberfall software raycaster.
//!
//! This module is deliberately self-contained: it does not depend on the
//! `rustcraft` crate so it can be compiled and unit-tested on its own with
//! `rustc`. The block id constants below mirror `rustcraft::sim` exactly
//! (AIR=0 .. WIRE=9); the integrator passes those same u16 ids into [`texel`].
//!
//! Every texel is produced by a deterministic integer hash of
//! `(block, face, u, v)` plus small per-block patterns (fine grain, low
//! frequency mottling, face-specific variants), so there are no allocations,
//! no tables, and no unsafe.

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
pub const ASHGRIT: u16 = 10;
pub const SAND: u16 = 11;
pub const COBBLE: u16 = 12;
pub const PLANKS: u16 = 13;
pub const GLASS: u16 = 14;
pub const LAVA: u16 = 15;
pub const IRON: u16 = 16;

/// Map a surface normal to a face index (0=top, 1=bottom, 2..=5 sides).
/// `normal_axis` is the dominant axis (-1..1), `normal_sign` its sign.
pub fn face_of(normal_axis: i8, normal_sign: i8) -> u8 {
    match normal_axis {
        1 => 0,  // +Y -> top
        -1 => 1, // -Y -> bottom
        _ => 2 + ((normal_sign & 1) as u8), // sides
    }
}

/// True for blocks whose texture reads as translucent (leaves, water).
/// The renderer may use this to skip or soften hard edges; `texel` already
/// bakes the translucent look into the colours themselves.
pub fn is_translucent(block: u16) -> bool {
    block == LEAF || block == WATER || block == GLASS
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

/// Low-frequency mottling in `0.0 ..= 1.0`: large soft patches that break up
/// flat faces without looking like per-texel noise. Quantises to 4x4 cells.
fn mottle(block: u16, u: u32, v: u32) -> f64 {
    (hash3(block as u32, 0x51ed_270b, (u / 4) * 17 + (v / 4) * 29) >> 8) as f64
        / 0x00ff_ffff as f64
}

/// Clamp a float into 0..=255 and cast to u8.
fn clamp255(x: f64) -> u8 {
    (x.clamp(0.0, 255.0)) as u8
}

/// Directional face brightness: tops full-bright, bottoms darkest, and the
/// two side-axis pairs deliberately differ so boxes read as lit from one
/// side rather than uniformly grey.
pub fn face_shade(face: u8) -> f64 {
    match face {
        0 => 1.0,  // top
        1 => 0.66, // bottom
        2 | 4 => 0.78, // one side axis (darker)
        _ => 0.88, // other side axis (lighter)
    }
}

/// Cheap ambient-occlusion-style edge darkening: texels near the texture
/// border are slightly darker, giving every face a bevelled, seated-in-the-
/// world look without needing neighbour solidity data. Returns 0..=1.
pub fn bevel(u: u32, v: u32) -> f64 {
    let edge = |x: u32| -> f64 {
        let d = x.min(TEX as u32 - 1 - x); // 0 at border, grows inward
        if d == 0 {
            0.82
        } else if d == 1 {
            0.93
        } else {
            1.0
        }
    };
    edge(u) * edge(v)
}

/// Return the RGB texel for `block` on `face` at integer coords `u`,`v`
/// (each expected in `0..TEX`). Out-of-range coords wrap. Pure and total:
/// always returns three in-range bytes.
pub fn texel_raw(block: u16, face: u8, u: u32, v: u32) -> (u8, u8, u8) {
    let u = u % TEX as u32;
    let v = v % TEX as u32;
    let shade = face_shade(face) * bevel(u, v);
    let n = noise(block, face, u, v); // fine grain, 0..1
    let n2 = noise(block, face ^ 0x55, u, v); // second independent channel
    let m = mottle(block, u, v); // low-frequency patchiness, 0..1
    let side = face >= 2; // not top, not bottom

    let (mut r, mut g, mut b) = match block {
        TURF => {
            if side {
                // Sides: ember loam with a grass fringe over the top rows.
                let fringe = v <= 2 || (v == 3 && n > 0.45);
                if fringe {
                    let base = 0.55 + 0.45 * n;
                    (70.0 * base, (118.0 + 38.0 * m) * base, 55.0 * base)
                } else {
                    let base = (0.6 + 0.4 * n) * (0.85 + 0.3 * m);
                    (112.0 * base, 84.0 * base, 58.0 * base)
                }
            } else if face == 1 {
                // Bottom: plain dirt.
                let base = (0.6 + 0.4 * n) * (0.85 + 0.3 * m);
                (112.0 * base, 84.0 * base, 58.0 * base)
            } else {
                // Top: layered greens, darker speckles, bright blades, soft
                // mottling so large lawns are not uniform.
                let base = 0.55 + 0.45 * n;
                let speck = if n2 > 0.82 { 0.7 } else { 1.0 };
                let patch = 0.88 + 0.24 * m;
                (
                    70.0 * base * speck * patch,
                    (120.0 + 40.0 * n) * speck * patch,
                    55.0 * base * speck * patch,
                )
            }
        }
        LOAM => {
            // Dirt: warm browns, granular, with occasional pale pebbles.
            let pebble = if n2 > 0.9 { 1.25 } else { 1.0 };
            let base = (0.6 + 0.4 * n) * (0.85 + 0.3 * m) * pebble;
            (112.0 * base, 84.0 * base, 58.0 * base)
        }
        ROCK => {
            // Stone: grey with darker crack lines and soft patchiness.
            let crack = if n < 0.18 { 0.6 } else { 1.0 };
            let base = (0.62 + 0.38 * n) * crack * (0.85 + 0.3 * m);
            (112.0 * base, 112.0 * base, 118.0 * base)
        }
        CORE => {
            // Ember core: deep orange with bright glowing veins and hot spots.
            let vein = if n2 > 0.78 { 1.0 } else { 0.0 };
            let hot = if m > 0.8 && n > 0.6 { 0.35 } else { 0.0 };
            let base = 0.6 + 0.4 * n;
            (
                150.0 * base + 105.0 * vein + 60.0 * hot,
                70.0 * base + 90.0 * vein + 35.0 * hot,
                30.0 * base + 20.0 * vein,
            )
        }
        BARK => {
            if face == 0 || face == 1 {
                // Top/bottom: growth rings around the trunk centre.
                let cx = u as f64 - 7.5;
                let cy = v as f64 - 7.5;
                let ring = ((cx * cx + cy * cy).sqrt() * 1.1 + n * 1.5).sin();
                let base = 0.6 + 0.25 * ring + 0.15 * n;
                (110.0 * base, 82.0 * base, 54.0 * base)
            } else {
                // Sides: strong vertical grain, darker fissures.
                let grain = noise(block, face, u, 0) * 0.6 + n * 0.4;
                let fissure = if grain < 0.3 { 0.7 } else { 1.0 };
                let base = (0.55 + 0.45 * grain) * fissure * (0.88 + 0.24 * m);
                (96.0 * base, 68.0 * base, 44.0 * base)
            }
        }
        LEAF => {
            // Leaves: translucent-look greens — brighter, airier, with darker
            // holes where the hash is very low.
            let hole = if n < 0.14 { 0.55 } else { 1.0 };
            let glow = 0.9 + 0.25 * m;
            let base = (0.6 + 0.4 * n) * hole * glow;
            (58.0 * base, (140.0 + 40.0 * n2) * base, 78.0 * base)
        }
        MOSS => {
            // Moss: bright saturated green, soft mottling.
            let base = (0.65 + 0.35 * n) * (0.85 + 0.3 * m);
            (95.0 * base, 190.0 * base, 105.0 * base)
        }
        WATER => {
            // Water: translucent blues with horizontal ripples and slow sheen.
            let ripple = 0.5 + 0.5 * ((v as f64) * 0.9 + n * 2.0).sin();
            let sheen = 0.9 + 0.2 * m;
            let base = (0.6 + 0.4 * ripple) * sheen;
            (40.0 * base, (95.0 + 35.0 * n) * base, 190.0 * base)
        }
        WIRE => {
            // Wire: red with a bright filament line down the middle column.
            let filament = if u == TEX as u32 / 2 { 1.0 } else { 0.0 };
            let base = 0.6 + 0.4 * n;
            (150.0 * base + 100.0 * filament, 45.0 * base, 45.0 * base)
        }
        ASHGRIT => {
            // Ashgrit: dark grey-brown gritty patches.
            let base = (0.5 + 0.5 * n) * (0.85 + 0.3 * m);
            (86.0 * base, 78.0 * base, 70.0 * base)
        }
        SAND => {
            // Sand: pale warm grains, fine speckle.
            let base = 0.7 + 0.3 * n;
            (218.0 * base, 196.0 * base, 140.0 * base)
        }
        COBBLE => {
            // Cobblestone: grey with angular crack cells.
            let cell = if (u / 4 + v / 4) % 2 == 0 { 0.8 } else { 1.0 };
            let crack = if n < 0.2 { 0.6 } else { 1.0 };
            let base = (0.6 + 0.4 * n) * cell * crack * (0.85 + 0.3 * m);
            (120.0 * base, 120.0 * base, 124.0 * base)
        }
        PLANKS => {
            // Oak planks: horizontal board grain with darker seams.
            let board = v / 4;
            let seam = if v % 4 == 0 { 0.7 } else { 1.0 };
            let grain = 0.6 + 0.4 * noise(block, face, u, board * 7);
            let base = grain * seam * (0.88 + 0.24 * m);
            (170.0 * base, 130.0 * base, 80.0 * base)
        }
        GLASS => {
            // Glass: near-transparent pale blue with an edge frame.
            let edge = u == 0 || v == 0 || u == TEX as u32 - 1 || v == TEX as u32 - 1;
            if edge {
                (200.0, 220.0, 235.0)
            } else {
                (170.0 + 30.0 * n, 205.0 + 20.0 * n, 235.0)
            }
        }
        LAVA => {
            // Lava: bright orange/yellow with flowing cracks.
            let flow = 0.5 + 0.5 * ((v as f64) * 0.8 + n * 2.0).sin();
            let crack = if n < 0.25 { 0.5 } else { 1.0 };
            let base = (0.6 + 0.4 * flow) * crack;
            (230.0 * base, 110.0 * base + 60.0 * flow, 30.0 * base)
        }
        IRON => {
            // Iron ore: grey stone with metallic flecks.
            let fleck = if n2 > 0.8 { 1.0 } else { 0.0 };
            let base = (0.6 + 0.4 * n) * (0.85 + 0.3 * m);
            (
                118.0 * base + 90.0 * fleck,
                118.0 * base + 88.0 * fleck,
                122.0 * base + 80.0 * fleck,
            )
        }
        ASHGRIT => {
            // Gravel: mixed grey-brown pebbles.
            let base = (0.55 + 0.45 * n) * (0.85 + 0.3 * m);
            (118.0 * base, 110.0 * base, 100.0 * base)
        }
        SAND => {
            // Sand: pale tan, fine grain.
            let base = (0.7 + 0.3 * n) * (0.9 + 0.2 * m);
            (210.0 * base, 198.0 * base, 150.0 * base)
        }
        COBBLE => {
            // Cobblestone: rounded grey lumps with dark mortar.
            let lump = if n > 0.5 { 1.0 } else { 0.75 };
            let base = (0.6 + 0.4 * n) * lump * (0.85 + 0.3 * m);
            (110.0 * base, 110.0 * base, 116.0 * base)
        }
        PLANKS => {
            // Oak planks: horizontal boards with grain lines.
            let board = (v as f64 / 4.0).floor();
            let grain = noise(block, face, u, board as u32) * 0.5 + n * 0.3;
            let base = (0.6 + 0.4 * grain) * (0.9 + 0.2 * m);
            (170.0 * base, 140.0 * base, 90.0 * base)
        }
        GLASS => {
            // Glass: mostly transparent pale tint with a bright rim.
            let rim = u == 0 || v == 0 || u == 15 || v == 15;
            let base = if rim { 0.9 } else { 0.55 + 0.2 * n };
            (190.0 * base, 220.0 * base, 235.0 * base)
        }
        LAVA => {
            // Lava: bright orange with darker crust pockets.
            let crust = if n < 0.3 { 0.6 } else { 1.0 };
            let base = (0.7 + 0.3 * n) * crust;
            (230.0 * base, 110.0 * base, 30.0 * base)
        }
        IRON => {
            // Iron ore: stone with tan-orange nuggets.
            let fleck = if n2 > 0.75 { 1.0 } else { 0.0 };
            let base = (0.62 + 0.38 * n) * (0.85 + 0.3 * m);
            (
                112.0 * base + 90.0 * fleck,
                112.0 * base + 70.0 * fleck,
                118.0 * base + 50.0 * fleck,
            )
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

/// Cached 16×16 atlas per (block, face). Built once on first use so the
/// renderer's per-pixel path is an O(1) array read instead of recomputing
/// noise/mottle/bevel for every pixel.
static TABLES: [std::sync::OnceLock<[(u8, u8, u8); TN]>; 17 * 6] =
    [const { std::sync::OnceLock::new() }; 17 * 6];

const TN: usize = (TEX as usize) * (TEX as usize);

fn atlas(block: u16, face: u8) -> &'static [(u8, u8, u8); TN] {
    let idx = (block as usize) * 6 + (face as usize);
    TABLES[idx].get_or_init(|| {
        let mut a = [(0u8, 0u8, 0u8); TN];
        for v in 0..TEX {
            for u in 0..TEX {
                a[v as usize * TEX as usize + u as usize] =
                    texel_raw(block, face, u as u32, v as u32);
            }
        }
        a
    })
}

/// Return the RGB texel for `block` on `face` at integer coords `u`,`v`
/// (each in `0..TEX`; out-of-range wraps). O(1) lookup into a cached atlas.
pub fn texel(block: u16, face: u8, u: u32, v: u32) -> (u8, u8, u8) {
    let u = (u % TEX as u32) as usize;
    let v = (v % TEX as u32) as usize;
    atlas(block, face)[v * TEX as usize + u]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texels_are_total_and_in_range() {
        // u8 is always in 0..=255, so the real guarantee is totality: every
        // (block, face, u, v) must produce a texel without panicking, and the
        // solid blocks must not collapse to pure black.
        for block in [
            TURF, LOAM, ROCK, CORE, BARK, LEAF, MOSS, WATER, WIRE, AIR, ASHGRIT, SAND, COBBLE,
            PLANKS, GLASS, LAVA, IRON,
        ] {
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
    fn glass_and_water_are_translucent() {
        assert!(is_translucent(WATER));
        assert!(is_translucent(GLASS));
        assert!(!is_translucent(ROCK));
        assert!(!is_translucent(SAND));
    }

    #[test]
    fn new_blocks_are_textured() {
        for block in [SAND, COBBLE, PLANKS, LAVA, IRON, ASHGRIT] {
            let mut seen = std::collections::HashSet::new();
            for u in 0..TEX as u32 {
                for v in 0..TEX as u32 {
                    seen.insert(texel(block, 0, u, v));
                }
            }
            assert!(seen.len() > 2, "block {block} collapsed to {} colors", seen.len());
        }
    }

    #[test]
    fn deterministic() {
        assert_eq!(texel(BARK, 2, 7, 9), texel(BARK, 2, 7, 9));
        assert_eq!(texel(WATER, 3, 1, 12), texel(WATER, 3, 1, 12));
    }

    #[test]
    fn face_helper() {
        assert_eq!(face_of(1, 1), 0);
        assert_eq!(face_of(-1, -1), 1);
        assert!((2..6).contains(&face_of(0, 1)));
    }

    #[test]
    fn face_shades_are_distinct() {
        // Top brightest, bottom darkest, and the two side axes differ.
        assert!(face_shade(0) > face_shade(2));
        assert!(face_shade(2) > face_shade(1));
        assert_ne!(face_shade(2), face_shade(3));
    }

    #[test]
    fn bevel_darkens_edges_only() {
        assert!(bevel(0, 8) < 1.0);
        assert!(bevel(8, 8) == 1.0);
        assert!(bevel(3, 12) == 1.0);
    }

    #[test]
    fn turf_sides_have_grass_fringe() {
        // Top rows of a turf side are grassy (green-dominant), lower rows dirt.
        let top = texel(TURF, 2, 8, 0);
        let bottom = texel(TURF, 2, 8, 12);
        assert!(top.1 > top.0, "fringe row should be green-dominant");
        assert!(bottom.0 > bottom.2, "dirt row should be red-dominant");
    }

    #[test]
    fn bark_top_has_rings() {
        // Ring pattern: centre and edge of the top face should differ.
        let centre = texel(BARK, 0, 8, 8);
        let edge = texel(BARK, 0, 0, 8);
        assert_ne!(centre, edge);
    }

    #[test]
    fn translucent_flag() {
        assert!(is_translucent(LEAF));
        assert!(is_translucent(WATER));
        assert!(!is_translucent(ROCK));
    }
}