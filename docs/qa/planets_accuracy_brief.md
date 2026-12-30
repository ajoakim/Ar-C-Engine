# Planet render accuracy brief

Purpose: real-world values to check generated planet renders against. 8 lookups used. No renders were opened, so this is not a comparison.

Reliability tags: MEASURED (published instrument or fact-sheet value), SEARCH-SUMMARY (a search result gave it but I did not read the paper), ESTIMATE (my own, unsourced rule of thumb). Anything marked NOT FOUND was not sourced. All albedos are linear reflectance fractions, not sRGB. Convert before using them as colours.

## 1. Airless rocky bodies (Moon, Mercury)

| Fact | Value | Tag | Source |
|---|---|---|---|
| Moon geometric albedo | 0.12 | MEASURED | [1] |
| Moon Bond albedo | 0.11 | MEASURED | [1] |
| Mercury bolometric albedo, 0.43-1.01 um | 0.081 | SEARCH-SUMMARY (Domingue 2011, MDIS) | [7] |
| Mercury vs Moon | Mercury is darker on average, with a steeper red spectral slope (reflectance rises toward long wavelengths). Likely darkener is graphite. | MEASURED (Izenberg 2014) | [7] |
| Mare vs highland | Mare are the darkest terrain, especially Ti-rich lavas. Highlands are the brighter terrain. Maria cover about 16% of the surface and highlands about 84%. | MEASURED, qualitative | [3] |
| Fresh crater rays | Bright ray systems around young craters (Tycho, Copernicus). Giordano Bruno is the brightest crater in the Clementine view. | MEASURED, qualitative | [3] |

NOT FOUND: sourced numeric normal-albedo ranges for mare, highlands, rays or crater rims. Mercury geometric albedo (I did not retrieve the Mercury fact sheet). Regolith colour in numbers. Terminator behaviour. The ranges in section 4 are my own estimates.

Qualitative checks:
- Both bodies have no atmosphere, so there is no sky and no limb glow. Shadows are black apart from surface-bounce light.
- Colour is near-neutral grey with a slight red slope, stronger on Mercury.
- Mare must be visibly darker than highlands, and rays must be the brightest features.
- The mean disc albedo must stay near 0.1.

## 2. Thin-atmosphere desert world (Mars)

| Fact | Value | Tag | Source |
|---|---|---|---|
| Geometric albedo | 0.170 | MEASURED | [2] |
| Bond albedo | 0.250 | MEASURED | [2] |
| Surface pressure | 6.36 mb mean (4.0-8.7 seasonal) | MEASURED | [2] |
| Atmosphere | 95.1% CO2, 2.59% N2, 1.94% Ar | MEASURED | [2] |
| Bright vs dark terrain | Bright regions carry a fine dust mantle (Viking-era model, 1-2 m). Dark regions are dust-free and recover their albedo quickly after storms. | SEARCH-SUMMARY | [4] |
| Bright-surface albedo | A 2015 Icarus paper found bright-surface bolometric albedo about 17% higher than earlier estimates. Dark surfaces were about the same. | SEARCH-SUMMARY | [4] |
| Daytime sky | Rusty/butterscotch. Iron-oxide dust absorbs blue and scatters red. | SEARCH-SUMMARY | [5] |
| Sunset sky | Blue halo around the Sun, strongest when the Sun is near the horizon. Mie scattering by dust about one wavelength in size. Pathfinder and Curiosity both saw it. Sources differ on whether the blue is only a halo or fills more of the sky. | SEARCH-SUMMARY | [5], [5b] |

NOT FOUND (do not treat the figures I guessed in the query as sourced): numeric bright-dust and dark-basalt albedos. TES values are in Christensen 2001, which I did not read [4b]. Sky RGB values. Per-elevation sky colour at 1, 20 and 60 degrees. Limb glow colour. Dust-haze optical depth.

