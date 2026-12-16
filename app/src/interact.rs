//! Voxel raycast (Amanatides & Woo DDA) for block targeting.
//!
//! The ray starts at the eye position and walks the voxel grid one cell at a
//! time, returning the first solid cell within `max` blocks. The returned
//! `face` uses the same 0..5 convention as `textures::texel` (0 bottom,
//! 1 top, 2 -x, 3 +x, 4 -z, 5 +z), and `px/py/pz` is the adjacent empty
//! cell on the ray side — where a placed block would go.

#[derive(Clone, Copy)]
pub struct Hit {
    pub x: i64,
    pub y: i64,
    pub z: i64,
    pub face: u8,
    pub px: i64,
    pub py: i64,
    pub pz: i64,
}

pub fn raycast(
    mut get: impl FnMut(i64, i64, i64) -> u16,
    ex: f64,
    ey: f64,
    ez: f64,
    dx: f64,
    dy: f64,
    dz: f64,
    max: f64,
) -> Option<Hit> {
    // Cells the ray may occupy.
    let mut ix = ex.floor() as i64;
    let mut iy = ey.floor() as i64;
    let mut iz = ez.floor() as i64;

    let step_x = if dx > 0.0 { 1i64 } else if dx < 0.0 { -1 } else { 0 };
    let step_y = if dy > 0.0 { 1i64 } else if dy < 0.0 { -1 } else { 0 };
    let step_z = if dz > 0.0 { 1i64 } else if dz < 0.0 { -1 } else { 0 };

    let inv_dx = if dx == 0.0 { f64::INFINITY } else { 1.0 / dx };
    let inv_dy = if dy == 0.0 { f64::INFINITY } else { 1.0 / dy };
    let inv_dz = if dz == 0.0 { f64::INFINITY } else { 1.0 / dz };

    // t of the next grid-plane crossing on each axis.
    let mut t_max_x = if dx == 0.0 {
        f64::INFINITY
    } else {
        ((ix + if step_x > 0 { 1 } else { 0 }) as f64 - ex) * inv_dx
    };
    let mut t_max_y = if dy == 0.0 {
        f64::INFINITY
    } else {
        ((iy + if step_y > 0 { 1 } else { 0 }) as f64 - ey) * inv_dy
    };
    let mut t_max_z = if dz == 0.0 {
        f64::INFINITY
    } else {
        ((iz + if step_z > 0 { 1 } else { 0 }) as f64 - ez) * inv_dz
    };
    let t_del_x = inv_dx.abs();
    let t_del_y = inv_dy.abs();
    let t_del_z = inv_dz.abs();

    let mut face = 0u8;
    // Step direction of the last axis crossed; used for the placement cell.
    let mut lx = 0i64;
    let mut ly = 0i64;
    let mut lz = 0i64;
    let mut steps = 0;

    // The starting cell itself counts (e.g. eye inside foliage).
    loop {
        let b = get(ix, iy, iz);
        if b != 0 && b != 8 {
            // 8 = WATER: rays pass through water so you can target behind it.
            return Some(Hit {
                x: ix,
                y: iy,
                z: iz,
                face,
                px: ix - lx,
                py: iy - ly,
                pz: iz - lz,
            });
        }
        if steps > 64 {
            return None;
        }
        steps += 1;
        if t_max_x < t_max_y && t_max_x < t_max_z {
            if t_max_x > max {
                return None;
            }
            ix += step_x;
            t_max_x += t_del_x;
            face = if step_x > 0 { 3 } else { 2 };
            lx = step_x;
            ly = 0;
            lz = 0;
        } else if t_max_y < t_max_z {
            if t_max_y > max {
                return None;
            }
            iy += step_y;
            t_max_y += t_del_y;
            face = if step_y > 0 { 1 } else { 0 };
            lx = 0;
            ly = step_y;
            lz = 0;
        } else {
            if t_max_z > max {
                return None;
            }
            iz += step_z;
            t_max_z += t_del_z;
            face = if step_z > 0 { 5 } else { 4 };
            lx = 0;
            ly = 0;
            lz = step_z;
        }
    }
}