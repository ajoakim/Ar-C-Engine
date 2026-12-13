# ADR-0084: Force control in the pool window

Status: accepted (Phase 68, FRC-01..03)

## Context

The player could change the power with Up and Down but only saw it as a percent in the window title and as the cue being drawn back. The request was a way to determine how much force is applied.

## Decision

- Power stays `CueState::power` (0 to 1, speed `0.15 + 7.85 * power^2` m/s, ADR-0082). The title shows both numbers (`power 65% = 3.41 m/s`): the percent is what the controls move and the meter fills, the speed is what the physics gets.
- Coarse and fine: Up and Down move the power 50 percent per second, with Shift 5 percent per second; the wheel moves 5 percent a notch, with Shift 1 percent.
- Mouse pull-back (`cue::Drag`): the left button goes down at a cloth point; the cursor moving away from the aim along the cue line sets the power, 0.6 m of pull on the cloth being full power (about 170 pixels in the default camera); the aim does not move while the button is down; release shoots. A click that never pulled past 1 cm shoots at the power already set (the old behaviour of the button); a pull let back under 1 cm, or the right button, cancels and restores the power. In ball in hand the button still puts the ball down at once.
- The meter is drawn in the scene on the top of the near rail (track, ticks every quarter, fill in green to 50, amber to 80, red above), from the same flat lit meshes as the cue and the aim line. The debug-ui overlay was not used: it is a read-only snapshot with a fixed diagnostics schema (ADR-0018) and cannot draw a bar, and widening it for one demo would put a game concept in a general crate.

## Consequences

- No new dependency, flag or environment variable; keys: Shift with Up, Down and the wheel, left button hold and drag, right button.
- The numbers are only in the window title (the engine has no text drawing in the scene); the meter is the in-scene readout.
- Pull is measured on the cloth plane, so with a different camera the same pixel pull is a different power; the window has one fixed camera.
