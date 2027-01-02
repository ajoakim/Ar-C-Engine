//! Planetary reference app (orbit-to-surface flight) on the public SDK.
//!
//! Extension crate (tier 8). Allowed dependencies and layering rules are documented in
//! `docs/architecture/dependency-direction.md`.
//! Engine crates under crates/ must never depend on this crate.

pub mod atmosphere;
pub mod descent;
pub mod ephemeris;
pub mod flight_path;
pub mod free_flight;
pub mod lookahead;
pub mod overlay_snapshot;
mod rocks;
mod settings_menu;
pub mod stream_bench;
pub mod telemetry;
pub mod title;
pub mod user_settings;

use std::collections::BTreeSet;

use engine_sdk::tracing;
use engine_sdk::{
    App, AppControl, DVec3, DirectionalLight, DistanceFog, InputEvent, MAX_DRAWS_PER_FRAME,
    RenderItem, Resources, SceneState, SdkError, Vec3, WorldPos,
};
use planetary_core::lod::View;
use planetary_core::terrain::{
    BATHYMETRY_SCALE_MAX, BATHYMETRY_SCALE_MIN, RELIEF_SCALE_MAX, RELIEF_SCALE_MIN,
};
use planetary_core::{
    Archetype, AtmosphereLevel, CubeSphere, HexSphere, PlanetProfile, TerrainParams, Topology,
};
use planetary_terrain::{
    CameraParams, PlanetaryCamera, StreamBudget, TAN_HALF_FOV_Y, TerrainConfig, TerrainReport,
    TerrainSystem,
};

pub mod cloud_map;
pub use descent::DescentScript;
pub use flight_path::{FlightPath, PathHeader, PathSample, Replay, SunMode};
pub use free_flight::{DEFAULT_ROLL_RATE, FlightMode, FreeFlight};
pub use telemetry::{
    ALTITUDE_BANDS, Clock, FrameSample, PerfSettings, PerfSummary, SimClock, Telemetry, WallClock,
    band_of, spin_for_ms, summarize,
};

/// Largest `|exposure|` in stops accepted by `--exposure` and the menu.
pub const EXPOSURE_EV_MAX: f32 = 12.0;
/// Largest sun glare scale (`--sun-glare`).
pub const SUN_GLARE_MAX: f32 = 8.0;
/// Range of the sun size multiplier (`--sun-size`).
pub const SUN_SIZE_MIN: f32 = 0.1;
pub const SUN_SIZE_MAX: f32 = 16.0;
/// Longest lookahead horizon in seconds (`--lookahead`).
pub const LOOKAHEAD_MAX_S: f64 = 10.0;

/// Altitude (m) below which the haze is at full density.
pub const HAZE_FULL_ALTITUDE: f64 = 20_000.0;
/// Altitude (m) at and above which the haze is gone (space).
pub const HAZE_NONE_ALTITUDE: f64 = 200_000.0;
/// Full haze density per metre (half haze at 100 km, see `engine_render::fog_factor`).
pub const HAZE_DENSITY: f32 = 1.0e-5;
/// Sky colour (linear RGB); the fog colour and the clear colour at full haze.
pub const SKY_COLOR: [f32; 3] = [0.30, 0.45, 0.70];
/// Clear colour of space (the scene default).
pub const SPACE_COLOR: [f32; 4] = [0.02, 0.02, 0.05, 1.0];
/// World seed used by `--archetype` without `--planet-seed`.
pub const DEFAULT_PLANET_SEED: u64 = 1;
/// Earth radius in metres (profile radii are in Earth radii).
const EARTH_RADIUS_M: f64 = 6_371_000.0;

/// Builds the generated-planet profile for `--planet-seed` / `--archetype` (`None` when neither
/// flag is given). `archetype` is the raw CLI text, matched exactly against the fixed list.
///
/// # Errors
/// An unknown archetype name (the message lists the valid ones).
pub fn parse_generated(
    seed: Option<u64>,
    archetype: Option<&str>,
) -> Result<Option<PlanetProfile>, String> {
    if seed.is_none() && archetype.is_none() {
        return Ok(None);
    }
    let arch = match archetype {
        None => None,
        Some(name) => Some(Archetype::from_name(name).ok_or_else(|| {
            let valid: Vec<&str> = Archetype::ALL.iter().map(|a| a.name()).collect();
            format!("unknown archetype {name:?}; valid: {}", valid.join(", "))
        })?),
    };
    Ok(Some(PlanetProfile::from_seed(
        seed.unwrap_or(DEFAULT_PLANET_SEED),
        arch,
    )))
}

/// Sun elevation above the local horizon at the descent target (degrees).
pub const SUN_ELEVATION_DEG: f64 = 35.0;
/// Light intensity multiplier of the relief light.
pub const LIGHT_INTENSITY: f32 = 1.8;
/// Ambient light level (all channels). Raised from 0.025 (11-06D): slopes facing away from the sun
/// were pitch black; 0.18 (11-06E, raised again after the sharper 11-06E faces) keeps them readable. No golden renders with this light (the
/// atmosphere_ring golden uses `DirectionalLight::default()`).
pub const LIGHT_AMBIENT: f32 = 0.18;

/// Fraction of the configured screen-space error threshold used at and above 3000 km altitude
/// on a dataset planet (see [`AppSettings::orbit_detail`]).
pub const ORBIT_TAU_SCALE: f64 = 0.35;

/// Factor on the refinement threshold for a camera altitude in metres: 1 up to 500 km, falling
/// smoothly (smoothstep) to [`ORBIT_TAU_SCALE`] at 3000 km. Monotone non-increasing; a
/// non-finite altitude gives 1.
pub fn orbit_tau_scale(altitude_m: f64) -> f64 {
    if !altitude_m.is_finite() {
        return 1.0;
    }
    let t = ((altitude_m - 500_000.0) / 2_500_000.0).clamp(0.0, 1.0);
    let s = t * t * (3.0 - 2.0 * t);
    1.0 - (1.0 - ORBIT_TAU_SCALE) * s
}

/// Distance haze and sky colour for one altitude.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Haze {
    pub fog: DistanceFog,
    pub clear_color: [f32; 4],
}

/// Haze for the camera altitude (metres above the surface): full density up to
/// [`HAZE_FULL_ALTITUDE`], fading linearly to zero at [`HAZE_NONE_ALTITUDE`]. The clear colour
/// blends the sky colour (full haze) with space (no haze) by the same factor, so the horizon
/// fog colour equals the sky behind it. A non-finite altitude gives no haze.
#[must_use]
pub fn haze_for_altitude(altitude: f64) -> Haze {
    haze_with_sky(altitude, SKY_COLOR)
}

/// [`haze_for_altitude`] with an explicit sky colour (the atmosphere module's sun-tinted sky).
/// Density and fade are independent of the colour.
#[must_use]
pub(crate) fn haze_with_sky(altitude: f64, sky_color: [f32; 3]) -> Haze {
    let fade = if altitude.is_finite() {
        let t = (HAZE_NONE_ALTITUDE - altitude) / (HAZE_NONE_ALTITUDE - HAZE_FULL_ALTITUDE);
        t.clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let mix = |sky: f32, space: f32| sky * fade + space * (1.0 - fade);
    Haze {
        fog: DistanceFog {
            color: sky_color,
            density: HAZE_DENSITY * fade,
        },
        clear_color: [
            mix(sky_color[0], SPACE_COLOR[0]),
            mix(sky_color[1], SPACE_COLOR[1]),
            mix(sky_color[2], SPACE_COLOR[2]),
            1.0,
        ],
    }
}

/// Angular radius (degrees) of the polar caps inside which the follow sun climbs to the zenith.
const SUN_POLE_CAP_DEG: f64 = 20.0;

/// Light travel direction (unit, from the sun towards the planet) such that the sun stands
/// [`SUN_ELEVATION_DEG`] above the local horizon at `target_dir`. The sun's azimuth is fixed by
/// the world `Y` axis (towards the north pole). Deterministic; a degenerate target gives the
/// default light direction.
///
/// A fixed elevation with a continuous azimuth is impossible on a whole sphere (a sphere has no
/// continuous nonzero tangent field), so inside [`SUN_POLE_CAP_DEG`] of either pole the horizontal
/// part of the sun shrinks smoothly to zero and the sun climbs to the zenith exactly at the pole.
/// The direction is continuous everywhere; the elevation is exactly [`SUN_ELEVATION_DEG`] outside
/// the caps and rises towards 90 degrees inside them.
#[must_use]
pub fn sun_direction_for_target(target_dir: DVec3) -> Vec3 {
    let len = target_dir.length();
    if !(len.is_finite() && len > 0.0) {
        return DirectionalLight::default().direction;
    }
    let up = target_dir / len;
    let e = SUN_ELEVATION_DEG.to_radians();
    // Sine of the angle between `up` and the polar axis: the length of the tangent part of Y.
    let s = DVec3::Y.cross(up).length();
    let s0 = SUN_POLE_CAP_DEG.to_radians().sin();
    let to_sun = if s >= s0 {
        let east = DVec3::Y.cross(up).normalize();
        let north = up.cross(east);
        up * e.sin() + north * e.cos()
    } else {
        // Inside a cap: smoothstep weight on the horizontal part, zero at the pole itself.
        let u = s / s0;
        let w = u * u * (3.0 - 2.0 * u);
        let north = if s > 0.0 {
            up.cross(DVec3::Y.cross(up) / s)
        } else {
            DVec3::ZERO
        };
        (up * e.sin() + north * (e.cos() * w)).normalize()
    };
    let travel = -to_sun;
    Vec3::new(travel.x as f32, travel.y as f32, travel.z as f32)
}

/// Start of the real-time sky when no instant is given: J2000 noon UTC (Unix seconds).
pub const DEFAULT_UTC_START: f64 = 946_728_000.0;

/// Default subsolar latitude (degrees) of the fixed and the cycling sun (the orbit review sheets).
pub const DEFAULT_SUBSOLAR_LAT_DEG: f64 = 10.0;
/// Default subsolar longitude (degrees) of the fixed sun, and of the cycling sun at time zero.
pub const DEFAULT_SUBSOLAR_LON_DEG: f64 = -5.0;
/// Real minutes per planet day when `--sun cycle` gives no number.
pub const DEFAULT_DAY_MINUTES: f64 = 24.0;
/// Mean albedo of the moon surface (the real moon reflects about 12 percent).
const MOON_ALBEDO: f32 = 0.12;
/// Ambient floor of an airless world with the sun up (scene units, sun on a white surface reads 1):
/// shadowed crater walls keep a dim grey instead of pure black (ground bounce, not sky light).
pub const AIRLESS_BOUNCE: f32 = 0.05;
/// Sun elevation (degrees) over which [`AIRLESS_BOUNCE`] fades in from zero.
pub const AIRLESS_BOUNCE_RAMP_DEG: f64 = 12.0;
/// Moonlight added to the night-side ambient of lit surfaces at full moon (scene units, where the
/// sun on a white surface reads 1 and the night floor is about 0.005).
const MOONLIGHT_FULL: f64 = 0.02;

/// Light travel direction when the sun stands overhead at `lat_deg`, `lon_deg` (engine axes:
/// polar axis +Y, longitude 0 at +X, east towards -Z).
fn subsolar_travel(lat_deg: f64, lon_deg: f64) -> Vec3 {
    let (la, lo) = (lat_deg.to_radians(), lon_deg.to_radians());
    let to_sun = DVec3::new(la.cos() * lo.cos(), la.sin(), -la.cos() * lo.sin());
    let t = -to_sun;
    Vec3::new(t.x as f32, t.y as f32, t.z as f32)
}

/// Light travel direction of the cycling sun after `t_s` seconds of simulation time, with one full
/// planet rotation every `day_minutes` minutes: the subsolar latitude is fixed and the subsolar
/// longitude walks west from [`DEFAULT_SUBSOLAR_LON_DEG`]. A pure function of `t_s`, so recorded
/// flights replay identically.
#[must_use]
pub fn cycle_travel(day_minutes: f64, t_s: f64) -> Vec3 {
    let day_s = day_minutes * 60.0;
    let frac = if day_s > 0.0 && t_s.is_finite() {
        (t_s / day_s).rem_euclid(1.0)
    } else {
        0.0
    };
    subsolar_travel(
        DEFAULT_SUBSOLAR_LAT_DEG,
        DEFAULT_SUBSOLAR_LON_DEG - 360.0 * frac,
    )
}

/// Elevation in degrees of the sun above the local horizon at `pos` for light travel `dir`.
fn elevation_deg(pos: DVec3, dir: Vec3) -> f64 {
    let len = pos.length();
    if !(len.is_finite() && len > 0.0) {
        return 0.0;
    }
    let to_sun = -DVec3::new(f64::from(dir.x), f64::from(dir.y), f64::from(dir.z));
    (pos / len).dot(to_sun).clamp(-1.0, 1.0).asin().to_degrees()
}

/// The relief light for the scripted descent target direction.
#[must_use]
pub fn relief_light(target_dir: DVec3) -> DirectionalLight {
    DirectionalLight {
        direction: sun_direction_for_target(target_dir),
        color: [1.0, 0.97, 0.9],
        intensity: LIGHT_INTENSITY,
        ambient: [LIGHT_AMBIENT; 3],
        specular: 0.0,
    }
}

/// Planet topology flown by the app.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TopologyKind {
    /// Icosahedral hexagonal cell hierarchy (default, ADR-0011).
    #[default]
    Hex,
    /// Cube-sphere quadtree (reference / fallback).
    Cube,
}

impl TopologyKind {
    /// Flag value (`hex` or `cube`).
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Hex => "hex",
            Self::Cube => "cube",
        }
    }

    /// Parses a flag value; anything but `hex` or `cube` is `None`.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "hex" => Some(Self::Hex),
            "cube" => Some(Self::Cube),
            _ => None,
        }
    }
}

