"""PostToolUse: rustfmt the edited .rs file (keeps CI's fmt check green)."""
import json, subprocess, sys

p = (json.load(sys.stdin).get("tool_input") or {}).get("file_path", "")
if p.endswith(".rs"):
    subprocess.run(["rustfmt", "--edition", "2024", p], check=False)
