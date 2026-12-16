# Phase 116: Depth of field

`PostSettings::dof` and the pass `dof` (ADR-0124): a 24-tap gather sized by the circle of confusion from the reversed-Z depth, between `taa` and `grade`; `DepthOfField::apply_image` is the CPU twin; `dof.wgsl` has a row in `CORE_KERNEL_PARITY` and an entry in the milestone list of `parity_table.rs`. The village focuses each shot on its target (`--dof`, 2 px at 720 lines; a first value of 3 to 4 px made the street look like a miniature and was cut).
