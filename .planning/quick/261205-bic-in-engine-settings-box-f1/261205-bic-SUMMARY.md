---
phase: quick-261205-bic
plan: 01
status: complete
completed: 2026-12-05
commits: [de83c3c, 013baa7, a62596b, b363c52, 69d43d5, a306fe2]
---

# Quick 261205-bic: in-engine settings box (F1) Summary

F1 opens an interactive egui settings window in the planetary flight (feature `debug-overlay`); changes apply live and persist to `planetary_flight.ron`, with precedence defaults < file < CLI. Reproducible runs (headless, bench, replay) never read or write the file.

## Tasks 4 and 5
- Task 4 (b363c52): `file_args` / `prepare` / `is_reproducible_run` in `user_settings.rs`; shared `parse_cloud_quality`, `parse_present_mode`, `rt_tokens_valid` (own RT validator); dataset/generator cross rule (3 unit-tested combinations); example sets `settings.user_settings` from `prepare(..).persist`.
- Task 5 (69d43d5, a306fe2): offscreen PNG test of the real menu; docs (sdk-usage, limitations, ADR-0018 addendum), `.gitignore`.

## Deviations
- [Rule 1] PNG inspection found: egui fade-in made a 3-frame render transparent (test now runs 20 frames); window clipped at ~420 px hiding rows with no scrollbar (fixed with `default_height`, solid scrollbar, reason on the same row; regression test `long_list_window_uses_most_of_the_screen`). Files: crates/debug-ui/src/lib.rs.
- Tasks 1-3 deviations: see HANDOFF-1-3.md.

## Verification
fmt; clippy -D warnings (default, raytracing, debug-overlay, egui-overlay, debug-overlay+raytracing); debug-ui/engine-diagnostics/engine-platform/engine-sdk (both)/xtask tests; check-deps OK; cargo deny ok. Integration suite `cargo test -p planetary-app --features debug-overlay` (skipping the two slow `sdk_only` scans: `no_wall_clock_in_planetary_crates`, `wall_clock_only_in_telemetry_module`): all targets ok, EXIT=0, log D:/arc-frames/bic-planetary-tests.log. PNGs in D:/arc-frames (settings_menu*.png) were inspected: all items legible, greyed items show reasons, no overlap with F3; the list scrolls at 720p.

## Not verified
Not used in a real window by a human; RT per-frame switching confirmed by code reading only; the two skipped scans not run; integration suite not run with the `raytracing` feature.

## Self-Check: PASSED
