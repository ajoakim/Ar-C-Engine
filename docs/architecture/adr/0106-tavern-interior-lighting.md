# ADR-0106: Tavern interior lighting

Status: accepted (Phase 91, VIL-05, VIL-06)

## Context

The tavern must read as warm and lit from inside against a cold dusk. The sky's image-based ambient and the sun reach every interior in the lit shader (there is no occlusion), so a room looks as bright as the street.

## Decision

- The sky's ambient (`ibl.intensity` and the directional light's ambient) is scaled down by how far indoors the camera is (`Tavern::indoors`, a short ramp across the walls, 1 inside), every frame. The room is lit by clustered point lights only: one for the fire (a strong, small flicker from `sky::flicker`, a few incommensurate sines, no random state), three for the hanging lamps; the fixed lantern and window-front lights stay as they were.
- The flame is the emissive `Fire` surface; the tavern's chimney stack starts above the hood (`HouseSpec::chimney_from`) so it no longer fills the hearth.
- Interior and exterior shots are named `interior` and `tavern`.

## Not done

- No light bleeding through the walls or windows (a probe volume could carry it), no volumetric light shafts from the windows, no occlusion of the sky ambient by the walls beyond the camera-based fade: looking out of a window from inside uses the dimmed ambient for the whole frame.

## Consequences

An interior is judged by the camera position, not per surface; correct for the tour and the shots, approximate for a walk through the door (a ramp of about a metre).
