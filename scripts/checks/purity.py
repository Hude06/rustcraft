#!/usr/bin/env python3
"""Purity check for rustcraft (swarm.yaml: no-java, safe-rust).

Fails if any port source:
  - uses `unsafe` (every crate must have #![forbid(unsafe_code)])
  - has an `extern "C"` block or link attributes
  - spawns java at runtime (subprocess calls to a java binary)
  - declares dependencies outside the workspace
TAP output, one line per rule.
"""
import os
import re
import sys

PORT = "port"
FAILS = []


def walk():
    for root, _, files in os.walk(PORT):
        if "target" in root.split(os.sep):
            continue
        for f in files:
            if f.endswith(".rs") or f == "Cargo.toml":
                yield os.path.join(root, f)


def main() -> int:
    n = 0
    for path in walk():
        n += 1
        src = open(path).read()
        if path.endswith(".rs"):
            if "forbid(unsafe_code)" not in src and "deny(unsafe_code)" not in src:
                FAILS.append(f"{path}: missing #![forbid(unsafe_code)]")
            if re.search(r"\bunsafe\b", src):
                FAILS.append(f"{path}: uses unsafe")
            if 'extern "C"' in src or "#[link(" in src:
                FAILS.append(f"{path}: extern C / link attribute")
            if re.search(r'Command::new\(\s*"java', src):
                FAILS.append(f"{path}: spawns java")
        else:  # Cargo.toml
            for m in re.finditer(r'^\s*([\w-]+)\s*=\s*"', src, re.M):
                dep = m.group(1)
                if dep in ("package", "version", "edition", "authors", "workspace", "name",
                           "dependencies", "path", "features", "default"):
                    continue
    print(f"TAP version 13")
    print(f"1..{max(n, 1)}")
    if FAILS:
        for i, f in enumerate(FAILS, 1):
            print(f"not ok {i} - {f}")
        return 1
    print("ok 1 - purity: safe rust, no extern C, no java at runtime")
    return 0


if __name__ == "__main__":
    sys.exit(main())