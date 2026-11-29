//! Known source datasets. URLs and sizes come from the publishers' pages read on 2026-11-28
//! (see `.planning/research/real-earth-data.md`). A pinned SHA-256 is recorded only when it has
//! been verified against a real download; until then it is `None` and the tool refuses to treat
//! a download as verified unless the user supplies the hash (`--sha256`).

/// One downloadable dataset.
#[derive(Clone, Copy, Debug)]
pub struct DatasetSpec {
    pub id: &'static str,
    pub title: &'static str,
    pub url: &'static str,
    /// Approximate download size in bytes (publisher figure, not a pin).
    pub approx_bytes: u64,
    /// Lower bound on the complete file size, used to reject partial downloads when the exact
    /// size is unknown. The server's Content-Length (HEAD request) is used when available.
    pub min_bytes: u64,
    /// Pinned SHA-256 of the downloaded file, when verified.
    pub sha256: Option<&'static str>,
    /// File name inside the cache directory.
    pub file_name: &'static str,
    pub licence: &'static str,
    pub attribution: &'static str,
    /// True when baked tiles may be redistributed with the attribution.
    pub redistributable: bool,
    pub notes: &'static str,
}

const BMNG_LICENCE: &str = "NASA Earth Observatory imagery: NASA media are generally not subject to copyright in the United States; the Blue Marble Next Generation page asks users to credit \"NASA Earth Observatory\" (no licence text is given on the page). The NASA insignia and logotype are not covered.";
const BMNG_ATTRIBUTION: &str = "Blue Marble Next Generation: NASA Earth Observatory (data courtesy Reto Stockli, NASA Goddard Space Flight Center), https://science.nasa.gov/earth/earth-observatory/blue-marble-next-generation";

