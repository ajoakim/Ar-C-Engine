# Visual regression gate for the material lab

The photographic reference sheet (`extensions/conventional-3d/assets/sheets/reference.sheet.ron`, nine CC0 scans, displacement, self-shadow, environment lighting) must keep looking right. The gate is part of `tests/gpu_lab.rs` in `conventional-3d`, so the existing `image-diff` CI job (Linux with lavapipe, Windows with WARP, macOS skipped) runs it. Decision record: ADR-0072.

## What is checked

- `visual_gate_software_adapter_matches_the_reference_golden` (REG-01): the GPU pass draws the reference sheet at 480 x 480 on the software adapter and the picture is compared with the shared CPU golden `tests/golden/cpu/reference.png`. The CPU renderer is platform independent (no libm), so one golden serves every OS and no per-OS golden of this sheet is needed. Bound: at most two pixels over 2 levels, none over 32 levels, at most 0.02 percent of the pixels over 1 level, mean error at most 0.01 level (the relief bound of ADR-0071; WARP measures 1 level at most, mean 6e-5). With `ARC_REQUIRE_ADAPTER=1` a missing software adapter fails; without it the test skips.
- `visual_gate_catches_visible_changes` (the negative controls): the unchanged CPU image must equal the golden, and each of these changes must be rejected by the same bound: ambient light 10 percent up, auto exposure off, key light turned by 0.08, depth `Standard`, self-shadow off, latitude-longitude projection, daylight environment, bilinear filter, two swapped materials, and (on a software adapter) the GPU image with ambient up 10 percent. If the gate ever lets one through it checks nothing and the test fails. (A bare exposure change is not a control: the shipped sheet meters its exposure, which divides it out again.)
- `cpu_image_matches_the_shared_golden` and `gpu_image_matches_the_per_os_golden` keep the older goldens (starter, relief, model; the reference sheet has the CPU golden only).

A failed gate writes `target/image-diff/lab-gate-<name>.png` (golden | actual | difference times 8), which CI uploads with the other image-diff artifacts.

## Regenerating goldens (REG-02)

```
scripts/update-lab-goldens.sh
```

It runs `update_goldens_and_write_the_contact_sheet` with `ARC_UPDATE_GOLDENS=1`: every shared CPU golden is rewritten, and when a software adapter exists the per-OS GPU golden of this machine too (`tests/golden/windows`, `linux`; macOS has no software adapter and no GPU goldens). It writes `target/image-diff/lab-contact-sheet.png`, one row per golden: the old golden, the new image and their difference times 8 (grey where there was no old golden). Open the sheet and judge it before committing the goldens. Running the script again changes nothing (the images are deterministic). In CI the manual workflow dispatch with `update_goldens` runs the same test on Linux and Windows and uploads the goldens and the contact sheet as artifacts.

## When to regenerate

Only when a picture is meant to change (a new feature turned on in the shipped sheet, a material replaced). A parity failure between CPU and GPU is a bug to root-cause (ADR-0068), never a reason to regenerate or to loosen a bound.
