---
phase: 38
plan: 02
requirements-completed: [ACT-03]
---
# 38-02 summary: flight on actions, docs, ADR-0053

**Built:** `FreeFlight` and `FlyCamera` read default action maps (`default_flight_actions`, `default_fly_actions`, `actions_mut` for rebinding); ADR-0053 (+ index), `docs/sdk-usage.md` section, `docs/limitations.md` entry.

**Evidence:** `scripted_trace_is_bit_stable` hash 0x544e4d77c966ed71 recorded on the pre-port code and unchanged after the port; rebinding tests in both controllers; existing free_flight, free_flight_app and fly_camera suites unchanged and green.

**Deviations:** the pin script uses physically valid input (press only when up). With a non-repeat press of an already-down F the old code toggled again, the map does not; real input never does this. W and Up no longer share a bit (documented in the ADR). Replay recordings drive poses, not keys, so they are unaffected.
