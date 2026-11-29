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
];

pub fn find(id: &str) -> Option<&'static DatasetSpec> {
    CATALOG.iter().find(|d| d.id == id)
}
