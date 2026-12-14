# ADR-0104: Content pipeline and asset sidecars

Status: accepted (Phase 88, CNT-01, CNT-02)

## Context

Material map folders carry a `source.ron` (ADR-0066) checked by `material_sources.rs`, but the committed model (`textured_cube.glb`) and any future model, texture or sound had no licence record, and nothing failed when one arrived without it. The demonstration scenes will bring many such files.

## Decision

- A media file under `assets/` has `<file>.asset.ron` next to it: SPDX `licence` from a short allow-list, `author`, `source`, `generator`, `attribution` (required unless CC0-1.0 or MIT OR Apache-2.0). `conventional_3d::asset_sidecar` parses and validates it (`deny_unknown_fields`), `check_tree` walks a folder and lists the problems; a media file in a material folder is accepted with a valid known-licence `source.ron` instead, so the existing sets need no new files.
- `tests/asset_licences.rs` runs `check_tree` on the committed tree and fails on a missing sidecar, an orphan sidecar, an empty field or an unknown licence; unit tests cover each failure on a temporary tree.
- `docs/content-pipeline.md` describes sidecars, adding a licence and headless GLB generation (Rust procedural meshes and Blender in the background; GPL tools are run, never linked).

## Not done

- No check that the sidecar's licence matches the file's metadata or that the source URL resolves; no checksum or provenance chain; share-alike licences are on the list but are for local use (the shipped-asset rule stays in the planetary ADR); `.material.ron` and `.sheet.ron` are repository-authored data and need no sidecar.

## Consequences

A new asset without its sidecar fails the `conventional-3d` tests. The allow-list is code: a new licence is a reviewed change.
