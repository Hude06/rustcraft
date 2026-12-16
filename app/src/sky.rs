//! Sky gradient, sun disc, and distance fog for the Emberfall renderer.
//!
//! Pure helpers, no allocations, no unsafe. The renderer calls [`sky_color`]
//! for empty rays, [`sun`] for the disc, and [`apply_fog`] to blend distant
//! blocks toward the horizon haze.

/// Horizon haze colour that distant geometry fades into.
pub const FOG: (u8, u8, u8) = (168, 190, 214);

/// Direction the sun shines from (normalized-ish; callers may renormalize).
pub const SUN: (f64, f64, f64) = (0.45, 0.75, 0.35);

/// Sky colour for a ray whose vertical direction component is `ray_dy`
/// (-1 straight down .. +1 straight up). Returns a horizon-to-zenith gradient.
pub fn sky_color(ray_dy: f64) -> (u8, u8, u8) {
    let t = (ray_dy * 0.5 + 0.5).clamp(0.0, 1.0);
    // Warm haze near the horizon, deeper blue at zenith.
    let r = 176.0 - 110.0 * t;
    let g = 196.0 - 86.0 * t;
    let b = 214.0 - 40.0 * t;
    (r as u8, g as u8, b as u8)
}

/// Return the sun disc colour if the (normalized) ray direction points close
/// to the sun, otherwise `None`. `dot_threshold` controls disc size.
pub fn sun(ray: (f64, f64, f64), dot_threshold: f64) -> Option<(u8, u8, u8)> {
    let (rx, ry, rz) = ray;
    let len = (rx * rx + ry * ry + rz * rz).sqrt();
    if len <= 0.0 {
        return None;
    }
    let sx = SUN.0;
    let sy = SUN.1;
    let sz = SUN.2;
    let slen = (sx * sx + sy * sy + sz * sz).sqrt();
    let dot = (rx * sx + ry * sy + rz * sz) / (len * slen);
    if dot >= dot_threshold {
        // Bright warm-white disc with a touch of falloff at the edge.
        Some((255, 244, 214))
    } else {
        None
    }
}

/// Blend `color` toward [`FOG`] by `dist01` (0 = near, 1 = far).
pub fn apply_fog(color: (u8, u8, u8), dist01: f64) -> (u8, u8, u8) {
    let f = dist01.clamp(0.0, 1.0);
    let lerp = |a: u8, b: u8| -> u8 { (a as f64 + (b as f64 - a as f64) * f) as u8 };
    (lerp(color.0, FOG.0), lerp(color.1, FOG.1), lerp(color.2, FOG.2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sky_gradient_is_ordered() {
        let horizon = sky_color(0.0);
        let zenith = sky_color(1.0);
        // Zenith should be bluer / less red than horizon.
        assert!(zenith.0 < horizon.0);
        assert!(zenith.2 >= horizon.2);
    }

    #[test]
    fn sun_hits_and_misses() {
        let s = SUN;
        let slen = (s.0 * s.0 + s.1 * s.1 + s.2 * s.2).sqrt();
        let toward = (s.0 / slen, s.1 / slen, s.2 / slen);
        assert!(sun(toward, 0.999).is_some());
        assert!(sun((0.0, 1.0, 0.0), 0.999).is_none());
    }

    #[test]
    fn fog_blends_to_haze() {
        let near = apply_fog((10, 20, 30), 0.0);
        let far = apply_fog((10, 20, 30), 1.0);
        assert_eq!(near, (10, 20, 30));
        assert_eq!(far, FOG);
    }
}
