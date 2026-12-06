---
phase: 21-ice-archetype
plan: 04
status: complete
requirements: [ARCH-03]
---
# 21-04 Summary: render-and-look pass

`generated_review` supports `ARC_GEN_ARCHETYPE=ice` (limb sky must be black); `docs/planet-review-routine.md` has the ice checklist. Renders in `C:/development/gate-target/review21/` (800x450, hardware adapter), final set in `review21/final/` (seeds 1-3 x four poses, rendered after the last code change; orbit, limb, terminator and near-surface PNGs opened with Read).

| Image | What I saw | What I fixed |
|-------|-----------|--------------|
| ice_1 terminator (first render) | Moon-like cratered grey surface, many craters | Only the two largest crater size classes on ice (`crater_height_bins`) |
| ice_1 orbit/limb (first render) | Grey-green dull disc; a dense net of 14 crossing lines | Palette brighter and bluer, neutral light colour, +0.9 EV exposure; 10 shorter lines |
| ice_1/2/3 near_surface | Featureless plain, no ridge relief | Higher relief (k 0.12), crest 3500 m x radius/Earth, narrower lines; seed 4 at ARC_GEN_ALT_M=40000 shows a double-ridge band with a darker trough at the horizon (documented in the checklist) |
| specular A/B (ICE_SPECULAR 0 versus on, orbit seed 1) | Differs by up to 70 levels over about 5500 pixels; a glossy hot spot only with it on | Strength raised to 0.9 |
| final seeds 1-3 | White-blue ice, brown-red lineae, glossy highlight on the disc, black sky and sharp terminator at every pose, seeds differ | none |

Limitation: the near-surface pose often shows only a plain (nothing in view); ridges read as colour bands from orbit, limb and altitude.
