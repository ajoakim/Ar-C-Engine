//! Dataset height source of a planet (ADR-0021, plan 14-02).
//!
//! `PlanetTerrain` is either procedural (unchanged) or dataset-backed: heights come from a
//! [`HeightProvider`] (a cube-face int16 tile pyramid, implemented by `planetary-dataset`). This
//! module holds the trait, the configuration of the optional invented detail, the level mapping
//! and the index-derived residual of the dataset arm. Everything here is exact-op arithmetic
//! (`+ - * /`, `sqrt`, `floor`, integer maths): there is no trigonometry (ADR-0008).
//!
//! Level rule: a mesh vertex of a cell at level `L` reads the pyramid at sample level
//! `k = L + e`, where `e` depends only on the topology (`e = log2` of the cells per face edge for
//! the cube topology), never on which tiles happen to be resident. Levels beyond the finest
//! sample level read the finest level (bilinear), levels below the coarsest read the coarsest.

use core::f64::consts::FRAC_PI_2;
use std::sync::Arc;

use engine_sdk::DVec3;
use engine_sdk::procedural::layer_seed;

use crate::patch_id::PatchId;
use crate::terrain::{TerrainSample, fast_noise_3d};

/// Snapshot of the tile caches of a height provider (monotonic counters plus the bytes held now).
/// `colour` sums the day and water colour layers. Plan 14-06.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DatasetStats {
    pub height_hits: u64,
    pub height_misses: u64,
    pub colour_hits: u64,
    pub colour_misses: u64,
    pub water_hits: u64,
    pub water_misses: u64,
    /// Decoded tile bytes held by all layer caches.
    pub resident_bytes: u64,
    /// Lookups that found no tile at any level (served as height 0).
    pub missing_lookups: u64,
}

/// Height source of a dataset-backed planet. Implemented by `planetary-dataset`.
///
/// Heights are metres above the reference sphere (negative below sea level). The provider must
/// be deterministic: the same direction and level always give the same bits.
pub trait HeightProvider: Send + Sync {
    /// Deepest sample level (`finest tile level + log2(tile intervals)`).
    fn max_sample_level(&self) -> u8;

    /// Coarsest sample level (`log2(tile intervals)`, the lattice of the level-0 tiles).
    fn min_sample_level(&self) -> u8;

    /// Height in metres at unit direction `d`, sampled from the pyramid at lattice level
    /// `sample_level` (clamped to the available range). A missing tile falls back to the nearest
    /// coarser level that has one; `None` only if no level has it.
    fn height_at_dir(&self, d: DVec3, sample_level: u8) -> Option<f64>;

    /// Cache counters for telemetry; all zero for a provider without caches.
    fn stats(&self) -> DatasetStats {
        DatasetStats::default()
    }

    /// Exact stored minimum and maximum node height of tile `id`.
    fn tile_height_range(&self, id: PatchId) -> Option<(i16, i16)>;

    /// Largest `mip_error` of any tile of `tile_level` (metres): the largest difference between
    /// a node of that level and the midpoint upsample of its parent level.
    fn mip_residual(&self, tile_level: u8) -> f64;

    /// Local bounds of the tile that contains `d` at the tile level of `sample_level` (clamped to
    /// the available levels); `None` when the tile is absent.
    fn local_bound(&self, d: DVec3, sample_level: u8) -> Option<LocalBound>;

    /// Smallest and largest node height of the whole pyramid (metres).
    fn height_extent(&self) -> (f64, f64);

    /// Radius of the reference sphere the heights refer to (metres).
    fn radius_m(&self) -> f64;

    /// Sample levels `(coarsest, finest)` of the colour layer, `None` when the dataset has no
    /// colour (the default). Plan 14-03.
    fn colour_levels(&self) -> Option<(u8, u8)> {
        None
    }

    /// sRGB colour (bytes) at unit direction `d`, read at colour sample level `sample_level`
    /// (clamped to [`HeightProvider::colour_levels`]); `None` without a colour layer or when no
    /// level has the tile. Must be deterministic like the heights.
    fn colour_at_dir(&self, _d: DVec3, _sample_level: u8) -> Option<[u8; 3]> {
        None
    }

    /// Like [`HeightProvider::colour_at_dir`] for a water vertex: the image with land replaced
    /// by the nearest water colour. Defaults to the plain colour layer.
    fn water_colour_at_dir(&self, d: DVec3, sample_level: u8) -> Option<[u8; 3]> {
        self.colour_at_dir(d, sample_level)
    }

    /// Whether the dataset has a water class layer (plan 14-05b). Without one every point at or
    /// below sea level is water, flat at sea level (the rule of plans 14-02 to 14-05).
    fn has_water_class(&self) -> bool {
        false
    }

    /// Class of the surface at `d` (`None` without a water class layer or when its tile cannot
    /// be read, which falls back to the old rule); `raw` is the height read at `d`.
    fn surface_at_dir(&self, _d: DVec3, _raw: f64) -> Option<SurfaceSample> {
        None
    }

    /// What the finest tiles below the tile of `tile_level` that contains `d` hold, for the
    /// height bounds of a cell (`None` without a water class layer).
    fn water_bound(&self, _d: DVec3, _tile_level: u8) -> Option<WaterBound> {
        None
    }

    /// Lowest land height (metres, at most zero) of the dataset; zero without a water class layer.
    fn land_min_m(&self) -> f64 {
        0.0
    }
}

/// Class of a dataset surface point (plan 14-05b).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SurfaceClass {
    Land,
    /// Ocean: flat at sea level.
    Ocean,
    /// Inland water: flat at this level (metres, may be below zero or far above it).
    Lake(f64),
}

/// Result of [`HeightProvider::surface_at_dir`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceSample {
    pub class: SurfaceClass,
    /// Range of the land heights of the finest tile that contains the point; the drawn land
    /// height is clamped to it.
    pub land_lo: f64,
    pub land_hi: f64,
    /// Share of the four surrounding nodes' bilinear weight that is not land, 0 to 1.
    pub water_frac: f64,
    /// Level of the water the point is measured against (a neighbouring lake's level, else 0).
    pub ref_level: f64,
}

/// What a tile and everything below it holds, for the height bounds of a cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterBound {
    /// Range of the land node heights (metres), `None` without land.
    pub land: Option<(f64, f64)>,
    /// Whether any node is ocean (drawn at sea level).
    pub ocean: bool,
    /// Range of the inland water levels (metres), `None` without inland water.
    pub lake: Option<(f64, f64)>,
}

/// Bounds of one pyramid tile, from the index only (no node is read).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocalBound {
    /// Bound (metres) on how far the surface of any finer pyramid level can differ from the
    /// surface of this tile's own level, anywhere inside the tile: the sum over the levels below
    /// the tile of the largest mip error in the subtree, with the difference between the baked
    /// midpoint weights and the reader's tangent-space weights added.
    pub err_sub: f64,
    /// Bound (metres) on the difference of two adjacent nodes of this tile.
    pub grad: f64,
    /// Smallest and largest stored node of the tile and of every finer tile below it (metres):
    /// the surface of any pyramid level inside the tile lies between them.
    pub lo: f64,
    pub hi: f64,
}

