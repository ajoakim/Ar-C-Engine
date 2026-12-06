# 25-04 Summary: contact shadows and the multi-scale scene

Done: `contact-shadows` graph pass (`contact.wgsl`): per-pixel depth ray-march toward the sun with
noise offset and multiply blend, sky and back-facing pixels skipped. `basic_scene` gained
`--shadows`, `--contact-shadows`, `--shadow-res`, `--shadow-distance`.

Evidence: with contact shadows only, a prop base darkens (87 vs 153 luma) and nothing changes when
off; contact_on.png shows a thin dark wedge at the base of the tall prop, contact_off.png none.
Per-pass GPU times are reported through the pass timings (`shadow-cascades`, `scene`).
