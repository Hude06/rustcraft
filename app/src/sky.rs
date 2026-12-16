//! Sky gradient, sun disc, halo, and distance fog for the Emberfall renderer.
//!
//! Pure helpers, no allocations, no unsafe. The renderer calls [`sky_color`]
//! for empty rays, [`sun`] for the disc, [`sun_glow`] for the soft halo, and
//! [`apply_fog`] to blend distant blocks toward the horizon haze.

/// Horizon haze colour that distant geometry fades into.
pub const FOG: (u8, u8, u8) = (168, 190, 214);

/// Direction the sun shines from (normalized-ish; callers may renormalize).
pub const SUN: (f64, f64, f64) = (0.45, 0.75, 0.35);

/// Strength of the horizon haze band for a ray's vertical component: 1 at the
/// horizon, falling off quickly above and below. Used by [`sky_color`].
pub fn horizon_band(ray_dy: f64) -> f64 {
    // Gaussian-ish falloff around ray_dy == 0.
    let d = ray_dy * 6.0;
    (-d * d).exp()
}

/// Sky colour for a ray whose vertical direction component is `ray_dy`
/// (-1 straight down .. +1 straight up). Returns a horizon-to-zenith gradient
/// with a subtle warm haze band hugging the horizon.
pub fn sky_color(ray_dy: f64) -> (u8, u8, u8) {
    let t = (ray_dy * 0.5 + 0.5).clamp(0.0, 1.0);
    // Warm haze near the horizon, deeper blue at zenith.
    let mut r = 176.0 - 110.0 * t;
    let mut g = 196.0 - 86.0 * t;
    let mut b = 188.0 + 46.0 * t; // deeper, richer blue toward zenith
    // Horizon haze band: pull slightly toward the warm FOG tone near dy=0.
    let h = horizon_band(ray_dy) * 0.35;
    r += (FOG.0 as f64 - r) * h * 0.6;
    g += (FOG.1 as f64 - g) * h * 0.4;
    b += (FOG.2 as f64 - b) * h * 0.2;
    (r as u8, g as u8, b as u8)
}

/// Sun glow intensity in `0.0 ..= 1.0` for a normalized-ish ray direction,
/// using a soft angular falloff around [`SUN`]. `radius` is the cosine of the
/// halo's outer edge (smaller radius = tighter halo). Returns `None` when the
/// ray is outside the halo entirely.
pub fn sun_glow(ray: (f64, f64, f64), radius: f64) -> Option<f64> {
    let (rx, ry, rz) = ray;
    let len = (rx * rx + ry * ry + rz * rz).sqrt();
    if len <= 0.0 {
        return None;
    }
    let (sx, sy, sz) = SUN;
    let slen = (sx * sx + sy * sy + sz * sz).sqrt();
    let dot = (rx * sx + ry * sy + rz * sz) / (len * slen);
    if dot < radius {
        return None;
    }
    // Smooth falloff from 1 at the sun centre to 0 at the halo edge.
    let span = (1.0 - radius).max(1e-9);
    Some(((dot - radius) / span).powf(2.0))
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

/// Blend `color` toward [`FOG`] by `dist01` (0 = near, 1 = far). The blend
/// uses a smoothstep curve so nearby terrain stays crisp while distant
/// terrain fades gracefully into the haze.
pub fn apply_fog(color: (u8, u8, u8), dist01: f64) -> (u8, u8, u8) {
    let x = dist01.clamp(0.0, 1.0);
    let f = x * x * (3.0 - 2.0 * x); // smoothstep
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
    fn horizon_haze_band_peaks_at_horizon() {
        assert!(horizon_band(0.0) > horizon_band(0.3));
        assert!(horizon_band(0.3) > horizon_band(0.9));
        assert!((horizon_band(0.0) - 1.0).abs() < 1e-9);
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
    fn sun_glow_falls_off_away_from_disc() {
        let s = SUN;
        let slen = (s.0 * s.0 + s.1 * s.1 + s.2 * s.2).sqrt();
        let toward = (s.0 / slen, s.1 / slen, s.2 / slen);
        let centre = sun_glow(toward, 0.9).unwrap();
        assert!((centre - 1.0).abs() < 1e-9);
        // A ray offset from the sun axis is dimmer than the centre.
        let off = (s.0 + 0.3, s.1, s.2);
        let edge = sun_glow(off, 0.9).unwrap();
        assert!(edge < centre);
        // A ray far from the sun has no glow.
        assert!(sun_glow((0.0, 1.0, 0.0), 0.9).is_none());
    }

    #[test]
    fn fog_blends_to_haze() {
        let near = apply_fog((10, 20, 30), 0.0);
        let far = apply_fog((10, 20, 30), 1.0);
        assert_eq!(near, (10, 20, 30));
        assert_eq!(far, FOG);
    }

    #[test]
    fn fog_falloff_is_monotonic_and_bounded() {
        // The smoothstep blend must be monotonic in distance and never
        // overshoot the haze colour.
        let a = apply_fog((0, 0, 0), 0.25);
        let b = apply_fog((0, 0, 0), 0.5);
        let c = apply_fog((0, 0, 0), 0.75);
        assert!(a.0 <= b.0 && b.0 <= c.0);
        assert!(c.0 <= FOG.0);
    }
}