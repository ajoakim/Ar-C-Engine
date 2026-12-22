# Phase 162: frosty firs

Goal: conifers read green at every distance (ADR-0145).

## Symptom and measurement

`hilltop.png` (sun 38): far firs (97, 132, 153), the near fir (68, 114, 128), the grass (78, 126, 92). Needle albedo is green (graded map means 37, 80, 31).

Experiments, each one switch on the same view (mean colour of the same crops):

| switch | far fir | near fir |
|--------|---------|----------|
| none | 97, 132, 153 | 68, 114, 128 |
| aerial in-scatter 0 | 97, 131, 150 | 68, 113, 126 |
| fog 0 | 81, 127, 151 | 64, 115, 131 |
| bloom 0 | 71, 102, 121 | 47, 86, 99 |
| sky Rayleigh tint off | 98, 132, 153 | 69, 113, 125 |
| IBL x0.4 | 63, 83, 98 | 41, 75, 87 |
| IBL desaturated to a quarter | 115, 133, 125 | 82, 114, 107 |
| tree tint black | 97, 115, 153 | 67, 90, 129 |
| needle roughness 1 | 51, 79, 63 | 35, 83, 73 |

Reading: the v1.31 cyan Rayleigh and the aerial gain are not the cause (the first only colours the camera's sky, the second changed nothing). With the albedo zeroed the fir was still (67, 90, 129): the colour was a reflection. The image-based lighting's roughness-aware Fresnel gives a surface of roughness 0.7 up to 30 percent reflectance of the sky probe at a grazing angle, over an albedo near 0.05.

## Decision

`look::canopy`: roughness 1.0 on every texel of the leaf and needle maps (and their crown variants). Nothing else changed: no engine or shader change.
