# 28-01 Summary: Generic description and archetype atmospheres

Requirements: ATM-01 (generic description, goldens unchanged), ATM-04 (archetype parameters from the planetary extension)

`AtmosphereSettings` gains defaulted `aerial_distance_scale` and `compute_tables`; `engine-render::atmosphere_ref` holds the CPU table references (`transmittance_table`, `multiscatter_table`, `sky_irradiance`, `skyview_table`), `AtmosphereTables::sun_light` and `AtmosphereSettings::ground_scene`. `planetary-app::archetype_atmosphere` is the single supply point (rocky and ice airless, desert thin, earth-like otherwise). Baselines (frame_baseline, planet frame_baseline_planet, rocky and desert goldens, atmosphere_ring) were green before and after the refactor.

Commit: feat(28): CPU atmosphere table references, sun light helper and archetype atmosphere supply (ATM-01, ATM-04)
