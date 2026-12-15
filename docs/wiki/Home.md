# Ar-C-Engine wiki

A general-purpose 3D engine in Rust: a layered core plus extensions. The core stays free of any specialised capability (planets, physics, scripting, an editor); extensions are proven by demanding reference applications.

| Planet from orbit to surface | Generated worlds | Photographic materials | Pool physics |
|---|---|---|---|
| ![Limb of the Earth with sun glint](images/limb-with-sun-glint.jpg) | ![Desert world at the terminator](images/generated-desert.jpg) | ![Nine scanned materials](images/material-sheet-reference.png) | ![Pool window with the cue aimed](images/pool-live-aim.png) |

## Start here

- [Getting Started](Getting-Started): toolchain, build, the runnable examples
- [Architecture](Architecture): crate tiers, dependency rules, extensions
- [Rendering](Rendering): the wgpu path, PBR, shadows, post, and the CPU twins
- [Material Lab](Material-Lab): scanned materials, sheets, GPU and CPU renderers, the visual gate
- [Planetary](Planetary): the planet extension, real Earth and generated worlds
- [Physics and Pool](Physics-and-Pool): the deterministic solver, the pool demo, replay and gates
- [Scripting and Materials](Scripting-and-Materials): sandboxed scripts, a scripted pool game, surfaces that wet, wear, heat and break
- [Assets and Scenes](Assets-and-Scenes): material files, models, scene files, the asset graph
- [Testing and CI](Testing-and-CI): gates, goldens, software adapters, compiler root causes
- [ADR Index](ADR-Index), [Roadmap and Milestones](Roadmap-and-Milestones), [Contributing](Contributing)

## More pictures

| | |
|---|---|
| ![Sunset over the ocean](images/sunset-over-ocean.jpg) | ![Antarctica at the terminator](images/terminator-antarctica.jpg) |
| ![Himalaya low sun](images/earth-himalaya-low-sun.jpg) | ![Ice world](images/generated-ice.jpg) |
| ![Pool break frames](images/pool-break-sheet.png) | ![Relief materials](images/material-sheet-relief.png) |
| ![Surfaces dry, wet, worn, hot and burnt](images/material-states-sheet.png) | ![Glass and ceramic breaking](images/materials-fracture.png) |

## Status

Milestones v1.0 to v1.17 are shipped (2026-11-27 to 2026-12-14). APIs will change. The repository is at <https://github.com/ajoakim/Ar-C-Engine>; this wiki is generated from `docs/wiki/` in that repository, so edit it there (see [Contributing](Contributing)).
