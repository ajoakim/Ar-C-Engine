# Phase 170: worn paths, rose beds, wall-foot moss, ridged peak, cleaner lime

Goal: gaps 2 and 3 of the brief (ADR-0147).

## Decisions

- `kit::worn_path`: a ribbon whose two edges wander independently (smooth noise, 35 percent of the width, ends taper). Two are laid per footpath: a dry verge (the driest meadow tone) and a core of trodden earth (`looks.mud`), so the earth is worn into the grass. `world::footpaths()` (mill foot to jetty, east lane to the abbey) also count in `built()`, so no grass or flowers grow on them.
- `kit::rose_bed`: stone kerb, earth, a bush per 0.9 m (leaf mounds, seven blooms each); two `Kind::RoseBed` along the mill lane meadow.
- `kit::wall_moss`: ragged leaf patches on both faces of a town wall up to about a metre and on the ground at its foot; added in the `Kind::Wall` arm. The ground cover hides the ground ones.
- Peak: two scales of crease (900 m and 430 m) cut the cone into ridges and gullies; the old single 520 m crease could not show on the far ring's mesh (cells of about 400 m).
- Lime: the plaster wear's tone spread 0.42 to 0.3 and the fallen-plaster thresholds raised (the patches rarer, about 11 percent of a wall still), for every painted wall; the edge width is unchanged (the soft-edge test still holds).
- Shots `footpath`, `wallfoot`.
