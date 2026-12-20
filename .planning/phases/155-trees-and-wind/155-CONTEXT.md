# Phase 155: tree variety and wind

Goal: cypress, poplar and a deciduous variety near the village and the vineyard; wind sway for foliage, vine and leaf cards with a CPU twin; off by default outside the village (ADR-0143).

## Constraints that shaped it

- The lit vertex stages had no access to a time or a per-material amplitude: the frame and PBR uniforms were fragment-only.
- A new draw-command field would touch 53 struct literals; the PBR material uniform already has a free float and a per-frame uniform a free component.
- The planetary path shares the shader file and must not move a vertex or a bit: both carriers are 0 when unset and the branch is skipped.
- Instanced trees move with `vs_instanced`; every instance needs a phase that does not change when the camera moves (the instance matrix is camera-relative).

## Decisions

`PbrMaterialDesc::sway`, `PostSettings::wind`, `wind.wgsl` embedded in the lit shader with twins and a parity row; time wrapped to a 60 s period on the CPU with whole waves so a GPU sine never sees a large argument. Bark and shadow maps stay still (recorded in limitations).
