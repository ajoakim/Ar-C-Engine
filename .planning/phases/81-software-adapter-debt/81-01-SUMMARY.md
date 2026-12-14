# 81-01 summary

Every named test passes on WARP (see the ADR table). The crash is WARP corrupting memory when several devices of one process render at once; a creation-only lock failed (4 in 200), a gate that allows one software device per process removed it (0 in 300, baseline 3 in 100 and 2 in 35). Probe stack: d3d10warp.dll + 0xa842f on a WARP worker thread.