/// Where the sun stands.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum SunSetting {
    /// Default: a real fixed sun (subsolar point 10 N, 5 W, giving a day side, a terminator and a
    /// night side) for a dataset planet or when the HDR post chain is on, the headlight sun
    /// otherwise.
    #[default]
    Auto,
    /// Headlight-style sun that follows the camera at a fixed elevation (the ground under the
    /// camera is always lit; there is no night side).
    Follow,
    /// Fixed light travel direction in world axes (unit vector, from the sun towards the planet),
    /// so the planet has a day side, a terminator and a night side.
    Fixed(Vec3),
    /// Day and night cycle: the subsolar longitude advances with simulation time, one full
    /// rotation every `day_minutes` minutes.
    Cycle {
        /// Minutes per planet day (finite, positive).
        day_minutes: f64,
    },
    /// Real-time sky (ADR-0027): the sun and the moon stand where they do in the sky at the
    /// UTC instant `AppSettings::utc_start` plus `time_scale` times the simulation time. The
    /// default for a dataset planet.
    Utc,
}

/// The sun a running app uses, after `Auto` and a replayed path's header are resolved.
#[derive(Clone, Copy, Debug, PartialEq)]
enum SunRun {
    Follow,
    Fixed(Vec3),
    Cycle { day_minutes: f64 },
    Utc { start_unix: f64, scale: f64 },
}

impl SunSetting {
    /// Parses `auto`, `follow`, `cycle[:minutes]`, `fixed:x,y,z` (direction towards the sun, any
    /// length) or `subsolar:lat,lon` (the sun stands overhead at that latitude and longitude in
    /// degrees, engine axes: polar axis +Y, longitude 0 at +X, east towards -Z). `None` for
    /// anything else (non-finite numbers, a zero vector, latitude beyond 90 degrees, a day length
    /// that is not positive).
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim();
        match s {
            "auto" => return Some(Self::Auto),
            "follow" => return Some(Self::Follow),
            "utc" => return Some(Self::Utc),
            "cycle" => {
                return Some(Self::Cycle {
                    day_minutes: DEFAULT_DAY_MINUTES,
                });
            }
            _ => {}
        }
        if let Some(rest) = s.strip_prefix("cycle:") {
            let m = rest.trim().parse::<f64>().ok()?;
            return (m.is_finite() && m > 0.0 && m <= 1.0e6)
                .then_some(Self::Cycle { day_minutes: m });
        }
        let nums = |rest: &str, n: usize| -> Option<Vec<f64>> {
            let v: Vec<f64> = rest
                .split(',')
                .map(|t| t.trim().parse::<f64>().ok().filter(|x| x.is_finite()))
                .collect::<Option<_>>()?;
            (v.len() == n).then_some(v)
        };
        if let Some(rest) = s.strip_prefix("fixed:") {
            let v = nums(rest, 3)?;
            let to_sun = DVec3::new(v[0], v[1], v[2]);
            let l = to_sun.length();
            if l <= 1.0e-9 {
                return None;
            }
            let t = -to_sun / l;
            return Some(Self::Fixed(Vec3::new(t.x as f32, t.y as f32, t.z as f32)));
        }
        if let Some(rest) = s.strip_prefix("subsolar:") {
            let v = nums(rest, 2)?;
            if v[0].abs() > 90.0 || v[1].abs() > 360.0 {
                return None;
            }
            return Some(Self::Fixed(subsolar_travel(v[0], v[1])));
        }
        None
    }
}

/// Planetary app settings.
#[derive(Clone, Debug, PartialEq)]
pub struct AppSettings {
    /// Topology of the planet (default hex).
    pub topology: TopologyKind,
    pub terrain: TerrainConfig,
    pub camera: CameraParams,
    /// Initial altitude above the nominal radius for the interactive camera.
    pub start_altitude: f64,
    pub viewport_height: u32,
    /// Initial viewport width (updated from resize events).
    pub viewport_width: u32,
    /// Attach the camera frustum to the selection view (default true).
    pub frustum_culling: bool,
    /// Scripted descent; `None` means the interactive camera.
    pub script: Option<DescentScript>,
    /// Frame telemetry options (all off by default).
    pub perf: PerfSettings,
    /// Adapt the per-frame streaming caps to the measured prepare plus gpu_frame cost
    /// (default off; the flight example turns it on). Needs a real [`Clock`].
    pub adaptive_streaming: bool,
    /// Compute the terrain churn counters (flicker diagnosis; default off, see
    /// `TerrainConfig::diagnostics`).
    pub diagnostics: bool,
    /// Altitude-faded distance haze and sky colour (default on). Off keeps the scene fog and
    /// clear colour at their defaults; the relief light is always set.
    pub haze: bool,
    /// Sun-tinted sky colour and the opaque limb ring (default on, ADR-0019). Needs `haze`; off
    /// keeps exactly the plain haze behaviour.
    pub atmosphere: bool,
    /// Write the flown camera path here on exit (`--record-path`); `None` records nothing.
    pub record_path: Option<std::path::PathBuf>,
    /// Drive the camera from a recorded path at a fixed step per frame (`--replay-path`).
    /// Takes priority over the script and the interactive camera.
    pub replay: Option<Replay>,
    /// Velocity lookahead for streaming (default off; the flight example turns it on).
    pub lookahead: lookahead::LookaheadParams,
    /// Baked dataset pack the planet was loaded from (`--dataset`); `None` is the procedural
    /// planet. Set by [`AppSettings::set_dataset`].
    pub dataset_dir: Option<std::path::PathBuf>,
    /// Generated planet profile (`--planet-seed` / `--archetype`); `None` is the Earth-like demo.
    /// Set by [`AppSettings::set_generated`].
    pub generated: Option<PlanetProfile>,
    /// HDR scene, tone mapping, bloom, black space with stars (plan 15-01; default off so the
    /// headless runs and goldens are unchanged, the flight example turns it on).
    pub post: bool,
    /// Exposure in stops applied by the post chain (default -0.7: with a white surface facing
    /// the sun reading 1, an Earth-like albedo of 0.3 to 0.5 then sits mid grey, as in photographs).
    pub exposure_ev: f32,
    /// Experimental hardware ray tracing (ADR-0029, needs the `raytracing` feature and a
    /// ray-query adapter); `None` renders the raster result. The flight example takes
    /// `--rt shadows|ao|reflections|all`.
    pub ray_tracing: Option<engine_sdk::RayTracingSettings>,
    /// With ray tracing and frustum culling on: keep raster draws frustum culled and submit the
    /// off-screen cells whose shadow can reach the view RT-only (16-04d; default off, ray
    /// tracing then turns culling off in the flight example). The flight example takes
    /// `--rt-casters`.
    pub rt_casters: bool,
    /// Automatic exposure adaptation on top of `exposure_ev` (plan 15-05; default on: dark
    /// terminator and night views are brought up within a clamped range, bright discs down).
    pub auto_exposure: bool,
    /// Scale of the veiling glare around the sun in the post chain (default 1; 0 disables it).
    pub sun_glare: f32,
    /// Artistic multiplier of the sun disc's angular size (default 1, the true size of about
    /// 0.53 degrees; values above 1 are an artistic choice, the disc keeps its radiance).
    pub sun_size: f32,
    /// Faint lens streaks and ghosts driven by the sun (default off).
    pub sun_streaks: bool,
    /// Finer terrain refinement from orbit on dataset planets (plan 15-05; default on): the
    /// screen-space error threshold falls smoothly to [`ORBIT_TAU_SCALE`] of its configured
    /// value between 500 and 3000 km altitude, so coasts and colour at orbital distance are
    /// not whole hexagons. Has no effect on the procedural planet or below 500 km.
    pub orbit_detail: bool,
    /// Cascaded surface shadows of the sun near the ground (`--shadows`; default off). The app
    /// only feeds the generic `SceneState::shadows` settings: on below `shadow_altitude_m`, fading
    /// out toward it, off above (see [`shadow_settings_for_altitude`]).
    pub shadows: bool,
    /// Altitude in metres above the surface at which the shadows have faded out completely
    /// (`--shadow-altitude`; default 5000).
    pub shadow_altitude_m: f64,
    /// Where the sun stands (default: [`SunSetting::Auto`]).
    pub sun: SunSetting,
    /// Start instant of the real-time sky as Unix seconds in UTC (`--utc`; the example fills it
    /// from the system clock). `None` starts at J2000 noon, so library and test runs never read
    /// a clock.
    pub utc_start: Option<f64>,
    /// Simulated seconds of sky time per second of simulation time (`--time-scale`; default 1,
    /// 0 pauses the sky).
    pub time_scale: f64,
    /// Global cloud layer in the physical atmosphere (plan 15-04; default on, only seen when
    /// `post` and `atmosphere` are on).
    pub clouds: bool,
    /// Cloud march quality.
    pub cloud_quality: engine_sdk::CloudQuality,
    /// Real cloud cover map replacing the procedural one (`--cloud-map`, see
    /// [`cloud_map::load_pgm`]).
    pub cloud_map: Option<std::sync::Arc<engine_sdk::CloudMap>>,
    /// The ray-tracing device is active (set by [`AppSettings::set_ray_tracing`]); the F1 menu
    /// offers the RT items only then.
    pub rt_device: bool,
    /// Where the F1 menu saves its changes and what the file held; `None` (the default for
    /// library and test runs) turns persistence off.
    pub user_settings: Option<(std::path::PathBuf, user_settings::UserSettings)>,
}

/// Frustum culling and RT caster selection for a configuration: `(culling, casters active)`.
/// Culling is off while ray tracing runs on an active device without caster selection (off-screen
/// shadow casters must be in the acceleration structure); casters need culling and RT shadows.
#[must_use]
pub fn rt_culling(
    culling_cfg: bool,
    rt: Option<engine_sdk::RayTracingSettings>,
    rt_casters: bool,
    rt_active: bool,
) -> (bool, bool) {
    (
        culling_cfg && !(rt.is_some() && !rt_casters && rt_active),
        rt_casters && culling_cfg && rt.is_some_and(|r| r.shadows),
    )
}

impl AppSettings {
    /// Applies `--rt`: stores the settings and the device state `rt_active`; the app then turns
    /// frustum culling off with an active device unless `rt_casters` selects the casters (see
    /// [`rt_culling`]). Without a device culling stays on, so the leaf budget is not spent
    /// off-screen; returns true when the request cannot be honoured (warn then).
    pub fn set_ray_tracing(
        &mut self,
        rt: Option<engine_sdk::RayTracingSettings>,
        rt_casters: bool,
        rt_active: bool,
    ) -> bool {
        self.ray_tracing = rt;
        self.rt_casters = rt_casters;
        self.rt_device = rt_active;
        rt.is_some() && !rt_active
    }

    /// Makes the planet dataset-backed: opens the baked pack in `dir` (`index.bin` and
    /// `tiles.pack`, written by `planetary-bake`), takes the planet radius from it and selects the
    /// level-dependent dataset terrain with the invented `detail` (off by default). An earlier
    /// [`AppSettings::set_relief_scale`] is kept. On error the settings are unchanged. Both
    /// topologies read the same pack.
    pub fn set_dataset(
        &mut self,
        dir: &std::path::Path,
        detail: planetary_core::DetailConfig,
    ) -> Result<(), String> {
        let ds = planetary_dataset::Dataset::open(dir)
            .map_err(|e| format!("dataset {}: {e}", dir.display()))?;
        let source = planetary_core::DatasetSource {
            heights: planetary_core::DatasetHeights::new(std::sync::Arc::new(ds)),
            detail,
        };
        let relief_scale = self.terrain.terrain.relief_scale;
        let mut p = TerrainParams::demo_v3();
        p.radius = source.heights.0.radius_m();
        p.relief_scale = relief_scale;
        p.bathymetry_scale = self.terrain.terrain.bathymetry_scale;
        self.terrain.terrain = p;
        self.terrain.dataset = Some(source);
        self.dataset_dir = Some(dir.to_path_buf());
        Ok(())
    }

    /// Makes the planet a generated one (`--planet-seed` / `--archetype`): radius, world seed and
    /// terrain parameters come from `profile` (Phase 18 D-02: no RON file, no picker). All three
    /// first-phase archetypes exist. An earlier relief or bathymetry scale is kept. On
    /// error the settings are unchanged.
    ///
    /// # Errors
    /// A dataset planet is set.
    pub fn set_generated(&mut self, profile: &PlanetProfile) -> Result<(), String> {
        if self.dataset_dir.is_some() {
            return Err("a generated planet replaces --dataset: do not combine them".into());
        }
        let radius_m = profile.radius_earth * EARTH_RADIUS_M;
        let mut p = match profile.archetype {
            Archetype::RockyAirless => TerrainParams::rocky_airless(radius_m),
            Archetype::Desert => TerrainParams::desert(radius_m),
            Archetype::Ice => TerrainParams::ice(radius_m),
        };
        p.relief_scale = self.terrain.terrain.relief_scale;
        p.bathymetry_scale = self.terrain.terrain.bathymetry_scale;
        self.terrain.terrain = p;
        self.terrain.world_seed = profile.seed;
        self.start_altitude = radius_m;
        self.generated = Some(*profile);
        Ok(())
    }

    /// Selects the terrain generator version (1, 2 or 3 as the example's `--generator`).
    /// Returns false (settings unchanged) for any other value.
    /// An earlier [`AppSettings::set_relief_scale`] is kept, so the two setters commute.
    pub fn set_generator(&mut self, version: u32) -> bool {
        let relief_scale = self.terrain.terrain.relief_scale;
        let bathymetry_scale = self.terrain.terrain.bathymetry_scale;
        self.terrain.terrain = match version {
            1 => TerrainParams::default(),
            2 => TerrainParams::demo_v2(),
            3 => TerrainParams::demo_v3(),
            _ => return false,
        };
        self.terrain.terrain.relief_scale = relief_scale;
        self.terrain.terrain.bathymetry_scale = bathymetry_scale;
        true
    }

