# 68-01 summary

Done (FRC-01..03, ADR-0084).

- `cue.rs`: `Drag`, `DRAG_FULL` 0.6 m, `DRAG_MIN` 1 cm, `power_for_speed`, `meter_fill`; 4 new unit tests.
- `live.rs`: left button down while aiming starts a pull-back, the cursor sets the power along the cue line and the aim stays, release shoots (a click without a pull still shoots), the right button or a pull let back under 1 cm cancels; Up and Down 50 percent per second, Shift 5 percent per second, wheel 5 percent a notch, Shift 1 percent; meter on the near rail; title `power 65% = 3.41 m/s`.
- `tests/live.rs`: pull, cancel and shoot with events; the meter at 20, 65 and 100 percent renders differently; fine and coarse rates measured.
- Looked at the offscreen pictures (software adapter). First version: the meter was washed out by the lamp glare on the varnished rail and crossed the side pocket; darker, saturated fill colours, a wider track and a start right of the pocket fixed it. 65 percent shows the green zone full and the amber zone part way, ticks every quarter.
