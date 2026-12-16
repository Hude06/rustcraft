# SPEC — Rustcraft simulation core v4

Rustcraft is an original deterministic voxel sandbox. This file is the design
spec: the reference implementation (`ref/refcraft`) and the port
(`port/crates/rustcraft`) are both written against it, and the harness
(ref/HARNESS.md) diffs them. Every constant, formula and ordering rule here is
normative; if the two sides disagree, the spec wins. v3 adds caves, the
ashgrit block and three crafting recipes (§3, §12).

## 1. World

- Infinite horizontal plane, chunk = 16×16 columns, world height 128 (y 0..127).
- Blocks are u16 ids:
  - 0 air, 1 grass block, 2 dirt, 3 stone, 4 coal ore,
  - 5 oak log, 6 oak leaves, 7 moss block, 8 water, 9 redstone,
  - 10 gravel, 11 sand, 12 cobblestone, 13 oak planks, 14 glass, 15 lava,
  - 16 iron ore.
- All blocks except air and water are solid for collision.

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
- y == h: grass block (1)
- h-3 <= y < h: dirt (2)
- y < h-3: stone (3), except y < 8 and (x*31 + y*17 + z*7) % 5 == 0 →
  coal ore (4)

Ashgrit patches (v3): if `noise(seed ^ 0xA5C41700, x, z, 48) < 1200`, then
for y in h-2..=h, every grass block (1) or dirt (2) becomes gravel
(10). Ashgrit is solid like the blocks it replaces.

Caves (v3): after the fill and the ashgrit pass, and before trees, for
y in 4..=h-4: if `noise(seed ^ 0xC4E5B000, x + 3*y, z - 5*y, 40) > 1900`
then that cell becomes air. The carve never touches y < 4 or the top four
cells of the column, and never runs above ground.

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
- wires: `wires=N;` where N = powered emberwires with |x| <= 16 (§11)
- inventory: `inv=S;` where S is the sorted `id:count` list joined by `;`,
  or `-` when empty (§12)
- time: `time=t;`
- statehash = sha256 of the concatenation, first 16 hex chars.
- entityhash = sha256 over the sorted crawler dump (§9), first 16 hex chars;
  `sha256("")` prefix when there are no mobs.
- blockchanges: sorted `x,y,z,id` of blocks changed this tick, or `none`.

Trace line: `T<tick> <statehash> <blockchanges> <entityhash> <player>` where
`<player>` is `x,y,z,yaw,pitch,health,inv` (inv per above, `-` when empty).

## 6. Input tape ops (v1)

- `move` {dx, dz}: sets desired horizontal direction for this tick.
- `jump`: jump flag for this tick.
- `use` {x,y,z}: place moss block (7) at the target if air.
- `sprint`: double horizontal speed this tick (§4).
- `sneak`: halve horizontal speed this tick (§4).
- `attack` {x,y,z}: set the target block to air and add its id to the
  inventory (§12).
- `water` {x,y,z}: place water (8) at the target, level 8 (§10).
- `spark` {x,y,z}: place coal ore (4) at the target (§11).
- `craft` {recipe}: craft recipe `recipe` from the inventory (§12).
- `look`, `drop`, `sneak`, `chat`: recorded, no effect in v1.

## 7. Save format

`EFSAV1` magic, then u64 LE tick, then f64 LE x,y,z,yaw,pitch,health, then
u32 LE count of block changes and that many (i32 LE x, i32 LE y, i32 LE z,
u16 LE id) sorted, then u32 LE inventory count and that many (u16 LE id,
u32 LE count) sorted. Two sides with identical final state write identical
bytes; diff-save compares the files byte-for-byte.

## 8. Categories

- `worldgen`: seed, zero input, 200 ticks; compare chunk block hashes at the
  fixed coordinates in tests/worldgen_coords.txt.
- `physics`: movement tape; per-tick player state.
- `state`: full tape, full per-tick trace comparison.
- `save`: run the tape, compare save bytes.
- `mobs`: seed, zero input, 300 ticks; per-tick entity hash and player state.
- `fluids`: water tape, 200 ticks; per-tick block changes and state hash.
- `redstone`: spark tape, 150 ticks; powered-wire count in the state hash.
- `craft`: gather-and-craft tape, 300 ticks; inventory in the trace.
## 9. Mobs — ember crawlers

