#!/usr/bin/env python3
"""Speed check (swarm.yaml: not-slower, required: false). Median wall time of
the port on a fixed run set must be <= the vanilla server's on the same
machine. Ratio <= 1.0, no margin."""
import os
import statistics
import subprocess
import time

RUNS = int(os.environ.get("SPEED_RUNS", "5"))


def median_time(binpath: str, cat: str) -> float:
    ts = []
    for _ in range(RUNS):
        t0 = time.time()
        subprocess.run([binpath, "--category", cat, "--cases", "cases", "--out", "out/speed"],
                       check=True)
        ts.append(time.time() - t0)
    return statistics.median(ts)


def main() -> int:
    print("TAP version 13\n1..1")
    ref = median_time(os.environ.get("RUSTCRAFT_REF", "ref/refcraft/target/release/refcraft"), "state")
    port = median_time(os.environ.get("RUSTCRAFT_PORT", "port/target/release/rustcraft-headless"), "state")
    ratio = port / ref
    if ratio <= 1.0:
        print(f"ok 1 - speed: port {port:.2f}s <= ref {ref:.2f}s (ratio {ratio:.2f})")
        return 0
    print(f"not ok 1 - speed: port {port:.2f}s > ref {ref:.2f}s (ratio {ratio:.2f})")
    return 1


if __name__ == "__main__":
    sys.exit(main())