# Third-party data

Datasets the `planetary-bake` tool can fetch (catalogue: `extensions/planetary/planetary-bake/src/catalog.rs`). The engine code is `MIT OR Apache-2.0`; the data below has separate terms. Terms were read from the publishers' pages on 2026-11-28 (see `.planning/research/real-earth-data.md`). `licences.rs` fails if a catalogue id is missing from this file.

## Distribution

- Tile packs and source rasters are built locally by `planetary-bake` and are never committed (decision D-05). A test (`planetary-bake/tests/licences.rs`) fails if git tracks a `.pack`, `.tif` or `.tiff` outside the fixture directory.
- The only tracked dataset bytes are `extensions/planetary/planetary-dataset/tests/fixtures/{index.bin,tiles.pack}` (about 4 KB). They are a synthetic polynomial field written by the pyramid builder (test `committed_fixture_matches_builder_and_reads_back` in `planetary-dataset/tests/pyramid.rs`, regenerated with `UPDATE_FIXTURE=1`). They contain no real data and need no licence.
- Each bake writes an `ATTRIBUTION.txt` next to its output with the credit strings below.

## Sources

### gebco2026-ice
- Title: GEBCO 2026 grid, ice-surface elevation, GeoTIFF
- Publisher: GEBCO Compilation Group (hosted by BODC at CEDA)
- URL: https://dap.ceda.ac.uk/bodc/gebco/global/gebco_2026/ice_surface_elevation/geotiff/gebco_2026_geotiff.zip?download=1
- Licence (catalogue): Public domain (GEBCO terms of use: credit the source, do not imply endorsement, not for navigation)
- Credit: GEBCO Compilation Group (2026) GEBCO 2026 Grid. Use the citation and DOI published at https://www.gebco.net/data-products/gridded-bathymetry-data
- Terms read: 2026-11-28. The research file verified the GEBCO terms page for the 2024 grid; the 2026 page links the same terms (the 2026 terms text itself was not separately re-read).
- Obligations: credit GEBCO; do not imply GEBCO/IHO/IOC endorsement; not for navigation.
- Pinned SHA-256: none (not yet recorded from a verified download in the catalogue).

### bmng-base-2004-09
- Title: NASA Blue Marble Next Generation base map (no relief shading), September 2004, 2 km, GeoTIFF
- Publisher: NASA Earth Observatory (data courtesy Reto Stockli, NASA Goddard Space Flight Center)
- URL: https://assets.science.nasa.gov/content/dam/science/esd/eo/images/bmng/bmng-base/september/world.200409.3x21600x10800_geo.tif
- Licence (catalogue): NASA Earth Observatory imagery: NASA media are generally not subject to copyright in the United States; the page asks users to credit "NASA Earth Observatory". No licence text is given on the page. The NASA insignia and logotype are not covered.
- Credit: Blue Marble Next Generation: NASA Earth Observatory (data courtesy Reto Stockli, NASA Goddard Space Flight Center), https://science.nasa.gov/earth/earth-observatory/blue-marble-next-generation
- Terms read: 2026-11-28 (BMNG page and the NASA media page).
- Obligations: credit NASA Earth Observatory; use no NASA marks (insignia, logotype, identifiers). The absence of an explicit licence text is a limit of the source, not something this repository resolves.

### bmng500-base-2004-09-a1, -a2, -b1, -b2, -c1, -c2, -d1, -d2
The eight 21600 x 21600 pieces (A..D west to east, 1 north, 2 south) of the 500 m Blue Marble Next Generation base map, September 2004. Ids: `bmng500-base-2004-09-a1`, `bmng500-base-2004-09-a2`, `bmng500-base-2004-09-b1`, `bmng500-base-2004-09-b2`, `bmng500-base-2004-09-c1`, `bmng500-base-2004-09-c2`, `bmng500-base-2004-09-d1`, `bmng500-base-2004-09-d2`.
- Publisher, licence, credit, terms read date and obligations: identical to `bmng-base-2004-09` above (the catalogue shares one licence and one credit string for them).
- URL pattern: https://assets.science.nasa.gov/content/dam/science/esd/eo/images/bmng/bmng-base/september/world.200409.3x21600x21600.{A1,A2,B1,B2,C1,C2,D1,D2}_geo.tif
- Pinned SHA-256: one verified download each (2026-11-28); NASA publishes no hashes.

## Excluded from shipped assets (D-04)

Not in the catalogue, not used, and never to be shipped in tiles or the repository. They may only be used for a local bake by someone who accepts their terms.

| Source | Terms (research file) | Reason |
|--------|-----------------------|--------|
| FABDEM | CC BY-NC-SA 4.0 | non-commercial and share-alike conflict with an MIT/Apache repository |
| OpenStreetMap-derived data | ODbL | share-alike on derived databases |
| GSHHG | GNU LGPL (README snippet; not read in full) | awkward to combine with MIT/Apache; Natural Earth covers the need |
| HydroSHEDS / HydroRIVERS | v2 CC BY 4.0 versus v1 CC BY-NC 3.0, conflicting; terms page not read (unverified) | exact product and version must be confirmed before any use |
| ALOS AW3D30 | JAXA terms text not read (unverified) | treat as build-locally until read |
| Copernicus DEM GLO-30 | licence read in full; Article 6 flow-down terms | only as a separate data pack with its own notice; not in the shipped set |

## Not verified

- ETOPO 2022 was researched but is not in the catalogue; its upstream terms were not stated on the pages read.
- NASADEM, ESA WorldCover, Natural Earth: researched only, not used by the bake; terms in the research file are partly unverified.
- The dates above are the dates the research file records; they were not re-fetched when this file was written.

## Scanned materials

- `extensions/conventional-3d/assets/materials/*` and `extensions/physics/physics-demo/assets/pool/wood066/`: ambientCG PBR scans, CC0 1.0 (credit "ambientCG.com", no obligation). The source page and pack id of each is in its `source.ron`.
