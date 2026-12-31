//! The dusk: a low sun through a physical atmosphere, an environment for image-based lighting, a
//! volumetric haze, cascaded shadows and the water (ADR-0107). Time is explicit, so a frame is
//! reproducible.

use std::sync::Arc;

use engine_sdk::prelude::*;
use engine_sdk::{
    AtmosphereSettings, AtmosphereTables, CloudQuality, CloudSettings, ClusterSettings, ColorLut,
    ContactShadowSettings, Environment, FogSettings, GradeSettings, IblSettings, Light,
    LocalShadowSettings, PostSettings, ShadowSettings, SkyGradient, Tonemap, WaterSettings,
};

use crate::world::WATER_LEVEL;

/// Azimuth of the sun (0 is +x, a quarter turn is +z): in the south-west.
pub const SUN_AZIMUTH: f32 = 2.75;
/// The default azimuth in degrees.
pub const SUN_AZIMUTH_DEG: f32 = 157.5;

/// Direction towards the sun for an elevation in degrees.
#[must_use]
pub fn sun_dir(elevation_deg: f32, azimuth_deg: f32) -> Vec3 {
    let e = elevation_deg.to_radians();
    let a = azimuth_deg.to_radians();
    Vec3::new(e.cos() * a.cos(), e.sin(), e.cos() * a.sin())
}

/// A flickering factor around 1 for a flame: a few incommensurate sines (no random state).
#[must_use]
pub fn flicker(t: f32, phase: f32) -> f32 {
    let t = t + phase;
    1.0 + 0.11 * (t * 11.3).sin() + 0.07 * (t * 17.9 + 1.3).sin() + 0.05 * (t * 27.1 + 0.4).sin()
}

/// The look of the sky for a sun elevation: stops from blue hour to noon, linearly mixed.
struct Palette {
    zenith: Vec3,
    horizon: Vec3,
    exposure_ev: f32,
    fog: f32,
    stars: f32,
    water_sun: f32,
}