Two crawlers spawn deterministically from the seed. For `i` in 0..2:
`v = sm64(seed ^ 0x4D0B5000 ^ i).1`; x = -8 + v%17, z = -8 + (v>>17)%17,
y = height(x,z)+1; position (x+0.5, y, z+0.5), yaw 0, health 10.

A crawler is an AABB of width 0.6 and height 0.9. Per tick, after the player
step and before fluids/redstone are observed, each crawler (sorted by id):

1. vy -= 0.08, clamp vy >= -3.92.
2. Direction from yaw: dx = sin(yaw) * 0.06, dz = cos(yaw) * 0.06 (radians).
3. Move x by dx; if blocked, yaw = (yaw + 90) % 360.
4. Move y by vy; if blocked downward, vy = 0, grounded.
5. Move z by dz; if blocked, yaw = (yaw + 90) % 360.
6. Contact: if the player is within 1.0 (squared distance in x/z) and |dy| < 2,
   player health -= 1, floored at 0.

Entity dump for the entity hash: sorted by id, `id;x,y,z;yaw;health;` with
%.4f,%.4f,%.4f,%.1f,%.1f.

## 10. Fluids — water

Block id 8, water. Not solid. Placed by the `water` op at level 8 (a level
map keyed by coordinate; default 8).

Per tick, after the player step: collect every water cell in loaded columns
with |x|,|z| <= 24, sorted by (y descending, x, z). From that snapshot, for
each cell: if the cell below is air, the cell below becomes water at the same
level; else if level > 1, each horizontal neighbour that is air becomes water
at level-1. Apply all placements together (a cell already watered this tick is
not watered again).

## 11. Redstone — redstone

Block id 9, redstone. Placed by nothing in v1 tapes except worldgen-free
tests; powered by adjacency. An emberwire is powered if it is orthogonally
adjacent to an embercore (4), or adjacent to a powered emberwire (fixed point,
computed per tick over loaded columns within radius 24). The state hash
includes `wires=N` (powered wires with |x| <= 16).

## 12. Crafting and inventory

Inventory: a map of block id -> count, starting empty. `attack` adds the
broken block's id to the inventory. `craft {recipe}` consumes the ingredients
and adds the product iff every ingredient is present:

- recipe 0: 2 oak log + 1 moss block -> 1 oak leaves
- recipe 1: 3 stone -> 1 coal ore
- recipe 2: 2 grass block + 1 dirt -> 1 oak log
- recipe 3 (v3): 3 gravel + 1 dirt -> 1 stone
- recipe 4 (v3): 2 gravel + 1 oak leaves -> 1 moss block
- recipe 5 (v3): 2 coal ore + 1 moss block -> 1 redstone
- recipe 6 (v4): 1 oak log -> 4 oak planks
- recipe 7 (v4): 2 sand + 1 coal ore -> 1 glass
- recipe 8 (v4): 4 cobblestone -> 1 stone

The inventory appears in the state hash (`inv=`), the trace player field and
the save format (§5, §7).

## 13. v4 — new blocks, physics, crafting

New block ids (display names): 11 sand, 12 cobblestone, 13 oak planks,
14 glass, 15 lava, 16 iron ore. All solid except water/lava handling below.

Worldgen placement (after the v3 cave pass, before trees):
- Sand: if `noise(seed ^ 0x5A11D500, x, z, 40) < 1100`, for y in h-1..=h every
  grass block or dirt becomes sand.
- Cobblestone: if `noise(seed ^ 0x5B0B1200, x, z, 24) < 900`, for y in 12..=24
  every stone becomes cobblestone.
- Iron ore: for y in 4..12, stone with (x*13 + y*7 + z*11) % 9 == 0 becomes
  iron ore.
- Lava: for y in 0..6, stone with (x*5 + y*3 + z*17) % 11 == 0 becomes lava.
- Glass and oak planks are not in worldgen; they are craftable/placeable.

Physics v4 (§4 additions):
- Swimming: if the block at the player's feet is water, vy is damped (×0.8,
  clamped ≥ −0.8) and a jump input sets vy = 0.12 (swim up) instead of gravity.
- Sprint: op `sprint` doubles horizontal speed this tick.
- Sneak: op `sneak` halves horizontal speed this tick.
- Water flow (§10) spreads water down and sideways with bounded levels.

Crafting v3 (§12 additions): recipe 6 (1 oak log -> 4 oak planks), recipe 7
(2 sand + 1 coal ore -> 1 glass), recipe 8 (4 cobblestone -> 1 stone).
