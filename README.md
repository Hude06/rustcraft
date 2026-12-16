# rustcraft (Emberfall)

An original deterministic voxel sandbox, **Emberfall**, developed against a
[Swarm Board](https://swarm-board.dev)-style manifest. The design spec
(`ref/SPEC.md`) is normative; `ref/refcraft` is a second implementation written
directly against the spec text, and the port in `port/` is diffed against it.
Same seed + same input tape ⇒ byte-identical traces, tick for tick. No Java, no
network, no wall-clock: everything runs locally and deterministically.

| path | what |
|---|---|
| `ref/SPEC.md` | **the normative design spec** (worldgen, physics, blocks, saves) |
| `ref/HARNESS.md` | the comparison harness: case files, tick clock, traces, state hash |
| `ref/refcraft` | reference implementation of the spec (the answer key) |
| `port/crates/rustcraft` | the port's engine |
| `port/crates/rustcraft-headless` | the port's test runner |
| `port/SUPPORTED` | categories the port claims to match; guarded against regressions |
| `scripts/swarm/` | case generator (`gen.py`), runner (`run.py`) |
| `scripts/checks/` | `purity.py` (safe Rust, no Java), `regress.py`, `speed.py` |
| `scripts/check.sh` | build + generate + diff + purity, in one shot |

## Running a comparison locally

    export PATH="$HOME/.cargo/bin:$PATH"
    cargo build --release --manifest-path ref/refcraft/Cargo.toml
    cargo build --release --manifest-path port/Cargo.toml
    python3 scripts/swarm/gen.py
    python3 scripts/swarm/run.py ref  state
    python3 scripts/swarm/run.py port state
    diff -r out/ref-state out/port-state

or just `bash scripts/check.sh`.

Categories: `worldgen physics state save mobs fluids redstone craft`. A check
passes iff the reference output and the port output are byte-identical.
`scripts/checks/fuzz.py` runs the same diff over several random seeds.

## Playing the game

    cargo run -p emberfall-app

Opens an 800×450 window. Controls: **WASD** move, **Space** jump, **click** to
grab the mouse and look, **left click** mine the targeted block, **right
click** place the selected block, **1–9** pick a hotbar slot, **Esc** release
the cursor. The world seed defaults to `1234`; override with
`EMBERFALL_SEED=<n>`. Set `EMBERFALL_DUMP=1` to write the framebuffer to
`/tmp/emberfall.pgm` (useful headless, e.g. under Xvfb).

## What is and isn't in scope

In scope (v1+v2): value-noise terrain with trees, fixed-tick player physics
with AABB collision and fall damage, block use/attack, mobs, fluids, redstone
and crafting, the `EFSAV1` save format, and a playable windowed front-end
(`app/`) with mining, placing and a hotbar.

Out of scope: multiplayer/auth, launchers, and any rendering beyond the
simulation state (the per-tick trace is the parity criterion).

## Licence

MIT. Clean-room Rust written against `ref/SPEC.md`; no third-party assets.
