#![forbid(unsafe_code)]

//! refcraft — the reference implementation of ref/SPEC.md (Emberfall v1–v3).
//! Runs case files and emits per-tick traces + saves per ref/HARNESS.md.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::env;
use std::fs;
use std::path::PathBuf;

// ---------------------------------------------------------------- sha256

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    let bitlen = (data.len() as u64) * 8;
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bitlen.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v[7] = v[6];
            v[6] = v[5];
            v[5] = v[4];
            v[4] = v[3].wrapping_add(t1);
            v[3] = v[2];
            v[2] = v[1];
            v[1] = v[0];
            v[0] = t1.wrapping_add(t2);
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    let mut out = [0u8; 32];
    for i in 0..8 {
        out[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_be_bytes());
    }
    out
}

fn hex16(d: &[u8; 32]) -> String {
    d[..8].iter().map(|b| format!("{:02x}", b)).collect()
}

// ---------------------------------------------------------------- spec §2

const MIX1: u64 = 0x9E37_79B9_7F4A_7C15;
const MIX2: u64 = 0xD1B5_4A32_D192_ED03;

fn sm64(state: u64) -> (u64, u64) {
    let state = state.wrapping_add(MIX1);
    let mut z = state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (state, z ^ (z >> 31))
}

fn lattice(seed: u64, i: i64, j: i64) -> i64 {
    let (_, z) = sm64(
        seed ^ (i as u64).wrapping_mul(MIX1) ^ (j as u64).wrapping_mul(MIX2),
    );
    (z % 4096) as i64
}

fn noise(seed: u64, x: i64, z: i64, scale: i64) -> i64 {
    let ix = x.div_euclid(scale);
    let iz = z.div_euclid(scale);
    let fx = x - ix * scale;
    let fz = z - iz * scale;
    let v00 = lattice(seed, ix, iz);
    let v10 = lattice(seed, ix + 1, iz);
    let v01 = lattice(seed, ix, iz + 1);
    let v11 = lattice(seed, ix + 1, iz + 1);
    let ss = scale * scale;
    let a = v00 + (v10 - v00) * fx / ss;
    let b = v01 + (v11 - v01) * fx / ss;
    a + (b - a) * fz / ss
}

fn height(seed: u64, x: i64, z: i64) -> i64 {
    56 + noise(seed, x, z, 96) / 256 + noise(seed, x, z, 24) / 683
}

// ---------------------------------------------------------------- spec §3

const AIR: u16 = 0;
const TURF: u16 = 1;
const LOAM: u16 = 2;
const ROCK: u16 = 3;
const CORE: u16 = 4;
const BARK: u16 = 5;
const LEAF: u16 = 6;
const MOSS: u16 = 7;
const WATER: u16 = 8;
const WIRE: u16 = 9;
const ASHGRIT: u16 = 10;
pub const SAND: u16 = 11;
pub const COBBLE: u16 = 12;
pub const PLANKS: u16 = 13;
pub const GLASS: u16 = 14;
pub const LAVA: u16 = 15;
pub const IRON: u16 = 16;

