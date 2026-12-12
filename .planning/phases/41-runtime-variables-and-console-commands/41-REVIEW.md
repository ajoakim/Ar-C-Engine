# Phase 41 review: Runtime variables and console commands

Reviewed 2026-12-12 in Phase 51 (QA-01). Read-only review by a gsd-code-reviewer agent (code read, nothing compiled or run by the reviewer), each finding re-checked by the author before fixing. Not a substitute for a second human review.

Scope: crates/engine-core/src/vars.rs, crates/engine-sdk/src/runtime.rs (ARC_VARS), tests/vars.rs.

## Findings

| Id | Severity | Where | Problem | Resolution | Status |
|---|---|---|---|---|---|
| 41-W1 | warning | docs/sdk-usage.md | The ARC_VARS example separated entries with ',' but the parser splits on ';' so lab.gpu was never set and nothing was reported. | Doc example fixed to ';' | fixed |
| 41-W2 | warning | vars.rs pending / rejected | Both grew without bound; names, text values and console lines had no caps; text with a newline broke one-line listings. | Caps (name 128, text 4096 and no control characters, line 1024, 256 rejections, 1024 pending); test hostile_input_is_capped_and_typos_stay_visible | fixed |
| 41-W3 | warning | vars.rs apply_env_str | A valid but never-registered name stayed pending forever and was never reported (typos silent). | Vars::pending_names lists them; documented | fixed (visibility; still not an error) |
| 41-W4 | warning | runtime.rs ARC_VARS | A non-UTF-8 value was silently ignored. | Reported through Vars::note_rejected | fixed (no automated test: needs an invalid-Unicode env var; checked by reading) |
| 41-W5 | warning | vars.rs check_range | A NaN float bound accepted every value. | Comparison rewritten so NaN bounds reject; asserted in the hostile-input test | fixed |
| 41-I1 | info | vars.rs check_range | Integer ranges are compared as f64, exact only to 2^53. | limitations.md and ADR-0056 amendment | left (documented) |

## Examined and found clean

No panics in execute or parse_text; non-finite floats rejected; no file I/O (callers write the user layer); lock handling not applicable.

## Not examined

The reviewer did not compile or run anything. See Gaps in 41-VALIDATION.md for what the tests do not cover.
