#!/usr/bin/env bash
# Regenerate the pool scene goldens and replay traces (GAT-01, GAT-02, ADR-0079).
# Then look at target/image-diff/physics-contact-sheet.png (old | new | difference x 8) before committing.
set -euo pipefail
cd "$(dirname "$0")/.."
ARC_UPDATE_GOLDENS=1 cargo test -p physics-demo --locked --test pool_gate update_goldens_and_write_the_contact_sheet -- --nocapture
ARC_UPDATE_GOLDENS=1 cargo test -p physics-demo --locked --test replay update_goldens_when_asked
echo "review: target/image-diff/physics-contact-sheet.png"
