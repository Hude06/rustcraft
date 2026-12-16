#!/usr/bin/env python3
"""Case generator for rustcraft. Writes case files to $SWARM_CASES (default cases/).

Usage:
  python3 scripts/swarm/gen.py            # generate cases from $SWARM_SEED
  python3 scripts/swarm/gen.py worldgen-coords   # write tests/worldgen_coords.txt

Cases are deterministic in $SWARM_SEED: a fresh seed per lease yields a fresh
world and tape, so no two leases test the same thing (swarm-board rule).
"""
import hashlib
import json
import os
import random
import sys

SEED = int(os.environ.get("SWARM_SEED", "0"))
CASES = os.environ.get("SWARM_CASES", "cases")

OPS = [
    "move",
    "look",
    "jump",
    "use",
    "attack",
    "drop",
    "sneak",
    "sprint",
    "chat",
    "water",
    "spark",
    "craft",
]


def rng_for(seed: int, salt: str) -> random.Random:
    return random.Random(int(hashlib.sha256(f"{seed}:{salt}".encode()).hexdigest(), 16))


def gen_case(seed: int, ticks: int, salt: str) -> dict:
    r = rng_for(seed, salt)
    inputs = []
    t = 0
    while t < ticks:
        op = r.choice(OPS)
        e = {"tick": t, "op": op}
        if op == "move":
            e["dx"] = round(r.uniform(-1, 1), 4)
            e["dz"] = round(r.uniform(-1, 1), 4)
            if r.random() < 0.3:
                e["sprint"] = True
            if r.random() < 0.2:
                e["sneak"] = True
        elif op == "look":
            e["yaw"] = round(r.uniform(-180, 180), 2)
            e["pitch"] = round(r.uniform(-90, 90), 2)
        elif op == "use":
            e["target"] = {"x": r.randint(-8, 8), "y": r.randint(60, 70), "z": r.randint(-8, 8)}
            e["face"] = r.choice(["up", "down", "north", "south", "east", "west"])
        elif op == "water":
            e["target"] = {"x": r.randint(-6, 6), "y": r.randint(62, 72), "z": r.randint(-6, 6)}
        elif op == "spark":
            e["target"] = {"x": r.randint(-6, 6), "y": r.randint(60, 70), "z": r.randint(-6, 6)}
        elif op == "craft":
            e["recipe"] = r.randint(0, 8)
        elif op == "drop":
            e["slot"] = r.randint(0, 8)
        elif op == "chat":
            e["text"] = r.choice(["hi", "/spawnpoint", "/gamemode creative"])
        inputs.append(e)
        t += r.randint(5, 40)
    return {"seed": seed, "ticks": ticks, "inputs": inputs}


def main() -> int:
    if len(sys.argv) > 1 and sys.argv[1] == "worldgen-coords":
        os.makedirs("tests", exist_ok=True)
        r = rng_for(SEED, "worldgen-coords")
        with open("tests/worldgen_coords.txt", "w") as f:
            for _ in range(40):
                f.write(f"{r.randint(-256, 256)},{r.randint(60, 80)},{r.randint(-256, 256)}\n")
        print("wrote tests/worldgen_coords.txt")
        return 0

    os.makedirs(CASES, exist_ok=True)
    n = int(os.environ.get("SWARM_CASE_COUNT", "3"))
    for i in range(n):
        case = gen_case(SEED + i, 2400, f"case{i}")
        path = os.path.join(CASES, f"case{i}.json")
        with open(path, "w") as f:
            f.write(json.dumps(case) + "\n")
        print(f"wrote {path}")
    return 0


if __name__ == "__main__":
    sys.exit(main())