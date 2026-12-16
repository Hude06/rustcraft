# SPEC — Emberfall simulation core v1

Emberfall is an original deterministic voxel sandbox. This file is the design
spec: the reference implementation (`ref/refcraft`) and the port
(`port/crates/rustcraft`) are both written against it, and the harness
(ref/HARNESS.md) diffs them. Every constant, formula and ordering rule here is
normative; if the two sides disagree, the spec wins.

## 1. World

- Infinite horizontal plane, chunk = 16×16 columns, world height 128 (y 0..127).
- Blocks are u16 ids:
  - 0 air, 1 ashen turf, 2 ember loam, 3 deeprock, 4 embercore,
  - 5 emberbark, 6 glowleaf, 7 glowmoss.
- All blocks except air are solid for collision.

## 2. Deterministic randomness

`sm64` (splitmix64), the only PRNG primitive:

```
fn sm64(state: u64) -> (u64, u64) {
    state = state.wrapping_add(0x9E3779B97F4A7C15);
    let mut z = state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
    (state, z ^ (z >> 31))
}
```

`lattice(seed, i, j) = sm64(seed ^ i.wrapping_mul(0x9E3779B97F4A7C15)
^ j.wrapping_mul(0xD1B54A32D192ED03)).1 % 4096`

## 3. Terrain

`noise(seed, x, z, scale)` — integer value noise, all arithmetic in i64:

```
ix = floor_div(x, scale);  fx = x - ix*scale        // fx in 0..scale-1
v00 = lattice(seed, ix,     iz);      v10 = lattice(seed, ix+1, iz)
v01 = lattice(seed, ix,     iz+1);    v11 = lattice(seed, ix+1, iz+1)
tx = fx; ty = fz (same for z)
a = v00 + ((v10 - v00) * tx) / (scale*scale)
b = v01 + ((v11 - v01) * tx) / (scale*scale)
v = a  + ((b - a) * ty) / (scale*scale)
```

(`floor_div` and `/` are Euclidean-style integer division truncating toward
negative infinity for the numerator sign handling; both sides implement the
same helper and unit-test it.)

`height(x, z) = 56 + noise(seed, x, z, 96)/256 + noise(seed, x, z, 24)/683`
(integer division). Range 56..78.

Column fill, for y in 0..128:

- y > h: air
- y == h: ashen turf (1)
- h-3 <= y < h: ember loam (2)
- y < h-3: deeprock (3), except y < 8 and (x*31 + y*17 + z*7) % 5 == 0 →
  embercore (4)

Trees: `th = sm64(seed ^ 0x7REES_ALT).1` — concretely
`sm64(seed ^ 0x7EE5E5C0 ^ (x as u64).wrapping_mul(0x9E3779B97F4A7C15)
^ (z as u64).wrapping_mul(0xD1B54A32D192ED03)).1`. If `th % 29 == 0` and
`h >= 60`: trunk of `4 + th % 3` emberbark (5) at y = h+1..h+trunk_h; leaves
(glowleaf, 6) at every (dx,dy,dz) with -2<=dx,dz<=2, dy in
trunk_h-2..=trunk_h+1, |dx|+|dy|+|dz| <= 4, overwriting air only.

## 4. Player and physics

- AABB: width 0.6, height 1.8. Spawn at (0.5, height(0,0)+1, 0.5), yaw 0,
  pitch 0, health 20.0.
- Per tick, in this exact order:
  1. Apply inputs whose `tick == t` (see §6).
  2. If jump input this tick and grounded: vy = 0.42.
  3. vy -= 0.08; clamp vy >= -3.92.
  4. Horizontal velocity: (dx, dz) normalized (if length > 1) × 0.1.
  5. Move axis-by-axis in order x, y, z; each axis: tentative position, then
     resolve penetration against solid blocks (standard AABB push-out along
     that axis only, most restrictive edge along the move direction). If the
     y-move is blocked, set vy = 0. Grounded = a downward y-move was blocked
     this tick.
  6. Fall damage: on the tick a downward move is blocked, impact = -vy before
     clamping to the move; if impact > 1.2, health -= floor((impact - 1.2)
     * 4). Health floors at 0.
- f64 arithmetic, IEEE-754, same operation order on both sides.

## 5. Trace hashing

Per tick t, after the step:

- blocks: every non-air block with |x| <= 16 and |z| <= 16, sorted by
  (x, y, z), as `x,y,z,id;`
- player: `x,y,z,yaw,pitch,health` quantised %.4f,%.4f,%.4f,%.2f,%.2f,%.1f
- time: `time=t;`
- statehash = sha256 of the concatenation, first 16 hex chars.
- entityhash = sha256("") first 16 hex chars (v1 has no entities).
- blockchanges: sorted `x,y,z,id` of blocks changed this tick, or `none`.

Trace line: `T<tick> <statehash> <blockchanges> <entityhash> <player>`.

## 6. Input tape ops (v1)

- `move` {dx, dz}: sets desired horizontal direction for this tick.
- `jump`: jump flag for this tick.
- `use` {x,y,z}: place glowmoss (7) at the target if air.
- `attack` {x,y,z}: set the target block to air.
- `look`, `drop`, `sneak`, `chat`: recorded, no effect in v1.

## 7. Save format

`EFSAV1` magic, then u64 LE tick, then f64 LE x,y,z,yaw,pitch,health, then
u32 LE count of block changes and that many (i32 LE x, i32 LE y, i32 LE z,
u16 LE id) sorted. Two sides with identical final state write identical
bytes; diff-save compares the files byte-for-byte.

## 8. Categories

- `worldgen`: seed, zero input, 200 ticks; compare chunk block hashes at the
  fixed coordinates in tests/worldgen_coords.txt.
- `physics`: movement tape; per-tick player state.
- `state`: full tape, full per-tick trace comparison.
- `save`: run the tape, compare save bytes.