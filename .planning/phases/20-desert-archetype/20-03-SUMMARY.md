---
phase: 20-desert-archetype
plan: 03
status: complete
requirements: [ARCH-02]
---
# 20-03 Summary: desert in the app

- `set_generated` builds `TerrainParams::desert`; ice still errors ("implemented: rocky-airless, desert").
- `generated_desert: Option<PlanetProfile>` on `PlanetaryApp`: clouds forced off, atmosphere and haze left on; airless forcing unchanged.
- `desert_atmosphere(profile)`: Rayleigh from the profile colour (about 12e-6 x clamped thickness), Mie 12e-6, scale heights 11 km and 3 km, 60 km height, no ozone, reddish ground albedo (starting values, tuned in 20-04). Non-desert planets keep `earth_like()`.
- F1 menu: clouds and cloud quality show "no clouds" for desert.
- Tests: generated_planet (3 new), lib unit test for the atmosphere (validate, thin, warm, earth unchanged), app_headless desert run; clippy clean; rocky_golden green; CLI `--archetype desert --headless 30` exits 0, `--archetype ice` exits 1 with the new message.
