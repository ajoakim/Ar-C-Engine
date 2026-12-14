# Phase 76 verification

- GAT-07: `apps/scripted-demos/tests/gate.rs` (goldens match, 21 controls rejected, repeated three times for stability); contact sheet `target/image-diff/scripting-contact-sheet.png` and `docs/images/scripting`, `docs/images/materials` looked at; golden traces unchanged (`physics-demo` replay, pool_gate, pool, lib, live; `physics-core` tests).
- GAT-08: `tests/usage_doc.rs`; `docs/sdk-usage.md`, `docs/scripting-visual-gate.md`, wiki `Scripting-and-Materials`, `_Sidebar`, `Home`, README; ADR-0087 to ADR-0093 accepted in the index; CI steps "Verify scripted pool window" (with `ARC_REQUIRE_ADAPTER`) and "Verify scripting visual gate".
- GAT-09: `.planning/milestones/v1.14-MILESTONE-AUDIT.md`, `v1.14-ROADMAP.md`, `v1.14-REQUIREMENTS.md`, MILESTONES and RETROSPECTIVE entries, annotated tag `v1.14` (not pushed).