    /// Sets the depth-tint scale of dataset planets (the example's `--bathymetry-scale`): the
    /// depth at which the ocean tint saturates is 6000 m times it. Returns false (settings
    /// unchanged) when `scale` is not finite or outside
    /// `BATHYMETRY_SCALE_MIN..=BATHYMETRY_SCALE_MAX` (0.1..=10.0).
    pub fn set_bathymetry_scale(&mut self, scale: f64) -> bool {
        if !(scale.is_finite() && (BATHYMETRY_SCALE_MIN..=BATHYMETRY_SCALE_MAX).contains(&scale)) {
            return false;
        }
        self.terrain.terrain.bathymetry_scale = scale;
        true
    }

    /// Sets the relief exaggeration (generator v3 only; the example's `--relief`). Returns false
    /// (settings unchanged) when `scale` is not finite or outside
    /// `RELIEF_SCALE_MIN..=RELIEF_SCALE_MAX` (0.1..=8.0).
    pub fn set_relief_scale(&mut self, scale: f64) -> bool {
        if !(scale.is_finite() && (RELIEF_SCALE_MIN..=RELIEF_SCALE_MAX).contains(&scale)) {
            return false;
        }
        self.terrain.terrain.relief_scale = scale;
        true
    }

    /// Cube-sphere settings (32 cells per edge), the reference topology.
    #[must_use]
    pub fn cube_default() -> Self {
        Self {
            topology: TopologyKind::Cube,
            terrain: TerrainConfig {
                cells_per_edge: 32,
                ..TerrainConfig::default()
            },
            ..Self::default()
        }
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            topology: TopologyKind::Hex,
            terrain: TerrainConfig {
                cells_per_edge: 16,
                ..TerrainConfig::default()
            },
            camera: CameraParams::default(),
            start_altitude: TerrainParams::default().radius,
            viewport_height: 720,
            viewport_width: 1280,
            frustum_culling: true,
            script: None,
            perf: PerfSettings::default(),
            adaptive_streaming: false,
            diagnostics: false,
            haze: true,
            atmosphere: true,
            record_path: None,
            replay: None,
            lookahead: lookahead::LookaheadParams::off(),
            dataset_dir: None,
            generated: None,
            post: false,
            exposure_ev: -0.7,
            ray_tracing: None,
            rt_casters: false,
            auto_exposure: true,
            sun_glare: 1.0,
            sun_size: 1.0,
            sun_streaks: false,
            orbit_detail: true,
            shadows: false,
            shadow_altitude_m: DEFAULT_SHADOW_ALTITUDE_M,
            sun: SunSetting::Auto,
            utc_start: None,
            time_scale: 1.0,
            clouds: true,
            cloud_quality: engine_sdk::CloudQuality::Medium,
            cloud_map: None,
            rt_device: false,
            user_settings: None,
        }
    }
}

/// Level of the cell in `set` (ascending) containing `dir`, searching all levels.
fn level_in<T: Topology>(topo: &T, set: &[T::Cell], dir: DVec3, max_level: u8) -> Option<u8> {
    (0..=max_level).find(|&l| set.binary_search(&topo.locate(dir, l)).is_ok())
}

/// Cut validity: every split cell has its required splits split, every root is split or
/// drawn, and every drawn cell is a piece cell of the split set.
fn cut_closed<T: Topology>(topo: &T, split: &BTreeSet<T::Cell>, drawn: &[T::Cell]) -> bool {
    let mut buf = Vec::new();
    for &c in split {
        buf.clear();
        topo.required_splits(c, &mut buf);
        if buf.iter().any(|r| !split.contains(r)) {
            return false;
        }
    }
    let drawn_set: BTreeSet<T::Cell> = drawn.iter().copied().collect();
    if !topo
        .roots()
        .iter()
        .all(|r| split.contains(r) || drawn_set.contains(r))
    {
        return false;
    }
    let mut pieces = Vec::new();
    topo.pieces(split, &mut pieces);
    // Pieces of cells that are not resident are skipped by the effective cut, so the drawn
    // cells must be a subset of the pieces' cells and every drawn cell must belong to a piece.
    let piece_cells: BTreeSet<T::Cell> = pieces.iter().map(|p| p.cell).collect();
    drawn_set.is_subset(&piece_cells)
}

/// Topology dispatch over the two terrain systems.
enum AnyTerrain {
    Hex(TerrainSystem<HexSphere>),
    Cube(TerrainSystem<CubeSphere>),
}

macro_rules! each {
    ($self:expr, $t:ident => $e:expr) => {
        match $self {
            AnyTerrain::Hex($t) => $e,
            AnyTerrain::Cube($t) => $e,
        }
    };
}

#[allow(clippy::result_large_err)] // SdkError is the SDK-wide error type.
impl AnyTerrain {
    fn report(&self) -> &TerrainReport {
        each!(self, t => t.report())
    }
    fn surface_radius_at(&self, d: DVec3) -> f64 {
        each!(self, t => t.surface_radius_at(d))
    }
    fn drawn_error_at(&self, d: DVec3) -> f64 {
        each!(self, t => t.drawn_error_at(d))
    }
    fn setup(&mut self, r: &mut Resources<'_>, s: &mut SceneState) -> Result<(), SdkError> {
        each!(self, t => t.setup(r, s))
    }
    fn prepare_with(&mut self, v: &View, probe: &mut dyn planetary_terrain::ScopeProbe) {
        each!(self, t => t.prepare_with(v, probe));
    }
    fn gpu_frame_with(
        &mut self,
        r: &mut Resources<'_>,
        s: &mut SceneState,
        probe: &mut dyn planetary_terrain::ScopeProbe,
    ) -> Result<(), SdkError> {
        each!(self, t => t.gpu_frame_with(r, s, probe))
    }
    fn gpu_latencies(&self) -> Vec<u32> {
        each!(self, t => t.gpu_stage().latencies().to_vec())
    }
    fn held(&self) -> usize {
        each!(self, t => t.held_mesh_count())
    }
    fn drawn_morphs(&self) -> Vec<f64> {
        each!(self, t => t.drawn().iter().map(|&c| t.drawn_morph(c).unwrap_or(0.0)).collect())
    }
    fn set_frame_cost(&mut self, ms: f64) {
        each!(self, t => t.set_frame_cost(ms));
    }
    fn set_raster_frustum(&mut self, f: Option<[[f64; 4]; 6]>) {
        each!(self, t => t.set_raster_frustum(f));
    }
    fn relief_m(&self) -> f64 {
        each!(self, t => {
            let h = t.model().height;
            h.max - h.min
        })
    }
    fn set_tau_px(&mut self, tau: f64) {
        each!(self, t => t.set_tau_px(tau));
    }
    fn set_lookahead(&mut self, v: Option<View>) {
        each!(self, t => t.set_lookahead(v));
    }
    fn wait_for_workers(&mut self) {
        each!(self, t => t.wait_for_workers());
    }
    fn stream_budget(&self) -> StreamBudget {
        each!(self, t => t.stream_budget())
    }
    #[cfg(feature = "debug-overlay")]
    fn held_mesh_cap(&self) -> u64 {
        each!(self, t => t.held_mesh_cap())
    }
    fn shutdown(self) {
        each!(self, t => t.shutdown());
    }
    fn wanted_split_raw(&self) -> Vec<u64> {
        each!(self, t => t.wanted_split().iter().map(|&c| t.topology().raw(c)).collect())
    }
    fn drawn_raw(&self) -> Vec<u64> {
        each!(self, t => t.drawn().iter().map(|&c| t.topology().raw(c)).collect())
    }
    fn wanted_raw(&self) -> Vec<u64> {
        each!(self, t => t.wanted_leaves().iter().map(|&c| t.topology().raw(c)).collect())
    }
    fn drawn_levels(&self) -> Vec<u8> {
        each!(self, t => t.drawn().iter().map(|&c| t.topology().level(c)).collect())
    }
    fn wanted_levels(&self) -> Vec<u8> {
        each!(self, t => t.wanted_leaves().iter().map(|&c| t.topology().level(c)).collect())
    }
    fn level_at(&self, d: DVec3, wanted: bool) -> Option<u8> {
        each!(self, t => {
            let max = t.config().lod.max_level;
            let set = if wanted { t.wanted_leaves() } else { t.drawn() };
            level_in(&**t.topology(), set, d, max)
        })
    }
    fn cut_closed(&self) -> bool {
        each!(self, t => cut_closed(&**t.topology(), t.drawn_split(), t.drawn()))
    }
}

/// The startup readout: adapter, requested and active present mode, supported modes, frame
/// latency and the monitor refresh rate.
#[must_use]
pub fn startup_line(info: &engine_sdk::StartupInfo) -> String {
    let refresh = info.monitor_refresh_mhz.map_or_else(
        || "unknown".to_string(),
        |mhz| format!("{:.3} Hz", f64::from(mhz) / 1000.0),
    );
    let present = info.present.as_ref().map_or_else(
        || "present: n/a".to_string(),
        |p| {
            format!(
                "present: requested {}, active {}{}, supported [{}], frame latency {}",
                p.requested.name(),
                p.active,
                if p.fell_back { " (fell back)" } else { "" },
                p.supported.join(", "),
                p.frame_latency
            )
        },
    );
    format!("gpu: {} | {present} | refresh: {refresh}", info.adapter)
}

/// Flies the planetary camera over streamed terrain.
pub struct PlanetaryApp {
    kind: TopologyKind,
    script: Option<DescentScript>,
    terrain: AnyTerrain,
    /// Dataset behind the terrain (`None` for procedural planets); read for telemetry only.
    dataset: Option<std::sync::Arc<dyn planetary_core::HeightProvider>>,
    camera: PlanetaryCamera,
    free: FreeFlight,
    viewport_h: u32,
    viewport_w: u32,
    frustum_culling: bool,
    /// RT caster selection active (`rt_casters` with ray tracing and frustum culling on).
    rt_casters: bool,
    time: f64,
    last_view: Option<View>,
    quit: bool,
    nominal_radius: f64,
    telemetry: Telemetry,
    frames: u64,
    exit_after_frames: Option<u64>,
    adaptive_streaming: bool,
    /// Configured screen-space error threshold and whether it is refined from orbit.
    base_tau_px: f64,
    orbit_detail: bool,
    shadows: bool,
    shadow_altitude_m: f64,
    haze: bool,
    atmosphere: bool,
    /// The generated planet has no atmosphere: black sky, no haze, no ambient light.
    generated_airless: bool,
    /// The generated planet is ice: a specular highlight on the lit surface.
    generated_ice: bool,
    /// The generated planet is a desert: clouds forced off, thin profile-coloured atmosphere on.
    generated_desert: Option<PlanetProfile>,
    /// Boulders near the ground (rocky airless worlds only).
    rocks: Option<rocks::Rocks>,
    /// Post-processing settings sent to the scene every frame (`None`: render straight).
    post: Option<engine_sdk::PostSettings>,
    /// Cloud layer template (time is filled per frame); `None` is a clear sky.
    clouds: Option<engine_sdk::CloudSettings>,
    /// The sun in use now, and the configured one (what `set_sun_override(None)` restores).
    sun_run: SunRun,
    sun_cfg: SunRun,
    /// Sky (sun, moon, sidereal time) of the current frame in the real-time sun mode.
    sky: Option<ephemeris::SkyState>,
    /// Outer radius of the planet for the ring: nominal radius plus maximum relief.
    ring_radius: f64,
    /// Ring mesh uploaded last frame, destroyed before the next one is built.
    ring_mesh: Option<engine_sdk::MeshHandle>,
    light: DirectionalLight,
    generator_version: u32,
    relief_scale: f64,
    prev_pos: Option<DVec3>,
    pose_override: Option<(DVec3, engine_sdk::DQuat)>,
    /// Camera samples collected for `--record-path`.
    recorder: Option<(std::path::PathBuf, Vec<PathSample>)>,
    /// Active replay and the number of replay frames applied so far.
    replay: Option<(Replay, u64)>,
    /// Camera motion history and settings of the streaming lookahead.
    motion: lookahead::MotionTracker,
    lookahead: lookahead::LookaheadParams,
    /// F1 settings menu state and the configured values the menu restores or edits (see
    /// `settings_menu.rs`).
    menu_open: bool,
    culling_cfg: bool,
    rt_device: bool,
    rt_casters_cfg: bool,
    post_cfg: engine_sdk::PostSettings,
    clouds_cfg: engine_sdk::CloudSettings,
    lookahead_s: f64,
    /// Start and scale of the real-time sky (what a restart with `--sun utc` would give).
    utc_cfg: (f64, f64),
    /// Index into the menu's sun choice (0 = configured).
    sun_choice: usize,
    /// Read-only startup values listed in the menu.
    startup_lines: Vec<(&'static str, String)>,
    /// Settings file path, its content, and whether the menu changed it since the last save.
    user: Option<(std::path::PathBuf, user_settings::UserSettings, bool)>,
    /// The file's `sun` value at start, restored by the menu's "configured" choice.
    sun_file_orig: Option<String>,
    /// F3 toggles the read-only debug overlay (hidden at start).
    #[cfg(feature = "debug-overlay")]
    overlay_visible: bool,
    /// Capabilities of the GPU backend, copied from the scene each frame for the overlay.
    #[cfg(feature = "debug-overlay")]
    gpu_caps: engine_sdk::GpuCapabilities,
}

/// Smallest elevation used for the shadow reach (rad, 2 degrees): below it the reach is clamped.
const CASTER_MIN_ELEVATION_RAD: f64 = 2.0 * std::f64::consts::PI / 180.0;
const CASTER_MIN_REACH_M: f64 = 2_000.0;
const CASTER_MAX_REACH_M: f64 = 300_000.0;

/// Shadow reach of terrain relief: `relief / tan(max(elevation, 2 degrees))`, clamped to
/// [2 km, 300 km]. Monotone: grows with relief, shrinks with elevation. Render-side only: it
/// uses `tan`, which `planetary-core` bans (moved here from `planetary_core::lod`).
fn caster_reach_m(relief_m: f64, elevation_rad: f64) -> f64 {
    let e = elevation_rad.max(CASTER_MIN_ELEVATION_RAD);
    (relief_m / e.tan()).clamp(CASTER_MIN_REACH_M, CASTER_MAX_REACH_M)
}

/// Light travel direction for a sun run at sim time `t`, or `None` for the follow sun.
fn sun_travel_at(run: SunRun, t: f64) -> Option<Vec3> {
    match run {
        SunRun::Follow => None,
        SunRun::Fixed(d) => Some(d),
        SunRun::Cycle { day_minutes } => Some(cycle_travel(day_minutes, t)),
        SunRun::Utc { start_unix, scale } => {
            let d = -ephemeris::sky_at(start_unix + scale * t).sun_dir;
            Some(Vec3::new(d.x as f32, d.y as f32, d.z as f32))
        }
    }
}

fn initial_sun_direction(run: SunRun) -> Option<Vec3> {
    sun_travel_at(run, 0.0)
}

/// The sun a run uses: an explicit setting, else the header of a replayed path, else by planet:
/// the real-time sky for a dataset (real Earth) planet, a fixed sun at the default subsolar point
/// when the HDR post chain is on, the headlight sun otherwise (so procedural goldens are unchanged).
fn resolve_sun(settings: &AppSettings) -> SunRun {
    let utc = |_: ()| SunRun::Utc {
        start_unix: settings.utc_start.unwrap_or(DEFAULT_UTC_START),
        scale: settings.time_scale,
    };
    match settings.sun {
        SunSetting::Follow => SunRun::Follow,
        SunSetting::Fixed(d) => SunRun::Fixed(d),
        SunSetting::Cycle { day_minutes } => SunRun::Cycle { day_minutes },
        SunSetting::Utc => utc(()),
        SunSetting::Auto => match settings.replay.as_ref().map(|r| r.path.header.sun) {
            Some(SunMode::Follow) => SunRun::Follow,
            Some(SunMode::Fixed(d)) => SunRun::Fixed(d),
            Some(SunMode::Cycle { day_minutes }) => SunRun::Cycle { day_minutes },
            Some(SunMode::Utc { start_unix, scale }) => SunRun::Utc { start_unix, scale },
            None if settings.terrain.dataset.is_some() => utc(()),
            None if settings.post => SunRun::Fixed(subsolar_travel(
                DEFAULT_SUBSOLAR_LAT_DEG,
                DEFAULT_SUBSOLAR_LON_DEG,
            )),
            None => SunRun::Follow,
        },
    }
}

/// Direction of the point the sun is anchored to: the end of the descent script, or the end of
/// the default descent when flying interactively.
fn sun_target(script: Option<&DescentScript>, radius: f64) -> DVec3 {
    let s = script
        .copied()
        .unwrap_or_else(|| DescentScript::orbit_to_surface(radius));
    let (pos, _) = s.pose_at(s.descent_seconds, &|_| radius);
    pos
}

impl PlanetaryApp {
    /// Builds the terrain system and the initial camera.
    ///
    /// # Errors
    /// `SdkError::App` for an invalid configuration or camera start.
    #[allow(clippy::result_large_err)] // SdkError is the SDK-wide error type.
    pub fn new(settings: AppSettings) -> Result<Self, SdkError> {
        Self::with_clock(settings, Box::new(SimClock::new(16_666_667)))
    }

