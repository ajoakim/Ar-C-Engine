# Phase 143: upper cloud deck and forest tone (context)

Goal (SKY-03): a second cloud layer at another altitude and wind so a moving camera sees parallax; keep the cumulus look. Forest tone (VEG-04) if cheap.

Decision: one thin slab of altocumulus at 6.2 km (`CloudSettings::upper_deck`, `alto_layer`, `alto_density` with a CPU twin and a parity row in the existing `cloud_shape.rs` kernel), composed between the low layer and the cirrus; warmer tree tints. ADR-0140.
