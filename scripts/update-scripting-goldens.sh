#!/usr/bin/env bash
# Regenerate the scripting picture goldens (GAT-07, ADR-0093).
# Then look at target/image-diff/scripting-contact-sheet.png (old | new | difference x 8) before committing.
set -euo pipefail
cd "$(dirname "$0")/.."
ARC_UPDATE_GOLDENS=1 cargo test --release -p scripted-demos --locked --test gate -- --nocapture
echo "review: target/image-diff/scripting-contact-sheet.png"