/// Shared handle to a [`HeightProvider`] with the equality and `Debug` that configuration types
/// need (two handles are equal when they point at the same provider).
#[derive(Clone)]
pub struct DatasetHeights(pub Arc<dyn HeightProvider>);

impl DatasetHeights {
    #[must_use]
    pub fn new(provider: Arc<dyn HeightProvider>) -> Self {
        Self(provider)
    }
}

impl PartialEq for DatasetHeights {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl core::fmt::Debug for DatasetHeights {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "DatasetHeights(levels {}..={})",
            self.0.min_sample_level(),
            self.0.max_sample_level()
        )
    }
}

/// Invented fine detail below the native resolution of the dataset (ADR-0021 item 6).
///
/// Zero-mean value-noise octaves whose wavelengths are shorter than the native lattice spacing,
/// so they only appear on mesh levels finer than the finest sample level. The sum never exceeds
/// `cap_m` in magnitude, it is damped to zero over water and flat ground, and it is off by
/// default.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DetailConfig {
    pub enabled: bool,
    /// Hard cap of the detail magnitude in metres (not scaled by the relief setting).
    pub cap_m: f64,
}

impl Default for DetailConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            cap_m: 40.0,
        }
    }
}

impl DetailConfig {
    /// The setting the flight example and the app use for a dataset planet unless told otherwise:
    /// on, capped at [`DETAIL_DEFAULT_CAP_M`] metres.
    #[must_use]
    pub fn recommended() -> Self {
        Self {
            enabled: true,
            cap_m: DETAIL_DEFAULT_CAP_M,
        }
    }
}

/// Cap of [`DetailConfig::recommended`] (metres).
pub const DETAIL_DEFAULT_CAP_M: f64 = 120.0;
/// Largest accepted [`DetailConfig::cap_m`].
pub const DETAIL_CAP_MAX_M: f64 = 500.0;
/// Number of detail octaves (wavelengths native / 1 down to native / 2^(N-1)).
pub const DETAIL_OCTAVES: u32 = 6;
/// Local slope variation at which the detail is fully on: the difference of two neighbouring
/// pyramid levels over the node spacing (a dimensionless slope, about 2.3 degrees). Flatter
/// ground gets proportionally less, down to [`DETAIL_LAND_FLOOR`].
pub const DETAIL_SLOPE_REF: f64 = 0.04;
/// Share of the detail amplitude that flat land keeps (open water gets none).
pub const DETAIL_LAND_FLOOR: f64 = 0.06;
/// Layer name and version of the detail noise seed.
pub const DETAIL_NOISE_LAYER: &str = "planet.dataset.detail";
pub const DETAIL_NOISE_VERSION: u32 = 1;
/// Layer names of the amplitude field and the domain warp of the detail noise (plan 14-05b).
pub const DETAIL_SHAPE_LAYER: &str = "planet.dataset.detail.shape";
/// Wavelength (metres) of the smooth, non-repeating field that varies the detail amplitude from
/// place to place (rugged districts and quiet ones), so no part of a landscape looks like another.
pub const DETAIL_MACRO_WAVE_M: f64 = 60_000.0;
/// Lowest share of the detail amplitude the macro field leaves (it never exceeds 1).
pub const DETAIL_MACRO_FLOOR: f64 = 0.45;
/// Upper bound of `|bicubic - bilinear|` as a multiple of the largest difference between two
/// adjacent nodes of the stencil (Catmull-Rom, tensor product); see `planetary_dataset::interp`.
pub const CUBIC_DEVIATION: f64 = 0.5;
/// Ocean depth (m) at which the depth tint saturates.
pub const OCEAN_DEPTH_FULL_M: f64 = 6000.0;

/// Dataset configuration of a planet: the provider and the detail setting.
#[derive(Clone, Debug, PartialEq)]
pub struct DatasetSource {
    pub heights: DatasetHeights,
    pub detail: DetailConfig,
}

impl DatasetSource {
    /// Highest possible surface height (metres) with the given relief scale: the highest node
    /// times the scale plus the detail cap when the detail is on.
    #[must_use]
    pub fn max_height_m(&self, relief_scale: f64) -> f64 {
        let (_, hi) = self.heights.0.height_extent();
        let land = if hi > 0.0 { hi } else { 0.0 };
        land * relief_scale
            + if self.detail.enabled {
                self.detail.cap_m
            } else {
                0.0
            }
    }
}

/// Cube lattice level offset `e` for a topology whose level-0 sample spacing is `sample_angle0`
/// (radians), and whether the topology's sample lattice coincides with the cube lattice (true
/// for the cube topology: its vertices are exactly the nodes of sample level `L + e`).
#[must_use]
pub fn level_offset(sample_angle0: f64) -> (u8, bool) {
    let mut spacing = FRAC_PI_2;
    let mut e = 0u8;
    while e < 30 && spacing >= sample_angle0 * core::f64::consts::SQRT_2 {
        spacing *= 0.5;
        e += 1;
    }
    (e, spacing == sample_angle0)
}

/// Depth tint in `[0, 1]` for a water depth in metres (square root keeps the shelf resolved).
#[must_use]
pub fn depth_tint(depth_m: f64) -> f64 {
    depth_tint_scaled(depth_m, OCEAN_DEPTH_FULL_M)
}

/// [`depth_tint`] with the saturation depth `full_m` (metres, `OCEAN_DEPTH_FULL_M` times the
/// bathymetry scale).
#[must_use]
pub fn depth_tint_scaled(depth_m: f64, full_m: f64) -> f64 {
    let t = depth_m / full_m;
    let t = t.clamp(0.0, 1.0);
    t.sqrt()
}

/// Per-vertex colour of a dataset mesh (plan 14-03): a land colour, a water colour and a water
/// mask. The fragment picks `mask >= 128 ? water : land`, so a coast never blends the two
/// surfaces' colours through intermediate palette entries. All values are sRGB bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VertexColour {
    /// Surface colour when the vertex is land (and the colour a water vertex shows over land).
    pub land: [u8; 3],
    /// Open-water colour: bathymetric depth ramp modulated by the image.
    pub water: [u8; 3],
    /// High byte of the shoreline field, see [`VertexColour::field`]: 255 deep in water, 0 deep on
    /// land, near 128 at the shore.
    pub mask: u8,
    /// Low byte of the shoreline field.
    pub mask_lo: u8,
    /// The same three values read one pyramid level coarser (the geomorph target of the colour,
    /// plan 14-05): a vertex that morphs to its parent's surface morphs to its parent's colour.
    pub morph_land: [u8; 3],
    pub morph_water: [u8; 3],
    pub morph_mask: u8,
    pub morph_mask_lo: u8,
    /// Local relief character 0..=255 (see `DETAIL_SLOPE_REF`): how rugged the ground is at the
    /// scale of this mesh level. Drives the fragment detail (rock exposure, bump strength).
    pub rough: u8,
    /// Relief character at blend 1 (plan 12-03: equals `rough` until plan 04/05 fill the target).
    pub morph_rough: u8,
    /// Slope byte at blend 1 (plan 12-05): the parent-level slope interpolated at this vertex;
    /// the vertex's own slope where no target exists.
    pub morph_slope: u8,
}