fn column(seed: u64, x: i64, z: i64) -> [u16; 128] {
    let mut col = [AIR; 128];
    let h = height(seed, x, z);
    for y in 0..128usize {
        let y = y as i64;
        col[y as usize] = if y > h {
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
    if noise(seed ^ 0xA5C4_1700, x, z, 48) < 1200 {
        for dy in (h - 2)..=h {
            let y = dy as usize;
            if col[y] == TURF || col[y] == LOAM {
                col[y] = ASHGRIT;
            }
        }
    }
    // v3 §3: cave carve pass
    for y in 4..=(h - 4) {
        let cave = noise(seed ^ 0xC4E5_B000, x + 3 * y, z - 5 * y, 40);
        if cave > 1900 {
            col[y as usize] = AIR;
        }
    }
    // v4 §3: surface sand; cobble patches; iron ore deeper; lava pockets far down.
    if noise(seed ^ 0x5A11D500, x, z, 40) < 1100 {
        for dy in (h - 1)..=h {
            let y = dy as usize;
            if col[y] == TURF || col[y] == LOAM {
                col[y] = SAND;
            }
        }
    }
    if noise(seed ^ 0x5B0B1200, x, z, 24) < 900 {
        for y in 12..=24i64 {
            if col[y as usize] == ROCK {
                col[y as usize] = COBBLE;
            }
        }
    }
    for y in 4..12i64 {
        if col[y as usize] == ROCK && (x * 13 + y * 7 + z * 11) % 9 == 0 {
            col[y as usize] = IRON;
        }
    }
    for y in 0..6i64 {
        if col[y as usize] == ROCK && (x * 5 + y * 3 + z * 17) % 11 == 0 {
            col[y as usize] = LAVA;
        }
    }
    if h >= 60 {
        let (_, th) = sm64(
            seed ^ 0x7EE5_E5C0 ^ (x as u64).wrapping_mul(MIX1) ^ (z as u64).wrapping_mul(MIX2),
        );
        if th % 29 == 0 {
            let trunk = 4 + (th % 3) as i64;
            for dy in 1..=trunk {
                col[(h + dy) as usize] = BARK;
            }
            for dy in (trunk - 2)..=(trunk + 1) {
                for dx in -2..=2i64 {
                    for dz in -2..=2i64 {
                        if dx.abs() + dy.abs() + dz.abs() <= 4 {
                            let y = h + dy;
                            if col[y as usize] == AIR {
                                col[y as usize] = LEAF;
                            }
                        }
                    }
                }
            }
        }
    }
    col
}

// ---------------------------------------------------------------- world

struct World {
    seed: u64,
    cols: HashMap<(i64, i64), [u16; 128]>,
    changes: Vec<(i64, i64, i64, u16)>,
}

impl World {
    fn new(seed: u64) -> Self {
        World {
            seed,
            cols: HashMap::new(),
            changes: Vec::new(),
        }
    }

    fn col(&mut self, x: i64, z: i64) -> [u16; 128] {
        *self.cols.entry((x, z)).or_insert_with(|| column(self.seed, x, z))
    }

    fn get(&mut self, x: i64, y: i64, z: i64) -> u16 {
        if y < 0 || y >= 128 {
            return AIR;
        }
        self.col(x, z)[y as usize]
    }

    fn set(&mut self, x: i64, y: i64, z: i64, id: u16) {
        if y < 0 || y >= 128 {
            return;
        }
        let mut col = self.col(x, z);
        col[y as usize] = id;
        *self.cols.get_mut(&(x, z)).unwrap() = col;
        self.changes.push((x, y, z, id));
    }

    fn solid(&mut self, x: i64, y: i64, z: i64) -> bool {
        let id = self.get(x, y, z);
        id != AIR && id != WATER
    }
}

// ---------------------------------------------------------------- spec §4

const HW: f64 = 0.3; // player half width
const PH: f64 = 1.8; // player height
const SPEED: f64 = 0.1;
const GRAV: f64 = 0.08;
const JUMP: f64 = 0.42;
const TERM: f64 = -3.92;

// crawler (spec §9)
const CHW: f64 = 0.3;
const CHH: f64 = 0.9;
const CSPEED: f64 = 0.06;

fn blocked_axis(
    world: &mut World,
    pos: &mut [f64; 3],
    hw: f64,
    hh: f64,
    axis: u8,
    delta: f64,
) -> bool {
    if delta == 0.0 {
        return false;
    }
    let mut p = *pos;
    p[axis as usize] += delta;
    let mut hit = false;
    let mut best = p;
    let x0 = (p[0] - hw).floor() as i64;
    let x1 = (p[0] + hw).floor() as i64;
    let y0 = p[1].floor() as i64;
    let y1 = (p[1] + hh).floor() as i64;
    let z0 = (p[2] - hw).floor() as i64;
    let z1 = (p[2] + hw).floor() as i64;
    for bx in x0..=x1 {
        for by in y0..=y1 {
            for bz in z0..=z1 {
                if !world.solid(bx, by, bz) {
                    continue;
                }
                hit = true;
                let edge = match axis {
                    0 => {
                        if delta > 0.0 {
                            bx as f64 - hw
                        } else {
                            (bx + 1) as f64 + hw
                        }
                    }
                    1 => {
                        if delta > 0.0 {
                            by as f64 - hh
                        } else {
                            (by + 1) as f64
                        }
                    }
                    _ => {
                        if delta > 0.0 {
                            bz as f64 - hw
                        } else {
                            (bz + 1) as f64 + hw
                        }
                    }
                };
                let cur = best[axis as usize];
                best[axis as usize] = if delta > 0.0 { cur.min(edge) } else { cur.max(edge) };
            }
        }
    }
    if hit {
        *pos = best;
    }
    hit
}

struct Player {
    x: f64,
    y: f64,
    z: f64,
    yaw: f64,
    pitch: f64,
    vy: f64,
    health: f64,
    grounded: bool,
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

// ---------------------------------------------------------------- sim

struct Sim {
    world: World,
    p: Player,
    mobs: Vec<Crawler>,
    levels: HashMap<(i64, i64, i64), u8>,
    powered: HashSet<(i64, i64, i64)>,
    inv: BTreeMap<u16, u32>,
    tick: u64,
    tick_start: usize,
}

// recipes: (ingredients, product)
const RECIPES: [([(u16, u32); 2], usize, u16); 9] = [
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

impl Sim {
    fn new(seed: u64) -> Self {
        let h = height(seed, 0, 0);
        let mut mobs = Vec::new();
        for i in 0..2u64 {
            let (_, v) = sm64(seed ^ 0x4D0B_5000 ^ i);
            let x = -8 + (v % 17) as i64;
            let z = -8 + ((v >> 17) % 17) as i64;
            let y = height(seed, x, z) + 1;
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
        Sim {
            world: World::new(seed),
            p: Player {
                x: 0.5,
                y: (h + 1) as f64,
                z: 0.5,
                yaw: 0.0,
                pitch: 0.0,
                vy: 0.0,
                health: 20.0,
                grounded: true,
            },
            mobs,
            levels: HashMap::new(),
            powered: HashSet::new(),
            inv: BTreeMap::new(),
            tick: 0,
            tick_start: 0,
        }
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
        let mut keys: Vec<(i64, i64)> = self
            .world
            .cols
            .keys()
            .filter(|(x, z)| x.abs() <= 24 && z.abs() <= 24)
            .copied()
            .collect();
        keys.sort();
        let mut cells: Vec<(i64, i64, i64, u8)> = Vec::new();
        for (x, z) in keys {
            let col = self.world.cols[&(x, z)];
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
            if self.world.get(x, y - 1, z) == AIR {
                placed.push((x, y - 1, z, lvl));
            } else if lvl > 1 {
                for &(nx, nz) in &[(x - 1, z), (x + 1, z), (x, z - 1), (x, z + 1)] {
                    if self.world.get(nx, y, nz) == AIR {
                        placed.push((nx, y, nz, lvl - 1));
                    }
                }
            }
        }
        for (x, y, z, lvl) in placed {
            if self.world.get(x, y, z) == AIR {
                self.world.set(x, y, z, WATER);
                self.levels.insert((x, y, z), lvl);
            }
        }
    }

    fn step_redstone(&mut self) {
        let mut keys: Vec<(i64, i64)> = self
            .world
            .cols
            .keys()
            .filter(|(x, z)| x.abs() <= 24 && z.abs() <= 24)
            .copied()
            .collect();
        keys.sort();
        let mut wires: Vec<(i64, i64, i64)> = Vec::new();
        let mut cores: Vec<(i64, i64, i64)> = Vec::new();
        for (x, z) in keys {
            let col = self.world.cols[&(x, z)];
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
        for &(x, y, z) in &wires {
            for &(nx, ny, nz) in &[
                (x + 1, y, z),
                (x - 1, y, z),
                (x, y + 1, z),
                (x, y - 1, z),
                (x, y, z + 1),
                (x, y, z - 1),
            ] {
                if cores.contains(&(nx, ny, nz)) {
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
            let dx = rad.sin() * CSPEED;
            let dz = rad.cos() * CSPEED;
            self.mobs[i].vy -= GRAV;
            if self.mobs[i].vy < TERM {
                self.mobs[i].vy = TERM;
            }
            let mut pos = [self.mobs[i].x, self.mobs[i].y, self.mobs[i].z];
            if blocked_axis(&mut self.world, &mut pos, CHW, CHH, 0, dx) {
                self.mobs[i].yaw = (self.mobs[i].yaw + 90.0) % 360.0;
            }
            let vy = self.mobs[i].vy;
            let down = blocked_axis(&mut self.world, &mut pos, CHW, CHH, 1, vy);
            if blocked_axis(&mut self.world, &mut pos, CHW, CHH, 2, dz) {
                self.mobs[i].yaw = (self.mobs[i].yaw + 90.0) % 360.0;
            }
            self.mobs[i].x = pos[0];
            self.mobs[i].y = pos[1];
            self.mobs[i].z = pos[2];
            if down {
                self.mobs[i].vy = 0.0;
            }
            self.mobs[i].grounded = down;
            let ddx = self.p.x - self.mobs[i].x;
            let ddz = self.p.z - self.mobs[i].z;
            let ddy = self.p.y - self.mobs[i].y;
            if ddx * ddx + ddz * ddz < 1.0 && ddy.abs() < 2.0 {
                self.p.health = (self.p.health - 1.0).max(0.0);
            }
        }
    }

    fn step(&mut self, inputs: &[Input]) {
        self.tick_start = self.world.changes.len();
        let mut dx = 0.0;
        let mut dz = 0.0;
        let mut jump = false;
        let mut sprint = false;
        let mut sneak = false;
        for inp in inputs {
            if inp.tick != self.tick {
                continue;
            }
            match inp.op.as_str() {
                "move" => {
                    dx = inp.dx.unwrap_or(0.0);
                    dz = inp.dz.unwrap_or(0.0);
                }
                "jump" => jump = true,
                "sprint" => sprint = true,
                "sneak" => sneak = true,
                "use" => {
                    if let Some(t) = &inp.target {
                        if self.world.get(t.0, t.1, t.2) == AIR {
                            self.world.set(t.0, t.1, t.2, MOSS);
                        }
                    }
                }
                "attack" => {
                    if let Some(t) = &inp.target {
                        let id = self.world.get(t.0, t.1, t.2);
                        if id != AIR {
                            self.world.set(t.0, t.1, t.2, AIR);
                            self.levels.remove(&(t.0, t.1, t.2));
                            *self.inv.entry(id).or_insert(0) += 1;
                        }
                    }
                }
                "water" => {
                    if let Some(t) = &inp.target {
                        self.world.set(t.0, t.1, t.2, WATER);
                        self.levels.insert((t.0, t.1, t.2), 8);
                    }
                }
                "spark" => {
                    if let Some(t) = &inp.target {
                        self.world.set(t.0, t.1, t.2, CORE);
                    }
                }
                "craft" => {
                    if let Some(r) = inp.recipe {
                        self.craft(r as usize);
                    }
                }
                _ => {}
            }
        }
        if jump && self.p.grounded {
            self.p.vy = JUMP;
        }
        // v4 §4: swimming in water; sprint/sneak scale horizontal speed.
        let in_water = self.world.get(
            self.p.x.floor() as i64,
            self.p.y.floor() as i64,
            self.p.z.floor() as i64,
        ) == WATER;
        if in_water {
            self.p.vy *= 0.8;
            if self.p.vy < -0.8 {
                self.p.vy = -0.8;
            }
            if jump {
                self.p.vy = 0.12;
            }
        } else {
            self.p.vy -= GRAV;
            if self.p.vy < TERM {
                self.p.vy = TERM;
            }
        }
        let mul = if sprint { 2.0 } else if sneak { 0.5 } else { 1.0 };
        let len = (dx * dx + dz * dz).sqrt();
        let (mut hx, mut hz) = (0.0, 0.0);
        if len > 1.0 {
            hx = dx / len * SPEED * mul;
            hz = dz / len * SPEED * mul;
        } else {
            hx = dx * SPEED * mul;
            hz = dz * SPEED * mul;
        }
        let mut pp = [self.p.x, self.p.y, self.p.z];
        blocked_axis(&mut self.world, &mut pp, HW, PH, 0, hx);
        let vy = self.p.vy;
        let falling = vy < 0.0;
        let impact = -vy;
        let down = blocked_axis(&mut self.world, &mut pp, HW, PH, 1, vy);
        blocked_axis(&mut self.world, &mut pp, HW, PH, 2, hz);
        self.p.x = pp[0];
        self.p.y = pp[1];
        self.p.z = pp[2];
        if down {
            self.p.vy = 0.0;
        }
        self.p.grounded = down;
        if down && falling && impact > 1.2 {
            self.p.health -= ((impact - 1.2) * 4.0).floor();
            if self.p.health < 0.0 {
                self.p.health = 0.0;
            }
        }
        self.step_fluids();
        self.step_redstone();
        self.step_mobs();
        self.tick += 1;
    }

    fn inv_str(&self) -> String {
        if self.inv.is_empty() {
            return "-".into();
        }
        self.inv
            .iter()
            .map(|(id, n)| format!("{}:{}", id, n))
            .collect::<Vec<_>>()
            .join(";")
    }

    fn statehash(&mut self) -> String {
        let mut s = String::new();
        for x in -16..=16i64 {
            for z in -16..=16i64 {
                let col = self.world.col(x, z);
                for (y, &id) in col.iter().enumerate() {
                    if id != AIR {
                        s.push_str(&format!("{},{},{},{};", x, y, z, id));
                    }
                }
            }
        }
        let wires = self
            .powered
            .iter()
            .filter(|(x, _, _)| x.abs() <= 16)
            .count();
        let p = &self.p;
        s.push_str(&format!(
            "{:.4},{:.4},{:.4},{:.2},{:.2},{:.1};wires={};inv={};time={};",
            p.x,
            p.y,
            p.z,
            p.yaw,
            p.pitch,
            p.health,
            wires,
            self.inv_str(),
            self.tick
        ));
        hex16(&sha256(s.as_bytes()))
    }

    fn entityhash(&self) -> String {
        let mut s = String::new();
        let mut v: Vec<&Crawler> = self.mobs.iter().collect();
        v.sort_by(|a, b| a.id.cmp(&b.id));
        for m in v {
            s.push_str(&format!(
                "{};{:.4},{:.4},{:.4},{:.1},{:.1};",
                m.id, m.x, m.y, m.z, m.yaw, m.health
            ));
        }
        hex16(&sha256(s.as_bytes()))
    }

    fn changes_str(&self) -> String {
        if self.world.changes[self.tick_start..].is_empty() {
            return "none".into();
        }
        let mut v = self.world.changes[self.tick_start..].to_vec();
        v.sort();
        v.iter()
            .map(|(x, y, z, id)| format!("{},{},{},{}", x, y, z, id))
            .collect::<Vec<_>>()
            .join(";")
    }

    fn save(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"EFSAV1");
        out.extend_from_slice(&self.tick.to_le_bytes());
        for v in [&self.p.x, &self.p.y, &self.p.z, &self.p.yaw, &self.p.pitch, &self.p.health] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        let mut v = self.world.changes.clone();
        v.sort();
        out.extend_from_slice(&(v.len() as u32).to_le_bytes());
        for (x, y, z, id) in &v {
            out.extend_from_slice(&(*x as i32).to_le_bytes());
            out.extend_from_slice(&(*y as i32).to_le_bytes());
            out.extend_from_slice(&(*z as i32).to_le_bytes());
            out.extend_from_slice(&id.to_le_bytes());
        }
        out.extend_from_slice(&(self.inv.len() as u32).to_le_bytes());
        for (id, n) in &self.inv {
            out.extend_from_slice(&id.to_le_bytes());
            out.extend_from_slice(&(*n as u32).to_le_bytes());
        }
        out
    }
}

// ---------------------------------------------------------------- cases

#[derive(Debug, Clone)]
struct Input {
    tick: u64,
    op: String,
    dx: Option<f64>,
    dz: Option<f64>,
    target: Option<(i64, i64, i64)>,
    recipe: Option<u64>,
}

struct Case {
    seed: u64,
    ticks: u64,
    inputs: Vec<Input>,
}

fn load_cases(dir: &PathBuf) -> Vec<Case> {
    let mut paths: Vec<_> = fs::read_dir(dir)
        .expect("cannot read cases dir")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))
        .collect();
    paths.sort();
    let mut cases = Vec::new();
    for p in paths {
        let text = fs::read_to_string(&p).expect("read case");
        for line in text.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let v: serde_json::Value = serde_json::from_str(line).expect("case json");
            let inputs = v["inputs"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|i| {
                            Some(Input {
                                tick: i["tick"].as_u64()?,
                                op: i["op"].as_str()?.to_string(),
                                dx: i["dx"].as_f64(),
                                dz: i["dz"].as_f64(),
                                target: i["target"].as_object().map(|t| {
                                    (
                                        t["x"].as_i64().unwrap_or(0),
                                        t["y"].as_i64().unwrap_or(0),
                                        t["z"].as_i64().unwrap_or(0),
                                    )
                                }),
                                recipe: i["recipe"].as_u64(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            cases.push(Case {
                seed: v["seed"].as_u64().expect("seed") as i64 as u64,
                ticks: v["ticks"].as_u64().expect("ticks"),
                inputs,
            });
        }
    }
    cases
}

fn main() {
    let mut category = None;
    let mut cases_dir = PathBuf::from(env::var("SWARM_CASES").unwrap_or_else(|_| "cases".into()));
    let mut out = PathBuf::from(env::var("SWARM_OUT").unwrap_or_else(|_| "out".into()));
    let mut smoke = false;
    let mut args = env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--category" => category = args.next(),
            "--cases" => cases_dir = PathBuf::from(args.next().expect("--cases value")),
            "--out" => out = PathBuf::from(args.next().expect("--out value")),
            "--smoke" => smoke = true,
            _ => {}
        }
    }
    let category = category.expect("--category");
    let cases = load_cases(&cases_dir);
    fs::create_dir_all(&out).ok();
    for (i, case) in cases.iter().enumerate() {
        let mut sim = Sim::new(case.seed);
        let n = if smoke {
            100
        } else {
            match category.as_str() {
                "worldgen" => 200,
                "mobs" => 300,
                "fluids" => 200,
                "redstone" => 150,
                "craft" => 300,
                _ => case.ticks,
            }
        };
        let mut trace = String::new();
        for t in 0..n {
            let tick_inputs: Vec<Input> = case
                .inputs
                .iter()
                .filter(|inp| inp.tick == t)
                .cloned()
                .collect();
            sim.step(&tick_inputs);
            trace.push_str(&format!(
                "T{} {} {} {} {:.4},{:.4},{:.4},{:.2},{:.2},{:.1},{}\n",
                t,
                sim.statehash(),
                sim.changes_str(),
                sim.entityhash(),
                sim.p.x,
                sim.p.y,
                sim.p.z,
                sim.p.yaw,
                sim.p.pitch,
                sim.p.health,
                sim.inv_str()
            ));
        }
        fs::write(out.join(format!("case{}.trace", i)), trace).expect("write trace");
        if category == "save" {
            fs::write(out.join(format!("case{}.save", i)), sim.save()).expect("write save");
        }
        if category == "worldgen" {
            let mut wg = String::new();
            if let Ok(coords) = fs::read_to_string("tests/worldgen_coords.txt") {
                for line in coords.lines() {
                    let mut it = line.split(',');
                    let x: i64 = it.next().unwrap().parse().unwrap();
                    let y: i64 = it.next().unwrap().parse().unwrap();
                    let z: i64 = it.next().unwrap().parse().unwrap();
                    wg.push_str(&format!("{},{},{},{}\n", x, y, z, sim.world.get(x, y, z)));
                }
            }
            fs::write(out.join("worldgen.txt"), wg).expect("write worldgen");
        }
    }
    eprintln!("refcraft: ran {} case(s), category {}", cases.len(), category);
}
