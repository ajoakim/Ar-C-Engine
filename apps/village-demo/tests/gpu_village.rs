//! The village renders on a real adapter (Phase 90, ADR-0105): a dusk picture of the square with
//! lit windows against a darker sky and ground, a picture that changes with the shot and with the
//! weather, and a second render with the same options that is bit-identical. Skips without an
//! adapter unless `ARC_REQUIRE_ADAPTER=1`; `ARC_SCENE_PNG_DIR` writes the pictures.
#![allow(clippy::result_large_err)]

use village_demo::headless::{Frame, backend, render, write_png};
use village_demo::look::Weather;
use village_demo::scene::Options;

const SIZE: (u32, u32) = (480, 270);

fn shot(name: &str, weather: Weather) -> Option<Frame> {
    if backend((16, 16)).is_err() {
        assert!(
            std::env::var("ARC_REQUIRE_ADAPTER").as_deref() != Ok("1"),
            "{name}: no adapter"
        );
        println!("SKIP {name}: no adapter");
        return None;
    }
    let opts = Options {
        shot: name.to_owned(),
        weather,
        size: SIZE,
        ..Options::default()
    };
    let (_, frame) = render(opts, 3, 1.0 / 60.0).expect("render");
    if let Ok(dir) = std::env::var("ARC_SCENE_PNG_DIR") {
        write_png(
            &std::path::Path::new(&dir).join(format!("village_{name}_{}.png", weather.name())),
            &frame,
        )
        .expect("png");
    }
    Some(frame)
}

fn luma(p: &[u8]) -> f32 {
    0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])
}

fn mean_luma(f: &Frame) -> f32 {
    f.rgba.chunks(4).map(luma).sum::<f32>() / (f.rgba.len() / 4) as f32
}

/// Share of pixels that are bright and warm (lit windows and lanterns).
fn warm_bright(f: &Frame) -> f32 {
    let n = f
        .rgba
        .chunks(4)
        .filter(|p| p[0] > 235 && p[1] > 170 && p[2] < 235 && p[0] > p[2])
        .count();
    n as f32 / (f.rgba.len() / 4) as f32
}

fn diff_share(a: &Frame, b: &Frame) -> f64 {
    let bad = a
        .rgba
        .iter()
        .zip(&b.rgba)
        .filter(|(x, y)| x.abs_diff(**y) > 2)
        .count();
    bad as f64 / a.rgba.len() as f64
}

/// Two renders with the same options are the same bits, on any adapter. (A half-precision
/// transparency accumulator used to leave a few smoke pixels one level apart between runs on
/// hardware GPUs; the accumulator is 32-bit where the device can blend it, ADR-0113.)
fn assert_repeats(a: &Frame, b: &Frame, what: &str) {
    assert_eq!(a.rgba, b.rgba, "{what} repeats");
}

#[test]
fn the_village_is_a_dusk_picture_that_changes_with_shot_and_weather_and_repeats() {
    let Some(dry) = shot("square", Weather::Dry) else {
        return;
    };
    let m = mean_luma(&dry);
    let warm = warm_bright(&dry);
    println!("mean luma {m:.1}, warm bright share {warm:.4}");
    assert!(
        m > 25.0 && m < 190.0,
        "a dusk picture is neither black nor white: {m}"
    );
    assert!(warm > 0.0005, "lit windows show: {warm}");
    // A different shot is a different picture.
    let tavern = shot("tavern", Weather::Dry).expect("adapter");
    assert!(diff_share(&dry, &tavern) > 0.3);
    // Rain darkens the village.
    let wet = shot("square", Weather::Wet).expect("adapter");
    assert!(mean_luma(&wet) < m, "wet {} vs dry {m}", mean_luma(&wet));
    // The same options give the same bits.
    let again = shot("square", Weather::Dry).expect("adapter");
    assert_repeats(&dry, &again, "square");
}

#[test]
fn the_tavern_is_lit_by_its_own_fire_and_lamps() {
    let Some(f) = shot("interior", Weather::Dry) else {
        return;
    };
    let n = (f.rgba.len() / 4) as f32;
    let mean = |c: usize| f.rgba.chunks(4).map(|p| f32::from(p[c])).sum::<f32>() / n;
    let (r, b) = (mean(0), mean(2));
    println!(
        "interior mean red {r:.1} blue {b:.1}, luma {:.1}",
        mean_luma(&f)
    );
    assert!(r > 1.6 * b, "firelight is warm: red {r} blue {b}");
    assert!(mean_luma(&f) > 30.0, "the room is lit");
    assert!(
        warm_bright(&f) > 0.002,
        "flames and lamps are bright: {}",
        warm_bright(&f)
    );
    // The sky's ambient is shut out: indoors is darker than the square outside.
    let out = shot("square", Weather::Dry).expect("adapter");
    assert!(
        mean_luma(&f) < mean_luma(&out),
        "indoors is darker than the square"
    );
}

