//! Water surface in the demonstration meadow (Phase 87, WTR-03, ADR-0103): the pond basin is
//! filled to `WATER_LEVEL` by `PostSettings::water`; the picture differs from the same scene
//! without water in the pond and nowhere else, shows foam along the shore and moves with the
//! time setting. Skips without an adapter unless `ARC_REQUIRE_ADAPTER=1`; `ARC_SCENE_PNG_DIR`
//! writes the pictures.
#![allow(clippy::result_large_err)]

mod support;

use engine_sdk::prelude::*;
use engine_sdk::{PostSettings, WaterSettings};
use support::meadow::{self, WATER_LEVEL};
use support::shot::{Shot, render};

struct Pond {
    water: bool,
    time_s: f32,
    camera: DVec3,
}

impl App for Pond {
    fn setup(&mut self, res: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        meadow::populate(res, scene, false)?;
        meadow::sky(scene);
        scene.camera = Camera::new(WorldPos::new(scene.frames.root(), self.camera)?);
        scene.camera.orientation = Quat::from_rotation_y(-0.585) * Quat::from_rotation_x(-0.6);
        Ok(())
    }

    fn update(&mut self, _dt: f64, s: &mut SceneState) -> AppControl {
        let water = self.water.then(|| WaterSettings {
            camera_above_m: self.camera.y as f32 - WATER_LEVEL,
            camera_xz: [self.camera.x as f32, self.camera.z as f32],
            time_s: self.time_s,
            body: [0.03, 0.12, 0.13],
            absorption: [0.55, 0.16, 0.1],
            wave_amplitude_m: 0.02,
            foam_width_m: 0.15,
            sky_horizon: [0.7, 0.8, 0.88],
            sky_zenith: [0.3, 0.5, 0.85],
            sun_dir: [0.55, 0.55, 0.35],
            ..WaterSettings::default()
        });
        s.post = Some(PostSettings {
            water,
            bloom_strength: 0.0,
            ..PostSettings::default()
        });
        AppControl::Continue
    }
}

fn shot(name: &str, water: bool, time_s: f32) -> Option<Shot> {
    let camera = DVec3::new(14.0, 4.5, 4.0);
    render("gpu_water", name, (960, 540), (320, 180), 3, |_| Pond {
        water,
        time_s,
        camera,
    })
    .map(|(_, s)| s)
}

/// Mean (blue - red) over the pixels where `a` and `b` differ, and how many there are.
fn blueness_where_different(a: &Shot, b: &Shot) -> (f64, f64, usize) {
    let (mut sa, mut sb, mut n) = (0.0, 0.0, 0usize);
    for y in 0..a.size.1 {
        for x in 0..a.size.0 {
            let (p, q) = (a.pixel(x, y), b.pixel(x, y));
            if p != q {
                sa += f64::from(p[2]) - f64::from(p[0]);
                sb += f64::from(q[2]) - f64::from(q[0]);
                n += 1;
            }
        }
    }
    (sa / n.max(1) as f64, sb / n.max(1) as f64, n)
}

#[test]
fn the_pond_fills_with_water_that_moves_and_has_a_shore() {
    let Some(with) = shot("water_pond", true, 0.0) else {
        return;
    };
    let without = shot("water_pond_dry", false, 0.0).expect("adapter");
    let later = shot("water_pond_later", true, 1.1).expect("adapter");
    let (blue_with, blue_without, changed) = blueness_where_different(&with, &without);
    let total = (with.size.0 * with.size.1) as usize;
    println!(
        "water pixels {changed} of {total}; blue minus red {blue_with:.1} (dry {blue_without:.1})"
    );
    // The water covers the pond, not the whole frame, and is bluer than the basin it hides.
    assert!(changed * 100 > total * 3, "the water shows: {changed}");
    assert!(
        changed * 100 < total * 60,
        "the water stays in the pond: {changed}"
    );
    assert!(blue_with > blue_without + 20.0, "bluer than the dry basin");
    // The waves move: two times differ in the pond, not in the sky above it.
    let moved = with.diff_share(&later, 2);
    println!("share of channels changed by 1.1 s of waves: {moved:.4}");
    assert!(moved > 0.002, "waves move: {moved}");
    // Foam: some pond pixel is near white.
    let (w, h) = with.size;
    let foam = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let p = with.pixel(x, y);
            p[0] > 215 && p[1] > 215 && p[2] > 215 && without.pixel(x, y) != p
        })
        .count();
    println!("foam pixels: {foam}");
    assert!(foam > 10, "the shore has foam");
}
