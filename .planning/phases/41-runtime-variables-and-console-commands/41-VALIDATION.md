---
phase: 41
name: Runtime variables and console commands
validated: 2026-12-12
status: validated
---

# Phase 41 validation

Every test named below was checked to exist in the tree on 2026-12-12; the crates' test suites were re-run in Phase 51 (see STATE.md for the gate). "Verified" means a named automated test or reading of the named document supports the requirement; it does not mean exhaustive.

| Requirement | Evidence | Status |
|---|---|---|
| VAR-01 | vars::tests register_rules, typed_sets_and_rejections_keep_value | verified |
| VAR-02 | vars::tests changes_are_observed_once; engine-sdk tests/vars.rs console_edit_is_visible_next_frame_and_reported_once | verified |
| VAR-03 | vars::tests env_layer_waits_for_registration_and_reports_bad_entries, user_layer_round_trip_holds_only_non_defaults, hostile_input_is_capped_and_typos_stay_visible; tests/vars.rs env_string_applies_to_a_variable_registered_later | verified |
| VAR-04 | vars::tests console_commands; docs/sdk-usage.md names ARC_VARS; ADR-0056 | verified (no text-entry widget by decision; HOT-02 deferred in Phase 50) |

## Gaps

No console widget. Persistence left to the app. Non-UTF-8 ARC_VARS path has no automated test.

Review findings and their fixes: 41-REVIEW.md.
