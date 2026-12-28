# Summary 205-01

What changed: `PbrMaterialDesc::casts_shadow`, `Surface::LeafCard` (one quad, double-sided material) and `Surface::Course`, draw-caster skip in `backend.rs`.

What I saw and measured: Same session, Arc B580, 1080p, 900-frame tour, alternating: v1.43 binary 16.65, 16.87, 16.68 ms (60.0, 59.3, 59.9 fps); first v1.44 18.4, 18.6, 18.4 ms (54.4, 53.8, 54.2 fps); with casts_shadow and single-quad leaves 17.28 ms three times (57.9, 57.9, 57.8 fps). Net +0.6 ms for 0.6 M triangles of real geometry; `shadow-cascades` 2.34 ms and `local-shadows` 0.96 ms again equal to v1.43.