    /// Like [`PlanetaryApp::new`] with an explicit telemetry clock.
    ///
    /// # Errors
    /// `SdkError::App` for an invalid configuration, camera start or perf log.
    #[allow(clippy::result_large_err)]
    pub fn with_clock(settings: AppSettings, clock: Box<dyn Clock>) -> Result<Self, SdkError> {
        let mut settings = settings;
        let generated_airless = settings
            .generated
            .is_some_and(|g| g.atmosphere == AtmosphereLevel::None);
        let generated_ice = settings
            .generated
            .is_some_and(|g| g.archetype == Archetype::Ice);
        if generated_airless {
            // Airless forcing wins over the flags (ARCH-01).
            settings.atmosphere = false;
            settings.haze = false;
            settings.clouds = false;
        }
        let generated_desert = settings
            .generated
            .filter(|g| g.archetype == Archetype::Desert);
        if generated_desert.is_some() {
            // Desert has no clouds; the atmosphere and haze stay on (thin butterscotch sky).
            settings.clouds = false;
        }
        let rocks = settings
            .generated
            .filter(|g| g.archetype == Archetype::RockyAirless)
            .map(|_| rocks::Rocks::new(&settings.terrain))
            .transpose()?;
        let mut terrain_cfg = settings.terrain.clone();
        terrain_cfg.adaptive |= settings.adaptive_streaming;
        terrain_cfg.diagnostics |= settings.diagnostics;
        let n = settings.terrain.cells_per_edge;
        let terrain = match settings.topology {
            TopologyKind::Hex => {
                let topo = HexSphere::new(n).ok_or_else(|| {
                    SdkError::App(format!("invalid hex cells_per_edge {n} (even, 2..=64)"))
                })?;
                AnyTerrain::Hex(TerrainSystem::new(terrain_cfg, topo)?)
            }
            TopologyKind::Cube => {
                AnyTerrain::Cube(TerrainSystem::new(terrain_cfg, CubeSphere::new(n))?)
            }
        };
        let radius = settings.terrain.terrain.radius;
        let sun_run = resolve_sun(&settings);
        let surface = |d: DVec3| terrain.surface_radius_at(d);
        let (pos, orient) = match settings.script {
            Some(s) => {
                let (p, q) = s.pose_at(0.0, &surface);
                (p, Some(q))
            }
            None => (DVec3::new(radius + settings.start_altitude, 0.0, 0.0), None),
        };
        let mut camera = PlanetaryCamera::new(pos, settings.camera)
            .ok_or_else(|| SdkError::App("invalid camera start pose".into()))?;
        if let Some(q) = orient {
            camera.set_pose(pos, q);
        }
        let free = FreeFlight::new(camera.position(), camera.orientation(), settings.camera)
            .ok_or_else(|| SdkError::App("invalid camera start pose".into()))?;
        let viewport_h = settings.viewport_height.max(1);
        let (culling, casters) = rt_culling(
            settings.frustum_culling,
            settings.ray_tracing,
            settings.rt_casters,
            settings.rt_device,
        );
        let post_cfg = engine_sdk::PostSettings {
            // Ice reflects most of the light: open the exposure so a white surface reads white.
            exposure_ev: settings.exposure_ev + if generated_ice { ICE_EXPOSURE_EV } else { 0.0 },
            ray_tracing: settings.ray_tracing,
            saturation: 1.2,
            sun_glare: settings.sun_glare,
            sun_size: settings.sun_size,
            sun_streaks: settings.sun_streaks,
            auto_exposure: settings
                .auto_exposure
                .then(engine_sdk::AutoExposure::earth_like),
            ..engine_sdk::PostSettings::photographic()
        };
        let clouds_cfg = engine_sdk::CloudSettings {
            quality: settings.cloud_quality,
            map: settings.cloud_map.clone(),
            ..engine_sdk::CloudSettings::earth_like()
        };
        let telemetry = Telemetry::new(clock, &settings.perf)
            .map_err(|e| SdkError::App(format!("perf log: {e}")))?;
        Ok(Self {
            kind: settings.topology,
            nominal_radius: radius,
            telemetry,
            frames: 0,
            exit_after_frames: settings.perf.exit_after_frames,
            adaptive_streaming: settings.adaptive_streaming,
            base_tau_px: settings.terrain.lod.tau_px,
            orbit_detail: settings.orbit_detail && settings.terrain.dataset.is_some(),
            shadows: settings.shadows,
            shadow_altitude_m: settings.shadow_altitude_m,
            haze: settings.haze,
            atmosphere: settings.atmosphere,
            generated_airless,
            generated_ice,
            generated_desert,
            rocks,
            post: settings.post.then(|| post_cfg.clone()),
            clouds: settings.clouds.then(|| clouds_cfg.clone()),
            post_cfg,
            clouds_cfg,
            menu_open: false,
            culling_cfg: settings.frustum_culling,
            rt_device: settings.rt_device,
            rt_casters_cfg: settings.rt_casters,
            lookahead_s: settings.lookahead.max_horizon_s,
            utc_cfg: (
                settings.utc_start.unwrap_or(DEFAULT_UTC_START),
                settings.time_scale,
            ),
            sun_choice: 0,
            startup_lines: settings_menu::startup_lines(&settings),
            sun_file_orig: settings
                .user_settings
                .as_ref()
                .and_then(|(_, u)| u.sun.clone()),
            user: settings.user_settings.map(|(p, u)| (p, u, false)),
            sun_run,
            sun_cfg: sun_run,
            sky: None,
            ring_radius: radius
                + settings.terrain.dataset.as_ref().map_or_else(
                    || settings.terrain.terrain.max_relief(),
                    |d| d.max_height_m(settings.terrain.terrain.relief_scale),
                ),
            ring_mesh: None,
            light: {
                let mut l = relief_light(sun_target(settings.script.as_ref(), radius));
                if let Some(d) = initial_sun_direction(sun_run) {
                    l.direction = d;
                }
                l
            },
            generator_version: settings.terrain.terrain.generator_version,
            relief_scale: settings.terrain.terrain.relief_scale,
            script: settings.script,
            terrain,
            dataset: settings
                .terrain
                .dataset
                .as_ref()
                .map(|d| std::sync::Arc::clone(&d.heights.0)),
            camera,
            free,
            viewport_h,
            viewport_w: settings.viewport_width.max(1),
            frustum_culling: culling,
            rt_casters: casters,
            time: 0.0,
            last_view: View::new(pos, viewport_h, TAN_HALF_FOV_Y),
            quit: false,
            prev_pos: None,
            pose_override: None,
            recorder: settings.record_path.map(|p| (p, Vec::new())),
            replay: settings.replay.map(|r| (r, 0)),
            motion: lookahead::MotionTracker::default(),
            lookahead: settings.lookahead,
            #[cfg(feature = "debug-overlay")]
            overlay_visible: false,
            #[cfg(feature = "debug-overlay")]
            gpu_caps: engine_sdk::GpuCapabilities::default(),
        })
    }

    /// Fix the sun (light travel direction) for review renders; `None` restores the configured
    /// sun. Takes effect at the next update.
    pub fn set_sun_override(&mut self, travel: Option<Vec3>) {
        self.sun_run = travel.map_or(self.sun_cfg, SunRun::Fixed);
    }

    /// Light travel direction currently sent to the scene.
    #[must_use]
    pub fn light_direction(&self) -> Vec3 {
        self.light.direction
    }

    /// Sun elevation above the local horizon at the camera for the light direction the scene
    /// currently uses, in degrees.
    #[must_use]
    pub fn sun_elevation_at_camera_deg(&self) -> f64 {
        elevation_deg(self.camera.position(), self.light.direction)
    }

    /// Look readout for the startup line: generator version, relief scale, topology and the sun
    /// elevation at the camera (the sun follows the camera from the first update of a free flight).
    #[must_use]
    pub fn look_line(&self) -> String {
        let dir = if matches!(self.sun_run, SunRun::Follow)
            && self.script.is_none()
            && self.pose_override.is_none()
        {
            sun_direction_for_target(self.camera.position())
        } else {
            self.light.direction
        };
        format!(
            "generator: v{} | relief scale: {}{} | topology: {} | sun elevation at camera: {:.1} deg",
            self.generator_version,
            self.relief_scale,
            if self.generator_version >= 3 {
                ""
            } else {
                " (ignored below v3)"
            },
            self.kind.name(),
            elevation_deg(self.camera.position(), dir)
        )
    }

    /// Topology in use.
    #[must_use]
    pub fn topology_kind(&self) -> TopologyKind {
        self.kind
    }

    /// Planet radius plus terrain height in direction `dir`.
    #[must_use]
    pub fn surface_radius_at(&self, dir: DVec3) -> f64 {
        self.terrain.surface_radius_at(dir)
    }

    /// Raw ids of the split set the last frame selected, ascending.
    #[must_use]
    pub fn wanted_split_raw(&self) -> Vec<u64> {
        self.terrain.wanted_split_raw()
    }

    /// Forces the camera pose every update (before the script or the interactive camera), for
    /// deterministic test paths such as seeded random flights. `None` restores normal control.
    pub fn set_pose_override(&mut self, pose: Option<(DVec3, engine_sdk::DQuat)>) {
        self.pose_override = pose;
    }

    /// Raw ids of the drawn cells, ascending.
    #[must_use]
    pub fn drawn_raw(&self) -> Vec<u64> {
        self.terrain.drawn_raw()
    }

    /// Shown geomorph factor of the drawn cells (same order as [`PlanetaryApp::drawn_raw`]).
    #[must_use]
    pub fn drawn_morphs(&self) -> Vec<f64> {
        self.terrain.drawn_morphs()
    }

    /// Levels of the drawn cells (same order as [`PlanetaryApp::drawn_raw`]).
    #[must_use]
    pub fn drawn_levels(&self) -> Vec<u8> {
        self.terrain.drawn_levels()
    }

    /// Raster draw items and RT-only caster items of the last frame (16-04d review output).
    #[must_use]
    pub fn draw_counts(&self) -> (usize, usize) {
        let r = self.terrain.report();
        (r.draw_items, r.rt_only_items)
    }

    /// Raw ids of the wanted leaves, ascending.
    #[must_use]
    pub fn wanted_raw(&self) -> Vec<u64> {
        self.terrain.wanted_raw()
    }

