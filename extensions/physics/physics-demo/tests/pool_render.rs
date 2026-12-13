//! POL-03, POL-04: the pool picture shows the table, the balls with numbers and stripes, and the
//! balls move between frames; the picture is deterministic.

use physics_core::DVec3;
use physics_demo::pool::{BREAK_SCENE, PoolGame, SceneDesc, scene_camera};
use physics_demo::pool_render::{ball_color, pool_frames, render_pool};

fn game() -> (PoolGame, SceneDesc) {
    let d = SceneDesc::from_ron(BREAK_SCENE).unwrap();
    (PoolGame::new(&d).unwrap(), d)
}

#[test]
fn balls_are_painted_by_number_stripe_and_dots() {
    let white = DVec3::new(238.0, 236.0, 224.0) / 255.0;
    // Spot at +z: the number sits on white inside the disc; the 8 is black around it.
    assert_eq!(ball_color(8, DVec3::new(0.0, 0.42, 0.907_524_6)), white);
    let around8 = ball_color(8, DVec3::new(1.0, 0.0, 0.0));
    assert!(around8.max_element() < 0.12, "{around8:?}");
    // A solid 3 is red, its stripe twin 11 is red only in the band around the equator (x is the
    // pole of the stripe) and white on the caps.
    let red = ball_color(3, DVec3::new(1.0, 0.0, 0.0));
    assert!(red.x > 0.6 && red.y < 0.3);
    assert_eq!(ball_color(11, DVec3::new(1.0, 0.0, 0.0)), white);
    assert!(ball_color(11, DVec3::new(0.0, 1.0, 0.0)).y < 0.3);
    // The cue ball is white with a red dot on each axis (so spin shows).
    assert_eq!(
        ball_color(0, DVec3::new(0.6, 0.6, 0.529).normalize()),
        white
    );
    assert!(ball_color(0, DVec3::new(0.0, 1.0, 0.0)).x > 0.6);
    // Some of the disc is ink for every number (the digits are really drawn).
    for n in 1..=15u8 {
        let mut ink = 0;
        for i in 0..21 {
            for j in 0..21 {
                let (u, v) = (-0.4 + 0.04 * f64::from(i), -0.4 + 0.04 * f64::from(j));
                let q = DVec3::new(u, v, (1.0 - u * u - v * v).sqrt());
                if ball_color(n, q).max_element() < 0.1 {
                    ink += 1;
                }
            }
        }
        assert!(ink > 10 || n == 8, "ball {n} shows no digit ({ink})");
    }
}

#[test]
fn the_picture_shows_felt_wood_and_balls_deterministically() {
    let (g, _) = game();
    let cam = scene_camera("break");
    let a = render_pool(&g, &cam, 192, 108, 1);
    assert_eq!(a, render_pool(&g, &cam, 192, 108, 1));
    let count = |f: &dyn Fn([i32; 3]) -> bool| {
        a.rgb
            .chunks(3)
            .filter(|p| f([i32::from(p[0]), i32::from(p[1]), i32::from(p[2])]))
            .count()
    };
    let green = count(&|p| p[1] > p[0] + 40 && p[1] > p[2]);
    let wood = count(&|p| p[0] > p[1] + 25 && p[1] > p[2] + 10);
    let white = count(&|p| p.iter().all(|c| *c > 190));
    assert!(green > 4000, "cloth {green}");
    assert!(wood > 800, "wood {wood}");
    assert!(white > 4, "cue ball {white}");
}

#[test]
fn the_break_frames_change_as_the_balls_move() {
    let (mut g, d) = game();
    let cam = scene_camera("break");
    let frames = pool_frames(&mut g, &d.shots, &cam, 4, 10, (128, 72), 1).unwrap();
    assert_eq!(frames.len(), 4);
    for w in frames.windows(2) {
        assert_ne!(w[0], w[1]);
    }
    // And the same game replayed gives the same frames.
    let (mut g2, _) = game();
    assert_eq!(
        frames,
        pool_frames(&mut g2, &d.shots, &cam, 4, 10, (128, 72), 1).unwrap()
    );
}
