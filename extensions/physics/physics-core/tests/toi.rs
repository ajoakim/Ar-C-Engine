//! COL-04: time of impact so fast bodies do not tunnel.

mod common;
use common::Rng;
use physics_core::{BodyDesc, DQuat, DVec3, Pose, Shape, World, WorldConfig, collide, toi_sphere};

fn id(p: DVec3) -> Pose {
    Pose::new(p, DQuat::IDENTITY)
}

#[test]
fn closed_forms_for_plane_and_sphere_targets() {
    // Plane: centre at 3 m, radius 0.5, falling 5 m: touches after (3 - 0.5) / 5.
    let t = toi_sphere(
        0.5,
        DVec3::new(0.0, 3.0, 0.0),
        DVec3::new(0.0, -5.0, 0.0),
        &Shape::Plane,
        &id(DVec3::ZERO),
        DVec3::ZERO,
    )
    .unwrap();
    assert!((t.t - 0.5).abs() < 1e-8 && (t.normal + DVec3::Y).length() < 1e-12);
    // Sphere moving at a sphere: distance 10, radii 0.5 + 0.5, displacement 20 toward it: 0.45.
    let s = Shape::Sphere { radius: 0.5 };
    let t = toi_sphere(
        0.5,
        DVec3::ZERO,
        DVec3::new(20.0, 0.0, 0.0),
        &s,
        &id(DVec3::new(10.0, 0.0, 0.0)),
        DVec3::ZERO,
    )
    .unwrap();
    assert!((t.t - 0.45).abs() < 1e-8);
    // Both moving: closing speed 20 + 10, same geometry.
    let t = toi_sphere(
        0.5,
        DVec3::ZERO,
        DVec3::new(20.0, 0.0, 0.0),
        &s,
        &id(DVec3::new(10.0, 0.0, 0.0)),
        DVec3::new(-10.0, 0.0, 0.0),
    )
    .unwrap();
    assert!((t.t - 0.3).abs() < 1e-8);
    // Moving away, too short, or passing by: no hit. Already touching or overlapping: t = 0.
    assert!(
        toi_sphere(
            0.5,
            DVec3::ZERO,
            DVec3::new(-20.0, 0.0, 0.0),
            &s,
            &id(DVec3::new(10.0, 0.0, 0.0)),
            DVec3::ZERO
        )
        .is_none()
    );
    assert!(
        toi_sphere(
            0.5,
            DVec3::ZERO,
            DVec3::new(8.0, 0.0, 0.0),
            &s,
            &id(DVec3::new(10.0, 0.0, 0.0)),
            DVec3::ZERO
        )
        .is_none()
    );
    assert!(
        toi_sphere(
            0.5,
            DVec3::ZERO,
            DVec3::new(20.0, 3.0, 0.0),
            &s,
            &id(DVec3::new(10.0, 0.0, 0.0)),
            DVec3::ZERO
        )
        .is_none()
    );
    assert_eq!(
        toi_sphere(
            0.5,
            DVec3::new(9.2, 0.0, 0.0),
            DVec3::X,
            &s,
            &id(DVec3::new(10.0, 0.0, 0.0)),
            DVec3::ZERO
        )
        .unwrap()
        .t,
        0.0
    );
}