    /// Levels of the wanted leaves (same order as [`PlanetaryApp::wanted_raw`]).
    #[must_use]
    pub fn wanted_levels(&self) -> Vec<u8> {
        self.terrain.wanted_levels()
    }

    /// Level of the drawn cell containing `dir`.
    #[must_use]
    pub fn piece_level_at(&self, dir: DVec3) -> Option<u8> {
        self.terrain.level_at(dir, false)
    }

    /// Level of the wanted leaf containing `dir`.
    #[must_use]
    pub fn wanted_level_at(&self, dir: DVec3) -> Option<u8> {
        self.terrain.level_at(dir, true)
    }

    /// True when the drawn cut is closed: no drawn cell under another, every split cell has its
    /// required splits split, every root covered.
    #[must_use]
    pub fn cut_closed(&self) -> bool {
        self.terrain.cut_closed()
    }

    /// Drawn cells form an exact partition (cube: leaf partition; hex: closed cut, see
    /// [`PlanetaryApp::cut_closed`]; hex exact coverage is proven in planetary-core).
    #[must_use]
    pub fn drawn_is_partition(&self) -> bool {
        match &self.terrain {
            AnyTerrain::Cube(t) => planetary_core::lod::is_partition(t.drawn()),
            AnyTerrain::Hex(_) => self.terrain.cut_closed(),
        }
    }

    /// Vertex buffers held by the terrain.
    #[must_use]
    pub fn held_mesh_count(&self) -> usize {
        self.terrain.held()
    }

    /// GPU buffers held by the atmosphere ring (0 or 1): the vertex buffer uploaded last frame.
    #[must_use]
    pub fn ring_buffer_count(&self) -> usize {
        usize::from(self.ring_mesh.is_some())
    }

    /// Current adaptive streaming caps.
    #[must_use]
    pub fn stream_budget(&self) -> StreamBudget {
        self.terrain.stream_budget()
    }

    /// Overlay data for this frame (LOD histograms, queue, budgets, timings).
    #[cfg(feature = "debug-overlay")]
    #[must_use]
    pub fn diagnostics_snapshot(&self) -> engine_sdk::DiagnosticsSnapshot {
        let sample = self.telemetry.last().cloned().unwrap_or_default();
        overlay_snapshot::build(
            &sample,
            &self.terrain.drawn_levels(),
            &self.terrain.wanted_levels(),
            self.terrain.stream_budget(),
            self.terrain.held_mesh_cap(),
            &self.gpu_caps,
        )
    }

    /// Whether the F3 overlay is currently shown.
    #[cfg(feature = "debug-overlay")]
    #[must_use]
    pub fn overlay_visible(&self) -> bool {
        self.overlay_visible
    }

    /// Current interactive flight mode. Defaults to [`FlightMode::Free`]; the F key toggles it.
    #[must_use]
    pub fn flight_mode(&self) -> FlightMode {
        self.free.mode()
    }

    #[must_use]
    pub fn camera(&self) -> &PlanetaryCamera {
        &self.camera
    }

    #[must_use]
    pub fn report(&self) -> &TerrainReport {
        self.terrain.report()
    }

    /// Frames from a cell being drawn from its CPU mesh to its GPU result being applied, per
    /// promoted tile (empty without `--gpu-gen detail`).
    #[must_use]
    pub fn gpu_latencies(&self) -> Vec<u32> {
        self.terrain.gpu_latencies()
    }

    /// Simulated seconds accumulated by `update`.
    #[must_use]
    pub fn simulated_time(&self) -> f64 {
        self.time
    }

    #[must_use]
    pub fn telemetry(&self) -> &Telemetry {
        &self.telemetry
    }

    /// Frames recorded by telemetry.
    #[must_use]
    pub fn frames_recorded(&self) -> u64 {
        self.frames
    }

    /// BLOCKING: waits for the terrain jobs started so far (bench and test pacing only).
    pub fn wait_for_workers(&mut self) {
        self.terrain.wait_for_workers();
    }

    /// Writes the recorded path (`--record-path`), if any samples were taken. Errors are
    /// logged and printed, never fatal: the flight itself is already over.
    fn write_recording(&self) {
        let Some((path, samples)) = &self.recorder else {
            return;
        };
        if samples.is_empty() {
            return;
        }
        let fp = FlightPath {
            header: PathHeader {
                generator: self.generator_version,
                relief: self.relief_scale,
                topology: self.kind,
                sun: match self.sun_run {
                    SunRun::Follow if self.script.is_none() && self.pose_override.is_none() => {
                        SunMode::Follow
                    }
                    SunRun::Follow => SunMode::Fixed(self.light.direction),
                    SunRun::Fixed(d) => SunMode::Fixed(d),
                    SunRun::Cycle { day_minutes } => SunMode::Cycle { day_minutes },
                    SunRun::Utc { start_unix, scale } => SunMode::Utc { start_unix, scale },
                },
            },
            samples: samples.clone(),
        };
        match std::fs::write(path, fp.to_text()) {
            Ok(()) => println!(
                "recorded {} samples to {}",
                fp.samples.len(),
                path.display()
            ),
            Err(e) => {
                eprintln!("record path: cannot write {}: {e}", path.display());
                tracing::warn!(error = %e, "record path write failed");
            }
        }
    }

    /// Stops the terrain worker pool.
    pub fn shutdown(mut self) {
        self.write_recording();
        self.telemetry.flush();
        self.terrain.shutdown();
    }

    /// Window-title readout (altitude, speed, level) on throttle frames. Counts frames only,
    /// never reads a clock; the host ignores it for headless runs.
    /// UTC time, sun elevation at the camera and moon phase of the real-time sky (the window title
    /// readout); `None` in the other sun modes.
    #[must_use]
    pub fn sky_readout(&self) -> Option<String> {
        let sky = self.sky?;
        Some(format!(
            "UTC {} | sun {:.0} deg | moon {:.0}% {}",
            ephemeris::format_iso_utc(sky.unix_s),
            elevation_deg(self.camera.position(), self.light.direction),
            sky.moon_illuminated * 100.0,
            if sky.moon_waxing { "waxing" } else { "waning" }
        ))
    }

    fn update_title(&mut self, dt: f64, scene: &mut SceneState) {
        let pos = self.camera.position();
        let moved = self.prev_pos.map_or(0.0, |p| (pos - p).length());
        self.prev_pos = Some(pos);
        if !title::should_update_title(self.frames, title::TITLE_EVERY_FRAMES) {
            return;
        }
        let len = pos.length();
        let (alt, level) = if len > 0.0 {
            let dir = pos / len;
            (
                len - self.terrain.surface_radius_at(dir),
                self.terrain.level_at(dir, false),
            )
        } else {
            (0.0, None)
        };
        let mut t = title::format_title(
            alt,
            title::speed_from_displacement(moved, dt),
            self.kind.name(),
            level,
        );
        if let Some(sky) = self.sky_readout() {
            t.push_str(" | ");
            t.push_str(&sky);
        }
        scene.window_title = Some(t);
    }

    /// The strict frustum relaxed toward the sun (and the moon when it is up) by the shadow reach
    /// of the planet's relief at the lowest sun elevation visible from the camera (16-04d).
    fn caster_planes(&self, strict: &[[f64; 4]; 6], alt: f64) -> [[f64; 4]; 6] {
        let pos = self.camera.position();
        let len = pos.length();
        if len <= 0.0 {
            return *strict;
        }
        let up = pos / len;
        let r = self.nominal_radius;
        // Angle from the sub-camera point to the horizon: ground in view lies within it.
        let horizon = (r / (r + alt.max(0.0))).acos();
        let sun = -DVec3::new(
            f64::from(self.light.direction.x),
            f64::from(self.light.direction.y),
            f64::from(self.light.direction.z),
        );
        let mut lights = Vec::with_capacity(2);
        let mut min_elev = f64::INFINITY;
        let mut add = |to_light: DVec3| {
            let elev = to_light.dot(up).clamp(-1.0, 1.0).asin();
            // A light below the horizon of the whole view casts no shadow into it.
            if elev > -horizon {
                lights.push(to_light);
                min_elev = min_elev.min(elev - horizon);
            }
        };
        add(sun.normalize_or_zero());
        if let Some(m) = self.moon_settings(pos) {
            add(DVec3::new(
                f64::from(m.direction[0]),
                f64::from(m.direction[1]),
                f64::from(m.direction[2]),
            ));
        }
        if lights.is_empty() {
            return *strict;
        }
        planetary_core::lod::caster_frustum(
            strict,
            &lights,
            caster_reach_m(self.terrain.relief_m(), min_elev),
        )
    }

    /// The selection view for the camera pose a short horizon ahead (see [`lookahead`]), or `None`
    /// when the lookahead is off, the camera is slow or not yet tracked. The tracker advances by
    /// the replay step when replaying (so the prediction follows the path's own time, not the
    /// wall-clock frame time) and by `dt` otherwise; a pose override resets it.
    fn predicted_view(&mut self, dt: f64) -> Option<View> {
        if !self.lookahead.enabled() {
            return None;
        }
        if self.pose_override.is_some() {
            self.motion.reset();
            return None;
        }
        let step = self.replay.as_ref().map_or(dt, |(r, _)| r.step);
        self.motion
            .update(step, self.camera.position(), self.camera.orientation());
        let pred = self.motion.predict(&self.lookahead)?;
        let alt = self.camera.altitude(&|d| self.terrain.surface_radius_at(d));
        let pos = lookahead::clamp_predicted_altitude(
            pred.pos,
            alt,
            self.lookahead.altitude_floor_frac,
            &|d| self.terrain.surface_radius_at(d),
        );
        let view = View::new(pos, self.viewport_h, TAN_HALF_FOV_Y)?;
        if !self.frustum_culling {
            return Some(view);
        }
        let mut cam = self.camera.clone();
        cam.set_pose(pos, pred.rot);
        let aspect = (f64::from(self.viewport_w) / f64::from(self.viewport_h)).max(16.0 / 9.0);
        let near = f64::from(PlanetaryCamera::near_plane(alt));
        Some(view.with_frustum(cam.frustum_planes(aspect, near)))
    }

    /// Replaces last frame's limb-ring mesh with this frame's ring item (after the terrain has
    /// rewritten `scene.items`). Failures are logged and skip the ring; the flight goes on.
    fn update_ring(
        &mut self,
        resources: &mut Resources<'_>,
        scene: &mut SceneState,
        altitude: f64,
    ) {
        if let Some(old) = self.ring_mesh.take()
            && let Err(e) = resources.destroy_mesh(old)
        {
            tracing::warn!(error = %e, "ring mesh destroy failed");
        }
        if !(self.haze && self.atmosphere)
            || self.post.is_some()
            || scene.items.len() >= MAX_DRAWS_PER_FRAME
        {
            return;
        }
        let Some(ring) = atmosphere::ring_frame(
            self.camera.position(),
            self.ring_radius,
            altitude,
            self.light.direction,
            scene.clear_color,
        ) else {
            return;
        };
        let Ok(position) = WorldPos::from_xyz(scene.frames.root(), 0.0, 0.0, 0.0) else {
            return;
        };
        match resources.create_mesh("atmosphere-ring", &ring.vertices) {
            Ok(mesh) => {
                self.ring_mesh = Some(mesh);
                let mut item = RenderItem::new(mesh, position);
                item.rotation = ring.rotation;
                item.scale = Vec3::splat(ring.scale);
                scene.items.push(item);
            }
            Err(e) => tracing::warn!(error = %e, "ring mesh upload failed"),
        }
    }

    /// Earth-like atmosphere for the frame: the planet's nominal radius, the current sun and the
    /// planet centre relative to the camera.
    fn atmosphere_settings(&self) -> engine_sdk::AtmosphereSettings {
        let pos = self.camera.position();
        let d = self.light.direction;
        let base = archetype_atmosphere(
            self.generated_desert.as_ref(),
            self.generated_airless,
            self.nominal_radius,
        )
        .unwrap_or_else(engine_sdk::AtmosphereSettings::earth_like);
        engine_sdk::AtmosphereSettings {
            planet_radius_m: base.planet_radius_m,
            sun_direction: [-d.x, -d.y, -d.z],
            planet_center: [-pos.x as f32, -pos.y as f32, -pos.z as f32],
            moon: self.moon_settings(pos),
            sidereal_angle: self.sky.map_or(0.0, |s| s.gmst as f32),
            clouds: self.clouds.clone().map(|c| engine_sdk::CloudSettings {
                time_s: self.time as f32,
                ..c
            }),
            ..base
        }
    }

    /// The moon as seen from the camera (topocentric: the parallax of up to a degree from the
    /// ground is applied), `None` outside the real-time sky mode.
    fn moon_settings(&self, cam: DVec3) -> Option<engine_sdk::MoonSettings> {
        let sky = self.sky?;
        let v = sky.moon_dir * sky.moon_dist_m - cam;
        let dist = v.length();
        if !(dist.is_finite() && dist > ephemeris::MOON_RADIUS_KM * 1.0e3) {
            return None;
        }
        let d = v / dist;
        Some(engine_sdk::MoonSettings {
            direction: [d.x as f32, d.y as f32, d.z as f32],
            angular_radius: (ephemeris::MOON_RADIUS_KM * 1.0e3 / dist).asin() as f32,
            albedo: MOON_ALBEDO,
            moonlight: (MOONLIGHT_FULL * sky.moon_illuminated) as f32,
        })
    }

    /// Ground-bounce light of an airless world: the share of sunlight that sunlit terrain around a
    /// shadowed wall sends into it. Fades in over the first [`AIRLESS_BOUNCE_RAMP_DEG`] of sun
    /// elevation and is zero with the sun below the horizon, so the night side stays black.
    fn airless_bounce(&self) -> f32 {
        let e = elevation_deg(self.camera.position(), self.light.direction);
        let t = (e / AIRLESS_BOUNCE_RAMP_DEG).clamp(0.0, 1.0) as f32;
        AIRLESS_BOUNCE * t * t * (3.0 - 2.0 * t)
    }

