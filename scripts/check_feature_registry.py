#!/usr/bin/env python3
"""Validate docs/platform/feature-registry.tsv against the repository.

Rules:
- Header and status values must match the schema below.
- IDs are unique.
- Every evidence path (semicolon-separated, repo-relative) must exist.
- A row with status `done` must list at least one evidence path.
- `partial` rows should list evidence; missing evidence is a warning.

Exit status 1 when any error is found. Run from any directory:
    python3 scripts/check_feature_registry.py
"""
from __future__ import annotations

import sys
from collections import Counter, defaultdict
from pathlib import Path

HEADER = ["id", "track", "capability", "status", "evidence", "hermes_ref", "notes"]
STATUSES = {"done", "partial", "missing", "deferred"}

ROOT = Path(__file__).resolve().parent.parent
REGISTRY = ROOT / "docs" / "platform" / "feature-registry.tsv"


def main() -> int:
    if not REGISTRY.is_file():
        print(f"error: registry not found: {REGISTRY}")
        return 1

    lines = REGISTRY.read_text(encoding="utf-8").splitlines()
    errors: list[str] = []
    warnings: list[str] = []

    if not lines or lines[0].split("\t") != HEADER:
        errors.append(f"header must be: {chr(9).join(HEADER)}")
        header_ok = False
    else:
        header_ok = True

    seen_ids: set[str] = set()
    per_track: dict[str, Counter] = defaultdict(Counter)
    rows = 0

    for number, line in enumerate(lines[1:], start=2):
        if not line.strip():
            continue
        cells = line.split("\t")
        if len(cells) != len(HEADER):
            errors.append(f"line {number}: expected {len(HEADER)} columns, got {len(cells)}")
            continue
        row = dict(zip(HEADER, cells))
        rows += 1
        rid, status = row["id"], row["status"]

        if rid in seen_ids:
            errors.append(f"line {number}: duplicate id {rid}")
        seen_ids.add(rid)

        if status not in STATUSES:
            errors.append(f"line {number} ({rid}): status '{status}' not in {sorted(STATUSES)}")

        per_track[row["track"]][status] += 1

        evidence = [e.strip() for e in row["evidence"].split(";") if e.strip()]
        if status == "done" and not evidence:
            errors.append(f"line {number} ({rid}): status done needs evidence")
        if status == "partial" and not evidence:
            warnings.append(f"line {number} ({rid}): partial without evidence")

        for path in evidence:
            if not (ROOT / path).exists():
                errors.append(f"line {number} ({rid}): evidence path not found: {path}")

    print(f"registry: {REGISTRY.relative_to(ROOT).as_posix()}")
    print(f"rows: {rows}")
    for track, counts in per_track.items():
        summary = ", ".join(f"{k}={counts[k]}" for k in ["done", "partial", "missing", "deferred"] if counts[k])
        print(f"  {track}: {summary}")

    for w in warnings:
        print(f"warning: {w}")
    for e in errors:
        print(f"error: {e}")

    if not header_ok or errors:
        print(f"FAILED: {len(errors)} error(s)")
        return 1
    print("OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
