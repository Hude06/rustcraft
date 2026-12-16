#!/usr/bin/env bash
# Build + smoke-check the Emberfall harness on this machine.
set -e
cd "$(dirname "$0")/.."
cargo build --release --manifest-path ref/refcraft/Cargo.toml
cargo build --release --manifest-path port/Cargo.toml
python3 scripts/swarm/gen.py
python3 scripts/swarm/run.py ref state
python3 scripts/swarm/run.py port state
diff -r out/ref-state out/port-state && echo "STATE DIFF OK"
python3 scripts/swarm/run.py ref worldgen
python3 scripts/swarm/run.py port worldgen
diff -r out/ref-worldgen out/port-worldgen && echo "WORLDGEN DIFF OK"
python3 scripts/checks/purity.py