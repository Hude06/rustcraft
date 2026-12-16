#![forbid(unsafe_code)]

//! Emberfall engine — the port side, written against ref/SPEC.md.
//! Independent of ref/refcraft by design: the harness diffs the two.

use std::collections::{BTreeMap, HashMap, HashSet};

// ---------------------------------------------------------------- sha256

const ROUND: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h = [
        0x6a09e667u32, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut m = data.to_vec();
    let bits = (data.len() as u64) * 8;
    m.push(0x80);
    while m.len() % 64 != 56 {
        m.push(0);
    }
    m.extend_from_slice(&bits.to_be_bytes());
    for blk in m.chunks(64) {
        let mut w = [0u32; 64];
        w[..16].copy_from_slice(&bytemap(&blk[..64]));
        for i in 16..64 {
            let s = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let r = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s).wrapping_add(w[i - 7]).wrapping_add(r);
        }
        let mut t = h;
        for i in 0..64 {
            let s1 = t[4].rotate_right(6) ^ t[4].rotate_right(11) ^ t[4].rotate_right(25);
            let e = t[7]
                .wrapping_add(s1)
                .wrapping_add((t[4] & t[5]) | (!t[4] & t[6]))
                .wrapping_add(ROUND[i])
                .wrapping_add(w[i]);
            let s0 = t[0].rotate_right(2) ^ t[0].rotate_right(13) ^ t[0].rotate_right(22);
            let f = (t[0] & t[1]) | (t[0] & t[2]) | (t[1] & t[2]);
            let g = e.wrapping_add(s0).wrapping_add(f);
            t[7] = t[6];
            t[6] = t[5];
            t[5] = t[4];
            t[4] = t[3].wrapping_add(e);
            t[3] = t[2];
            t[2] = t[1];
            t[1] = t[0];
            t[0] = g;
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(t[i]);
        }
    }
    let mut o = [0u8; 32];
    for i in 0..8 {
        o[i * 4..][..4].copy_from_slice(&h[i].to_be_bytes());
    }
    o
}

fn bytemap(b: &[u8]) -> [u32; 16] {
    let mut w = [0u32; 16];
    for i in 0..16 {
        w[i] = u32::from_be_bytes([b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]]);
    }
    w
}

fn hash16(d: &[u8; 32]) -> String {
    let mut s = String::with_capacity(16);
    for &b in &d[..8] {
        s.push_str(&format!("{:02x}", b));
    }
    s
}

// ---------------------------------------------------------------- spec §2-§3

const A: u64 = 0x9E37_79B9_7F4A_7C15;
const B: u64 = 0xD1B5_4A32_D192_ED03;

