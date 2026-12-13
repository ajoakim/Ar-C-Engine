# Phase 69 context

Goal: play the shot ahead on a clone of the game with the real solver and report the paths and the first two interactions. Decisions in ADR-0085. Requirements PRD-01..04.

Theme: Pool game. Key findings while building it: `World::contacts()` after a step cannot see a collision that starts and ends inside the step (balls at pool speeds meet and part within one fixed step), so the world got an observation-only contact log per substep; the touch point inside the step is found from the straight lines the balls follow from where they were at the start of the step.