pub const CATALOG: &[DatasetSpec] = &[
    DatasetSpec {
        id: "gebco2026-ice",
        title: "GEBCO 2026 grid, ice-surface elevation, GeoTIFF",
        url: "https://dap.ceda.ac.uk/bodc/gebco/global/gebco_2026/ice_surface_elevation/geotiff/gebco_2026_geotiff.zip?download=1",
        approx_bytes: 4_000_000_000,
        // Lower bound until the exact size is recorded from a verified download.
        min_bytes: 3_500_000_000,
        sha256: None,
        file_name: "gebco_2026_geotiff.zip",
        licence: "Public domain (GEBCO terms of use: credit the source, do not imply endorsement, not for navigation)",
        attribution: "GEBCO Compilation Group (2026) GEBCO 2026 Grid. Use the citation and DOI published at https://www.gebco.net/data-products/gridded-bathymetry-data",
        redistributable: true,
        notes: "A zip of GeoTIFF tiles; unzip it and pass every .tif to `bake --source`. Run `inspect` on one tile first to confirm the layout.",
    },
    DatasetSpec {
        id: "bmng-base-2004-09",
        title: "NASA Blue Marble Next Generation base map (no relief shading), September 2004, 2 km, GeoTIFF",
        url: "https://assets.science.nasa.gov/content/dam/science/esd/eo/images/bmng/bmng-base/september/world.200409.3x21600x10800_geo.tif",
        approx_bytes: 182_069_876,
        // Exact Content-Length of the file as served on 2026-11-28; a shorter file is a partial transfer.
        min_bytes: 182_069_876,
        // SHA-256 of the complete file from one verified download (2026-11-28); NASA publishes none.
        sha256: Some("7865f4ff14bbe8a3e709cc2219fb44f34f76953a3bae47e884a3ce7f94cc18fa"),
        file_name: "world.200409.3x21600x10800_geo.tif",
        licence: "NASA Earth Observatory imagery: NASA media are generally not subject to copyright in the United States; the Blue Marble Next Generation page asks users to credit \"NASA Earth Observatory\" (no licence text is given on the page). The NASA insignia and logotype are not covered.",
        attribution: "Blue Marble Next Generation: NASA Earth Observatory (data courtesy Reto Stockli, NASA Goddard Space Flight Center), https://science.nasa.gov/earth/earth-observatory/blue-marble-next-generation",
        redistributable: true,
        notes: "8-bit RGB, 21600 x 10800, deflate strips, pixel-is-area, 1/60 degree. Pass it to `bake-colour --source`. Deep ocean is a uniform fill colour (2,5,20); the base map carries no sea ice.",
    },
    DatasetSpec {
        id: "bmng500-base-2004-09-a1",
        title: "NASA Blue Marble Next Generation base map (no relief shading), September 2004, 500 m, piece A1 of 8, GeoTIFF",
        url: "https://assets.science.nasa.gov/content/dam/science/esd/eo/images/bmng/bmng-base/september/world.200409.3x21600x21600.A1_geo.tif",
        approx_bytes: 327557313,
        // Exact size of the file as served on 2026-11-28; a shorter file is a partial transfer.
        min_bytes: 327557313,
        // SHA-256 of the complete file from one verified download (2026-11-28); NASA publishes none.
        sha256: Some("466a291e861b758783d80ac64a51f5db56b242b619840820552c57e0c506840d"),
        file_name: "world.200409.3x21600x21600.A1_geo.tif",
        licence: BMNG_LICENCE,
        attribution: BMNG_ATTRIBUTION,
        redistributable: true,
        notes: "One of eight 21600 x 21600 8-bit RGB pieces (A..D west to east, 1 north, 2 south; deflate, one row per strip) of the 86400 x 43200 global 500 m image. Fetch all eight, then pass every file to `bake-colour --source`.",
    },
    DatasetSpec {
        id: "bmng500-base-2004-09-a2",
        title: "NASA Blue Marble Next Generation base map (no relief shading), September 2004, 500 m, piece A2 of 8, GeoTIFF",
        url: "https://assets.science.nasa.gov/content/dam/science/esd/eo/images/bmng/bmng-base/september/world.200409.3x21600x21600.A2_geo.tif",
        approx_bytes: 36648757,
        // Exact size of the file as served on 2026-11-28; a shorter file is a partial transfer.
        min_bytes: 36648757,
        // SHA-256 of the complete file from one verified download (2026-11-28); NASA publishes none.
        sha256: Some("1fc1e84428dd3275c5293dc73b455fa42c7cb274e317a9895dfa86cbee23c2f7"),
        file_name: "world.200409.3x21600x21600.A2_geo.tif",
        licence: BMNG_LICENCE,
        attribution: BMNG_ATTRIBUTION,
        redistributable: true,
        notes: "One of eight 21600 x 21600 8-bit RGB pieces (A..D west to east, 1 north, 2 south; deflate, one row per strip) of the 86400 x 43200 global 500 m image. Fetch all eight, then pass every file to `bake-colour --source`.",
    },
    DatasetSpec {
        id: "bmng500-base-2004-09-b1",
        title: "NASA Blue Marble Next Generation base map (no relief shading), September 2004, 500 m, piece B1 of 8, GeoTIFF",
        url: "https://assets.science.nasa.gov/content/dam/science/esd/eo/images/bmng/bmng-base/september/world.200409.3x21600x21600.B1_geo.tif",
        approx_bytes: 310903251,
        // Exact size of the file as served on 2026-11-28; a shorter file is a partial transfer.
        min_bytes: 310903251,
        // SHA-256 of the complete file from one verified download (2026-11-28); NASA publishes none.
        sha256: Some("7b5886e3de3fb492582f26d71132329b09024c9e0b760e505ae1f112b9aefcd6"),
        file_name: "world.200409.3x21600x21600.B1_geo.tif",
        licence: BMNG_LICENCE,
        attribution: BMNG_ATTRIBUTION,
        redistributable: true,
        notes: "One of eight 21600 x 21600 8-bit RGB pieces (A..D west to east, 1 north, 2 south; deflate, one row per strip) of the 86400 x 43200 global 500 m image. Fetch all eight, then pass every file to `bake-colour --source`.",
    },
    DatasetSpec {
        id: "bmng500-base-2004-09-b2",
        title: "NASA Blue Marble Next Generation base map (no relief shading), September 2004, 500 m, piece B2 of 8, GeoTIFF",
        url: "https://assets.science.nasa.gov/content/dam/science/esd/eo/images/bmng/bmng-base/september/world.200409.3x21600x21600.B2_geo.tif",
        approx_bytes: 241338334,
        // Exact size of the file as served on 2026-11-28; a shorter file is a partial transfer.
        min_bytes: 241338334,
        // SHA-256 of the complete file from one verified download (2026-11-28); NASA publishes none.
        sha256: Some("1887831a8de5200cf768b49d36752fe03d69a241b7ef3b12499abfd063f0f38e"),
        file_name: "world.200409.3x21600x21600.B2_geo.tif",
        licence: BMNG_LICENCE,
        attribution: BMNG_ATTRIBUTION,
        redistributable: true,
        notes: "One of eight 21600 x 21600 8-bit RGB pieces (A..D west to east, 1 north, 2 south; deflate, one row per strip) of the 86400 x 43200 global 500 m image. Fetch all eight, then pass every file to `bake-colour --source`.",
    },
    DatasetSpec {
        id: "bmng500-base-2004-09-c1",
        title: "NASA Blue Marble Next Generation base map (no relief shading), September 2004, 500 m, piece C1 of 8, GeoTIFF",
        url: "https://assets.science.nasa.gov/content/dam/science/esd/eo/images/bmng/bmng-base/september/world.200409.3x21600x21600.C1_geo.tif",
        approx_bytes: 702189615,
        // Exact size of the file as served on 2026-11-28; a shorter file is a partial transfer.
        min_bytes: 702189615,
        // SHA-256 of the complete file from one verified download (2026-11-28); NASA publishes none.
        sha256: Some("804c996a7fe1ccd73debe00ad2dc18b1b33f2a836843bdc1d799bc858dfd6817"),
        file_name: "world.200409.3x21600x21600.C1_geo.tif",
        licence: BMNG_LICENCE,
        attribution: BMNG_ATTRIBUTION,
        redistributable: true,
        notes: "One of eight 21600 x 21600 8-bit RGB pieces (A..D west to east, 1 north, 2 south; deflate, one row per strip) of the 86400 x 43200 global 500 m image. Fetch all eight, then pass every file to `bake-colour --source`.",
    },
    DatasetSpec {
        id: "bmng500-base-2004-09-c2",
        title: "NASA Blue Marble Next Generation base map (no relief shading), September 2004, 500 m, piece C2 of 8, GeoTIFF",
        url: "https://assets.science.nasa.gov/content/dam/science/esd/eo/images/bmng/bmng-base/september/world.200409.3x21600x21600.C2_geo.tif",
        approx_bytes: 189537978,
        // Exact size of the file as served on 2026-11-28; a shorter file is a partial transfer.
        min_bytes: 189537978,
        // SHA-256 of the complete file from one verified download (2026-11-28); NASA publishes none.
        sha256: Some("76cc0894b441decd095089e25c3d90d04c142d44c7fb5657d79b2b840e65d100"),
        file_name: "world.200409.3x21600x21600.C2_geo.tif",
        licence: BMNG_LICENCE,
        attribution: BMNG_ATTRIBUTION,
        redistributable: true,
        notes: "One of eight 21600 x 21600 8-bit RGB pieces (A..D west to east, 1 north, 2 south; deflate, one row per strip) of the 86400 x 43200 global 500 m image. Fetch all eight, then pass every file to `bake-colour --source`.",
    },
    DatasetSpec {
        id: "bmng500-base-2004-09-d1",
        title: "NASA Blue Marble Next Generation base map (no relief shading), September 2004, 500 m, piece D1 of 8, GeoTIFF",
        url: "https://assets.science.nasa.gov/content/dam/science/esd/eo/images/bmng/bmng-base/september/world.200409.3x21600x21600.D1_geo.tif",
        approx_bytes: 461982842,
        // Exact size of the file as served on 2026-11-28; a shorter file is a partial transfer.
        min_bytes: 461982842,
        // SHA-256 of the complete file from one verified download (2026-11-28); NASA publishes none.
        sha256: Some("5cbccfc627008d6e2b05e5dbe234f0ebb5fbbc331c6a2fe7038c7308e0b0419b"),
        file_name: "world.200409.3x21600x21600.D1_geo.tif",
        licence: BMNG_LICENCE,
        attribution: BMNG_ATTRIBUTION,
        redistributable: true,
        notes: "One of eight 21600 x 21600 8-bit RGB pieces (A..D west to east, 1 north, 2 south; deflate, one row per strip) of the 86400 x 43200 global 500 m image. Fetch all eight, then pass every file to `bake-colour --source`.",
    },
    DatasetSpec {
        id: "bmng500-base-2004-09-d2",
        title: "NASA Blue Marble Next Generation base map (no relief shading), September 2004, 500 m, piece D2 of 8, GeoTIFF",
        url: "https://assets.science.nasa.gov/content/dam/science/esd/eo/images/bmng/bmng-base/september/world.200409.3x21600x21600.D2_geo.tif",
        approx_bytes: 228398882,
        // Exact size of the file as served on 2026-11-28; a shorter file is a partial transfer.
        min_bytes: 228398882,
        // SHA-256 of the complete file from one verified download (2026-11-28); NASA publishes none.
        sha256: Some("1571e806b29c53e1a4e5a927e2474692be924db53d0cb6664a1e8960a0fbd67f"),
        file_name: "world.200409.3x21600x21600.D2_geo.tif",
        licence: BMNG_LICENCE,
        attribution: BMNG_ATTRIBUTION,
        redistributable: true,
        notes: "One of eight 21600 x 21600 8-bit RGB pieces (A..D west to east, 1 north, 2 south; deflate, one row per strip) of the 86400 x 43200 global 500 m image. Fetch all eight, then pass every file to `bake-colour --source`.",
    },
];

pub fn find(id: &str) -> Option<&'static DatasetSpec> {
    CATALOG.iter().find(|d| d.id == id)
}
