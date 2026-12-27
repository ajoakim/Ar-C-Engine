# Phase 191: shadow level of detail and grass levels

v1.40 named the far cascades redrawing the instance buckets as the largest cost of a slow frame (13 to 19 M triangles in the cascades) and the aerial view's 53 000 instances as the largest main-pass cost. Goal: a per-bucket shadow proxy chosen per cascade by a stated rule, distance levels for the grass, and a measurement of what each is worth.