fn mix(state: u64) -> u64 {
    let s = state.wrapping_add(A);
    let mut z = s;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn cell(seed: u64, i: i64, j: i64) -> i64 {
    (mix(seed ^ (i as u64).wrapping_mul(A) ^ (j as u64).wrapping_mul(B)) % 4096) as i64
}

fn field(seed: u64, x: i64, z: i64, scale: i64) -> i64 {
    let (ix, fx) = (x.div_euclid(scale), x.rem_euclid(scale));
    let (iz, fz) = (z.div_euclid(scale), z.rem_euclid(scale));
    let d = scale * scale;
    let lo = cell(seed, ix, iz) + (cell(seed, ix + 1, iz) - cell(seed, ix, iz)) * fx / d;
    let hi =
        cell(seed, ix, iz + 1) + (cell(seed, ix + 1, iz + 1) - cell(seed, ix, iz + 1)) * fx / d;
    lo + (hi - lo) * fz / d
}

pub fn terrain_height(seed: u64, x: i64, z: i64) -> i64 {
    56 + field(seed, x, z, 96) / 256 + field(seed, x, z, 24) / 683
}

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

pub fn terrain_column(seed: u64, x: i64, z: i64) -> [u16; 128] {
    let h = terrain_height(seed, x, z);
    let mut c = [AIR; 128];
    for (y, slot) in c.iter_mut().enumerate() {
        let y = y as i64;
        *slot = if y > h {
            AIR
        } else if y == h {
            TURF
        } else if y >= h - 3 {
            LOAM
        } else if y < 8 && (x * 31 + y * 17 + z * 7) % 5 == 0 {
            CORE
        } else {
            ROCK
        };
    }
    // v3 §3: ashgrit patches where the surface field is low
    if field(seed ^ 0xA5C4_1700, x, z, 48) < 1200 {
        for dy in (h - 2)..=h {
            let y = dy as usize;
            if c[y] == TURF || c[y] == LOAM {
                c[y] = ASHGRIT;
            }
        }
    }
    // v3 §3: cave carve pass
    for y in 4..=(h - 4) {
        let cave = field(seed ^ 0xC4E5_B000, x + 3 * y, z - 5 * y, 40);
        if cave > 1900 {
            c[y as usize] = AIR;
        }
    }
    // v4 §3: surface sand where the sand field is low; cobble patches; iron
    // ore deeper; lava pockets far down.
    if field(seed ^ 0x5A11D500, x, z, 40) < 1100 {
        for dy in (h - 1)..=h {
            let y = dy as usize;
            if c[y] == TURF || c[y] == LOAM {
                c[y] = SAND;
            }
        }
    }
    if field(seed ^ 0x5B0B1200, x, z, 24) < 900 {
        for y in 12..=24i64 {
            if c[y as usize] == ROCK {
                c[y as usize] = COBBLE;
            }
        }
    }
    for y in 4..12i64 {
        if c[y as usize] == ROCK && (x * 13 + y * 7 + z * 11) % 9 == 0 {
            c[y as usize] = IRON;
        }
    }
    for y in 0..6i64 {
        if c[y as usize] == ROCK && (x * 5 + y * 3 + z * 17) % 11 == 0 {
            c[y as usize] = LAVA;
        }
    }
    if h >= 60 {
        let th = mix(
            seed ^ 0x7EE5_E5C0 ^ (x as u64).wrapping_mul(A) ^ (z as u64).wrapping_mul(B),
        );
        if th % 29 == 0 {
            let trunk = 4 + (th % 3) as i64;
            for dy in 1..=trunk {
                c[(h + dy) as usize] = BARK;
            }
            for dy in (trunk - 2)..=(trunk + 1) {
                for dx in -2i64..=2 {
                    for dz in -2i64..=2 {
                        if dx.abs() + dy.abs() + dz.abs() <= 4 && c[(h + dy) as usize] == AIR {
                            c[(h + dy) as usize] = LEAF;
                        }
                    }
                }
            }
        }
    }
    c
}

// ---------------------------------------------------------------- spec §4

const HALF: f64 = 0.3;
const HEIGHT: f64 = 1.8;
const WALK: f64 = 0.1;
const GRAVITY: f64 = 0.08;
const LEAP: f64 = 0.42;
const SINK: f64 = -3.92;

// crawler (spec §9)
const C_HALF: f64 = 0.3;
const C_HEIGHT: f64 = 0.9;
const C_WALK: f64 = 0.06;

#[derive(Clone)]
pub struct Input {
    pub tick: u64,
    pub op: String,
    pub dx: f64,
    pub dz: f64,
    pub target: Option<(i64, i64, i64)>,
    pub recipe: Option<u64>,
}

struct Crawler {
    id: u32,
    x: f64,
    y: f64,
    z: f64,
    yaw: f64,
    vy: f64,
    health: f64,
    grounded: bool,
}

pub struct Engine {
    seed: u64,
    cols: BTreeMap<(i64, i64), [u16; 128]>,
    x: f64,
    y: f64,
    z: f64,
    yaw: f64,
    pitch: f64,
    vy: f64,
    health: f64,
    grounded: bool,
    mobs: Vec<Crawler>,
    levels: HashMap<(i64, i64, i64), u8>,
    powered: HashSet<(i64, i64, i64)>,
    inv: BTreeMap<u16, u32>,
    tick: u64,
    all_changes: Vec<(i64, i64, i64, u16)>,
    tick_from: usize,
}

// recipes: (ingredients, product count, product)
const RECIPES: [([(u16, u32); 2], u32, u16); 9] = [
    ([(BARK, 2), (MOSS, 1)], 1, LEAF),
    ([(ROCK, 3), (AIR, 0)], 1, CORE),
    ([(TURF, 2), (LOAM, 1)], 1, BARK),
    // v3 §12
    ([(ASHGRIT, 3), (LOAM, 1)], 1, ROCK),
    ([(ASHGRIT, 2), (LEAF, 1)], 1, MOSS),
    ([(CORE, 2), (MOSS, 1)], 1, WIRE),
    // v4 §12
    ([(BARK, 1), (AIR, 0)], 4, PLANKS),
    ([(SAND, 2), (CORE, 1)], 1, GLASS),
    ([(COBBLE, 4), (AIR, 0)], 1, ROCK),
];

impl Engine {
    pub fn new(seed: u64) -> Engine {
        let mut mobs = Vec::new();
        for i in 0..2u64 {
            let v = mix(seed ^ 0x4D0B_5000 ^ i);
            let x = -8 + (v % 17) as i64;
            let z = -8 + ((v >> 17) % 17) as i64;
            let y = terrain_height(seed, x, z) + 1;
            mobs.push(Crawler {
                id: i as u32,
                x: x as f64 + 0.5,
                y: y as f64,
                z: z as f64 + 0.5,
                yaw: 0.0,
                vy: 0.0,
                health: 10.0,
                grounded: true,
            });
        }
        Engine {
            seed,
            cols: BTreeMap::new(),
            x: 0.5,
            y: (terrain_height(seed, 0, 0) + 1) as f64,
            z: 0.5,
            yaw: 0.0,
            pitch: 0.0,
            vy: 0.0,
            health: 20.0,
            grounded: true,
            mobs,
            levels: HashMap::new(),
            powered: HashSet::new(),
            inv: BTreeMap::new(),
            tick: 0,
            all_changes: Vec::new(),
            tick_from: 0,
        }
    }

    fn column(&mut self, x: i64, z: i64) -> [u16; 128] {
        match self.cols.get(&(x, z)) {
            Some(c) => *c,
            None => {
                let c = terrain_column(self.seed, x, z);
                self.cols.insert((x, z), c);
                c
            }
        }
    }

    fn block(&mut self, x: i64, y: i64, z: i64) -> u16 {
        if y < 0 || y > 127 {
            return AIR;
        }
        self.column(x, z)[y as usize]
    }

    fn solid(&mut self, x: i64, y: i64, z: i64) -> bool {
        let id = self.block(x, y, z);
        id != AIR && id != WATER
    }

    fn put(&mut self, x: i64, y: i64, z: i64, id: u16) {
        if y < 0 || y > 127 {
            return;
        }
        let mut c = self.column(x, z);
        c[y as usize] = id;
        self.cols.insert((x, z), c);
        self.all_changes.push((x, y, z, id));
    }

    /// Move one axis, resolving against solids. Returns true if blocked.
    fn slide(&mut self, hw: f64, hh: f64, pos: &mut [f64; 3], axis: u8, d: f64) -> bool {
        if d == 0.0 {
            return false;
        }
        let mut p = *pos;
        p[axis as usize] += d;
        let lo = [p[0] - hw, p[1], p[2] - hw];
        let hi = [p[0] + hw, p[1] + hh, p[2] + hw];
        let mut blocked = false;
        let mut best = p;
        for bx in (lo[0].floor() as i64)..=(hi[0].floor() as i64) {
            for by in (lo[1].floor() as i64)..=(hi[1].floor() as i64) {
                for bz in (lo[2].floor() as i64)..=(hi[2].floor() as i64) {
                    if !self.solid(bx, by, bz) {
                        continue;
                    }
                    blocked = true;
                    let edge = match axis {
                        0 => {
                            if d > 0.0 {
                                bx as f64 - hw
                            } else {
                                (bx + 1) as f64 + hw
                            }
                        }
                        1 => {
                            if d > 0.0 {
                                by as f64 - hh
                            } else {
                                (by + 1) as f64
                            }
                        }
                        _ => {
                            if d > 0.0 {
                                bz as f64 - hw
                            } else {
                                (bz + 1) as f64 + hw
                            }
                        }
                    };
                    // most restrictive edge along the move direction
                    let cur = best[axis as usize];
                    best[axis as usize] = if d > 0.0 { cur.min(edge) } else { cur.max(edge) };
                }
            }
        }
        if blocked {
            *pos = best;
        }
        blocked
    }

    fn craft(&mut self, r: usize) {
        let (ings, _, prod) = RECIPES[r];
        for &(id, n) in ings.iter() {
            if id == AIR {
                continue;
            }
            if self.inv.get(&id).copied().unwrap_or(0) < n {
                return;
            }
        }
        for &(id, n) in ings.iter() {
            if id == AIR {
                continue;
            }
            let c = self.inv.get(&id).copied().unwrap_or(0);
            if c == n {
                self.inv.remove(&id);
            } else {
                self.inv.insert(id, c - n);
            }
        }
        *self.inv.entry(prod).or_insert(0) += 1;
    }

    fn step_fluids(&mut self) {
        let mut cells: Vec<(i64, i64, i64, u8)> = Vec::new();
        for (&(x, z), col) in self.cols.range(&(-24, -24)..=&(24, 24)) {
            for y in 0..128i64 {
                if col[y as usize] == WATER {
                    let lvl = *self.levels.get(&(x, y, z)).unwrap_or(&8);
                    cells.push((x, y, z, lvl));
                }
            }
        }
        cells.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)).then(a.2.cmp(&b.2)));
        let mut placed: Vec<(i64, i64, i64, u8)> = Vec::new();
        for &(x, y, z, lvl) in &cells {
            if self.block(x, y - 1, z) == AIR {
                placed.push((x, y - 1, z, lvl));
            } else if lvl > 1 {
                for &(nx, nz) in &[(x - 1, z), (x + 1, z), (x, z - 1), (x, z + 1)] {
                    if self.block(nx, y, nz) == AIR {
                        placed.push((nx, y, nz, lvl - 1));
                    }
                }
            }
        }
        for (x, y, z, lvl) in placed {
            if self.block(x, y, z) == AIR {
                self.put(x, y, z, WATER);
                self.levels.insert((x, y, z), lvl);
            }
        }
    }

    fn step_redstone(&mut self) {
        let mut wires: Vec<(i64, i64, i64)> = Vec::new();
        let mut cores: Vec<(i64, i64, i64)> = Vec::new();
        for (&(x, z), col) in self.cols.range(&(-24, -24)..=&(24, 24)) {
            for y in 0..128i64 {
                match col[y as usize] {
                    WIRE => wires.push((x, y, z)),
                    CORE => cores.push((x, y, z)),
                    _ => {}
                }
            }
        }
        let mut powered: HashSet<(i64, i64, i64)> = HashSet::new();
        let mut queue: Vec<(i64, i64, i64)> = Vec::new();
        let core_set: HashSet<(i64, i64, i64)> = cores.iter().copied().collect();
        for &(x, y, z) in &wires {
            for &(nx, ny, nz) in &[
                (x + 1, y, z),
                (x - 1, y, z),
                (x, y + 1, z),
                (x, y - 1, z),
                (x, y, z + 1),
                (x, y, z - 1),
            ] {
                if core_set.contains(&(nx, ny, nz)) {
                    powered.insert((x, y, z));
                    queue.push((x, y, z));
                    break;
                }
            }
        }
        let wire_set: HashSet<(i64, i64, i64)> = wires.iter().copied().collect();
        while let Some(c) = queue.pop() {
            for &(nx, ny, nz) in &[
                (c.0 + 1, c.1, c.2),
                (c.0 - 1, c.1, c.2),
                (c.0, c.1 + 1, c.2),
                (c.0, c.1 - 1, c.2),
                (c.0, c.1, c.2 + 1),
                (c.0, c.1, c.2 - 1),
            ] {
                if wire_set.contains(&(nx, ny, nz)) && !powered.contains(&(nx, ny, nz)) {
                    powered.insert((nx, ny, nz));
                    queue.push((nx, ny, nz));
                }
            }
        }
        self.powered = powered;
    }

    fn step_mobs(&mut self) {
        for i in 0..self.mobs.len() {
            let rad = self.mobs[i].yaw.to_radians();
            let dx = rad.sin() * C_WALK;
            let dz = rad.cos() * C_WALK;
            self.mobs[i].vy -= GRAVITY;
            if self.mobs[i].vy < SINK {
                self.mobs[i].vy = SINK;
            }
            let mut pos = [self.mobs[i].x, self.mobs[i].y, self.mobs[i].z];
            if self.slide(C_HALF, C_HEIGHT, &mut pos, 0, dx) {
                self.mobs[i].yaw = (self.mobs[i].yaw + 90.0) % 360.0;
            }
            let vy = self.mobs[i].vy;
            let down = self.slide(C_HALF, C_HEIGHT, &mut pos, 1, vy);
            if self.slide(C_HALF, C_HEIGHT, &mut pos, 2, dz) {
                self.mobs[i].yaw = (self.mobs[i].yaw + 90.0) % 360.0;
            }
            self.mobs[i].x = pos[0];
            self.mobs[i].y = pos[1];
            self.mobs[i].z = pos[2];
            if down {
                self.mobs[i].vy = 0.0;
            }
            self.mobs[i].grounded = down;
            let ddx = self.x - self.mobs[i].x;
            let ddz = self.z - self.mobs[i].z;
            let ddy = self.y - self.mobs[i].y;
            if ddx * ddx + ddz * ddz < 1.0 && ddy.abs() < 2.0 {
                self.health = (self.health - 1.0).max(0.0);
            }
        }
    }

    pub fn step(&mut self, inputs: &[Input]) {
        self.tick_from = self.all_changes.len();
        let mut dx = 0.0;
        let mut dz = 0.0;
        let mut leap = false;
        let mut sprint = false;
        let mut sneak = false;
        for i in inputs {
            if i.tick != self.tick {
                continue;
            }
            match i.op.as_str() {
                "move" => {
                    dx = i.dx;
                    dz = i.dz;
                }
                "jump" => leap = true,
                "sprint" => sprint = true,
                "sneak" => sneak = true,
                "use" => {
                    if let Some((x, y, z)) = i.target {
                        if self.block(x, y, z) == AIR {
                            self.put(x, y, z, MOSS);
                        }
                    }
                }
                "attack" => {
                    if let Some((x, y, z)) = i.target {
                        let id = self.block(x, y, z);
                        if id != AIR {
                            self.put(x, y, z, AIR);
                            self.levels.remove(&(x, y, z));
                            *self.inv.entry(id).or_insert(0) += 1;
                        }
                    }
                }
                "water" => {
                    if let Some((x, y, z)) = i.target {
                        self.put(x, y, z, WATER);
                        self.levels.insert((x, y, z), 8);
                    }
                }
                "spark" => {
                    if let Some((x, y, z)) = i.target {
                        self.put(x, y, z, CORE);
                    }
                }
                "craft" => {
                    if let Some(r) = i.recipe {
                        self.craft(r as usize);
                    }
                }
                _ => {}
            }
        }
        if leap && self.grounded {
            self.vy = LEAP;
        }
        // v4 §4: swimming — in water, buoyancy slows the fall and jump swims up.
        let in_water = self.block(self.x.floor() as i64, self.y.floor() as i64, self.z.floor() as i64) == WATER;
        if in_water {
            self.vy = (self.vy * 0.8).max(-0.8);
            if leap {
                self.vy = 0.12;
            }
        } else {
            self.vy = (self.vy - GRAVITY).max(SINK);
        }
        // v4 §4: sprint doubles, sneak halves horizontal speed.
        let mul = if sprint { 2.0 } else if sneak { 0.5 } else { 1.0 };
        let n = (dx * dx + dz * dz).sqrt();
        let (hx, hz) = if n > 1.0 {
            (dx / n * WALK * mul, dz / n * WALK * mul)
        } else {
            (dx * WALK * mul, dz * WALK * mul)
        };
        let mut pp = [self.x, self.y, self.z];
        self.slide(HALF, HEIGHT, &mut pp, 0, hx);
        let v = self.vy;
        let down = self.slide(HALF, HEIGHT, &mut pp, 1, v);
        self.slide(HALF, HEIGHT, &mut pp, 2, hz);
        self.x = pp[0];
        self.y = pp[1];
        self.z = pp[2];
        if down {
            self.vy = 0.0;
        }
        self.grounded = down;
        if down && v < 0.0 && -v > 1.2 {
            self.health = (self.health - ((-v - 1.2) * 4.0).floor()).max(0.0);
        }
        self.step_fluids();
        self.step_redstone();
        self.step_mobs();
        self.tick += 1;
    }

    pub fn inv_str(&self) -> String {
        if self.inv.is_empty() {
            return "-".to_string();
        }
        self.inv
            .iter()
            .map(|(id, n)| format!("{id}:{n}"))
            .collect::<Vec<_>>()
            .join(";")
    }

    pub fn state_hash(&mut self) -> String {
        let mut s = String::new();
        for x in -16..=16 {
            for z in -16..=16 {
                for (y, &id) in self.column(x, z).iter().enumerate() {
                    if id != AIR {
                        s.push_str(&format!("{x},{y},{z},{id};"));
                    }
                }
            }
        }
        let wires = self.powered.iter().filter(|(x, _, _)| x.abs() <= 16).count();
        s.push_str(&format!(
            "{:.4},{:.4},{:.4},{:.2},{:.2},{:.1};wires={};inv={};time={};",
            self.x,
            self.y,
            self.z,
            self.yaw,
            self.pitch,
            self.health,
            wires,
            self.inv_str(),
            self.tick
        ));
        hash16(&sha256(s.as_bytes()))
    }

    pub fn entity_hash(&self) -> String {
        let mut s = String::new();
        let mut v: Vec<&Crawler> = self.mobs.iter().collect();
        v.sort_by(|a, b| a.id.cmp(&b.id));
        for m in v {
            s.push_str(&format!(
                "{};{:.4},{:.4},{:.4},{:.1},{:.1};",
                m.id, m.x, m.y, m.z, m.yaw, m.health
            ));
        }
        hash16(&sha256(s.as_bytes()))
    }

    pub fn tick_changes(&self) -> String {
        if self.all_changes[self.tick_from..].is_empty() {
            "none".to_string()
        } else {
            let mut v = self.all_changes[self.tick_from..].to_vec();
            v.sort();
            v.iter()
                .map(|(x, y, z, id)| format!("{x},{y},{z},{id}"))
                .collect::<Vec<_>>()
                .join(";")
        }
    }

    pub fn save(&self) -> Vec<u8> {
        let mut v = self.all_changes.clone();
        v.sort();
        let mut out = b"EFSAV1".to_vec();
        out.extend_from_slice(&self.tick.to_le_bytes());
        for f in [self.x, self.y, self.z, self.yaw, self.pitch, self.health] {
            out.extend_from_slice(&f.to_le_bytes());
        }
        out.extend_from_slice(&(v.len() as u32).to_le_bytes());
        for (x, y, z, id) in v {
            out.extend_from_slice(&(x as i32).to_le_bytes());
            out.extend_from_slice(&(y as i32).to_le_bytes());
            out.extend_from_slice(&(z as i32).to_le_bytes());
            out.extend_from_slice(&id.to_le_bytes());
        }
        out.extend_from_slice(&(self.inv.len() as u32).to_le_bytes());
        for (id, n) in &self.inv {
            out.extend_from_slice(&id.to_le_bytes());
            out.extend_from_slice(&(*n as u32).to_le_bytes());
        }
        out
    }

    pub fn x(&self) -> f64 {
        self.x
    }
    pub fn y(&self) -> f64 {
        self.y
    }
    pub fn z(&self) -> f64 {
        self.z
    }
    pub fn yaw(&self) -> f64 {
        self.yaw
    }
    pub fn pitch(&self) -> f64 {
        self.pitch
    }
    pub fn health(&self) -> f64 {
        self.health
    }

    pub fn worldgen_dump(&mut self) -> String {
        let mut s = String::new();
        if let Ok(coords) = std::fs::read_to_string("tests/worldgen_coords.txt") {
            for line in coords.lines() {
                let mut f = line.split(',');
                let (x, y, z) = (
                    f.next().unwrap().parse().unwrap(),
                    f.next().unwrap().parse().unwrap(),
                    f.next().unwrap().parse().unwrap(),
                );
                s.push_str(&format!("{},{},{},{}\n", x, y, z, self.block(x, y, z)));
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terrain_in_range() {
        for seed in [0u64, 1, 12345] {
            for x in -200..200 {
                for z in -200..200 {
                    let h = terrain_height(seed, x, z);
                    assert!((56..=78).contains(&h), "h={} out of range", h);
                }
            }
        }
    }

    #[test]
    fn sha_matches_known() {
        // sha256("abc")
        let d = sha256(b"abc");
        assert_eq!(&d[..4], &[0xba, 0x78, 0x16, 0xbf][..], "sha256 sanity");
    }
}
