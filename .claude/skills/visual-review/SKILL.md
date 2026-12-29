---
name: visual-review
description: Orchestrates an expert visual review of the village: picks which specialist lenses a change needs, renders the standard set, dispatches visual-reviewer agents (and visual-accuracy-researcher when a number or a realism claim needs a source), and returns one ranked change list. Use when the look "feels off", before closing a look-changing milestone, or after a user screenshot complaint.
---
Run this in the main session (it dispatches agents, and subagents cannot dispatch further ones).
Be sparing: the user asked for lean runs. Default is 3 reviewers + 1 chair; add lenses only when needed.

1. Triage: which lenses does the change or complaint touch?
   - palette, plaster, sky, grade, exposure, DoF/bloom/grain -> colour-and-photo
   - sun, shadows, AO/bounce, lamps, windows, time of day, fog, water -> lighting-and-atmosphere
   - houses, props, plants, materials, textures, relief -> environment-and-materials
   - shimmer, hatching, cracks, popping, banding (a walking or windowed complaint) -> motion-and-aliasing
     (run the flicker tools first: `docs/qa/visual-qa.md`; a lens cannot judge motion from stills)
   - "feels off" with no detail -> colour-and-photo + lighting-and-atmosphere + environment-and-materials
2. Render (on the AMD rig or locally, release build, never in a debug build): `village --shot all --size 1600x900`
   plus the six-time-of-day sheet (`--sun 55|15|8|4|-1.2|-6`, azimuth 157/60/242/242), into the
   scratchpad. Include the user's own screenshot if there is one (view it; it beats any render).
3. Dispatch one `visual-reviewer` per lens in parallel, each with its lens name and 8-10 file paths.
   Dispatch `visual-accuracy-researcher` instead of guessing when a reviewer or you would set a
   value from memory (albedo, light colour, proportions) or when "realistic" is claimed.
4. Chair: read the reports, view 3-4 images yourself, reconcile contradictions, name the single
   biggest cause, and list at most 6 changes in priority order with effort (S/M/L) and risk.
5. Verify before trusting: reviewers only see stills and estimate numbers. Re-render after each
   change, compare before/after (same camera), and measure what can be measured (clipped-pixel
   share, mean saturation, flicker share) rather than adopting a reviewer's value.
6. Report honestly to the user what the panel could not judge (motion, performance) and what it did not check.
