#!/usr/bin/env bash
# Regenerate the material lab goldens (REG-02, ADR-0072) and write the contact sheet to review them.
# Shared CPU goldens always; per-OS GPU goldens when a software adapter (WARP, lavapipe) exists.
# Then look at target/image-diff/lab-contact-sheet.png (old | new | difference x 8) before committing.
set -euo pipefail
cd "$(dirname "$0")/.."
ARC_UPDATE_GOLDENS=1 cargo test --release -p conventional-3d --locked --test gpu_lab \
  update_goldens_and_write_the_contact_sheet -- --nocapture --test-threads=1
echo "review: target/image-diff/lab-contact-sheet.png"
