# ADR-0175: weathering stain cards use the blended (OIT) pass

Status: accepted

The wall weathering cards (`Surface::Stain`) were alpha-cutout, which can only be hard-edged: they read
as black ink shapes. A dithered cutout (a shader flag) showed stipple without temporal filtering, so it was
rejected.

Decision: the stain material is a blended material (`alpha_blend`, base alpha 0.4) drawn in the existing
sorted transparent pass (as the smoke, ADR-0167). The atlas edge is feathered (about 5 percent of a cell).
Streaks are placed only under ground-storey sills; upper-storey cards read as floating blocks.

No shader change, so no new parity entry. Limitation: stains are one atlas colour at a fixed opacity, not
tinted per wall; the plaster shows through, which keeps them faint.
