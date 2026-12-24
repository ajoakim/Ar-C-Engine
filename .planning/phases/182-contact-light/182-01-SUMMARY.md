# Plan 182-01 summary

Done. AO costs about 1.1 ms after the denoise fix. A spatially varying bounce (probe grid or lightmap) was not done: the probe volume is capped at 4096 probes and clamps at its edge, which would light the whole valley with its edge probe. See ADR-0151.
