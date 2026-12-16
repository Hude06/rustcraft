#!/usr/bin/env python3
"""Runner for rustcraft. Runs one side (ref|port) over one category and writes
traces to $SWARM_OUT. A check passes iff ref-out and port-out are identical.

The ref side is ref/refcraft, the reference implementation of ref/SPEC.md.

Usage:
  python3 scripts/swarm/run.py ref  state
  python3 scripts/swarm/run.py port state
  python3 scripts/swarm/run.py port state --smoke   # short tape, for skeleton tasks

Categories (ref/HARNESS.md §6): worldgen physics state save.
"""
import os
import subprocess
import sys

OUT = os.environ.get("SWARM_OUT", "out")
CASES = os.environ.get("SWARM_CASES", "cases")

REF_BIN = os.environ.get("RUSTCRAFT_REF", "ref/refcraft/target/release/refcraft").split()
PORT_BIN = os.environ.get("RUSTCRAFT_PORT", "port/target/release/rustcraft-headless").split()

VALID = {"worldgen", "physics", "state", "save", "mobs", "fluids", "redstone", "craft"}


def main() -> int:
    if len(sys.argv) < 3:
        print("usage: run.py <ref|port> <worldgen|physics|state|save|mobs|fluids|redstone|craft> [--smoke]", file=sys.stderr)
        return 2
    side, cat = sys.argv[1], sys.argv[2]
    smoke = "--smoke" in sys.argv
    if side not in ("ref", "port"):
        print(f"unknown side {side}", file=sys.stderr)
        return 2
    if cat not in VALID:
        print(f"unknown category {cat}", file=sys.stderr)
        return 2

    outdir = os.path.join(OUT, f"{side}-{cat}")
    os.makedirs(outdir, exist_ok=True)
    binpath = REF_BIN if side == "ref" else PORT_BIN
    if not os.path.exists(binpath[0]):
        print(f"{side} binary not built yet: {binpath[0]}", file=sys.stderr)
        print("ref side: task harness-ref. port side: task port-skeleton.", file=sys.stderr)
        return 1

    cmd = binpath + ["--category", cat, "--cases", CASES, "--out", outdir]
    if smoke:
        cmd += ["--smoke"]
    r = subprocess.run(cmd)
    if r.returncode != 0:
        print(f"{side} {cat} failed with exit {r.returncode}", file=sys.stderr)
    return r.returncode


if __name__ == "__main__":
    sys.exit(main())