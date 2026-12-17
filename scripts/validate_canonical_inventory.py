#!/usr/bin/env python3
"""Validate the bounded canonical cross-incumbent inventory."""
from __future__ import annotations

import csv
import re
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TSV = ROOT / "docs/platform/canonical-cross-incumbent-capability-inventory.tsv"
REQUIRED = {
    "capability_id", "product", "product_source_sha", "source_location",
    "behavior", "conditions_limits_failure", "evidence_state",
    "plaesy_baseline", "requirement_ids", "scenario_or_task", "disposition",
    "disposition_provenance", "next_action", "open_questions",
}
PRODUCTS = {
    "Hermes Agent", "Paperclip", "DeepSeek Harness", "Nimbalyst", "Orca",
    "Craft Anything", "FigCraft", "DeckCraft", "WordCraft", "Herald OS",
    "OpenProject",
}
EVIDENCE = {"documented", "source-reviewed", "test-read", "test-executed", "runtime-verified", "inferred", "unknown"}
DISPOSITIONS = {"in-scope", "deferred", "excluded", "unresolved"}
SHA = re.compile(r"^[0-9a-f]{40}$|^multiple pinned SHAs$")
REQ = re.compile(r"^R(?:[1-9]|1[0-6])$")
TASK = re.compile(r"^(?:[a-z]+_(?:feature|chore|bug|task)-[a-z0-9-]+|candidate .+|high_feature-[a-z0-9-]+|critical_feature-[a-z0-9-]+|high_chore-[a-z0-9-]+)$")


def fail(message: str) -> None:
    print(f"FAIL: {message}")
    raise SystemExit(1)


def main() -> int:
    if not TSV.is_file():
        fail(f"missing {TSV}")
    with TSV.open(encoding="utf-8", newline="") as handle:
        reader = csv.DictReader(handle, delimiter="\t")
        if reader.fieldnames is None or set(reader.fieldnames) != REQUIRED:
            fail(f"schema mismatch: {reader.fieldnames}")
        rows = list(reader)
    if not rows:
        fail("inventory has no rows")

    ids = [row["capability_id"] for row in rows]
    duplicates = [key for key, count in Counter(ids).items() if count > 1]
    if duplicates:
        fail(f"duplicate capability IDs: {duplicates}")
    products = {row["product"] for row in rows if row["product"] in PRODUCTS}
    missing = sorted(PRODUCTS - products)
    if missing:
        fail(f"missing product coverage: {missing}")

    for number, row in enumerate(rows, start=2):
        for key in REQUIRED:
            if not row[key].strip():
                fail(f"blank {key} at TSV line {number}")
        if not SHA.fullmatch(row["product_source_sha"]):
            fail(f"unpinned source SHA at TSV line {number}: {row['product_source_sha']}")
        states = {part.strip() for part in row["evidence_state"].split("+")}
        if not states <= EVIDENCE:
            fail(f"invalid evidence state at TSV line {number}: {states - EVIDENCE}")
        if row["disposition"] not in DISPOSITIONS:
            fail(f"invalid disposition at TSV line {number}: {row['disposition']}")
        reqs = [part.strip() for part in row["requirement_ids"].split(";") if part.strip()]
        if not reqs or not all(REQ.fullmatch(req) for req in reqs):
            fail(f"invalid requirement IDs at TSV line {number}: {row['requirement_ids']}")
        if "UNKNOWN" not in row["plaesy_baseline"] and row["plaesy_baseline"].strip() == "":
            fail(f"missing Plaesy baseline at TSV line {number}")
        if row["disposition"] == "unresolved" and "UNKNOWN" not in row["next_action"] + row["open_questions"] + row["disposition_provenance"]:
            fail(f"unresolved row lacks explicit uncertainty at TSV line {number}")

    evidence_counts = Counter("+".join(sorted({part.strip() for part in row["evidence_state"].split("+")})) for row in rows)
    disposition_counts = Counter(row["disposition"] for row in rows)
    print("PASS: canonical inventory structural validation")
    print(f"rows={len(rows)}")
    print(f"unique_ids={len(set(ids))}")
    print(f"products={len(products)}/11")
    print("evidence=" + ",".join(f"{key}:{value}" for key, value in sorted(evidence_counts.items())))
    print("disposition=" + ",".join(f"{key}:{value}" for key, value in sorted(disposition_counts.items())))
    print(f"unknown_baselines={sum('UNKNOWN' in row['plaesy_baseline'] for row in rows)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
