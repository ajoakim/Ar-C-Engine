# Summary 208-01

What changed: `planetary-core::system` (Sol as authored data, libm-free sine, cosine and Kepler solver, uniform
heliocentric compression, `SystemClock`), its tests, ADR-0186, v1.46 requirements and roadmap entries. The only
existing source line touched is the module export in `lib.rs`.

What I measured against JPL Horizons (J2000 and 2025-01-01): inner planets and Mars 700 to 19000 km, Jupiter and
Saturn 0.6 to 3.8 million km, Uranus and Neptune 138000 to 280000 km from the barycentre, Moon 6000 to 10000 km.
The planet bounds are JPL's nominal errors plus 1 percent (Venus in 2025 is 0.08 percent over); the Moon's is
2.5 degrees.

Deviations: Uranus and Neptune are compared with barycentric vectors (from the Sun the model is 1.1 million km off,
ADR-0186).
Pause and single-step come from the engine timeline rather than a second implementation in the clock.
