#!/usr/bin/env python3
"""Checks that the module's writes of `tasks:Task` follow the pinned `tasks` catalog.

The attach names every attribute other than `subject`, `status` and `role` empty, and the detach
ends every reference end of the task first (see `ops/logic/src/task.rs`). Both lists must match
the type as the catalog built in CI has it.

Usage: check.py <catalog.json> <task.rs>
"""
import json
import re
import sys


def listed(source: str, name: str) -> set:
    m = re.search(r"pub const " + name + r": \[&str; \d+\] = \[(.*?)\];", source, re.S)
    if not m:
        sys.exit(f"{name} not found")
    return set(re.findall(r'"([^"]+)"', m.group(1)))


def main() -> None:
    catalog = json.load(open(sys.argv[1]))
    source = open(sys.argv[2]).read()
    task = next(t for t in catalog["types"] if t["name"] == "tasks:Task")
    attributes = {a["name"] for a in task["attributes"]} - {"subject", "status", "role"}
    ends = set()
    for r in catalog["references"]:
        if r["holder"]["type"] == "tasks:Task":
            ends.add(r["holder"]["end"])
        if r["target"]["type"] == "tasks:Task":
            ends.add(r["target"]["end"])
    ok = True
    for name, want in (("TASK_ATTRIBUTES_EMPTIED", attributes), ("TASK_ENDS", ends)):
        have = listed(source, name)
        if have != want:
            ok = False
            print(f"::error::{name}: missing {sorted(want - have)}, unknown {sorted(have - want)}")
    if not ok:
        sys.exit(1)
    print("task writes follow the catalog")


if __name__ == "__main__":
    main()