#[test]
fn snow_brightens_the_village_and_the_burnt_barn_is_dark() {
    let Some(dry) = shot("square", Weather::Dry) else {
        return;
    };
    let snow = shot("square", Weather::Snow).expect("adapter");
    println!(
        "mean luma dry {:.1} snow {:.1}",
        mean_luma(&dry),
        mean_luma(&snow)
    );
    assert!(mean_luma(&snow) > 1.05 * mean_luma(&dry), "snow is lighter");
    // The barn wall (below the roof, left of the middle) is charred: far darker than plaster.
    let barn = shot("barn", Weather::Dry).expect("adapter");
    let (w, h) = (SIZE.0 as usize, SIZE.1 as usize);
    let at = |f: &Frame, x: usize, y: usize| luma(&f.rgba[(y * w + x) * 4..][..4]);
    let wall = at(&barn, w * 45 / 100, h * 52 / 100);
    println!("barn wall luma {wall:.1}");
    assert!(wall < 80.0, "a burnt wall is dark: {wall}");
}

#[test]
fn the_game_room_changes_as_the_script_plays() {
    if backend((16, 16)).is_err() {
        assert!(
            std::env::var("ARC_REQUIRE_ADAPTER").as_deref() != Ok("1"),
            "no adapter"
        );
        println!("SKIP: no adapter");
        return;
    }
    let at = |start_s: f32| {
        let opts = Options {
            shot: "game".to_owned(),
            size: SIZE,
            start_s,
            ..Options::default()
        };
        render(opts, 1, 1.0 / 60.0).expect("render").1
    };
    let (before, after) = (at(24.0), at(28.4));
    let share = diff_share(&before, &after);
    println!("game picture differs in {share:.4} of the channels");
    assert!(share > 0.002, "pins and shards moved: {share}");
}

#[test]
fn the_wheel_the_sign_and_the_smoke_move_with_scene_time() {
    if backend((16, 16)).is_err() {
        assert!(
            std::env::var("ARC_REQUIRE_ADAPTER").as_deref() != Ok("1"),
            "no adapter"
        );
        println!("SKIP: no adapter");
        return;
    }
    let at = |shot: &str, start_s: f32| {
        let opts = Options {
            shot: shot.to_owned(),
            size: SIZE,
            start_s,
            ..Options::default()
        };
        render(opts, 1, 1.0 / 60.0).expect("render").1
    };
    // The church shot (v1.20) is a distant view with one small plume; the square has several.
    for shot in ["mill", "square", "tavern"] {
        let (a, b) = (at(shot, 0.0), at(shot, 2.0));
        let share = diff_share(&a, &b);
        println!("{shot}: {share:.4} of the channels differ after two seconds");
        assert!(share > 0.001, "{shot} is still: {share}");
        // The same time is the same picture, bit for bit.
        assert_repeats(&b, &at(shot, 2.0), shot);
    }
}

#[test]
fn the_tour_moves_the_camera_through_the_tavern_door() {
    if backend((16, 16)).is_err() {
        assert!(
            std::env::var("ARC_REQUIRE_ADAPTER").as_deref() != Ok("1"),
            "no adapter"
        );
        println!("SKIP: no adapter");
        return;
    }
    let at = |start_s: f32| {
        let opts = Options {
            size: SIZE,
            start_s,
            tour: Some(village_demo::tour::default_tour()),
            ..Options::default()
        };
        render(opts, 1, 1.0 / 60.0).expect("render").1
    };
    // Outside at 13 s (the facade), inside at 25 s (firelight): the pictures are far apart and
    // the room is darker and warmer than the street.
    let (out, inside) = (at(13.0), at(25.0));
    println!(
        "tour luma outside {:.1} inside {:.1}",
        mean_luma(&out),
        mean_luma(&inside)
    );
    assert!(diff_share(&out, &inside) > 0.5);
    let n = (inside.rgba.len() / 4) as f32;
    let red = inside.rgba.chunks(4).map(|p| f32::from(p[0])).sum::<f32>() / n;
    let blue = inside.rgba.chunks(4).map(|p| f32::from(p[2])).sum::<f32>() / n;
    assert!(red > 1.6 * blue, "inside is warm: {red} {blue}");
}

#[test]
fn bump_maps_and_the_sky_change_the_picture() {
    if backend((16, 16)).is_err() {
        assert!(
            std::env::var("ARC_REQUIRE_ADAPTER").as_deref() != Ok("1"),
            "no adapter"
        );
        println!("SKIP: no adapter");
        return;
    }
    let with = |shot: &str, bump: bool, sun_deg: f32| {
        let opts = Options {
            shot: shot.to_owned(),
            size: SIZE,
            bump,
            sun_deg,
            ..Options::default()
        };
        render(opts, 3, 1.0 / 60.0).expect("render").1
    };
    // The normal maps relief the stones: the same shot with flat normals is a different picture.
    let (bumped, flat) = (with("cobbles", true, 12.0), with("cobbles", false, 12.0));
    let share = diff_share(&bumped, &flat);
    println!("bump on/off differ in {share:.4} of the channels");
    assert!(share > 0.05, "bump mapping shows: {share}");
    // The sky lights the scene: noon is brighter than the blue hour, same view.
    let (noon, dusk) = (with("woods", true, 55.0), with("woods", true, 2.0));
    println!(
        "luma noon {:.1} dusk {:.1}",
        mean_luma(&noon),
        mean_luma(&dusk)
    );
    assert!(
        mean_luma(&noon) > 1.5 * mean_luma(&dusk),
        "noon is brighter"
    );
}