impl VertexColour {
    /// The shoreline field `0..=SHORE_FIELD_MAX` of the vertex (`mask * 255 + mask_lo`): a signed
    /// height above the local water level, normalised and clamped to a quarter of the vertex
    /// spacing, mapped linearly so that [`SHORE_FIELD_WATER`] and above is water. The fragment
    /// interpolates it across the triangle and thresholds it there, so the shore is the iso-line
    /// of a field and not the lattice of the vertices.
    #[must_use]
    pub fn field(&self) -> u32 {
        u32::from(self.mask) * 255 + u32::from(self.mask_lo)
    }

    /// The geomorph target of [`VertexColour::field`].
    #[must_use]
    pub fn morph_field(&self) -> u32 {
        u32::from(self.morph_mask) * 255 + u32::from(self.morph_mask_lo)
    }

    /// Whether the vertex is water.
    #[must_use]
    pub fn is_water(&self) -> bool {
        self.field() >= SHORE_FIELD_WATER
    }
}

/// Largest value of the shoreline field (`255 * 255`).
pub const SHORE_FIELD_MAX: u32 = 65025;
/// Smallest shoreline field value that is water (the field is 0.5 at the shore).
pub const SHORE_FIELD_WATER: u32 = 32513;
/// Fraction of the vertex spacing at which the signed height above the water saturates.
const SHORE_CLAMP_SLOPE: f64 = 0.25;
/// Smallest magnitude of the normalised field on either side of a lake's shore.
const SHORE_LAKE_FLOOR: f64 = 0.005;
/// Share of the clamp that the class nodes' water weight adds to the field (see [`shore_field`]).
const SHORE_NODE_GAIN: f64 = 0.25;
/// Smallest magnitude of the normalised field away from the shore of the class layer.
const SHORE_INTERIOR: f64 = 0.1;
/// Smallest magnitude (metres) of the signed height: a vertex always lies on its own side.
const SHORE_MIN_M: f64 = 0.001;

/// Encode a signed water height (`depth` positive under the water level, negative above it, in
/// metres) as a shoreline field value for vertices `spacing_m` apart; `frac` is the share of the
/// surrounding class nodes that are not land. Linear in `depth` within
/// the clamp, monotone, and on the side of `water` by its height (a vertex classed land stays
/// below [`SHORE_FIELD_WATER`] whatever its height) unless the class nodes' weight `frac`, which
/// adds up to a quarter of the clamp, says otherwise.
#[must_use]
pub fn shore_field(depth: f64, water: bool, spacing_m: f64, frac: f64, lake: bool) -> u32 {
    let c = (SHORE_CLAMP_SLOPE * spacing_m).max(2.0 * SHORE_MIN_M);
    // The surface of a lake is flat in the data (no bathymetry for most), so a water vertex at
    // the level says nothing about how far the shore is: both sides keep a floor of a twentieth
    // of the clamp there and a flat shore falls back to the midpoint of the edge, where the sea
    // trusts its heights down to a millimetre.
    let floor = if lake {
        SHORE_LAKE_FLOOR
    } else {
        SHORE_MIN_M / c
    };
    let u0 = (depth / c).clamp(-1.0, 1.0);
    let mut u = if water { u0.max(floor) } else { u0.min(-floor) };
    // Away from the class layer's shore (all four surrounding nodes of one kind) the value keeps
    // a margin from the threshold, so a flat sea floor or a depression floor at the water level
    // is never an ambiguous mix of the two surfaces.
    if water && frac >= 0.999 {
        u = u.max(SHORE_INTERIOR);
    } else if !water && frac <= 0.001 {
        u = u.min(-SHORE_INTERIOR);
    }
    // Where the data is flat at the water level (a delta, a lake, a shallow bank) the height says
    // nothing about the shore: the weight of the class nodes around the point (0.5 at their
    // boundary) adds a smooth ramp, so the iso-line is sub-vertex accurate there. The sum is not
    // pinned to the vertex's side: a pinned vertex is a plateau at the threshold, and the iso-line
    // wanders along it (the stair steps of the former field); the shader blends the two colours.
    let u = (u + SHORE_NODE_GAIN * (2.0 * frac - 1.0)).clamp(-1.0, 1.0);
    ((0.5 + 0.5 * u) * f64::from(SHORE_FIELD_MAX)).round() as u32
}

/// Land colour of a depression shore vertex that has none in either colour layer (see
/// `DatasetArm::colour_parts`): a pale dry-ground tone.
const SHORE_FALLBACK: [u8; 3] = [112, 104, 78];
/// Land colour of a lake vertex (see `DatasetArm::colour_parts`): a muted olive bank.
const LAKE_BANK: [u8; 3] = [88, 94, 72];

/// Colour of the uniform deep-ocean fill of the Blue Marble base map (the image carries no
/// bathymetry there): where the image shows this colour the depth ramp is used alone.
pub const IMAGE_DEEP_FILL: [u8; 3] = [2, 5, 20];

/// Ocean colour per depth tint `t = r / 7` (shallow turquoise shelf to deep navy), sRGB bytes.
const OCEAN_RAMP: [[i32; 3]; 8] = [
    [28, 82, 112],
    [24, 72, 112],
    [20, 62, 108],
    [16, 54, 100],
    [13, 46, 92],
    [11, 40, 84],
    [9, 34, 76],
    [7, 28, 68],
];

/// Largest weight of the image colour in a water colour (the rest is the depth ramp): coastal
/// water in the base map is darker than open shelf water and would otherwise outline coasts.
pub const IMAGE_WATER_WEIGHT: f64 = 0.6;

/// Ocean ramp colour at depth tint `t` in `[0, 1]` (linear interpolation, bytes).
#[must_use]
pub fn ocean_ramp(t: f64) -> [f64; 3] {
    let x = t.clamp(0.0, 1.0) * 7.0;
    let i = (x.floor() as usize).min(6);
    let f = x - i as f64;
    let (a, b) = (OCEAN_RAMP[i], OCEAN_RAMP[i + 1]);
    [
        f64::from(a[0]) * (1.0 - f) + f64::from(b[0]) * f,
        f64::from(a[1]) * (1.0 - f) + f64::from(b[1]) * f,
        f64::from(a[2]) * (1.0 - f) + f64::from(b[2]) * f,
    ]
}

