#!/usr/bin/env python3
"""Validate the structured R15 design-code IR ADR contract."""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path
from typing import Any


class ValidationError(Exception):
    pass


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValidationError(message)


def string_at(obj: dict[str, Any], key: str) -> str:
    value = obj.get(key)
    require(isinstance(value, str) and value, f"{key} must be a non-empty string")
    return value


def validate_contract(contract: dict[str, Any]) -> None:
    require(contract.get("schema_version") == "design-ir/1", "schema_version must be design-ir/1")
    require(contract.get("status") == "proposed", "ADR must remain proposed until owner approval")

    approval = contract.get("approval")
    require(isinstance(approval, dict), "approval object is required")
    for key in ("approver", "date", "owner"):
        string_at(approval, key)
    require(approval["approver"] == "UNKNOWN", "approval must not claim an approver")
    require(approval["date"] == "UNKNOWN", "approval must not claim an approval date")

    nodes = contract.get("nodes")
    require(isinstance(nodes, dict), "nodes object is required")
    expected_nodes = {"frame", "rect", "text", "image", "vector", "instance", "opaque"}
    require(set(nodes) == expected_nodes, "nodes must exactly cover the canonical node set")
    for name, spec in nodes.items():
        require(isinstance(spec, dict), f"node {name} must be an object")
        required = spec.get("required")
        invariants = spec.get("invariants")
        require(isinstance(required, list) and required, f"node {name} required fields are missing")
        require(all(isinstance(item, str) and item for item in required), f"node {name} has invalid required field")
        require(isinstance(invariants, list) and invariants, f"node {name} invariants are missing")
        require(all(isinstance(item, str) and item for item in invariants), f"node {name} has invalid invariant")
    require("source" in nodes["opaque"]["required"], "opaque must require source")
    require("construct" in nodes["opaque"]["required"], "opaque must require construct")
    require("text" in nodes["text"]["required"], "text must require text")
    require("src" in nodes["image"]["required"], "image must require src")
    require("component" in nodes["instance"]["required"], "instance must require component")

    identity = contract.get("identity")
    require(isinstance(identity, dict), "identity object is required")
    require(identity.get("stable_key") == "node_id", "identity stable_key must be node_id")
    for key in ("preserve_across_edits", "retired_ids_reused", "new_id_required"):
        require(isinstance(identity.get(key), bool), f"identity {key} must be boolean")
    require(identity["preserve_across_edits"], "IDs must be preserved across edits")
    require(not identity["retired_ids_reused"], "retired IDs must not be reused")
    require(identity["new_id_required"], "new nodes must receive IDs")

    source_map = contract.get("source_map")
    require(isinstance(source_map, dict), "source_map object is required")
    required_map_fields = source_map.get("required")
    require(isinstance(required_map_fields, list), "source_map required fields are missing")
    for field in ("node_id", "source.format", "source.path", "target.file", "target.start_line", "target.end_line"):
        require(field in required_map_fields, f"source_map missing {field}")
    require(source_map.get("coordinate_semantics") == "one-based-inclusive", "source_map coordinate semantics are invalid")
    require(isinstance(source_map.get("path_semantics"), str) and source_map["path_semantics"], "source_map path semantics are missing")

    loss = contract.get("loss")
    require(isinstance(loss, dict), "loss object is required")
    loss_required = loss.get("required")
    require(isinstance(loss_required, list), "loss required fields are missing")
    for field in ("direction", "construct", "reason_code", "severity", "action", "detail"):
        require(field in loss_required, f"loss missing {field}")
    actions = loss.get("actions")
    require(isinstance(actions, list) and {"preserve-in-ir", "opaque", "reject", "not-parsed"}.issubset(actions), "loss actions are incomplete")
    require(loss.get("silent_drop") is False, "silent loss must be forbidden")

    directions = contract.get("directions")
    require(isinstance(directions, dict), "directions object is required")
    expected_directions = {"design-to-ir", "ir-to-design", "ir-to-code", "code-to-ir"}
    require(set(directions) == expected_directions, "all four lowering directions are required")
    for name, direction in directions.items():
        require(isinstance(direction, dict), f"direction {name} must be an object")
        for field in ("input", "output", "mapping", "loss"):
            value = direction.get(field)
            require(isinstance(value, str) and value, f"direction {name} missing {field}")
        require(direction["loss"] == "structured-loss", f"direction {name} must use structured-loss")

    targets = contract.get("targets")
    require(isinstance(targets, dict), "targets object is required")
    for key in ("design_source", "code_target", "owner", "review_trigger"):
        string_at(targets, key)
    require(targets["design_source"] == "UNKNOWN", "design source must remain UNKNOWN without owner approval")
    require(targets["code_target"] == "UNKNOWN", "code target must remain UNKNOWN without owner approval")

    fidelity = contract.get("fidelity")
    require(isinstance(fidelity, dict), "fidelity object is required")
    for key in ("corpus_version", "metric", "aggregation", "threshold", "owner", "review_trigger"):
        string_at(fidelity, key)
    require(fidelity["corpus_version"] == "UNKNOWN", "corpus version must remain UNKNOWN")
    require(fidelity["threshold"] == "UNKNOWN", "fidelity threshold must remain UNKNOWN")

    edit_policy = contract.get("edit_policy")
    require(isinstance(edit_policy, dict), "edit_policy object is required")
    require(edit_policy.get("choice") == "UNKNOWN", "edit policy choice must remain UNKNOWN")
    options = edit_policy.get("options")
    require(isinstance(options, list) and len(options) == 3, "edit policy must enumerate three options")
    require(set(options) == {"A-one-way-regeneration", "B-guarded-merge", "C-full-bidirectional"}, "edit policy options are incomplete")
    for key in ("owner", "review_trigger"):
        string_at(edit_policy, key)


def main(argv: list[str]) -> int:
    if len(argv) != 2:
        print(f"usage: {argv[0]} PATH", file=sys.stderr)
        return 2
    path = Path(argv[1])
    try:
        text = path.read_text(encoding="utf-8")
        match = re.search(r"<!-- ir-adr-contract\s*(\{.*?\})\s*-->", text, re.DOTALL)
        require(match is not None, "structured ir-adr-contract block not found")
        contract = json.loads(match.group(1))
        require(isinstance(contract, dict), "contract root must be an object")
        validate_contract(contract)
    except (OSError, json.JSONDecodeError, ValidationError) as exc:
        print(f"FAIL: {exc}", file=sys.stderr)
        return 1
    print(f"PASS: {path} contains a complete proposed design-code IR contract")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
