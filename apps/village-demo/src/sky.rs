//! The dusk: a low sun through a physical atmosphere, an environment for image-based lighting, a
//! volumetric haze, cascaded shadows and the water (ADR-0107). Time is explicit, so a frame is
//! reproducible.

use std::sync::Arc;

use engine_sdk::prelude::*;
use engine_sdk::{
    AtmosphereSettings, AtmosphereTables, ClusterSettings, ContactShadowSettings, Environment,
    FogSettings, GradeSettings, IblSettings, Light, LocalShadowSettings, PostSettings,
    ShadowSettings, SkyGradient, Tonemap, WaterSettings,
};

use crate::world::WATER_LEVEL;

/// Azimuth of the sun (0 is +x, a quarter turn is +z): in the south-west.
pub const SUN_AZIMUTH: f32 = 2.75;

/// Direction towards the sun for an elevation in degrees.
#[must_use]
pub fn sun_dir(elevation_deg: f32) -> Vec3 {
    let e = elevation_deg.to_radians();
    Vec3::new(
        e.cos() * SUN_AZIMUTH.cos(),
        e.sin(),
        e.cos() * SUN_AZIMUTH.sin(),
    )
}

/// A flickering factor around 1 for a flame: a few incommensurate sines (no random state).
#[must_use]
pub fn flicker(t: f32, phase: f32) -> f32 {
    let t = t + phase;
    1.0 + 0.11 * (t * 11.3).sin() + 0.07 * (t * 17.9 + 1.3).sin() + 0.05 * (t * 27.1 + 0.4).sin()
}

/// Set up the light, the sky, the environment and the effects.
pub fn setup(scene: &mut SceneState, elevation_deg: f32, snow: bool) -> Result<(), SdkError> {
    let mut a = AtmosphereSettings::ground_scene(elevation_deg.to_radians(), SUN_AZIMUTH, 2.0);
    a.aerial_distance_scale = 6.0;
    a.ground_albedo = if snow {
        [0.8, 0.82, 0.85]
    } else {
        [0.12, 0.13, 0.08]
    };
    let tables = AtmosphereTables::build(&a);
    let sun = tables.sun_light(&a, 2.0);
    scene.light = DirectionalLight {
        direction: -sun_dir(elevation_deg),
        color: sun.color,
        intensity: 1.0,
        ambient: sun.ambient,
        specular: 0.0,
    };
    scene.clear_color = [0.02, 0.03, 0.06, 1.0];
    // The environment seen from the ground: a dusk gradient, orange low in the south-west.
    let to_sun = sun_dir(elevation_deg);
    let sky = SkyGradient {
        zenith: Vec3::new(0.05, 0.09, 0.2),
        horizon: Vec3::new(0.55, 0.3, 0.2),
        ground: Vec3::new(0.05, 0.045, 0.04),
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
        max_distance: 120.0,
        ..ClusterSettings::default()
    };
    scene.local_shadows = LocalShadowSettings {
        enabled: true,
        max_lights: 2,
        ..LocalShadowSettings::default()
    };
    scene.post = Some(PostSettings {
        exposure_ev: 0.6,
        stars: 0.7,
        tonemap: Tonemap::Aces,
        bloom_strength: 0.12,
        saturation: 1.05,
        atmosphere: Some(a),
        fog: Some(FogSettings {
            density: 0.0035,
            albedo: [0.9, 0.8, 0.75],
            anisotropy: 0.55,
            max_distance_m: 160.0,
            ..FogSettings::uniform(0.0035)
        }),
        grade: GradeSettings {
            vignette: 0.25,
            vignette_radius: 0.55,
            ..GradeSettings::default()
        },
        ..PostSettings::default()
    });
    Ok(())
}

/// Refresh what depends on the camera and the time: the atmosphere's planet centre, the fog's
/// camera height, the water plane and its waves.
pub fn refresh(scene: &mut SceneState, cam: DVec3, time_s: f32, elevation_deg: f32) {
    let to_sun = sun_dir(elevation_deg);
    let Some(post) = scene.post.as_mut() else {
        return;
    };
    if let Some(a) = post.atmosphere.as_mut() {
        a.planet_center = [
            -(cam.x as f32),
            -(a.planet_radius_m + cam.y as f32),
            -(cam.z as f32),
        ];
    }
    if let Some(f) = post.fog.as_mut() {
        f.camera_height_m = cam.y as f32;
        f.up = [0.0, 1.0, 0.0];
    }
    post.water = Some(WaterSettings {
        camera_above_m: cam.y as f32 - WATER_LEVEL,
        camera_xz: [cam.x as f32, cam.z as f32],
        time_s,
        body: [0.02, 0.05, 0.06],
        absorption: [0.5, 0.2, 0.15],
        wave_amplitude_m: 0.03,
        foam_width_m: 0.12,
        foam: 0.45,
        sky_horizon: [0.45, 0.28, 0.2],
        sky_zenith: [0.05, 0.09, 0.2],
        sun_dir: to_sun.to_array(),
        sun_color: [2.5, 1.2, 0.5],
        sun_sharpness: 300.0,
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