/// Water colour from the depth tint `t` and the image colour `img` at the vertex: the depth ramp
/// where the image shows only the deep-ocean fill, the image colour where it departs from it
/// (shelves, reefs, turbid or inland water).
#[must_use]
pub fn water_colour(t: f64, img: [u8; 3]) -> [u8; 3] {
    let base = ocean_ramp(t);
    let dev = (0..3)
        .map(|k| (i32::from(img[k]) - i32::from(IMAGE_DEEP_FILL[k])).abs())
        .max()
        .unwrap_or(0);
    let w = ((f64::from(dev) - 6.0) / 30.0).clamp(0.0, 1.0) * IMAGE_WATER_WEIGHT;
    let mut out = [0u8; 3];
    for k in 0..3 {
        let v = base[k] * (1.0 - w) + f64::from(img[k]) * w;
        out[k] = (v + 0.5).floor().clamp(0.0, 255.0) as u8;
    }
    out
}

/// Colour of inland water: a murky green-blue that darkens with the depth below the surface
/// (`depth_m`; 0 for the many lakes without bathymetry, which get a flat mid-dark tone, the
/// shallow margin comes from the fragment shader's shore ramp). The base map's own pixel adds
/// only its blue part: it can be any colour on a lake (the water layer is the sea's there), a
/// flat cyan or a pink would read as no water at all.
#[must_use]
pub fn lake_colour(depth_m: f64, img: [u8; 3]) -> [u8; 3] {
    const SHALLOW: [f64; 3] = [92.0, 128.0, 118.0];
    const DEEP: [f64; 3] = [26.0, 62.0, 82.0];
    let t = (depth_m.max(0.0) / 25.0).clamp(0.7, 1.0);
    let w = if blue_dominant(img) { 0.3 } else { 0.0 };
    let mut out = [0u8; 3];
    for k in 0..3 {
        let base = SHALLOW[k] * (1.0 - t) + DEEP[k] * t;
        out[k] = (base * (1.0 - w) + f64::from(img[k]) * w + 0.5)
            .floor()
            .clamp(0.0, 255.0) as u8;
    }
    out
}

/// Whether an image colour is blue-dominant (the sea, a lake, the dilated water colour of the
/// water layer): sand, rock, salt and vegetation are not.
#[must_use]
pub fn blue_dominant(c: [u8; 3]) -> bool {
    let (r, g, b) = (i32::from(c[0]), i32::from(c[1]), i32::from(c[2]));
    b >= r + 12 && b >= g - 3
}

/// Mean of `|a|` for the signed value noise `a = 2 n - 1` of the detail octaves (measured over
/// 400 000 samples, see the test `detail_octave_terms_are_zero_mean_and_bounded`).
const NOISE_MEAN_ABS: f64 = 0.303;

/// Ridged variant of the signed octave noise `a` in `[-1, 1]`: sharp crests where `a` crosses
/// zero, centred (mean about zero) and scaled so that `|r| <= 1`.
#[must_use]
fn ridged_term(a: f64) -> f64 {
    (NOISE_MEAN_ABS - a.abs()) * 1.43
}

/// Smooth step from 0 at `a` to 1 at `b` (exact-op).
#[must_use]
pub fn sstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How much fine relief a surface of this colour carries, in `[0.3, 1]`: glacier ice and snow
/// fields (bright, nearly grey) and sand (red-yellow, bright) are smooth, vegetation slightly
/// smoothed, bare rock and everything else rugged. Smooth weights, no hard class edges.
#[must_use]
pub fn cover_factor(rgb: [u8; 3]) -> f64 {
    let (r, g, b) = (f64::from(rgb[0]), f64::from(rgb[1]), f64::from(rgb[2]));
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let lum = (r + g + b) / 3.0;
    let sat = if mx > 0.0 { (mx - mn) / mx } else { 0.0 };
    let snow = sstep(150.0, 200.0, lum) * (1.0 - sstep(0.12, 0.3, sat));
    let sand = sstep(0.12, 0.35, (r - b) / (mx + 1.0)) * sstep(100.0, 160.0, lum) * (1.0 - snow);
    let veg = sstep(0.0, 0.12, (g - r) / (mx + 1.0)) * (1.0 - snow) * (1.0 - sand);
    (1.0 - 0.7 * snow - 0.45 * sand - 0.2 * veg).clamp(0.3, 1.0)
}

/// The dataset arm of a `PlanetTerrain`.
pub(crate) struct DatasetArm {
    provider: Arc<dyn HeightProvider>,
    relief: f64,
    /// Depth (metres) at which the water tint saturates (bathymetry scale applied).
    tint_full_m: f64,
    detail: DetailConfig,
    octave_seeds: [u64; DETAIL_OCTAVES as usize],
    /// Seeds of the amplitude field (index 0) and of the three warp components (1 to 3).
    shape_seeds: [u64; 4],
    kmin: u8,
    kmax: u8,
    /// Positive height of the highest node (metres, before relief).
    max_land_m: f64,
    /// The provider has a water class layer (plan 14-05b): classes decide what is water.
    water: bool,
    /// Lowest drawn height of the dataset (land or inland water, at most zero, before relief).
    min_m: f64,
}

/// What gates the invented detail at one point: `damp0 = altitude * character * cover` (before the
/// district field) and the ridged share of the noise.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DetailGate {
    pub damp0: f64,
    pub ridge: f64,
}

/// See [`DatasetArm::gpu_consts`].
pub(crate) struct DatasetGpuConsts {
    pub octave_seeds: [u64; DETAIL_OCTAVES as usize],
    pub shape_seeds: [u64; 4],
    pub kmax: u8,
    pub cap: f64,
    pub enabled: bool,
    pub radius: f64,
}

/// A dataset sample before its invented detail.
pub(crate) struct SampleParts {
    pub height: f64,
    pub mask: f64,
    /// `Some` when detail applies at this level.
    pub gate: Option<DetailGate>,
}

/// Surface class of one point (see `DatasetArm::classify`).
struct Classed {
    water: bool,
    /// Level of an inland water body (`None` for the sea and for land).
    lake: Option<f64>,
    /// Depth tint of water.
    tint: f64,
    /// Share of the surrounding nodes' weight that is not land.
    frac: f64,
    /// Range of the land heights of the tile (land with a class layer only).
    land: Option<(f64, f64)>,
    /// Level of the water this point is measured against for the shoreline field (metres).
    ref_level: f64,
}

/// What the finest tiles below a cell's tile hold (plan 14-05b).
#[derive(Default)]
struct SubtreeWater {
    seen: bool,
    ocean: bool,
    land: Option<(f64, f64)>,
    lake: Option<(f64, f64)>,
}

fn merge_range(cur: Option<(f64, f64)>, new: (f64, f64)) -> Option<(f64, f64)> {
    Some(cur.map_or(new, |(x, y)| (x.min(new.0), y.max(new.1))))
}

