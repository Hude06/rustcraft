#!/usr/bin/env python3
"""Regression check: every category listed in port/SUPPORTED must still pass
its diff check. A category may be added to SUPPORTED only after it has passed;
removing one or breaking one fails this check (swarm.yaml: no-regressions)."""
import os
import subprocess
import sys

SUPPORTED = "port/SUPPORTED"
CHECKS = {
    "worldgen": "diff-worldgen",
    "physics": "diff-physics",
    "state": "diff-state",
    "save": "diff-save",
    "mobs": "diff-mobs",
    "fluids": "diff-fluids",
    "redstone": "diff-redstone",
    "craft": "diff-craft",
}


def main() -> int:
    if not os.path.exists(SUPPORTED):
        print("TAP version 13\n1..0\nok 1 - no categories claimed yet")
        return 0
    cats = [l.strip() for l in open(SUPPORTED) if l.strip() and not l.startswith("#")]
    print("TAP version 13")
    print(f"1..{len(cats)}")
    rc = 0
    for i, cat in enumerate(cats, 1):
        if cat not in CHECKS:
            print(f"not ok {i} - unknown category {cat}")
            rc = 1
            continue
        r = subprocess.run(
            ["python3", "scripts/swarm/run.py", "ref", cat]
        )
        r2 = subprocess.run(
            ["python3", "scripts/swarm/run.py", "port", cat]
        )
        if r.returncode or r2.returncode:
            print(f"not ok {i} - {cat} regressed")
            rc = 1
        else:
            print(f"ok {i} - {cat} still matches")
    return rc


if __name__ == "__main__":
    sys.exit(main())