    fn apply_camera(&self, scene: &mut SceneState) {
        let alt = self.camera.altitude(&|d| self.terrain.surface_radius_at(d));
        if let Err(e) = self
            .camera
            .apply_to(&mut scene.camera, scene.frames.root(), alt)
        {
            tracing::warn!(error = %e, "camera pose rejected, keeping previous camera");
        }
        scene.light = self.light;
        if self.generated_ice {
            scene.light.specular = ICE_SPECULAR;
            scene.light.color = [1.0; 3];
        }
        scene.surface_cracks = self.generated_ice.then(|| {
            let p = self.camera.position();
            let wrap = |v: f64| v.rem_euclid(engine_sdk::SurfaceCracks::PERIOD_M) as f32;
            engine_sdk::SurfaceCracks {
                anchor: [wrap(p.x), wrap(p.y), wrap(p.z)],
                strength: 1.0,
                tint: ICE_NEAR_TINT,
                // Deep blue in the groove, brighter fresh ice on the lips.
                groove: [0.5, 0.68, 0.9],
                lip: 0.08,
            }
        });
        if self.generated_airless {
            // No atmosphere, no sky light: the unlit side stays black (sharp terminator).
            scene.light.ambient = [self.airless_bounce(); 3];
            scene.clear_color = [0.0, 0.0, 0.0, 1.0];
        }
        if self.shadows {
            scene.shadows =
                shadow_settings_for_altitude(alt, self.shadow_altitude_m).unwrap_or_default();
        }
        scene.post = self.post.clone();
        if self.generated_ice
            && let Some(post) = &mut scene.post
        {
            post.exposure_ev +=
                ice_low_sun_ev(elevation_deg(self.camera.position(), self.light.direction))
                    + ice_ground_ev(alt);
        }
        let physical_sky = self.post.is_some() && self.atmosphere;
        if let Some(post) = &mut scene.post
            && self.atmosphere
        {
            post.atmosphere = Some(self.atmosphere_settings());
        }
        if self.post.is_some() {
            // Scene-referred light for the HDR chain: a white surface facing the sun reads 1.
            scene.light.intensity = 1.0;
            scene.light.ambient = if self.generated_airless {
                [self.airless_bounce(); 3]
            } else {
                [0.02; 3]
            };
        }
        if physical_sky {
            // The atmosphere pass supplies the haze, the sky and the limb glow.
            scene.fog = engine_sdk::DistanceFog::default();
        } else if self.haze {
            let haze = if self.atmosphere {
                atmosphere::atmosphere_for_view(alt, self.light.direction, self.camera.position())
            } else {
                haze_for_altitude(alt)
            };
            scene.fog = haze.fog;
            scene.clear_color = haze.clear_color;
        }
    }
}

/// Default altitude (metres above the surface) at which the surface shadows have faded out.
pub const DEFAULT_SHADOW_ALTITUDE_M: f64 = 5_000.0;

/// Generic cascaded shadow settings for a camera `altitude_m` above the ground, or `None` when the
/// shadows are off (at or above `limit_m`). The sun is the scene's primary light, so only ranges
/// are decided here: the reach grows with altitude (the view sees farther) from 300 m to 6 km,
/// the casters (mountains) may stand 2 km toward the sun, and the shadow strength fades to zero
/// over the upper 40 percent of the altitude range so the shadows never pop.
#[must_use]
pub fn shadow_settings_for_altitude(
    altitude_m: f64,
    limit_m: f64,
) -> Option<engine_sdk::ShadowSettings> {
    if !limit_m.is_finite() || limit_m <= 0.0 || !altitude_m.is_finite() || altitude_m >= limit_m {
        return None;
    }
    let alt = altitude_m.max(0.0);
    let t = ((alt / limit_m - 0.6) / 0.4).clamp(0.0, 1.0);
    let strength = 1.0 - t * t * (3.0 - 2.0 * t);
    Some(engine_sdk::ShadowSettings {
        enabled: true,
        cascades: 3,
        resolution: 2048,
        max_distance: (300.0 + alt * 6.0).min(6_000.0) as f32,
        split_lambda: 0.8,
        caster_distance: 2_000.0,
        strength: strength as f32,
        ..engine_sdk::ShadowSettings::default()
    })
}

/// Specular strength of an ice surface (Blinn-Phong, see `DirectionalLight::specular`).
const ICE_SPECULAR: f32 = 0.9;
/// Extra exposure (EV) for a low sun on ice: a flat plain lit at a grazing angle receives
/// `sin(elevation)` of the light, and a camera would open up to keep a white surface white. Zero at
/// 30 degrees and above, full below 20 degrees (smooth, so flying does not pop).
fn ice_low_sun_ev(elevation_deg: f64) -> f32 {
    let lo = 20.0_f64.to_radians().sin();
    let e = elevation_deg.to_radians().sin().max(lo);
    ((30.0_f64.to_radians().sin() / e).log2().max(0.0)) as f32
}

/// Exposure added on ice worlds (EV).
const ICE_EXPOSURE_EV: f32 = 0.9;

/// Extra exposure (EV) near the ground of an ice world, so that a plain under a low sun reads as
/// bright as the disc does from orbit: full below 20 km, none above 100 km (smooth).
fn ice_ground_ev(altitude_m: f64) -> f32 {
    let t = (((100_000.0 - altitude_m) / 80_000.0).clamp(0.0, 1.0)) as f32;
    0.7 * t * t * (3.0 - 2.0 * t)
}

/// Albedo factor of nearby ice (cool white-blue, see `SurfaceCracks::tint`).
const ICE_NEAR_TINT: [f32; 3] = [0.86, 0.95, 1.08];

/// The atmosphere parameters of a world, supplied by the planetary extension through the generic
/// `AtmosphereSettings` (ADR-0042): the desert archetype is thin and warm, airless worlds (the
/// rocky and ice archetypes) have none, every other world is earth-like at its nominal radius.
fn archetype_atmosphere(
    desert: Option<&PlanetProfile>,
    airless: bool,
    nominal_radius_m: f64,
) -> Option<engine_sdk::AtmosphereSettings> {
    if airless {
        return None;
    }
    Some(match desert {
        Some(g) => desert_atmosphere(g, nominal_radius_m),
        None => engine_sdk::AtmosphereSettings {
            planet_radius_m: nominal_radius_m as f32,
            ..engine_sdk::AtmosphereSettings::earth_like()
        },
    })
}

/// Thin butterscotch atmosphere of a desert world from its profile (starting values, tuned in the
/// plan 20-04 render pass). Rayleigh follows the profile colour at about a third of Earth's
/// strength, so the sky near the surface is pale and warm and the limb glow is faint orange.
fn desert_atmosphere(g: &PlanetProfile, radius_m: f64) -> engine_sdk::AtmosphereSettings {
    // Basins and craters sit below the nominal radius; the atmosphere composite assumes the ground
    // is never below its planet radius, so it starts at the lowest possible terrain height.
    let floor = TerrainParams::desert(radius_m).sea_level;
    let c = g.atmosphere_colour;
    let peak = c.iter().copied().fold(f64::MIN_POSITIVE, f64::max);
    let k = 10.0e-6 * (0.5 + g.atmosphere_thickness.clamp(0.0, 1.0));
    engine_sdk::AtmosphereSettings {
        planet_radius_m: (radius_m + floor) as f32,
        atmosphere_height_m: (85_000.0 - floor) as f32,
        rayleigh_scattering: [0, 1, 2].map(|i| (c[i] / peak * k) as f32),
        rayleigh_scale_height_m: 16_000.0,
        // Blue is absorbed low down (dust), so the sky and limb read warm instead of grey.
        ozone_absorption: [0.0, 2.0e-6, 8.0e-6],
        ozone_center_m: (3_000.0 - floor) as f32,
        ozone_half_width_m: 8_000.0,
        mie_scattering: 4.0e-6,
        mie_absorption: 1.5e-6,
        mie_scale_height_m: 9_000.0,
        mie_g: 0.7,
        ground_albedo: [0.30, 0.16, 0.09],
        // Mars gets 0.43 of Earth's sunlight; this keeps the optically thick limb below the tonemap shoulder.
        sun_irradiance: std::f32::consts::PI * 0.6,
        ..engine_sdk::AtmosphereSettings::earth_like()
    }
}

impl App for PlanetaryApp {
    fn setup(
        &mut self,
        resources: &mut Resources<'_>,
        scene: &mut SceneState,
    ) -> Result<(), SdkError> {
        self.terrain.setup(resources, scene)?;
        if let Some(rocks) = &mut self.rocks {
            rocks.setup(resources, scene)?;
        }
        if let Some(p) = &scene.startup.present {
            self.startup_lines.push(("present mode", p.active.clone()));
        }
        self.apply_camera(scene);
        if !scene.startup.adapter.is_empty() {
            println!("{} | {}", startup_line(&scene.startup), self.look_line());
        }
        Ok(())
    }

    fn input(&mut self, event: &InputEvent, scene: &mut SceneState) {
        // Simulation clock controls (ADR-0030): P pauses and resumes, the period key steps one
        // frame while paused. Everything driven by game time (flight, sky, clouds) follows.
        if let InputEvent::KeyPressed { key, repeat } = *event {
            if key == engine_sdk::KeyCode::P && !repeat {
                let paused = scene.timeline.toggle_pause();
                println!("simulation {}", if paused { "paused" } else { "running" });
            } else if key == engine_sdk::KeyCode::Period {
                scene.timeline.request_step();
            }
        }
        #[cfg(feature = "debug-overlay")]
        if matches!(
            event,
            InputEvent::KeyPressed {
                key: engine_sdk::KeyCode::F3,
                repeat: false
            }
        ) {
            self.overlay_visible = !self.overlay_visible;
        }
        if self.menu_key(event) {
            return;
        }
        match *event {
            InputEvent::Resized { width, height } if height > 0 => {
                self.viewport_h = height;
                self.viewport_w = width.max(1);
            }
            InputEvent::CloseRequested => {
                self.save_user_settings();
                self.quit = true;
            }
            _ => {}
        }
        if self.script.is_none() {
            let before = self.free.mode();
            self.free.handle_input(event);
            let after = self.free.mode();
            if after != before {
                println!("flight mode: {}", after.name());
                tracing::info!(mode = after.name(), "flight mode changed");
            }
            self.camera.handle_input(event);
        } else if matches!(
            event,
            InputEvent::KeyPressed {
                key: engine_sdk::KeyCode::Escape,
                ..
            }
        ) {
            self.quit = true;
        }
    }

    #[cfg(feature = "debug-overlay")]
    fn overlay_frame(&mut self) -> Option<engine_sdk::DiagnosticsSnapshot> {
        self.overlay_visible.then(|| self.diagnostics_snapshot())
    }

    #[cfg(feature = "debug-overlay")]
    fn settings_menu(&mut self) -> Option<Vec<engine_sdk::SettingItem>> {
        self.menu_open.then(|| self.settings_items())
    }