impl DatasetArm {
    pub(crate) fn new(
        world_seed: u64,
        source: &DatasetSource,
        relief: f64,
        bathymetry: f64,
    ) -> Result<Self, &'static str> {
        let p = &source.heights.0;
        let (kmin, kmax) = (p.min_sample_level(), p.max_sample_level());
        if kmax < kmin || kmax > 28 {
            return Err("dataset sample levels out of range");
        }
        let d = source.detail;
        if !(d.cap_m.is_finite() && (0.0..=DETAIL_CAP_MAX_M).contains(&d.cap_m)) {
            return Err("detail cap must be in 0..=500 m");
        }
        let (_, hi) = p.height_extent();
        Ok(Self {
            provider: Arc::clone(p),
            relief,
            tint_full_m: OCEAN_DEPTH_FULL_M * bathymetry,
            detail: d,
            octave_seeds: core::array::from_fn(|o| {
                layer_seed(
                    world_seed,
                    DETAIL_NOISE_LAYER,
                    DETAIL_NOISE_VERSION + o as u32,
                )
            }),
            shape_seeds: core::array::from_fn(|i| {
                layer_seed(
                    world_seed,
                    DETAIL_SHAPE_LAYER,
                    DETAIL_NOISE_VERSION + i as u32,
                )
            }),
            kmin,
            kmax,
            max_land_m: if hi > 0.0 { hi } else { 0.0 },
            water: p.has_water_class(),
            min_m: p.land_min_m().min(0.0),
        })
    }

    pub(crate) fn radius_m(&self) -> f64 {
        self.provider.radius_m()
    }

    /// Constants of the GPU detail kernel (`gpu_detail.rs`): octave and shape seeds, the finest
    /// data level, the detail cap, whether detail is on and the planet radius.
    pub(crate) fn gpu_consts(&self) -> DatasetGpuConsts {
        DatasetGpuConsts {
            octave_seeds: self.octave_seeds,
            shape_seeds: self.shape_seeds,
            kmax: self.kmax,
            cap: self.detail.cap_m,
            enabled: self.detail.enabled,
            radius: self.provider.radius_m(),
        }
    }

    /// Highest possible surface height above the sphere (relief applied, detail cap included).
    pub(crate) fn max_height_m(&self) -> f64 {
        self.max_land_m * self.relief + self.detail_cap()
    }

    /// Lowest possible surface height (negative land and inland water, detail cap included);
    /// zero for a dataset without a water class layer (water is flat at sea level there).
    pub(crate) fn min_height_m(&self) -> f64 {
        if self.water {
            (self.min_m * self.relief - self.detail_cap()).min(0.0)
        } else {
            0.0
        }
    }

    fn detail_cap(&self) -> f64 {
        if self.detail.enabled {
            self.detail.cap_m
        } else {
            0.0
        }
    }

    /// Sample level of the CPU truth (collision, camera altitude): the finest data level, plus
    /// every detail octave when the detail is enabled.
    pub(crate) fn finest_level(&self) -> u8 {
        if self.detail.enabled {
            self.kmax + DETAIL_OCTAVES as u8
        } else {
            self.kmax
        }
    }

    /// Whether the provider has a colour layer.
    pub(crate) fn has_colour(&self) -> bool {
        self.provider.colour_levels().is_some()
    }

    /// Height used for the depth tint of open water: the finest data level is read one level
    /// coarser, so the tint is continuous where a finest tile is absent (sparse pack) and its
    /// coarser ancestor stands in.
    fn tint_height(&self, d: DVec3, k: u8, raw: f64) -> f64 {
        if k >= self.kmax && self.kmax > self.kmin {
            self.provider.height_at_dir(d, self.kmax - 1).unwrap_or(raw)
        } else {
            raw
        }
    }

    /// Surface class of `d` for the height `raw` read at level `k`. Without a class layer water
    /// is every point at or below sea level.
    fn classify(&self, d: DVec3, k: u8, raw: f64) -> Classed {
        if self.water
            && let Some(s) = self.provider.surface_at_dir(d, raw)
        {
            return match s.class {
                SurfaceClass::Land => Classed {
                    water: false,
                    lake: None,
                    tint: 0.0,
                    frac: s.water_frac,
                    land: Some((s.land_lo, s.land_hi)),
                    ref_level: s.ref_level,
                },
                SurfaceClass::Ocean => Classed {
                    water: true,
                    lake: None,
                    tint: depth_tint_scaled(-self.tint_height(d, k, raw), self.tint_full_m),
                    frac: s.water_frac,
                    land: None,
                    ref_level: 0.0,
                },
                SurfaceClass::Lake(l) => Classed {
                    water: true,
                    lake: Some(l),
                    tint: depth_tint_scaled((l - raw).max(0.0), self.tint_full_m),
                    frac: s.water_frac,
                    land: None,
                    ref_level: l,
                },
            };
        }
        if raw <= 0.0 {
            Classed {
                water: true,
                lake: None,
                tint: depth_tint_scaled(-self.tint_height(d, k, raw), self.tint_full_m),
                frac: 1.0,
                land: None,
                ref_level: 0.0,
            }
        } else {
            Classed {
                water: false,
                lake: None,
                tint: 0.0,
                frac: 0.0,
                land: None,
                ref_level: 0.0,
            }
        }
    }

    /// Land colour, water colour, water mask, raw height and water flag at `d` for sample level
    /// `k`. Inland water that stands above sea level takes its colour from the land layer (the
    /// water layer holds the nearest sea colour there).
    fn colour_parts(&self, d: DVec3, k: u8) -> ([u8; 3], [u8; 3], u32, f64, bool) {
        let land_layer = self.provider.colour_at_dir(d, k).unwrap_or(IMAGE_DEEP_FILL);
        let raw = self.provider.height_at_dir(d, k).unwrap_or(0.0);
        let c = self.classify(d, k, raw);
        let (water, lake, t) = (c.water, c.lake, c.tint);
        let water_layer = self
            .provider
            .water_colour_at_dir(d, k)
            .unwrap_or(IMAGE_DEEP_FILL);
        // The land layer was classified with the old rule: where the heights are at or below
        // sea level it holds the nearest land colour or, when none lies within its dilation
        // radius, the fill colour. Land there (a depression the sea does not reach) shows the
        // base map's own pixels, which the water layer keeps (they are not blue); an island that the
        // coarse height smoothing sank to sea level keeps its land colour (the water layer is
        // the dilated sea colour there, which is blue). A hill inside such a depression (above
        // sea level, surrounded by pixels the old rule called water) has the fill colour in the
        // land layer too: a dark blue spot, replaced the same way.
        // Any blue-dominant land colour is the base map's water pixel under a lake, not land: the
        // dark fill and the lighter blues alike must not show as land (dark interiors with a pale rim).
        let fill = blue_dominant(land_layer);
        let land = if self.water
            && !water
            && (raw <= 0.0 || blue_dominant(land_layer))
            && !blue_dominant(water_layer)
        {
            water_layer
        } else if self.water && !water && fill {
            // A shore vertex of a depression lake whose pixel is water-coloured in both layers
            // (no land colour within the land layer's dilation radius): a dry-ground tone
            // instead of a black halo around the lake.
            SHORE_FALLBACK
        } else {
            land_layer
        };
        let wimg = if lake.is_some() && raw > 0.0 {
            land_layer
        } else {
            water_layer
        };
        // Shoreline field: the signed height of the read surface above or below the level of the
        // water it borders (the lake's, else the sea's), so the shore is the iso-line of the
        // data inside a triangle and not the vertex lattice.
        let level = lake.unwrap_or(c.ref_level);
        let spacing = FRAC_PI_2 * self.provider.radius_m() / (1u64 << k.min(40)) as f64;
        let is_lake = lake.is_some() || c.ref_level != 0.0;
        let field = shore_field(level - raw, water, spacing, c.frac, is_lake);
        let wc = match lake {
            Some(l) => lake_colour(l - raw, wimg),
            None => water_colour(t, wimg),
        };
        // The land colour of a lake vertex is the base map's pixel on the water (pink or white on
        // a frozen or salty lake): where the field falls below one half (a lake of one or two
        // nodes) it would show as a bright patch of land, so it is a muted bank tone instead.
        let land = if lake.is_some() { LAKE_BANK } else { land };
        (land, wc, field, raw, water)
    }

    /// Local relief character in `[0, 1]` at `d` for sample level `k`: the difference of two
    /// neighbouring pyramid levels over the node spacing, relative to [`DETAIL_SLOPE_REF`]. Zero
    /// over water. Levels beyond the finest data level use the finest pair.
    pub(crate) fn local_rough(&self, d: DVec3, k: u8, raw_at_k: f64, water: bool) -> f64 {
        if water {
            return 0.0;
        }
        let kk = k.clamp(self.kmin.saturating_add(1), self.kmax);
        let hk = if kk == k {
            raw_at_k
        } else {
            self.provider.height_at_dir(d, kk).unwrap_or(0.0)
        };
        let hc = self.provider.height_at_dir(d, kk - 1).unwrap_or(0.0);
        let spacing = FRAC_PI_2 * self.provider.radius_m() / (1u64 << kk) as f64;
        ((hk - hc).abs() / (spacing * DETAIL_SLOPE_REF)).min(1.0)
    }

    /// Per-vertex colour at `d` for the height sample level `k` (`None` without a colour layer).
    /// The image is read at `k` clamped to the colour levels; the mask is the same `raw <= 0`
    /// water rule as [`DatasetArm::sample`]. The geomorph colour is the same read at `k - 1`
    /// (copied when both levels clamp to the same data level).
    pub(crate) fn vertex_colour(&self, d: DVec3, k: u8) -> Option<VertexColour> {
        let (_, ck) = self.provider.colour_levels()?;
        let (land, water, field, raw, is_water) = self.colour_parts(d, k);
        let top = ck.max(self.kmax);
        let (mland, mwater, mfield) = if k > top {
            (land, water, field)
        } else {
            let (l, w, m, _, _) = self.colour_parts(d, k.saturating_sub(1).max(self.kmin));
            (l, w, m)
        };
        let rough = (self.local_rough(d, k, raw, is_water) * 255.0 + 0.5).floor() as u8;
        Some(VertexColour {
            land,
            water,
            mask: (field / 255) as u8,
            mask_lo: (field % 255) as u8,
            morph_land: mland,
            morph_water: mwater,
            morph_mask: (mfield / 255) as u8,
            morph_mask_lo: (mfield % 255) as u8,
            rough,
            morph_rough: rough,
            morph_slope: 0,
        })
    }

    /// Height and tint at `d`, read at sample level `k`.
    pub(crate) fn sample(&self, d: DVec3, k: u8) -> TerrainSample {
        let p = self.sample_parts(d, k);
        let height = match p.gate {
            Some(g) => p.height + self.detail_noise(d, k, g),
            None => p.height,
        };
        TerrainSample {
            height,
            mask: p.mask,
            raw: height,
        }
    }

    /// [`DatasetArm::sample`] before the invented detail: the height without it, the tint and,
    /// when detail applies at level `k`, the gate that scales it (the GPU kernel adds the noise,
    /// `gpu_detail.rs`; the CPU adds [`DatasetArm::detail_noise`]).
    pub(crate) fn sample_parts(&self, d: DVec3, k: u8) -> SampleParts {
        let raw = self.provider.height_at_dir(d, k).unwrap_or(0.0);
        let c = self.classify(d, k, raw);
        if c.water {
            // Water is flat: the sea at sea level, an inland body at its own level; the
            // bathymetry only feeds the colour tint.
            return SampleParts {
                height: c.lake.map_or(0.0, |l| l * self.relief),
                mask: c.tint,
                gate: None,
            };
        }
        // The drawn land never leaves the stored range of its tile's land nodes: the bound of
        // every coarser tile is then sound whatever the interpolation does at a coast or a
        // lake shore.
        let raw = c.land.map_or(raw, |(lo, hi)| raw.clamp(lo, hi));
        let wfrac = c.frac;
        let h = raw * self.relief;
        let gate = if self.detail.enabled && k > self.kmax {
            Some(self.detail_gate(d, k, h, wfrac))
        } else {
            None
        };
        SampleParts {
            height: h,
            mask: 0.0,
            gate,
        }
    }

    /// Invented detail at `d` for sample level `k > kmax` over land of height `h` (m): zero-mean
    /// noise, `|detail| <= cap_m * min(1, h / cap_m)`, so the surface never drops below sea level.
    ///
    /// Amplitude and character follow the data: the relief character (neighbouring pyramid
    /// levels over the node spacing) scales the amplitude from [`DETAIL_LAND_FLOOR`] on flat
    /// ground up to the cap on rugged ground, the land cover read from the colour layer damps
    /// glacier ice and sand (smooth surfaces) and the ruggedness blends plain value noise into
    /// ridged noise (sharp crests, an erosion-like look). Octave `o` has wavelength
    /// `native / 2^o` and only appears on mesh levels that resolve it. The sum of the octave
    /// weights is below one, so the cap holds for any input.
    /// The data-dependent part of [`DatasetArm::detail_at`]: amplitude gate and ridge share.
    fn detail_gate(&self, d: DVec3, k: u8, h: f64, water_frac: f64) -> DetailGate {
        let cap = self.detail.cap_m;
        if cap <= 0.0 {
            return DetailGate {
                damp0: 0.0,
                ridge: 0.0,
            };
        }
        // Land below sea level (a desert depression) carries full detail; land above it is
        // damped toward the coast so the surface never dips into the sea, and next to water
        // (any non-land node among the four around the point) the detail fades out so a shore
        // never sinks under the water surface.
        let alt = if h > 0.0 || !self.water {
            (h / cap).min(1.0)
        } else {
            1.0
        };
        let shore = if self.water {
            (1.0 - 2.0 * water_frac).max(0.0)
        } else {
            1.0
        };
        let alt = alt * shore;
        let rough = self.local_rough(d, k, h, false);
        let cover = match self.provider.colour_at_dir(d, self.kmax) {
            Some(rgb) => cover_factor(rgb),
            None => 1.0,
        };
        let character = DETAIL_LAND_FLOOR + (1.0 - DETAIL_LAND_FLOOR) * rough;
        DetailGate {
            damp0: alt * character * cover,
            ridge: sstep(0.4, 0.9, rough),
        }
    }

    /// Invented detail from its gate: the noise part, the same on the CPU and in the GPU kernel.
    pub(crate) fn detail_noise(&self, d: DVec3, k: u8, gate: DetailGate) -> f64 {
        let cap = self.detail.cap_m;
        if cap <= 0.0 {
            return 0.0;
        }
        // A smooth, non-repeating amplitude field (about 60 km across): districts differ.
        let radius = self.provider.radius_m();
        let fm = radius / DETAIL_MACRO_WAVE_M;
        let macro_field = fast_noise_3d(self.shape_seeds[0], d.x * fm, d.y * fm, d.z * fm);
        let district = DETAIL_MACRO_FLOOR + (1.0 - DETAIL_MACRO_FLOOR) * macro_field;
        let damp = gate.damp0 * district;
        if damp <= 0.0 {
            return 0.0;
        }
        let ridge = gate.ridge;
        let mut sum = 0.0;
        let mut amp = 0.5;
        let mut freq = (1u64 << self.kmax) as f64 / FRAC_PI_2;
        // Domain warp: every octave samples its lattice at a position displaced by a smooth
        // field (a quarter of the first octave's frequency, up to one lattice cell), so the
        // detail has no grid look. The warp moves where the noise is read, not what it can
        // hold: the value range, and with it the cap, is unchanged.
        let fw = freq * 0.25;
        let warp = [
            fast_noise_3d(self.shape_seeds[1], d.x * fw, d.y * fw, d.z * fw) - 0.5,
            fast_noise_3d(self.shape_seeds[2], d.x * fw, d.y * fw, d.z * fw) - 0.5,
            fast_noise_3d(self.shape_seeds[3], d.x * fw, d.y * fw, d.z * fw) - 0.5,
        ];
        for o in 0..DETAIL_OCTAVES {
            if u32::from(k) > u32::from(self.kmax) + o {
                let n = fast_noise_3d(
                    self.octave_seeds[o as usize],
                    d.x * freq + 1.6 * warp[0],
                    d.y * freq + 1.6 * warp[1],
                    d.z * freq + 1.6 * warp[2],
                );
                let a = 2.0 * n - 1.0;
                // Ridged variant: crests where the signed noise crosses zero, centred so it is
                // zero-mean like the plain term.
                let r = ridged_term(a);
                sum += amp * (a * (1.0 - ridge) + r * ridge);
            }
            amp *= 0.5;
            freq *= 2.0;
        }
        cap * damp * sum.clamp(-1.0, 1.0)
    }

    /// Height range of a mesh cell of `level` and of all its descendants, given the min/max of
    /// the cell's own sample heights: widened by the index-derived error bound of the tiles the
    /// cell touches and cut by their stored extremes (ADR-0021 item 5). `inner` are directions of interior grid vertices (a
    /// subset is enough), `border` those of the cell's border vertices, which are also probed
    /// just outside the cell so a tile that only overlaps the cell's rim is counted.
    pub(crate) fn cell_range(
        &self,
        inner: &[DVec3],
        border: &[DVec3],
        level: u8,
        sample_angle0: f64,
        own: (f64, f64),
    ) -> (f64, f64) {
        let (e, aligned) = level_offset(sample_angle0);
        let k_raw = u32::from(level) + u32::from(e);
        let kc = k_raw.clamp(u32::from(self.kmin), u32::from(self.kmax)) as u8;
        let mut err = 0.0f64;
        let mut grad = 0.0f64;
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        let mut seen = false;
        let mut sw = SubtreeWater::default();
        let tile_level = kc.saturating_sub(self.kmin);
        let mut visit = |d: DVec3| {
            if let Some(b) = self.provider.local_bound(d, kc) {
                err = err.max(b.err_sub);
                grad = grad.max(b.grad);
                lo = lo.min(b.lo);
                hi = hi.max(b.hi);
                seen = true;
            }
            if self.water
                && let Some(w) = self.provider.water_bound(d, tile_level)
            {
                sw.seen = true;
                sw.ocean |= w.ocean;
                if let Some(r) = w.land {
                    sw.land = merge_range(sw.land, r);
                }
                if let Some(r) = w.lake {
                    sw.lake = merge_range(sw.lake, r);
                }
            }
        };
        for &d in inner {
            visit(d);
        }
        let s = 2.0 * FRAC_PI_2 / (1u64 << kc) as f64;
        for &d in border {
            visit(d);
            let (t1, t2) = tangents(d);
            for (t, sign) in [(t1, 1.0), (t1, -1.0), (t2, 1.0), (t2, -1.0)] {
                let q = DVec3::new(
                    d.x + sign * s * t.x,
                    d.y + sign * s * t.y,
                    d.z + sign * s * t.z,
                );
                let l = (q.x * q.x + q.y * q.y + q.z * q.z).sqrt();
                visit(DVec3::new(q.x / l, q.y / l, q.z / l));
            }
        }
        if !seen {
            // No tile information (cannot happen for a complete pyramid): the global range.
            return (0.0, self.max_height_m());
        }
        // A topology whose samples are not nodes of level `kc` (or a level the pyramid cannot
        // resolve) measures its range between nodes: add the variation over a few lattice steps.
        let exact = aligned && k_raw == u32::from(kc);
        let slack = if exact { 0.0 } else { 4.0 * grad };
        // The pyramid is read bicubically: between nodes (every finer mesh level) the surface
        // can differ from the nodes' bilinear surface by `CUBIC_DEVIATION` times the node difference.
        let widen = (err + slack + CUBIC_DEVIATION * grad) * self.relief + 2.0 * self.detail_cap();
        // The widened own range, cut by the stored extremes of the touched tiles (so a deep ocean
        // cell with a steep seabed stays at sea level).
        let cap = self.detail_cap();
        if self.water && sw.seen {
            // Class layer: what is drawn is land (clamped to its tile's land node range, detail
            // included), the sea (level 0) and inland water (its level), so the cut is the union
            // of those ranges of the subtree; land below sea level is real.
            let mut tile_lo = f64::INFINITY;
            let mut tile_hi = f64::NEG_INFINITY;
            if let Some((a, b)) = sw.land {
                tile_lo = tile_lo.min(a * self.relief - cap);
                tile_hi = tile_hi.max(b * self.relief + cap);
            }
            if sw.ocean {
                tile_lo = tile_lo.min(0.0);
                tile_hi = tile_hi.max(0.0);
            }
            if let Some((a, b)) = sw.lake {
                tile_lo = tile_lo.min(a * self.relief);
                tile_hi = tile_hi.max(b * self.relief);
            }
            let max = (own.1 + widen).min(tile_hi).max(own.1);
            let min = (own.0 - widen).max(tile_lo).min(own.0);
            return (min, max);
        }
        let tile_hi = if hi > 0.0 {
            hi * self.relief + cap
        } else {
            0.0
        };
        let tile_lo = if lo > 0.0 {
            (lo * self.relief - cap).max(0.0)
        } else {
            0.0
        };
        let max = (own.1 + widen).min(tile_hi).max(own.1);
        let min = (own.0 - widen).max(tile_lo).min(own.0).max(0.0);
        (min, max)
    }
}

