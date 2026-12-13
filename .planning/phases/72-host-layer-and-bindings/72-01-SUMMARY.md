# 72-01 summary

Done as planned. Findings: a body spawned in a call cannot be read in it (reads see the world before the call), so the scene script reads before it spawns; `last_error` had to stay until a reload or a one-off failure vanished on the next good tick; existing physics goldens and replays pass unchanged after the physics-core additions. The first picture sheet was too small and flat in colour; camera and colours were changed and the sheet looked at again.
