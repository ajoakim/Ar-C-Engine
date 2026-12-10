"""PreToolUse: block hand-edits of Cargo.lock (cargo owns it; CI builds with --locked)."""
import json, sys

p = (json.load(sys.stdin).get("tool_input") or {}).get("file_path", "").replace("\\", "/")
if p.endswith("/Cargo.lock") or p == "Cargo.lock":
    print("Cargo.lock is generated: run cargo (e.g. cargo update -p <crate>) instead of editing it.", file=sys.stderr)
    sys.exit(2)