#[test]
fn random_sweeps_touch_exactly_at_the_reported_time_and_never_before() {
    let mut rng = Rng(99);
    let (mut hit, mut miss) = (0, 0);
    for _ in 0..3000 {
        let r = rng.f(0.1, 0.6);
        let target = match rng.u64() % 3 {
            0 => Shape::Sphere {
                radius: rng.f(0.3, 1.0),
            },
            1 => Shape::Box {
                half_extents: rng.vec(0.2, 1.0),
            },
            _ => Shape::Plane,
        };
        let pose = rng.pose(1.0);
        let from = rng.vec(-4.0, 4.0);
        let disp = rng.vec(-8.0, 8.0);
        let at = |t: f64| Pose::new(from + disp * t, DQuat::IDENTITY);
        let probe = Shape::Sphere { radius: r };
        let free = collide(&probe, &at(0.0), &target, &pose).is_none();
        match toi_sphere(r, from, disp, &target, &pose, DVec3::ZERO) {
            Some(h) => {
                hit += 1;
                assert!((0.0..=1.0).contains(&h.t));
                // Touching within the 1e-9 tolerance: a sphere grown by 1e-7 must overlap.
                let grown = Shape::Sphere { radius: r + 1e-7 };
                let m = collide(&grown, &at(h.t), &target, &pose).expect("touching at t");
                if free {
                    assert!(h.t > 0.0);
                    assert!(m.depth() < 1.2e-6, "depth {} at t = {}", m.depth(), h.t);
                } else {
                    assert_eq!(h.t, 0.0, "already overlapping reports t = 0");
                }
                assert!((h.normal.length() - 1.0).abs() < 1e-9);
                for k in 0..40 {
                    let tt = h.t * f64::from(k) / 40.0;
                    if tt < h.t - 1e-6 && free {
                        assert!(
                            collide(&probe, &at(tt), &target, &pose)
                                .is_none_or(|m| m.depth() < 1e-6),
                            "tunnelled before t"
                        );
                    }
                }
            }
            None => {
                miss += 1;
                for k in 0..=200 {
                    let tt = f64::from(k) / 200.0;
                    assert!(
                        collide(&probe, &at(tt), &target, &pose)
                            .is_none_or(|m| m.depth() < 1e-6 && !free),
                        "{target:?} touched at {tt}"
                    );
                }
            }
        }
    }
    assert!(hit > 300 && miss > 300, "{hit} hits, {miss} misses");
}

#[test]
fn a_ball_at_50_m_per_s_does_not_pass_a_thin_cushion() {
    // Cushion: 2 m wide, 0.1 m high, 0.02 m thick at x = 1. Ball radius 0.0285 (pool ball).
    let (r, cushion_x) = (0.028_575, 1.0);
    let mut w = World::new(WorldConfig {
        gravity: DVec3::ZERO,
        ..WorldConfig::default()
    });
    let cushion = w
        .add(BodyDesc::fixed(
            Shape::Box {
                half_extents: DVec3::new(0.01, 0.05, 1.0),
            },
            DVec3::new(cushion_x, 0.0, 0.0),
        ))
        .unwrap();
    let mut ball = BodyDesc::dynamic(Shape::Sphere { radius: r }, 0.17, DVec3::new(0.3, 0.0, 0.0));
    ball.linear_velocity = DVec3::new(50.0, 0.0, 0.0);
    let ball = w.add(ball).unwrap();
    let dt = w.step_seconds();
    let travel = 50.0 * dt;
    assert!(travel > 0.5, "one step moves {travel} m, 40 cushion widths");
    // Step until the ball has crossed x = 1 without the discrete test ever seeing it.
    let mut tunnelled = false;
    let mut first_sweep = None;
    for _ in 0..30 {
        let b = *w.body(ball).unwrap();
        let disp = b.linear_velocity * dt;
        if first_sweep.is_none()
            && let Some((hit, toi)) = w.sweep_sphere(r, b.position, disp, Some(ball))
        {
            first_sweep = Some((hit, toi, b.position, disp));
        }
        w.step();
        let after = w.body(ball).unwrap();
        if after.position.x > cushion_x + 0.01 + r {
            tunnelled = true;
            break;
        }
        assert!(
            w.contacts().is_empty(),
            "discrete detection saw the ball only because it overlapped"
        );
    }
    assert!(tunnelled, "without CCD the ball passes straight through");
    let (hit, toi, from, disp) = first_sweep.expect("the sweep sees the cushion");
    assert_eq!(hit, cushion);
    let face = cushion_x - 0.01 - r;
    assert!(
        (from.x + disp.x * toi.t - face).abs() < 1e-7,
        "touches the near face"
    );
    assert!((toi.normal - DVec3::X).length() < 1e-9);
    assert!(toi.t > 0.0 && toi.t < 1.0);
}
