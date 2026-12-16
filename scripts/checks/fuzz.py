#!/usr/bin/env python3
"""Fuzz check: stress determinism across many seeds and tapes.

For each seed in a range, regenerate case files into a temp dir, run the ref
and port binaries for the state/mobs/craft categories, and diff the outputs.
Prints TAP (ok/not ok per seed); exits nonzero on any mismatch.

Env:
  SWARM_FUZZ_BASE   first seed (default 0)
  SWARM_FUZZ_SEEDS  number of consecutive seeds (default 5)
  RUSTCRAFT_REF / RUSTCRAFT_PORT  binary overrides (as in scripts/swarm/run.py)
"""
import json
import os
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
REF = os.environ.get("RUSTCRAFT_REF", "ref/refcraft/target/release/refcraft")
PORT = os.environ.get("RUSTCRAFT_PORT", "port/target/release/rustcraft-headless")
CATEGORIES = ["state", "mobs", "craft"]
# Fuzz uses a shortened tape so many seeds fit in a reasonable time; the tape
# content (ops/seed) is still fully exercised, just over fewer ticks.
FUZZ_TICKS = int(os.environ.get("SWARM_FUZZ_TICKS", "400"))


def run_side(binary, category, cases, out):
    env = dict(os.environ, SWARM_CASES=cases, SWARM_OUT=out)
    return subprocess.run(
        [binary, "--category", category, "--cases", cases, "--out", out],
        cwd=ROOT,
        env=env,
        capture_output=True,
    )


def diff_dirs(a, b):
    r = subprocess.run(["diff", "-r", a, b], cwd=ROOT, capture_output=True)
    return r.returncode == 0, r.stdout.decode(errors="replace")


def main() -> int:
    base = int(os.environ.get("SWARM_FUZZ_BASE", "0"))
    n = int(os.environ.get("SWARM_FUZZ_SEEDS", "5"))
    print("TAP version 13")
    print(f"1..{n}")
    rc = 0
    for i in range(n):
        seed = base + i
        with tempfile.TemporaryDirectory() as tmp:
            cases = os.path.join(tmp, "cases")
            os.makedirs(cases)
            gen = subprocess.run(
                ["python3", "scripts/swarm/gen.py"],
                cwd=ROOT,
                env=dict(
                    os.environ,
                    SWARM_SEED=str(seed),
                    SWARM_CASES=cases,
                    SWARM_CASE_COUNT="1",
                ),
                capture_output=True,
            )
            if gen.returncode != 0:
                print(f"not ok {i + 1} - seed {seed}: gen failed: {gen.stderr.decode()}")
                rc = 1
                continue
            # shorten the tape in the temp dir (do not touch cases/ source)
            for name in os.listdir(cases):
                p = os.path.join(cases, name)
                with open(p) as fh:
                    case = json.load(fh)
                case["ticks"] = min(case.get("ticks", FUZZ_TICKS), FUZZ_TICKS)
                case["inputs"] = [x for x in case.get("inputs", []) if x["tick"] < case["ticks"]]
                with open(p, "w") as fh:
                    json.dump(case, fh)
            ok = True
            detail = ""
            for cat in CATEGORIES:
                ro = os.path.join(tmp, f"ref-{cat}")
                po = os.path.join(tmp, f"port-{cat}")
                r1 = run_side(REF, cat, cases, ro)
                r2 = run_side(PORT, cat, cases, po)
                if r1.returncode or r2.returncode:
                    ok = False
                    detail = f"{cat}: exit ref={r1.returncode} port={r2.returncode}"
                    break
                same, out = diff_dirs(ro, po)
                if not same:
                    ok = False
                    detail = f"{cat}: {out.splitlines()[0] if out.splitlines() else 'diff'}"
                    break
            if ok:
                print(f"ok {i + 1} - seed {seed}: state/mobs/craft identical")
            else:
                print(f"not ok {i + 1} - seed {seed}: {detail}")
                rc = 1
    return rc


if __name__ == "__main__":
    sys.exit(main())
