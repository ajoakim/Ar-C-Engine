# Phase 154: cloud shadows at the default

Goal: cloud shadows visible at the village's default azimuth (157.5), sun 38, instead of 1 to 2 per cent of the picture (ADR-0143). Ambient dims slightly in shadow. Planets stay byte-identical.

## What v1.29 measured and why

A sweep with only one thing changed at a time (the village sun at 157.5 and 38, the 6 km window, the camera fixed): the share of pixels the mask changes was 0.000 at drift phase 0, 0.28 to 0.41 at phases of 500000 to 1000000 s, 0.000 again at 1600000. So the window size, offset and the sun elevation are not the cause: the cover map has no cloud 1.7 to 6 km towards 157.5 at phase 0 (the sun ray crosses the layer between those distances), and the visible clouds were on the other side of the sky. At azimuth 100 the ray crosses cloud, which is why v1.29 only saw it there.

## Options considered

- A new default azimuth: relights every daylight picture and every doc that names 157.5.
- More coverage: puts cloud everywhere and kills the blue sky.
- A village sky phase: moves the clouds only; the light and the composition of the shots stay. Chosen.

## Also here

Erosion octaves in the mask march (crisper holes), a deeper floor (0.12), and the ambient factor `cloud_shadow_ambient` in the shader snippet with its twin and a parity check.