    #[cfg(feature = "debug-overlay")]
    fn settings_changed(&mut self, items: &[engine_sdk::SettingItem], changed: &[&'static str]) {
        self.apply_settings(items, changed);
    }

    fn update(&mut self, dt: f64, scene: &mut SceneState) -> AppControl {
        #[cfg(feature = "debug-overlay")]
        if self.gpu_caps != scene.caps {
            self.gpu_caps = scene.caps.clone();
        }
        if dt.is_finite() && dt > 0.0 {
            self.time += dt;
        }
        let mut replay_done = false;
        let mut sun_t = self.time;
        if let Some((pos, rot)) = self.pose_override {
            self.camera.set_pose(pos, rot);
            self.free.set_pose(pos, rot);
        } else if let Some((replay, n)) = &mut self.replay {
            // A paused frame holds the replay on its current pose (a single-step advances it).
            let hold = *n > 0 && scene.timeline.last().paused;
            if hold {
                *n -= 1;
            }
            if let Some(((pos, rot), last)) = replay.frame_pose(*n) {
                self.camera.set_pose(pos, rot);
                self.free.set_pose(pos, rot);
                replay_done = last;
                sun_t = replay.frame_time(*n);
                if matches!(self.sun_run, SunRun::Follow) {
                    self.light.direction = sun_direction_for_target(pos);
                }
            }
            *n += 1;
        } else if let Some(script) = self.script {
            let (pos, rot) = script.pose_at(self.time, &|d| self.terrain.surface_radius_at(d));
            self.camera.set_pose(pos, rot);
            self.free.set_pose(pos, rot);
        } else {
            let pos = self.free.position();
            let len = pos.length();
            let extra = if len > 0.0 {
                self.terrain.drawn_error_at(pos / len)
            } else {
                0.0
            };
            let terrain = &self.terrain;
            self.free
                .update(dt, &|d| terrain.surface_radius_at(d), extra);
            self.camera
                .set_pose(self.free.position(), self.free.orientation());
            // Headlight-style sun: fixed elevation over the camera (no day/night cycle).
            self.light.direction = sun_direction_for_target(self.camera.position());
        }
        if let Some((_, samples)) = &mut self.recorder {
            samples.push(PathSample {
                t: self.time,
                pos: self.camera.position(),
                rot: self.camera.orientation(),
            });
        }
        if let Some(d) = sun_travel_at(self.sun_run, sun_t) {
            self.light.direction = d;
        }
        self.sky = match self.sun_run {
            SunRun::Utc { start_unix, scale } => {
                Some(ephemeris::sky_at(start_unix + scale * sun_t))
            }
            _ => None,
        };
        self.apply_camera(scene);
        if self.rocks.is_some() {
            let alt = self.camera.altitude(&|d| self.terrain.surface_radius_at(d));
            if let Some(rocks) = &mut self.rocks {
                rocks.update(self.camera.position(), alt, scene);
            }
        }
        self.update_title(dt, scene);
        if let Some(view) = View::new(self.camera.position(), self.viewport_h, TAN_HALF_FOV_Y) {
            // Conservative aspect: never narrower than 16:9 so culling cannot clip visible edges.
            let aspect = (f64::from(self.viewport_w) / f64::from(self.viewport_h)).max(16.0 / 9.0);
            let alt = self.camera.altitude(&|d| self.terrain.surface_radius_at(d));
            if self.orbit_detail {
                self.terrain
                    .set_tau_px(self.base_tau_px * orbit_tau_scale(alt));
            }
            let near = f64::from(PlanetaryCamera::near_plane(alt));
            let strict = self
                .frustum_culling
                .then(|| self.camera.frustum_planes(aspect, near));
            let caster = strict
                .filter(|_| self.rt_casters)
                .map(|p| self.caster_planes(&p, alt));
            self.terrain.set_raster_frustum(caster.and(strict));
            self.last_view = Some(match caster.or(strict) {
                Some(p) => view.with_frustum(p),
                None => view,
            });
        }
        let predicted = self.predicted_view(dt);
        self.terrain.set_lookahead(predicted);
        if let Some(view) = self.last_view {
            self.telemetry.begin_phase();
            self.terrain.prepare_with(&view, &mut self.telemetry);
            self.telemetry.end_prepare();
        }
        let frames_done = self.exit_after_frames.is_some_and(|n| self.frames >= n);
        if self.quit || self.camera.exit_requested() || frames_done || replay_done {
            self.write_recording();
            AppControl::Exit
        } else {
            AppControl::Continue
        }
    }

    fn gpu_frame(
        &mut self,
        resources: &mut Resources<'_>,
        scene: &mut SceneState,
    ) -> Result<(), SdkError> {
        self.telemetry.measure_gpu_frame_start();
        let result = self
            .terrain
            .gpu_frame_with(resources, scene, &mut self.telemetry);
        let pos = self.camera.position();
        let len = pos.length();
        let altitude_m = if len > 0.0 {
            len - self.terrain.surface_radius_at(pos / len)
        } else {
            0.0
        };
        self.update_ring(resources, scene, altitude_m);
        let r = self.terrain.report();
        let sample = FrameSample {
            frame: self.frames + 1,
            sim_time_s: self.time,
            altitude_m,
            nominal_altitude_m: len - self.nominal_radius,
            center_distance_m: len,
            nodes_visited: r.select.nodes_visited,
            leaves: r.select.leaves,
            wanted_leaves: r.wanted_leaves,
            drawn_leaves: r.drawn_leaves,
            held_meshes: r.held_meshes,
            pending: r.stream.pending,
            in_flight: r.stream.in_flight,
            awaiting_upload: r.stream.awaiting_upload,
            started: r.stream.started,
            completions: r.stream.completions_applied,
            uploads: r.stream.uploads,
            uploaded_bytes: r.stream.uploaded_bytes,
            evicted: r.stream.evicted,
            cancelled: r.stream.cancelled,
            destroyed: r.destroyed,
            upload_rejects: r.upload_rejects,
            pending_requests: r.pending_requests,
            draw_items: r.draw_items,
            culled_draws: r.culled_draws,
            tau_eff: r.select.tau_eff,
            forced_splits: r.select.forced_splits,
            trimmed_splits: r.select.trimmed_splits,
            culled_horizon: r.select.culled_horizon,
            culled_frustum: r.select.culled_frustum,
            node_budget_hit: r.select.node_budget_hit,
            leaf_budget_hit: r.select.leaf_budget_hit,
            level_changes: r.level_changes,
            drawn_appeared: r.drawn_appeared,
            drawn_disappeared: r.drawn_disappeared,
            cull_toggles: r.cull_toggles,
            overlap_pairs: r.overlap_pairs,
            flipflops: r.flipflops,
            flipflops_unexplained: r.flipflops_unexplained,
            morph_min: r.morph_min,
            morph_mean: r.morph_mean,
            morph_first_frame_defects: r.morph_first_frame_defects,
            handover_gap_max: r.handover_gap_max,
            multi_level_handovers: r.multi_level_handovers,
            reselect_skipped: r.reselect_skipped,
            prep_lookups: r.range_lookups,
            prev: scene.timings,
            dataset: self.dataset.as_ref().map(|d| d.stats()).unwrap_or_default(),
            gpu: r.gpu.clone(),
            ..FrameSample::default()
        };
        self.telemetry.record(sample);
        if self.adaptive_streaming
            && let Some(last) = self.telemetry.last()
        {
            // The measured cost of this frame sets the caps of the next one.
            self.terrain
                .set_frame_cost(last.prepare_ms + last.gpu_frame_ms);
        }
        self.frames += 1;
        result
    }
}

#[cfg(test)]
mod look_tests {
    use super::*;

    #[test]
    fn desert_atmosphere_is_low_warm_and_valid() {
        let g = PlanetProfile::from_seed(2, Some(Archetype::Desert));
        let a = desert_atmosphere(&g, 3.39e6);
        a.validate().expect("valid");
        let earth = engine_sdk::AtmosphereSettings::earth_like();
        let max = a.rayleigh_scattering.iter().copied().fold(0.0, f32::max);
        assert!(max > 0.0 && a.atmosphere_height_m < 100_000.0, "{max}");
        assert!(
            a.ozone_absorption[2] > a.ozone_absorption[0],
            "blue absorbed"
        );
        assert!(
            a.rayleigh_scattering[0] >= a.rayleigh_scattering[2],
            "warm: {:?}",
            a.rayleigh_scattering
        );
        // Earth-like and dataset planets keep exactly the earth coefficients.
        let app = PlanetaryApp::new(AppSettings::default()).unwrap();
        let e = app.atmosphere_settings();
        assert_eq!(e.rayleigh_scattering, earth.rayleigh_scattering);
        assert_eq!(e.atmosphere_height_m, earth.atmosphere_height_m);
        assert_eq!(e.ozone_absorption, earth.ozone_absorption);
    }

    #[test]
    fn archetype_atmospheres_are_thin_or_absent_and_valid() {
        let earth = engine_sdk::AtmosphereSettings::earth_like();
        let rocky = PlanetProfile::from_seed(1, Some(Archetype::RockyAirless));
        let ice = PlanetProfile::from_seed(3, Some(Archetype::Ice));
        let desert = PlanetProfile::from_seed(2, Some(Archetype::Desert));
        // Airless worlds (rocky, ice) have no atmosphere at all.
        assert_eq!(rocky.atmosphere, AtmosphereLevel::None);
        assert_eq!(ice.atmosphere, AtmosphereLevel::None);
        assert!(archetype_atmosphere(None, true, 1.0e6).is_none());
        let d = archetype_atmosphere(Some(&desert), false, 3.39e6).expect("desert has one");
        d.validate().expect("valid");
        assert!(d.atmosphere_height_m < earth.atmosphere_height_m);
        assert!(d.rayleigh_scattering[0] < earth.rayleigh_scattering[2] * 0.6);
        let e = archetype_atmosphere(None, false, 6.371e6).expect("earth-like");
        assert_eq!(e.rayleigh_scattering, earth.rayleigh_scattering);
        assert_eq!(e.planet_radius_m, 6.371e6_f32);
    }

    #[test]
    fn rt_turns_culling_off_only_with_an_active_device() {
        let rt = Some(engine_sdk::RayTracingSettings::all());
        let mut s = AppSettings::default();
        assert!(s.set_ray_tracing(rt, false, false), "must warn");
        assert_eq!(
            rt_culling(true, s.ray_tracing, s.rt_casters, s.rt_device),
            (true, false)
        );
        let mut s = AppSettings::default();
        assert!(!s.set_ray_tracing(rt, false, true));
        assert_eq!(
            rt_culling(true, s.ray_tracing, s.rt_casters, s.rt_device),
            (false, false)
        );
        let mut s = AppSettings::default();
        s.set_ray_tracing(None, false, true);
        assert_eq!(
            rt_culling(true, s.ray_tracing, s.rt_casters, s.rt_device),
            (true, false)
        );
        // Casters keep culling on and need RT shadows.
        assert_eq!(rt_culling(true, rt, true, true), (true, true));
        assert_eq!(rt_culling(false, rt, true, true), (false, false));
        let ao = engine_sdk::RayTracingSettings::from_mode("ao");
        assert_eq!(rt_culling(true, ao, true, true), (true, false));
        // The built app applies the same rule.
        let mut s = AppSettings::default();
        s.set_ray_tracing(rt, false, true);
        let app = PlanetaryApp::new(s).unwrap();
        assert!(!app.frustum_culling && !app.rt_casters);
    }

    #[test]
    fn orbit_tau_scale_is_bounded_monotone_and_one_below_500_km() {
        assert_eq!(orbit_tau_scale(0.0), 1.0);
        assert_eq!(orbit_tau_scale(500_000.0), 1.0);
        assert!((orbit_tau_scale(3.0e6) - ORBIT_TAU_SCALE).abs() < 1e-12);
        assert!((orbit_tau_scale(1.0e9) - ORBIT_TAU_SCALE).abs() < 1e-12);
        assert_eq!(orbit_tau_scale(f64::NAN), 1.0);
        let mut prev = 2.0;
        for k in 0..200 {
            let v = orbit_tau_scale(f64::from(k) * 2.0e4);
            assert!(
                v <= prev + 1e-12 && (ORBIT_TAU_SCALE..=1.0).contains(&v),
                "{k}: {v}"
            );
            prev = v;
        }
    }