fn palette(e: f32) -> Palette {
    // (elevation, zenith, horizon, exposure, fog density, stars)
    #[allow(clippy::type_complexity)]
    const STOPS: [(f32, [f32; 3], [f32; 3], f32, f32, f32); 5] = [
        (
            -3.0,
            [0.035, 0.05, 0.18],
            [0.2, 0.2, 0.36],
            1.1,
            0.0035,
            0.9,
        ),
        (4.0, [0.05, 0.09, 0.2], [0.55, 0.3, 0.2], 0.6, 0.0035, 0.7),
        (9.0, [0.1, 0.2, 0.5], [0.95, 0.6, 0.3], 0.0, 0.0028, 0.0),
        (
            20.0,
            [0.14, 0.3, 0.75],
            [0.75, 0.75, 0.85],
            -0.4,
            0.0022,
            0.0,
        ),
        (
            40.0,
            [0.16, 0.36, 0.85],
            [0.62, 0.74, 0.92],
            -0.6,
            0.0018,
            0.0,
        ),
    ];
    let e = e.clamp(STOPS[0].0, STOPS[4].0);
    let k = STOPS.windows(2).position(|w| e <= w[1].0).unwrap_or(3);
    let (a, b) = (STOPS[k], STOPS[k + 1]);
    let t = ((e - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
    let m = |x: f32, y: f32| x + (y - x) * t;
    let v3 = |x: [f32; 3], y: [f32; 3]| Vec3::new(m(x[0], y[0]), m(x[1], y[1]), m(x[2], y[2]));
    Palette {
        zenith: v3(a.1, b.1),
        horizon: v3(a.2, b.2),
        exposure_ev: m(a.3, b.3),
        fog: m(a.4, b.4),
        stars: m(a.5, b.5),
        water_sun: 1.0,
    }
}

/// What the camera's sky gets over the physical one: factors on the Rayleigh coefficients and on
/// the sky's brightness (the light on the surfaces stays physical). The twilight sky of the
/// physical model is a dull mauve-grey; a blue hour photograph has a saturated deep blue, so below
/// the horizon the red and green scattering are cut and the blue raised (ADR-0116). By day the sky
/// is brightened up to twice, and (v1.31) its red scattering is cut and its blue raised, so it
/// reads as the saturated cyan-blue of a clear day and not as the pale blue of a haze.
#[must_use]
pub fn sky_style(elevation_deg: f32) -> ([f32; 3], f32) {
    const BLUE_HOUR: [f32; 3] = [0.28, 0.13, 3.3];
    const DAY: [f32; 3] = [0.85, 1.05, 1.25];
    let t = ((2.0 - elevation_deg) / 3.0).clamp(0.0, 1.0);
    let day = ((elevation_deg - 6.0) / 14.0).clamp(0.0, 1.0);
    let mut ray = BLUE_HOUR.map(|k| k.powf(t));
    for (r, k) in ray.iter_mut().zip(DAY) {
        *r *= k.powf(day);
    }
    (ray, 40.0f32.powf(t) * (1.0 + day))
}

/// Saturation and contrast of the grade for a sun elevation (v1.31): neutral at and below the blue
/// hour (as before), a vivid daylight grade at noon (saturation 1.1 since ADR-0166, contrast 1.12 about mid grey),
/// so the sun's side is bright and the shade deep and warm, as in a photograph of a clear day.
#[must_use]
pub fn day_grade(elevation_deg: f32) -> (f32, f32) {
    let day = ((elevation_deg - 6.0) / 14.0).clamp(0.0, 1.0);
    (1.0 + 0.1 * day, 1.0 + 0.12 * day)
}

/// The ambient light at night (ADR-0166): the physical table leans green, which tinted the hills; from
/// the blue hour down it moves 80 per cent of the way to a cool blue-violet grey of the same luminance.
#[must_use]
pub fn cool_night(ambient: [f32; 3], elevation_deg: f32) -> [f32; 3] {
    let w = 0.8 * ((-1.2 - elevation_deg) / 3.8).clamp(0.0, 1.0);
    let luma = 0.2126 * ambient[0] + 0.7152 * ambient[1] + 0.0722 * ambient[2];
    let cool = [0.75, 0.9, 1.4].map(|k| k * luma);
    std::array::from_fn(|i| ambient[i] + (cool[i] - ambient[i]) * w)
}

/// The sun's key on the surfaces: half a stop down (0.71) at and below the golden hour, back to 1
/// by the time the sky is blue (elevation 20 degrees). The low sun's warm light clipped the sunlit
/// plaster to white at dusk (ADR-0166); the shade, the sky and the lamps are untouched.
#[must_use]
pub fn sun_key(elevation_deg: f32) -> f32 {
    let day = ((elevation_deg - 6.0) / 14.0).clamp(0.0, 1.0);
    2.0f32.powf(-0.5 * (1.0 - day))
}

/// The village's colour grade as a look-up table over the tone-mapped picture (ADR-0166): the
/// saturation 0.9, a filmic shoulder that rolls the top of the range off to 0.96 (a clipped wall
/// or window reads as a bright tone and not as flat white), a black point of 0.02 and a faint
/// teal-violet tint in the shadows only. Built in the app, so no other application's grade changes.
#[must_use]
pub fn village_lut() -> ColorLut {
    const SAT: f32 = 0.9;
    const KNEE: f32 = 0.72;
    const TOP: f32 = 0.96;
    const BLACK: f32 = 0.02;
    let mut lut = ColorLut::identity(33);
    for e in &mut lut.data {
        let luma = 0.2126 * e[0] + 0.7152 * e[1] + 0.0722 * e[2];
        // The split tone weighs by the input's darkness: nothing above the mid grey is tinted.
        let shadow = ((0.5 - luma) / 0.5).clamp(0.0, 1.0);
        let shadow = shadow * shadow;
        let tint = [0.006, 0.01, 0.026];
        for (k, v) in e.iter_mut().enumerate() {
            let c = luma + (*v - luma) * SAT;
            // Slope 1 at the knee (a / tanh a = (1 - knee) / (top - knee) at a = 0.72), top at 1.
            let c = if c > KNEE {
                let t = ((c - KNEE) / (1.0 - KNEE)).min(1.0);
                KNEE + (TOP - KNEE) * (0.72 * t).tanh() / 0.72f32.tanh()
            } else {
                c
            };
            *v = (BLACK + c * (1.0 - BLACK) + tint[k] * shadow).clamp(0.0, 1.0);
        }
    }
    lut
}

/// Factor on the in-scatter over the land that undoes the daylight brightening of the sky (the sky
/// is up to twice as bright; the haze in front of the hills must not be, v1.28, ADR-0141). At and
/// below the blue hour the art-directed scattering applies to the land too, so the factor is 1.
#[must_use]
pub fn haze_gain(elevation_deg: f32) -> f32 {
    1.0 / (1.0 + ((elevation_deg - 6.0) / 14.0).clamp(0.0, 1.0))
}

/// Single-scattering albedo of the street haze: the horizon sky's hue (so distance fades to the
/// colour of the sky behind it) held 60 per cent of the way from the old warm off-white.
#[must_use]
pub fn haze_albedo(horizon: Vec3) -> [f32; 3] {
    let h = horizon / horizon.max_element().max(1e-3);
    h.lerp(Vec3::new(0.9, 0.8, 0.75), 0.4).to_array()
}

/// How dark it is: 0 by day, 1 at night (scales the lit windows and the lanterns).
#[must_use]
pub fn night(elevation_deg: f32) -> f32 {
    ((14.0 - elevation_deg) / 12.0).clamp(0.0, 1.0)
}

/// Where the clouds stand at scene time 0, as seconds of drift (v1.30, ADR-0143). With the cover map
/// as it is, the sun ray at the default azimuth (157.5) and elevation (38) crossed no cloud at all at
/// phase 0 (the cloud-shadow mask was 1 over the whole valley). The village starts its sky 450000 s
/// (0.9 rad of the drift) on, where a bank of cumulus lies across that ray over the foreground and ends
/// short of the far hill: the town is shaded, the hill and the castle are lit, and the sky has a cloudy
/// and a blue half.
pub const CLOUD_PHASE_S: f32 = 450_000.0;

/// Radiance of the ground the environment sees below the horizon (v1.38): the cobbles' warm
/// albedo lit by the sun, so a shaded wall (whose normal is level) takes the warm bounce of the
/// sunlit street in its ambient term; at the blue hour a dim warm glow of the lamps stands in. With
/// the baked bounce volume (v1.39) the streets' own sunlit cobbles and walls come from the volume,
/// so the environment keeps 0.35 of the lit term for the open country.
fn ground_bounce(elevation_deg: f32, sun: [f32; 3], volume: bool) -> Vec3 {
    let albedo = Vec3::new(0.34, 0.26, 0.18);
    let lit = elevation_deg.to_radians().sin().max(0.0);
    let day = 1.0 - night(elevation_deg);
    Vec3::new(0.05, 0.045, 0.04) * (1.0 + 4.0 * day)
        + albedo * Vec3::from(sun) * (lit * if volume { 0.35 } else { 0.9 })
        + Vec3::new(0.07, 0.045, 0.02) * night(elevation_deg)
}

/// Set up the light, the sky, the environment and the effects.
pub fn setup(
    scene: &mut SceneState,
    elevation_deg: f32,
    azimuth_deg: f32,
    snow: bool,
    bounce_volume: bool,
) -> Result<(), SdkError> {
    let pal = palette(elevation_deg);
    let mut a =
        AtmosphereSettings::ground_scene(elevation_deg.to_radians(), azimuth_deg.to_radians(), 2.0);
    a.aerial_distance_scale = 6.0;
    a.ground_albedo = if snow {
        [0.8, 0.82, 0.85]
    } else {
        [0.12, 0.13, 0.08]
    };
    if elevation_deg > 6.0 {
        // Daylight: a drifting layer of cumulus.
        a.clouds = Some(CloudSettings {
            // The camera is at the map's pole by default, where the map holds no weather: tilt
            // it to a latitude of about 10 degrees where there is weather (ADR-0122).
            map_tilt_rad: 1.4,
            coverage: 1.8,
            // Towering cumulus with crisp edges (v1.23, ADR-0132): a layer 3.3 km deep (v1.26: towers to 4.6 km, shear on the drift), marched at
            // 24 steps so a 150 m billow is resolved, thick enough to shade white to grey.
            cumulus: true,
            upper_deck: 0.9,
            base_m: 1_300.0,
            top_m: 4_600.0,
            extinction_per_km: 12.0,
            quality: CloudQuality::High,
            ..CloudSettings::earth_like()
        });
    }
    let tables = AtmosphereTables::build(&a);
    let sun = tables.sun_light(&a, 2.0);
    // The light on the surfaces is physical; the sky the camera sees is art-directed.
    let (ray, boost) = sky_style(elevation_deg);
    for (r, k) in a.rayleigh_scattering.iter_mut().zip(ray) {
        *r *= k;
    }
    a.sun_irradiance *= boost;
    // The boost is for the sky and the clouds; the haze over the land stays physical (v1.28).
    a.aerial_inscatter_gain = haze_gain(elevation_deg);
    scene.light = DirectionalLight {
        direction: -sun_dir(elevation_deg, azimuth_deg),
        color: sun.color,
        intensity: sun_key(elevation_deg),
        ambient: cool_night(sun.ambient, elevation_deg),
        specular: 0.0,
    };
    scene.clear_color = [0.02, 0.03, 0.06, 1.0];
    // The environment seen from the ground: the sky's gradient with the sun in it.
    let to_sun = sun_dir(elevation_deg, azimuth_deg);
    let sky = SkyGradient {
        zenith: pal.zenith,
        horizon: pal.horizon,
        ground: ground_bounce(elevation_deg, sun.color, bounce_volume),
        sun_dir: to_sun,
        sun: Vec3::new(sun.color[0], sun.color[1], sun.color[2]) * 2.0,
        sun_sharpness: 6.0,
    };
    scene.environment = Some(Arc::new(
        Environment::from_radiance(&|d| sky.radiance(d))
            .map_err(|e| SdkError::App(e.to_string()))?,
    ));
    scene.ibl = IblSettings {
        enabled: true,
        intensity: 1.0,
    };
    scene.shadows = ShadowSettings {
        enabled: true,
        cascades: 4,
        resolution: 2048,
        max_distance: 180.0,
        caster_distance: 120.0,
        ..ShadowSettings::default()
    };
    scene.contact_shadows = ContactShadowSettings::default();
    scene.clusters = ClusterSettings {
        enabled: true,
        max_distance: 400.0,
        ..ClusterSettings::default()
    };
    scene.local_shadows = LocalShadowSettings {
        enabled: true,
        max_lights: 2,
        ..LocalShadowSettings::default()
    };
    scene.post = Some(PostSettings {
        exposure_ev: pal.exposure_ev,
        stars: pal.stars,
        tonemap: Tonemap::Aces,
        bloom_strength: 0.18,
        saturation: day_grade(elevation_deg).0,
        contrast: day_grade(elevation_deg).1,
        atmosphere: Some(a),
        fog: Some(FogSettings {
            density: pal.fog * (1.0 + night(elevation_deg)),
            albedo: haze_albedo(pal.horizon),
            // The medium's ambient scatter is the dim dusk ambient; boosted in the dark so far
            // masses sit in a horizon-coloured haze and not as black cut-outs (aerial perspective).
            ambient: 1.0 + 5.0 * night(elevation_deg),
            anisotropy: 0.55,
            max_distance_m: 160.0,
            ..FogSettings::uniform(pal.fog)
        }),
        grade: GradeSettings {
            vignette: 0.25,
            vignette_radius: 0.55,
            lut: Some(village_lut()),
            ..GradeSettings::default()
        },
        ..PostSettings::default()
    });
    Ok(())
}

/// Refresh what depends on the camera and the time: the atmosphere's planet centre, the fog's
/// camera height, the water plane and its waves.
pub fn refresh(
    scene: &mut SceneState,
    cam: DVec3,
    time_s: f32,
    elevation_deg: f32,
    azimuth_deg: f32,
) {
    let to_sun = sun_dir(elevation_deg, azimuth_deg);
    let pal = palette(elevation_deg);
    let Some(post) = scene.post.as_mut() else {
        return;
    };
    if let Some(a) = post.atmosphere.as_mut() {
        a.planet_center = [
            -(cam.x as f32),
            -(a.planet_radius_m + cam.y as f32),
            -(cam.z as f32),
        ];
        if let Some(c) = a.clouds.as_mut() {
            c.time_s = time_s + CLOUD_PHASE_S;
        }
    }
    if let Some(f) = post.fog.as_mut() {
        f.camera_height_m = cam.y as f32;
        f.up = [0.0, 1.0, 0.0];
    }
    post.water = Some(WaterSettings {
        camera_above_m: cam.y as f32 - WATER_LEVEL,
        camera_xz: [cam.x as f32, cam.z as f32],
        time_s,
        // Deeper tint (red absorbed first, shallows stay clear and warm), ripples that catch
        // the light, and a visible rim of foam where the water meets the bank.
        body: [0.03, 0.07, 0.08],
        absorption: [0.75, 0.28, 0.16],
        wave_amplitude_m: 0.022,
        wave_length_m: 1.8,
        foam_width_m: 0.2,
        foam: 0.28,
        sky_horizon: pal.horizon.to_array(),
        sky_zenith: pal.zenith.to_array(),
        sun_dir: to_sun.to_array(),
        sun_color: [
            2.5 * pal.water_sun,
            1.2 * pal.water_sun,
            0.5 * pal.water_sun,
        ],
        sun_sharpness: 300.0,
        band_limit: 1.0,
        ..WaterSettings::default()
    });
}

/// A warm point light.
pub fn point(
    scene: &SceneState,
    at: Vec3,
    color: [f32; 3],
    intensity: f32,
    range: f32,
) -> Option<Light> {
    Some(Light::Point {
        position: WorldPos::new(
            scene.frames.root(),
            DVec3::new(f64::from(at.x), f64::from(at.y), f64::from(at.z)),
        )
        .ok()?,
        color,
        intensity,
        range,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sky_style_is_plain_at_noon_blue_at_the_blue_hour_and_continuous() {
        let (r, k) = sky_style(40.0);
        // By day the red scattering is cut and the blue raised, the brightness doubled.
        assert!(
            r[0] < 0.9 && r[2] > 1.2 && (r[1] - 1.05).abs() < 1e-6,
            "{r:?}"
        );
        assert!((k - 2.0).abs() < 1e-6);
        // Between the blue hour and the day grade the sky is untouched.
        assert_eq!(sky_style(4.0).0, [1.0; 3]);
        let (r, k) = sky_style(-1.2);
        assert!(r[2] > 3.2 && r[0] < 0.4 && k > 39.0, "{r:?} {k}");
        let mut last = sky_style(-5.0);
        for i in -250..2000 {
            let now = sky_style(i as f32 * 0.02);
            assert!(
                (now.1 / last.1 - 1.0).abs() < 0.04,
                "brightness jumps at {i}"
            );
            assert!(
                (now.0[2] / last.0[2] - 1.0).abs() < 0.04,
                "blue jumps at {i}"
            );
            last = now;
        }
    }

    #[test]
    fn the_day_grade_is_vivid_at_noon_and_neutral_in_the_evening() {
        assert_eq!(day_grade(40.0), (1.1, 1.12));
        assert_eq!(day_grade(6.0), (1.0, 1.0));
        assert_eq!(day_grade(-1.2), (1.0, 1.0));
    }

    #[test]
    fn the_village_lut_is_valid_keeps_a_black_point_rolls_off_the_top_and_leaves_the_mid_greys_neutral()
     {
        let lut = village_lut();
        lut.validate().unwrap();
        let black = lut.sample([0.0; 3]);
        assert!(black.iter().all(|v| (0.02..0.05).contains(v)), "{black:?}");
        let white = lut.sample([1.0; 3]);
        assert!(white.iter().all(|v| (0.94..=0.97).contains(v)), "{white:?}");
        let mid = lut.sample([0.6; 3]);
        assert!(mid.iter().all(|v| (v - 0.6).abs() < 0.03), "{mid:?}");
        let sat = |c: [f32; 3]| c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2]);
        assert!(sat(lut.sample([0.8, 0.4, 0.2])) < sat([0.8, 0.4, 0.2]));
    }

    #[test]
    fn the_haze_gain_undoes_the_daylight_sky_boost_and_is_plain_below() {
        assert!((haze_gain(40.0) * sky_style(40.0).1 - 1.0).abs() < 1e-6);
        assert_eq!(haze_gain(0.0), 1.0);
        assert_eq!(haze_gain(-1.2), 1.0);
        assert!(haze_gain(10.0) < 1.0 && haze_gain(10.0) > 0.5);
    }

    #[test]
    fn a_flame_flickers_around_one_without_going_dark() {
        let v: Vec<f32> = (0..600).map(|i| flicker(i as f32 / 60.0, 0.0)).collect();
        assert!(v.iter().all(|x| (0.7..1.3).contains(x)));
        assert!(v.windows(2).any(|w| (w[0] - w[1]).abs() > 0.01), "it moves");
        assert_ne!(
            flicker(1.0, 0.0),
            flicker(1.0, 1.7),
            "lights are out of step"
        );
    }
}
