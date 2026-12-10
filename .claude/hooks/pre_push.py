"""PreToolUse on Bash: run the CI gate before any `git push`; block the push if it fails."""
import json, re, subprocess, sys

cmd = (json.load(sys.stdin).get("tool_input") or {}).get("command", "")
if re.search(r"\bgit\s+push\b", cmd):
    for gate in (
        ["cargo", "fmt", "--all", "--", "--check"],
        ["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"],
        ["cargo", "xtask", "check-deps"],
    ):
        r = subprocess.run(gate, capture_output=True, text=True)
        if r.returncode:
            print(f"push blocked: `{' '.join(gate)}` failed\n{(r.stdout + r.stderr)[-1500:]}", file=sys.stderr)
            sys.exit(2)