    #[test]
    fn sun_setting_parses_and_rejects() {
        assert_eq!(SunSetting::parse("follow"), Some(SunSetting::Follow));
        let SunSetting::Fixed(t) = SunSetting::parse("fixed:0,2,0").unwrap() else {
            panic!("fixed");
        };
        assert_eq!(t, Vec3::new(0.0, -1.0, 0.0), "travel is away from the sun");
        let SunSetting::Fixed(t) = SunSetting::parse("subsolar:0,0").unwrap() else {
            panic!("subsolar");
        };
        assert!((t - Vec3::new(-1.0, 0.0, 0.0)).length() < 1e-6);
        let SunSetting::Fixed(t) = SunSetting::parse("subsolar:90,0").unwrap() else {
            panic!("subsolar");
        };
        assert!((t - Vec3::new(0.0, -1.0, 0.0)).length() < 1e-6);
        for bad in [
            "",
            "sun",
            "fixed:",
            "fixed:1,2",
            "fixed:0,0,0",
            "fixed:nan,0,1",
            "subsolar:91,0",
            "subsolar:0",
            "subsolar:0,inf",
        ] {
            assert_eq!(SunSetting::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn haze_density_endpoints_and_monotone() {
        assert_eq!(haze_for_altitude(HAZE_NONE_ALTITUDE).fog.density, 0.0);
        assert_eq!(haze_for_altitude(1.0e9).fog.density, 0.0);
        assert_eq!(
            haze_for_altitude(HAZE_FULL_ALTITUDE).fog.density,
            HAZE_DENSITY
        );
        assert_eq!(haze_for_altitude(0.0).fog.density, HAZE_DENSITY);
        assert_eq!(haze_for_altitude(-50.0).fog.density, HAZE_DENSITY);
        let mut last = f32::INFINITY;
        let mut alt = -100.0;
        while alt < 400_000.0 {
            let d = haze_for_altitude(alt).fog.density;
            assert!(
                d.is_finite() && d >= 0.0 && d <= last,
                "alt {alt}: {d} after {last}"
            );
            assert!(haze_for_altitude(alt).fog.validate().is_ok());
            last = d;
            alt += 997.0;
        }
        // Linear in between: halfway density is half.
        let mid = 0.5 * (HAZE_FULL_ALTITUDE + HAZE_NONE_ALTITUDE);
        let d = haze_for_altitude(mid).fog.density;
        assert!((d - 0.5 * HAZE_DENSITY).abs() < 1e-9, "{d}");
    }

    #[test]
    fn haze_is_nan_safe() {
        for a in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let h = haze_for_altitude(a);
            assert_eq!(h.fog.density, 0.0, "{a}");
            assert_eq!(h.clear_color, SPACE_COLOR);
            assert!(h.fog.validate().is_ok());
        }
    }

    #[test]
    fn clear_colour_is_sky_at_full_haze_and_space_at_none() {
        let full = haze_for_altitude(0.0);
        assert_eq!(full.clear_color[..3], SKY_COLOR);
        assert_eq!(full.fog.color, SKY_COLOR);
        let none = haze_for_altitude(HAZE_NONE_ALTITUDE);
        assert_eq!(none.clear_color, SPACE_COLOR);
        // The horizon fog colour equals the sky behind it at every altitude with haze.
        for alt in [0.0, 30_000.0, 100_000.0, 190_000.0] {
            let h = haze_for_altitude(alt);
            let fade = h.fog.density / HAZE_DENSITY;
            for k in 0..3 {
                let want = SKY_COLOR[k] * fade + SPACE_COLOR[k] * (1.0 - fade);
                assert!((h.clear_color[k] - want).abs() < 1e-6);
            }
        }
    }

    fn elevation_deg(target: DVec3) -> f64 {
        let travel = sun_direction_for_target(target);
        let to_sun = DVec3::new(
            -f64::from(travel.x),
            -f64::from(travel.y),
            -f64::from(travel.z),
        );
        assert!((to_sun.length() - 1.0).abs() < 1e-6);
        to_sun.dot(target.normalize()).asin().to_degrees()
    }

    #[test]
    fn sun_stands_35_degrees_above_the_target_horizon() {
        let script = DescentScript::orbit_to_surface(6_371_000.0);
        let (end, _) = script.pose_at(script.descent_seconds, &|_| 6_371_000.0);
        for t in [
            end,
            DVec3::new(1.0, 0.8, 0.6),
            DVec3::new(-0.3, 0.5, 0.1),
            DVec3::new(0.0, 0.0, -2.0),
            DVec3::new(1.0, 2.0, 3.0),
        ] {
            let e = elevation_deg(t);
            assert!((e - SUN_ELEVATION_DEG).abs() < 0.5, "{t:?}: {e}");
            assert_eq!(sun_direction_for_target(t), sun_direction_for_target(t));
        }
    }

    /// Angle in degrees between two light directions.
    fn angle_deg(a: Vec3, b: Vec3) -> f64 {
        let (a, b) = (a.as_dvec3(), b.as_dvec3());
        a.dot(b).clamp(-1.0, 1.0).acos().to_degrees()
    }

    /// Deterministic quasi-random unit vectors (no rand dependency).
    fn spiral(n: usize) -> impl Iterator<Item = DVec3> {
        (0..n).map(move |i| {
            let k = (i as f64 + 0.5) / n as f64;
            let z = 1.0 - 2.0 * k;
            let r = (1.0 - z * z).sqrt();
            let a = i as f64 * 2.399_963_229_728_653;
            DVec3::new(r * a.cos(), z, r * a.sin())
        })
    }

    #[test]
    fn follow_sun_is_continuous_everywhere_including_both_poles() {
        // Camera positions on and around both poles and over the whole sphere: for two directions
        // `dist` radians apart the sun moves by at most a small multiple of `dist` (the old
        // reference-axis switch jumped by up to 90 degrees for a step of a hundredth of a degree).
        let mut worst: f64 = 0.0;
        let mut check = |a: DVec3, b: DVec3| {
            let dist = a.normalize().dot(b.normalize()).clamp(-1.0, 1.0).acos();
            if dist < 1e-9 {
                return;
            }
            let da = angle_deg(
                sun_direction_for_target(a * 6.4e6),
                sun_direction_for_target(b * 6.4e6),
            );
            worst = worst.max(da.to_radians() / dist);
        };
        for s in [1.0, -1.0] {
            for k in 0..4000 {
                // Rings round the pole from 1e-4 to 30 degrees, every azimuth.
                let scale = if k % 7 == 0 { 1e-4 } else { 1.0 };
                let colat = 30.0_f64.to_radians() * (f64::from(k % 40) + 1.0) / 40.0 * scale;
                let az = f64::from(k) * 0.754_877_666;
                let p = DVec3::new(
                    colat.sin() * az.cos(),
                    s * colat.cos(),
                    colat.sin() * az.sin(),
                );
                let step = 3e-4 + 2e-3 * f64::from(k % 5);
                let q = DVec3::new(p.x + step * az.sin(), p.y, p.z - step * az.cos()).normalize();
                check(p, q);
                check(p, DVec3::new(0.0, s, 0.0));
                check(p, DVec3::new(p.x, p.y + s * 1e-3, p.z));
            }
        }
        let pts: Vec<DVec3> = spiral(6000).collect();
        for w in pts.windows(2) {
            if w[0].dot(w[1]) > 0.9999 {
                check(w[0], w[1]);
            }
        }
        // Neighbours across the old switch (|y| = 0.99) and the cap edge.
        for y in [0.989, 0.99, 0.991, 0.9397, 0.9398] {
            let r = (1.0_f64 - y * y).sqrt();
            for k in 0..720 {
                let a = f64::from(k).to_radians() * 0.5;
                let p = DVec3::new(r * a.cos(), y, r * a.sin());
                let q = DVec3::new(r * (a + 1e-3).cos(), y + 1e-3, r * (a + 1e-3).sin());
                check(p, q);
            }
        }
        assert!(
            worst < 12.0,
            "worst ratio of sun angle to camera angle: {worst}"
        );
    }

    #[test]
    fn follow_sun_keeps_its_elevation_outside_the_polar_caps_and_rises_inside() {
        let cap = SUN_POLE_CAP_DEG.to_radians().sin();
        for p in spiral(5000) {
            let e = elevation_deg(p);
            if DVec3::Y.cross(p).length() >= cap {
                assert!((e - SUN_ELEVATION_DEG).abs() < 1e-3, "{p:?}: {e}");
            } else {
                assert!(
                    (SUN_ELEVATION_DEG - 1e-3..=90.0 + 1e-3).contains(&e),
                    "{p:?}: {e}"
                );
            }
        }
        for pole in [DVec3::Y, DVec3::NEG_Y] {
            assert!(
                (elevation_deg(pole) - 90.0).abs() < 1e-3,
                "overhead at the pole"
            );
        }
    }

    #[test]
    fn sun_setting_parses_the_cycle_and_real_time_modes() {
        assert_eq!(SunSetting::parse("auto"), Some(SunSetting::Auto));
        assert_eq!(SunSetting::parse("utc"), Some(SunSetting::Utc));
        assert_eq!(
            SunSetting::parse("cycle"),
            Some(SunSetting::Cycle {
                day_minutes: DEFAULT_DAY_MINUTES
            })
        );
        assert_eq!(
            SunSetting::parse("cycle:6.5"),
            Some(SunSetting::Cycle { day_minutes: 6.5 })
        );
        for bad in [
            "cycle:",
            "cycle:0",
            "cycle:-3",
            "cycle:abc",
            "cycle:nan",
            "cycle:inf",
            "utc:1",
            "cycles",
        ] {
            assert_eq!(SunSetting::parse(bad), None, "{bad}");
        }
        assert_eq!(SunSetting::default(), SunSetting::Auto);
    }

    #[test]
    fn cycle_sun_is_a_deterministic_day_night_cycle() {
        assert_eq!(cycle_travel(24.0, 100.0), cycle_travel(24.0, 100.0));
        // Back to the start after one planet day; half a day later the sun is on the far side.
        assert!(angle_deg(cycle_travel(24.0, 0.0), cycle_travel(24.0, 24.0 * 60.0)) < 1e-3);
        assert!(angle_deg(cycle_travel(24.0, 0.0), cycle_travel(24.0, 12.0 * 60.0)) > 150.0);
        // The start is the default subsolar point and a quarter day moves it 90 degrees west.
        let Some(SunSetting::Fixed(f)) = SunSetting::parse(&format!(
            "subsolar:{DEFAULT_SUBSOLAR_LAT_DEG},{DEFAULT_SUBSOLAR_LON_DEG}"
        )) else {
            panic!("subsolar parses")
        };
        assert_eq!(cycle_travel(24.0, 0.0), f);
        let to_sun = -cycle_travel(24.0, 6.0 * 60.0).as_dvec3();
        let lon = (-to_sun.z).atan2(to_sun.x).to_degrees();
        assert!(
            (lon - (DEFAULT_SUBSOLAR_LON_DEG - 90.0)).abs() < 1e-3,
            "{lon}"
        );
        // Shorter days turn faster; a bad time falls back to the start.
        assert!(angle_deg(cycle_travel(1.0, 0.0), cycle_travel(1.0, 15.0)) > 80.0);
        assert_eq!(cycle_travel(24.0, f64::NAN), cycle_travel(24.0, 0.0));
    }

    #[test]
    fn default_sun_is_the_real_time_sky_for_a_dataset_planet_and_fixed_with_post() {
        let mut s = AppSettings::default();
        assert_eq!(
            resolve_sun(&s),
            SunRun::Follow,
            "procedural, no post: the old headlight"
        );
        s.post = true;
        let SunRun::Fixed(d) = resolve_sun(&s) else {
            panic!("fixed with post")
        };
        assert_eq!(
            d,
            subsolar_travel(DEFAULT_SUBSOLAR_LAT_DEG, DEFAULT_SUBSOLAR_LON_DEG)
        );
        s.sun = SunSetting::Follow;
        assert_eq!(
            resolve_sun(&s),
            SunRun::Follow,
            "explicit follow stays available"
        );
        s.sun = SunSetting::Utc;
        s.utc_start = Some(1_795_953_600.0);
        s.time_scale = 60.0;
        assert_eq!(
            resolve_sun(&s),
            SunRun::Utc {
                start_unix: 1_795_953_600.0,
                scale: 60.0
            }
        );
        s.utc_start = None;
        assert_eq!(
            resolve_sun(&s),
            SunRun::Utc {
                start_unix: DEFAULT_UTC_START,
                scale: 60.0
            }
        );
        s.sun = SunSetting::Cycle { day_minutes: 3.0 };
        assert_eq!(resolve_sun(&s), SunRun::Cycle { day_minutes: 3.0 });
    }

    #[test]
    fn replayed_header_sets_the_auto_sun() {
        let mut s = AppSettings::default();
        let path = |sun| {
            let mut p = flight_path::FlightPath::parse(
                "arc-flight-path v1\ngenerator=3\nrelief=1\ntopology=hex\nsun=follow\nsamples\n1,7000000,0,0,0,0,0,1\n",
            )
            .unwrap();
            p.header.sun = sun;
            Replay { path: p, step: 0.1 }
        };
        s.replay = Some(path(SunMode::Utc {
            start_unix: 5.0,
            scale: 2.0,
        }));
        assert_eq!(
            resolve_sun(&s),
            SunRun::Utc {
                start_unix: 5.0,
                scale: 2.0
            }
        );
        s.replay = Some(path(SunMode::Cycle { day_minutes: 9.0 }));
        assert_eq!(resolve_sun(&s), SunRun::Cycle { day_minutes: 9.0 });
        s.replay = Some(path(SunMode::Follow));
        s.post = true;
        assert_eq!(
            resolve_sun(&s),
            SunRun::Follow,
            "the header wins over the post default"
        );
        s.sun = SunSetting::Cycle { day_minutes: 2.0 };
        assert_eq!(
            resolve_sun(&s),
            SunRun::Cycle { day_minutes: 2.0 },
            "an explicit flag wins over the header"
        );
    }

    #[test]
    fn utc_sun_advances_with_sim_time_and_pauses_at_scale_zero() {
        let run = SunRun::Utc {
            start_unix: 1_795_953_600.0,
            scale: 3600.0,
        };
        let a = sun_travel_at(run, 0.0).unwrap();
        assert_eq!(a, sun_travel_at(run, 0.0).unwrap());
        // One sim second is one hour of sky: the subsolar longitude moves 15 degrees west.
        let b = sun_travel_at(run, 1.0).unwrap();
        let lon = |t: Vec3| {
            let d = -t.as_dvec3();
            (-d.z).atan2(d.x).to_degrees()
        };
        let dl = (lon(a) - lon(b)).rem_euclid(360.0);
        assert!((dl - 15.0).abs() < 0.1, "{dl}");
        let p = SunRun::Utc {
            start_unix: 1_795_953_600.0,
            scale: 0.0,
        };
        assert_eq!(sun_travel_at(p, 0.0), sun_travel_at(p, 1.0e6));
        assert_eq!(sun_travel_at(SunRun::Follow, 3.0), None);
    }

    #[test]
    fn degenerate_target_gives_the_default_direction() {
        for t in [DVec3::ZERO, DVec3::new(f64::NAN, 0.0, 0.0)] {
            assert_eq!(
                sun_direction_for_target(t),
                DirectionalLight::default().direction
            );
        }
    }

    #[test]
    fn relief_light_is_valid() {
        let l = relief_light(DVec3::new(1.0, 0.8, 0.6));
        assert!(l.validate().is_ok());
        assert_eq!(l.intensity, LIGHT_INTENSITY);
        assert_eq!(l.ambient, [LIGHT_AMBIENT; 3]);
    }
}

#[cfg(test)]
mod caster_reach_tests {
    use super::{CASTER_MAX_REACH_M, CASTER_MIN_REACH_M, caster_reach_m};

    #[test]
    fn reach_is_clamped_and_monotone() {
        assert_eq!(caster_reach_m(1.0, 1.0), CASTER_MIN_REACH_M);
        assert_eq!(caster_reach_m(1e6, 0.0), CASTER_MAX_REACH_M);
        let mut prev = 0.0;
        for r in [500.0, 2e3, 5e3, 9e3] {
            let v = caster_reach_m(r, 0.1);
            assert!(v >= prev);
            prev = v;
        }
        assert!(caster_reach_m(4e3, 0.1) >= caster_reach_m(4e3, 0.3));
        assert!(caster_reach_m(4e3, 0.03) >= caster_reach_m(4e3, 0.1));
    }
}

#[cfg(test)]
mod shadow_range_tests {
    #[test]
    fn ice_ground_exposure_fades_out_with_altitude() {
        assert_eq!(super::ice_ground_ev(0.0), 0.7);
        assert_eq!(super::ice_ground_ev(20_000.0), 0.7);
        assert_eq!(super::ice_ground_ev(100_000.0), 0.0);
        assert_eq!(super::ice_ground_ev(1.0e6), 0.0);
        assert!((super::ice_ground_ev(60_000.0) - 0.35).abs() < 1.0e-6);
    }

    use super::shadow_settings_for_altitude as f;

    #[test]
    fn off_above_the_limit_and_fading_below_it() {
        assert!(f(5_000.0, 5_000.0).is_none());
        assert!(f(9e9, 5_000.0).is_none());
        assert!(f(f64::NAN, 5_000.0).is_none());
        assert!(f(10.0, 0.0).is_none());
        assert_eq!(f(100.0, 5_000.0).unwrap().strength, 1.0);
        let mut prev = 1.0;
        for a in [3_000.0, 3_500.0, 4_000.0, 4_500.0, 4_999.0] {
            let s = f(a, 5_000.0).unwrap().strength;
            assert!(s <= prev && s >= 0.0);
            prev = s;
        }
        assert!(prev < 0.01);
    }

    #[test]
    fn reach_grows_with_altitude_and_is_capped() {
        let r = |a| f(a, 1e9).unwrap().max_distance;
        assert!(r(10.0) < r(500.0) && r(500.0) < r(5_000.0));
        assert_eq!(r(1e8), 6_000.0);
    }
}
