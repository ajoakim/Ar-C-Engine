# 29-02 Summary: Pure slot residency

`engine-render::residency::SlotTable`: budget/slot slots over arrays of `max_slots_per_array`, LRU (linear scan, documented shortcut), pins, no reuse of a slot granted this frame, per-frame upload cap, release. Unit tests (LRU order, pins, cap, 600 slots over 3 arrays with an 88-slot tail array, invalid config) and a 40-sequence random property test against budget, shared-slot and pin invariants.