/// Two unit tangents at `d` (the stencil basis of the mesh border normals).
fn tangents(d: DVec3) -> (DVec3, DVec3) {
    let (ax, ay, az) = (d.x.abs(), d.y.abs(), d.z.abs());
    let e = if ax <= ay && ax <= az {
        DVec3::new(1.0, 0.0, 0.0)
    } else if ay <= az {
        DVec3::new(0.0, 1.0, 0.0)
    } else {
        DVec3::new(0.0, 0.0, 1.0)
    };
    let c = DVec3::new(
        d.y * e.z - d.z * e.y,
        d.z * e.x - d.x * e.z,
        d.x * e.y - d.y * e.x,
    );
    let l = (c.x * c.x + c.y * c.y + c.z * c.z).sqrt();
    let t1 = DVec3::new(c.x / l, c.y / l, c.z / l);
    let t2 = DVec3::new(
        d.y * t1.z - d.z * t1.y,
        d.z * t1.x - d.x * t1.z,
        d.x * t1.y - d.y * t1.x,
    );
    (t1, t2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detail_octave_terms_are_zero_mean_and_bounded() {
        let (mut plain, mut ridged) = (0.0, 0.0);
        let (mut lo, mut hi) = (0.0f64, 0.0f64);
        let n = 400_000u32;
        for i in 0..n {
            let t = f64::from(i);
            let a =
                2.0 * fast_noise_3d(
                    7,
                    t * 0.618_033_988_7,
                    t * 0.414_213_562_3 + 3.3,
                    t * 0.732_050_8 - 1.1,
                ) - 1.0;
            let r = ridged_term(a);
            plain += a;
            ridged += r;
            lo = lo.min(r);
            hi = hi.max(r);
        }
        assert!((plain / f64::from(n)).abs() < 0.01, "plain mean");
        assert!(
            (ridged / f64::from(n)).abs() < 0.01,
            "ridged mean {}",
            ridged / f64::from(n)
        );
        assert!(lo >= -1.0 && hi <= 1.0, "ridged range {lo} {hi}");
    }

    #[test]
    fn cover_factor_is_bounded_and_ranks_surfaces() {
        let snow = cover_factor([240, 240, 245]);
        let sand = cover_factor([205, 170, 110]);
        let forest = cover_factor([30, 70, 35]);
        let rock = cover_factor([110, 100, 95]);
        for f in [snow, sand, forest, rock] {
            assert!((0.3..=1.0).contains(&f), "{f}");
        }
        assert!(
            snow < sand && sand < forest && forest < rock,
            "{snow} {sand} {forest} {rock}"
        );
        // Every byte triple stays inside the bounds (coarse sweep).
        for r in (0..=255).step_by(15) {
            for g in (0..=255).step_by(15) {
                for b in (0..=255).step_by(15) {
                    assert!((0.3..=1.0).contains(&cover_factor([r, g, b])));
                }
            }
        }
    }

    #[test]
    fn level_offset_of_cube_is_log2_n() {
        for (n, e) in [(8u32, 3u8), (16, 4), (32, 5), (64, 6)] {
            let (got, aligned) = level_offset(FRAC_PI_2 / f64::from(n));
            assert_eq!((got, aligned), (e, true), "n = {n}");
        }
    }

    #[test]
    fn level_offset_of_hex_is_not_aligned() {
        let hex = |n: f64| {
            (8.0 * core::f64::consts::PI / (10.0 * 3f64.sqrt())).sqrt() / (3f64.sqrt() * n)
        };
        let (e, aligned) = level_offset(hex(16.0));
        assert_eq!(e, 5);
        assert!(!aligned);
    }

    #[test]
    fn water_colour_uses_the_ramp_over_the_deep_fill_and_the_image_elsewhere() {
        // The deep fill of the image leaves the depth ramp alone.
        let deep = water_colour(1.0, IMAGE_DEEP_FILL);
        assert_eq!(deep, [7, 28, 68]);
        let shelf = water_colour(0.0, IMAGE_DEEP_FILL);
        assert_eq!(shelf, [28, 82, 112]);
        // A turquoise reef pixel pulls the colour toward the image by at most the image weight.
        let reef = water_colour(0.0, [8, 127, 143]);
        assert!(reef[1] > shelf[1] && reef[2] > shelf[2], "{reef:?}");
        let w = IMAGE_WATER_WEIGHT;
        let want = |k: usize, img: f64| (f64::from(shelf[k]) * (1.0 - w) + img * w).round();
        for (k, img) in [(0usize, 8.0), (1, 127.0), (2, 143.0)] {
            // The ramp is the shelf colour at t = 0, so the mix is exactly that (rounded).
            assert!(
                (f64::from(reef[k]) - want(k, img)).abs() <= 1.5,
                "channel {k}"
            );
        }
        // The ramp darkens with depth.
        let mut prev = u32::MAX;
        for r in 0..=7 {
            let c = ocean_ramp(f64::from(r) / 7.0);
            let luma = (c[0] + c[1] + c[2]) as u32;
            assert!(luma <= prev);
            prev = luma;
        }
    }

    #[test]
    fn depth_tint_is_monotone_and_clamped() {
        let mut prev = -1.0;
        for d in [-5.0, 0.0, 10.0, 200.0, 1000.0, 6000.0, 11_000.0] {
            let t = depth_tint(d);
            assert!((0.0..=1.0).contains(&t));
            assert!(t >= prev);
            prev = t;
        }
        assert_eq!(depth_tint(20_000.0), 1.0);
    }

    #[test]
    fn depth_tint_at_scale_one_is_bit_identical_to_the_old_formula() {
        for i in 0..1000 {
            let d = f64::from(i) * 13.7 - 50.0;
            let old = (d / OCEAN_DEPTH_FULL_M).clamp(0.0, 1.0).sqrt();
            assert_eq!(depth_tint(d).to_bits(), old.to_bits());
            assert_eq!(
                depth_tint_scaled(d, OCEAN_DEPTH_FULL_M * 1.0).to_bits(),
                old.to_bits()
            );
        }
        assert_eq!(depth_tint_scaled(6000.0, 12_000.0), 0.5_f64.sqrt());
    }
}
