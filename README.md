# rustcraft

A Rust port of **Minecraft 1.16.5 single-player** that plays **exactly** the
same: given the same world seed and the same input tape it reaches the same
world state, tick for tick. The vanilla 1.16.5 server (pinned by SHA1, inside
the check image) is the answer key.

This is a [Swarm Board](https://swarm-board.dev) project: work is split into
tasks in [`swarm.yaml`](swarm.yaml) and every pull request is judged by checks
that compare the port with vanilla on freshly generated seeds and input tapes.

| path | what |
|---|---|
| `ref/HARNESS.md` | **the specification of the comparison**: case files, tick clock, traces, state hash |
| `ref/UPSTREAM.md` | the pinned vanilla 1.16.5 jars and assets (URLs + SHA1s) |
| `port/crates/rustcraft` | the engine |
| `port/crates/rustcraft-headless` | the test runner |
| `port/SUPPORTED` | categories the port claims to match; guarded against regressions |
| `scripts/swarm/` | case generator (`gen.py`), runner (`run.py`) |
| `scripts/checks/` | `purity.py` (safe Rust, no java), `regress.py`, `speed.py` |
| `docker/Dockerfile` | the check environment: Java 8, Rust, pinned jars SHA1-verified |

## Running a comparison locally

    docker build -t rustcraft-env docker/
    docker run --rm -v "$PWD":/work -w /work rustcraft-env sh -c '
      SWARM_SEED=123 python3 scripts/swarm/gen.py &&
      SWARM_OUT=ref-out  python3 scripts/swarm/run.py ref  state &&
      SWARM_OUT=port-out python3 scripts/swarm/run.py port state &&
      diff -r ref-out port-out'

Categories: `worldgen physics state save interop`.

## What is and isn't ported

In scope: the 1.16.5 single-player simulation — worldgen, physics, blocks,
items, mobs, fluids, redstone, dimensions, saves — and enough of the protocol
to prove interop against a local offline-mode vanilla server.

Out of scope: authentication (Mojang/Microsoft), online-mode servers, skins,
chat signing, the client renderer's pixel output (simulation state per tick is
the parity criterion), and any version other than 1.16.5 (protocol 754).

## Licence

MIT. No Mojang code, jar or asset is stored in this repository; the pinned
jars live in the check image only (Mojang EULA). The port is clean-room Rust
written against observed behaviour.