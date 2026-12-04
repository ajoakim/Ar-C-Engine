# Phase 13: Validation & CI Debt Closure - Context

**Gathered:** 2026-12-03
**Status:** Ready for planning
**Mode:** Auto-generated from the ROADMAP goal (autonomous run; the user asked not to be asked)

<domain>
## Phase Boundary

Close or explicitly document the remaining v1.0 validation paperwork and CI gaps (DEBT-06..DEBT-10): 03-VALIDATION Wave 0 rows, audited VALIDATION.md for phases 01, 02, 04, 05, macOS goldens decision, bench job decision.
</domain>

<decisions>
## Implementation Decisions

### Claude's Discretion
All implementation choices are at Claude's discretion; use ROADMAP success criteria and codebase conventions.
Known extra item found in Phase 11: `cargo-deny` fails on CI only because `sha2 0.11.2` (via `planetary-bake`) is a yanked version in the live index. Fix it here (bump to a non-yanked version, or record a justified deny exception), without touching unrelated lockfile entries.
Do not push; pushing needs explicit user authorisation.
</decisions>

<code_context>
## Existing Code Insights

Gathered during plan-phase research.
</code_context>

<specifics>
## Specific Ideas

macOS goldens: CI already runs a macos build job; decide from its result whether goldens pass there or document the skip with reason, CI behaviour and revisit condition.
</specifics>

<deferred>
## Deferred Ideas

None.
</deferred>