Qualitative targets, ESTIMATE only:
- 60 degrees: tan to butterscotch sky, dull and low contrast.
- 20 degrees: darker and redder butterscotch.
- 1 degree: red-brown sky with a blue halo about 10-30 degrees wide around the Sun. I picked that width myself.
- Limb from orbit: thin haze layer, tan to dusty pink at the lit limb, with blueish tint possible at the terminator. This is not sourced.

## 3. Icy moons (Europa, Enceladus)

| Fact | Value | Tag | Source |
|---|---|---|---|
| Europa visual geometric albedo | 0.68 | MEASURED | [6] |
| Enceladus visual geometric albedo, 550 nm | 1.375 +/- 0.008 (above 1 because of a strong opposition effect) | MEASURED (quoted via Wikipedia) | [8] |
| Enceladus Bond albedo | 0.81 +/- 0.04 | MEASURED | [8] |
| Enceladus bolometric Bond albedo | 0.76 +/- 0.03 (2023 Icarus, Cassini + Hubble) | MEASURED | [9] |
| Enceladus older values | Geometric 0.99-1.04, Bond 0.9 (Voyager era) | MEASURED, superseded | [8] |

The sources disagree on Enceladus Bond albedo. Use 0.76-0.81 and prefer the recent figure.

NOT FOUND: Europa Bond albedo. Lineae colour numbers. Ice colour numbers. Specular behaviour from orbit. Qualitative knowledge, unsourced here: Europa lineae are reddish-brown against bright ice, and Enceladus is almost neutral white with blue-ish tint.

## 4. Mapping to this engine (all ESTIMATE)

I did not read `look.rs` or the kit, so parameter names are indicative only.
- Material albedo in linear space.
  - Moon highland: about 0.15-0.25. Mare: about 0.05-0.09. Fresh rays: up to about 0.35. These are estimates anchored to the 0.11-0.12 disc mean.
  - Mercury: scale the Moon down about 20-30% with a redder tint, anchored to bolometric 0.081.
  - Mars: disc-mean Bond about 0.25. Bright dust above that, dark basalt well below. Dust colour should be orange-tan, basalt dark brown-grey.
  - Europa: surface about 0.6-0.7. Enceladus: about 0.8-1.0, close to white.
- Check the rendered disc mean at full phase against the geometric albedo values above, not against surface albedo. A mismatch of more than about 30% suggests a wrong albedo or exposure.
- Roughness: icy moons and the Moon need high roughness (diffuse regolith, strong brightening at opposition). Avoid sharp specular from orbit on regolith.
- Mars sky: tie sky colour to sun elevation with a red-butterscotch day sky and a blue forward-scatter halo at low sun. Do not use Rayleigh-blue.
- Sun elevation, exposure and grade: keep exposure fixed across archetypes so relative brightness (Enceladus > Europa > Mars > Moon > Mercury) is preserved.

## Sources
1. https://nssdc.gsfc.nasa.gov/planetary/factsheet/moonfact.html
2. https://nssdc.gsfc.nasa.gov/planetary/factsheet/marsfact.html
3. https://www.esa.int/ESA_Multimedia/Images/1998/01/Clementine_albedo_map_of_the_Moon and https://www.jpl.nasa.gov/images/pia00302-nearside-of-earths-moon-as-seen-by-the-clementine-spacecraft
4. https://www.jpl.nasa.gov/images/mars-albedo and https://arxiv.org/pdf/1407.2831
4b. https://mars.asu.edu/christensen/docs/christensen_tesreview_2001.pdf (TES albedo, not read)
5. https://www.jpl.nasa.gov/images/pia00917-color-variations-in-the-sky-at-sunset/
5b. https://svs.gsfc.nasa.gov/11875
6. https://nssdc.gsfc.nasa.gov/planetary/factsheet/joviansatfact.html
7. https://www.uni-muenster.de/imperia/md/content/planetology/lectures/ss14/143311/izenberg_et_al._2014.pdf and https://arxiv.org/pdf/1703.02670
8. https://en.wikipedia.org/wiki/Enceladus and https://en.wikipedia.org/wiki/Bond_albedo
9. https://boris.unibe.ch/181854
