//! Atmosphere helpers for the Emberfall software raycaster.
//!
//! Pure, allocation-free functions the renderer calls per pixel:
//! a vertical sky gradient with a sun glow, distance fog that blends a block
//! color toward the horizon haze, and directional face shading by normal.

/// Normalized direction to the sun. Documents the sun-glow axis; SUN_Y is its
/// normalized vertical component.
#[allow(dead_code)]
const SUN: (f64, f64, f64) = (0.4, 0.7, -0.5);
/// The sun's normalized vertical component (SUN.y / |SUN|).
const SUN_Y: f64 = 0.737_801_2;

/// Deep blue at the zenith.
const ZENITH: (u8, u8, u8) = (38, 66, 120);
/// Pale haze at the horizon.
const HORIZON: (u8, u8,  u8) = (172, 202, 232);
/// Slightly darker haze used below the horizon line.
const NADIR: (u8, u8, u8) = (120, 142, 164);
/// Warm tint added by the sun glow.
const SUN_TINT: (u8, u8, u8) = (255, 232, 182);

fn clamp01(x: f64) -> f64 {
    if x < 0.0 {
        0.0
    } else if x > 1.0 {
        1.0
    } else {
        x
    }
}

fn mix(a: (u8, u8, u8), b: (u8, u8, u8), t: f64) -> (u8, u8, u8) {
    let t = clamp01(t);
    (
        (a.0 as f64 + (b.0 as f64 - a.0 as f64) * t) as u8,
        (a.1 as f64 + (b.1 as f64 - a.1 as f64) * t) as u8,
        (a.2 as f64 + (b.2 as f64 - a.2 as f64) * t) as u8,
    )
}

/// Vertical sky color for a normalized vertical ray component `dir_y` in
/// roughly [-1, 1]. Deep blue at the zenith, pale at the horizon, with a warm
/// sun glow where the ray points near the sun's altitude.
pub fn sky_color(dir_y: f64) -> (u8, u8, u8) {
    // Base gradient: horizon -> zenith over the upper hemisphere, horizon ->
    // nadir haze over the lower hemisphere.
    let base = if dir_y >= 0.0 {
        mix(HORIZON, ZENITH, clamp01(dir_y))
    } else {
        mix(HORIZON, NADIR, clamp01(-dir_y))
    };

    // Sun glow: a soft gaussian bump centered on the sun's altitude.
    let d = dir_y - SUN_Y;
    let glow = (-d * d * 8.0).exp();
    let glow = clamp01(glow);
    if glow <= 0.0 {
        return base;
    }
    mix(base, SUN_TINT, glow * 0.55)
}

/// Blend a shaded block color toward the horizon haze by distance. `shade` is
/// the directional face multiplier (~0.5..1.0); `dist` is the ray distance in
/// blocks. Fog reaches full strength at ~40 blocks.
pub fn fog(shade: f64, dist: f64, r: u8, g: u8, b: u8) -> (u8, u8, u8) {
    let shaded = (
        (r as f64 * shade).clamp(0.0, 255.0) as u8,
        (g as f64 * shade).clamp(0.0, 255.0) as u8,
        (b as f64 * shade).clamp(0.0, 255.0) as u8,
    );
    let amount = clamp01(dist / 40.0);
    let horizon = HORIZON;
    mix(shaded, horizon, amount)
}

/// Directional lighting multiplier by face normal. `axis` is 0=x, 1=y, 2=z and
/// `sign` is +1 or -1 for the face direction. Top faces are brightest, bottom
/// darkest, and the two horizontal axes differ slightly for definition.
pub fn face_shade(axis: i8, sign: i8) -> f64 {
    match axis {
        1 => {
            if sign >= 0 {
                1.0
            } else {
                0.5
            }
        }
        0 => {
            if sign >= 0 {
                0.8
            } else {
                0.7
            }
        }
        _ => {
            if sign >= 0 {
                0.7
            } else {
                0.6
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sky_color_in_range() {
        for i in -100..=100 {
            let y = i as f64 / 100.0;
            let _ = sky_color(y); // must not panic for any dir_y in [-1, 1]
        }
    }

    #[test]
    fn sky_zenith_darker_than_horizon() {
        let zenith = sky_color(1.0);
        let horizon = sky_color(0.0);
        // Zenith should be bluer/darker overall than the pale horizon.
        assert!(zenith.2 > zenith.0);
        assert!(horizon.0 >= zenith.0);
    }

    #[test]
    fn face_shade_ordering() {
        let top = face_shade(1, 1);
        let bottom = face_shade(1, -1);
        let side_x = face_shade(0, 1);
        let side_z = face_shade(2, 1);
        assert!(top > side_x);
        assert!(top > side_z);
        assert!(side_x > bottom);
        assert!(side_z > bottom);
        assert!((0.5..=1.0).contains(&top));
    }

    #[test]
    fn fog_blends_toward_sky() {
        let near = fog(1.0, 0.0, 100, 100, 100);
        let far = fog(1.0, 40.0, 100, 100, 100);
        // Far should be pulled toward the horizon haze (brighter here).
        assert!(far.0 > near.0);
        let beyond = fog(1.0, 100.0, 100, 100, 100);
        assert_eq!(beyond, HORIZON);
    }
}
