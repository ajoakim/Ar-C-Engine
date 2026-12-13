//! HST-03: `World::remove`, per-body grip and the per-step impact impulse (ADR-0089); none of
//! them changes the state hash while unused.

use physics_core::{BodyDesc, BodyKind, DVec3, Ray, Shape, World, WorldConfig};

fn floor_and_ball(y: f64, v: DVec3) -> (World, physics_core::BodyId, physics_core::BodyId) {
    let mut w = World::new(WorldConfig::default());
    let floor = w.add(BodyDesc::fixed(Shape::Plane, DVec3::ZERO)).unwrap();
    let mut d = BodyDesc::dynamic(Shape::Sphere { radius: 0.1 }, 2.0, DVec3::new(0.0, y, 0.0));
    d.linear_velocity = v;
    let ball = w.add(d).unwrap();
    let _ = floor;
    (w, floor, ball)
}

#[test]
fn unused_state_leaves_the_hash_alone() {
    let (mut a, _, ball) = floor_and_ball(1.0, DVec3::ZERO);
    let (mut b, _, ball_b) = floor_and_ball(1.0, DVec3::ZERO);
    b.set_grip(ball_b, 1.0).unwrap();
    for _ in 0..120 {
        a.step();
        b.step();
    }
    assert_eq!(a.state_hash(), b.state_hash());
    assert_eq!(
        a.body(ball).unwrap().position,
        b.body(ball_b).unwrap().position
    );
    // Using it does change the hash.
    b.set_grip(ball_b, 0.5).unwrap();
    assert_ne!(a.state_hash(), b.state_hash());
    assert!(b.set_grip(ball_b, -1.0).is_err() && b.set_grip(ball_b, f64::NAN).is_err());
}

#[test]
fn a_removed_body_is_gone_from_collision_queries_and_drawing() {
    let (mut w, _, ball) = floor_and_ball(0.5, DVec3::ZERO);
    let ray = Ray {
        origin: DVec3::new(0.0, 3.0, 0.0),
        dir: DVec3::NEG_Y,
    };
    assert_eq!(w.raycast(&ray, 10.0).unwrap().body, ball);
    let probe = physics_core::Pose::new(DVec3::new(0.0, 0.5, 0.0), physics_core::DQuat::IDENTITY);
    assert_eq!(
        w.overlap(&Shape::Sphere { radius: 0.05 }, &probe),
        vec![ball]
    );
    let before = w.debug_draw().spheres.len();
    w.remove(ball);
    w.remove(ball);
    w.remove(physics_core::BodyId(99));
    // The ray now meets the floor, nothing overlaps, one sphere less is drawn.
    assert_eq!(w.raycast(&ray, 10.0).unwrap().body, physics_core::BodyId(0));
    assert!(
        w.overlap(&Shape::Sphere { radius: 0.05 }, &probe)
            .is_empty()
    );
    assert_eq!(w.debug_draw().spheres.len() + 1, before);
    // It no longer falls, is not woken by an impulse or a teleport, and its id stays.
    let at = w.body(ball).unwrap().position;
    w.apply_impulse(ball, DVec3::new(0.0, 50.0, 0.0), at)
        .unwrap();
    w.teleport(ball, DVec3::new(5.0, 5.0, 5.0)).unwrap();
    for _ in 0..60 {
        w.step();
    }
    assert_eq!(w.body(ball).unwrap().position, at);
    assert!(w.body(ball).unwrap().removed);
    assert_eq!(w.bodies().len(), 2);
    // Another ball dropped where it was passes through its place and lands on the floor.
    let mut d = BodyDesc::dynamic(
        Shape::Sphere { radius: 0.1 },
        1.0,
        DVec3::new(0.0, 1.0, 0.0),
    );
    d.linear_velocity = DVec3::ZERO;
    let other = w.add(d).unwrap();
    for _ in 0..240 {
        w.step();
    }
    assert!((w.body(other).unwrap().position.y - 0.1).abs() < 5e-3);
}

fn slide_distance(grip: f64) -> f64 {
    let mut w = World::new(WorldConfig::default());
    w.add(BodyDesc::fixed(Shape::Plane, DVec3::ZERO)).unwrap();
    let mut d = BodyDesc::dynamic(
        Shape::Box {
            half_extents: DVec3::splat(0.1),
        },
        1.0,
        DVec3::new(0.0, 0.1, 0.0),
    );
    d.linear_velocity = DVec3::new(3.0, 0.0, 0.0);
    let b = w.add(d).unwrap();
    w.set_grip(b, grip).unwrap();
    for _ in 0..600 {
        w.step();
    }
    w.body(b).unwrap().position.x
}

#[test]
fn grip_scales_the_friction_a_sliding_box_feels() {
    let (full, half) = (slide_distance(1.0), slide_distance(0.5));
    // d = v^2 / (2 mu g): half the friction slides twice as far (the solver is not exact).
    assert!(full > 0.5 && half > 0.5, "{full} {half}");
    let ratio = half / full;
    assert!((ratio - 2.0).abs() < 0.15, "ratio {ratio}");
    assert!(slide_distance(0.0) > 10.0 * full, "no grip, no stopping");
}

#[test]
fn impact_is_the_impulse_of_a_collision_and_zero_at_rest() {
    let (mut w, _, ball) = floor_and_ball(0.6, DVec3::new(0.0, -4.0, 0.0));
    assert_eq!(w.impact(ball), 0.0);
    let mut worst = 0.0_f64;
    for _ in 0..120 {
        w.step();
        worst = worst.max(w.impact(ball));
    }
    // m * (1 + e) * v with m = 2 kg, 4 m/s and the default restitution 0.3 at that speed: about
    // 10 N s, never more than the elastic limit 2 m v = 16.
    assert!(worst > 6.0 && worst < 16.0, "{worst}");
    for _ in 0..600 {
        w.step();
    }
    assert!(
        w.body(ball).unwrap().asleep || w.impact(ball) < 0.05,
        "{}",
        w.impact(ball)
    );
    assert_eq!(w.impact(physics_core::BodyId(77)), 0.0);
    assert!(matches!(w.body(ball).unwrap().kind, BodyKind::Dynamic));
}
