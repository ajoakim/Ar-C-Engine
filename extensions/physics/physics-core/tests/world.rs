//! PHY-02, PHY-03: stepping, closed forms, determinism, Timeline coupling.

use engine_core::{Timeline, TimelineConfig};
use physics_core::{BodyDesc, DQuat, DVec3, PhysicsError, Shape, World, WorldConfig};

fn ball(pos: DVec3) -> BodyDesc {
    BodyDesc::dynamic(Shape::Sphere { radius: 0.5 }, 1.0, pos)
}

fn world() -> World {
    World::new(WorldConfig::default())
}

#[test]
fn free_fall_matches_closed_form_within_the_stated_bound() {
    // Semi-implicit Euler gives y = -g dt^2 n(n+1)/2: exactly the discrete sum, and within
    // g t dt / 2 of the continuous -g t^2 / 2.
    let mut w = world();
    let id = w.add(ball(DVec3::new(0.0, 10.0, 0.0))).unwrap();
    let (g, dt) = (9.81, w.step_seconds());
    for n in 1..=120u32 {
        w.step();
        let n = f64::from(n);
        let b = w.body(id).unwrap();
        let discrete = 10.0 - g * dt * dt * n * (n + 1.0) / 2.0;
        assert!((b.position.y - discrete).abs() < 1e-9, "step {n}");
        let t = w.time();
        let exact = 10.0 - 0.5 * g * t * t;
        assert!((b.position.y - exact).abs() <= 0.5 * g * t * dt + 1e-9);
        assert!((b.linear_velocity.y + g * t).abs() < 1e-9);
        assert_eq!(b.position.x, 0.0);
    }
}

#[test]
fn damping_decays_velocity_without_gravity() {
    let mut w = World::new(WorldConfig {
        gravity: DVec3::ZERO,
        ..WorldConfig::default()
    });
    let mut d = ball(DVec3::ZERO);
    d.linear_velocity = DVec3::new(10.0, 0.0, 0.0);
    d.linear_damping = 1.0;
    let id = w.add(d).unwrap();
    for _ in 0..60 {
        w.step();
    }
    let v = w.body(id).unwrap().linear_velocity.x;
    assert!(v < 10.0 / 1.9 && v > 10.0 / 3.0, "{v}");
}

fn spin_angle_error(shape: Shape, w0: DVec3, axis: DVec3) -> f64 {
    let mut w = World::new(WorldConfig {
        gravity: DVec3::ZERO,
        ..WorldConfig::default()
    });
    let mut d = BodyDesc::dynamic(shape, 2.0, DVec3::ZERO);
    d.angular_velocity = w0;
    let id = w.add(d).unwrap();
    for _ in 0..60 {
        w.step();
    }
    let q = w.body(id).unwrap().orientation;
    assert!((q.length() - 1.0).abs() < 1e-12);
    let exact = DQuat::from_axis_angle(axis, w0.length() * w.time());
    q.angle_between(exact)
}

#[test]
fn torque_free_spin_matches_closed_form() {
    // Angle error of first-order quaternion integration is (w dt)^3 / 12 per step.
    let sphere = Shape::Sphere { radius: 0.3 };
    let bound = 60.0 * (2.0_f64 * (1.0 / 60.0)).powi(3) / 12.0 + 1e-9;
    assert!(spin_angle_error(sphere, DVec3::new(0.0, 2.0, 0.0), DVec3::Y) <= bound);
    // A box spinning about a principal axis keeps its angular velocity (gyroscopic term is zero).
    let boxy = Shape::Box {
        half_extents: DVec3::new(0.5, 0.2, 0.1),
    };
    assert!(spin_angle_error(boxy, DVec3::new(0.0, 0.0, 2.0), DVec3::Z) <= bound);
    assert!(spin_angle_error(boxy, DVec3::new(2.0, 0.0, 0.0), DVec3::X) <= bound);
}

#[test]
fn free_box_conserves_angular_momentum_magnitude() {
    let mut w = World::new(WorldConfig {
        gravity: DVec3::ZERO,
        ..WorldConfig::default()
    });
    let h = DVec3::new(0.5, 0.2, 0.1);
    let mut d = BodyDesc::dynamic(Shape::Box { half_extents: h }, 2.0, DVec3::ZERO);
    d.angular_velocity = DVec3::new(0.3, 4.0, 0.2);
    let id = w.add(d).unwrap();
    let momentum = |w: &World| {
        let b = w.body(id).unwrap();
        let wl = b.orientation.inverse() * b.angular_velocity;
        (b.orientation * (b.inertia * wl)).length()
    };
    let l0 = momentum(&w);
    // Explicit gyroscopic term: not conservative for long tumbling (recorded in ADR-0073); 1 s stays close.
    for _ in 0..60 {
        w.step();
    }
    assert!(
        (momentum(&w) - l0).abs() / l0 < 0.02,
        "{} vs {l0}",
        momentum(&w)
    );
}

fn scene() -> World {
    let mut w = world();
    w.add(BodyDesc::fixed(Shape::Plane, DVec3::ZERO)).unwrap();
    for i in 0..5 {
        let mut d = ball(DVec3::new(f64::from(i), 3.0 + f64::from(i), 0.5));
        d.angular_velocity = DVec3::new(1.0, 2.0, 3.0 * f64::from(i));
        d.linear_velocity = DVec3::new(0.0, 1.0, -f64::from(i));
        w.add(d).unwrap();
    }
    w.add(BodyDesc::dynamic(
        Shape::Box {
            half_extents: DVec3::new(0.4, 0.3, 0.2),
        },
        3.0,
        DVec3::new(0.0, 5.0, 2.0),
    ))
    .unwrap();
    w
}

#[test]
fn same_input_sequence_gives_a_bit_identical_hash() {
    let (mut a, mut b) = (scene(), scene());
    assert_eq!(a.state_hash(), b.state_hash());
    for _ in 0..1000 {
        a.step();
        b.step();
    }
    assert_eq!(a.state_hash(), b.state_hash());
    assert_eq!(a, b);
    let mut c = scene();
    for _ in 0..999 {
        c.step();
    }
    assert_ne!(a.state_hash(), c.state_hash());
}

/// Platform-independent: the step uses only IEEE `+ - * /` and `sqrt`, so this value must hold on
/// every target. If it changes, the integrator changed; update it deliberately (ADR-0073).
#[test]
fn golden_hash_after_1000_steps() {
    let mut w = scene();
    for _ in 0..1000 {
        w.step();
    }
    assert_eq!(w.state_hash(), GOLDEN, "got {:#018x}", w.state_hash());
}
const GOLDEN: u64 = 0x4e2326b7e8e05d0d;

#[test]
fn timeline_drives_the_world_and_caps_the_step_count() {
    let mut w = scene();
    let mut tl = Timeline::new(w.timeline_config());
    let mut taken = 0;
    // Irregular frames (ns): the accumulator carries the remainder, so the total is exact.
    for dt in [
        10_000_000u64,
        40_000_000,
        16_666_667,
        3_000_000,
        90_000_000,
        16_666_667,
    ] {
        let f = tl.advance_ns(dt);
        taken += w.advance(&f);
    }
    assert_eq!(u64::from(taken), tl.fixed_tick_index());
    assert_eq!(w.step_count(), tl.fixed_tick_index());

    // One huge frame is clamped by the Timeline's max_dt and capped by max_fixed_per_frame.
    let cfg = TimelineConfig {
        max_fixed_per_frame: 3,
        max_dt_ns: 10_000_000_000,
        ..w.timeline_config()
    };
    let mut tl = Timeline::new(cfg);
    let mut w = scene();
    let f = tl.advance_ns(5_000_000_000);
    assert_eq!(w.advance(&f), 3);
    assert_eq!(w.step_count(), 3);
    assert!(tl.dropped_ns() > 0);
}

#[test]
fn invalid_bodies_are_rejected() {
    let mut w = world();
    assert_eq!(
        w.add(BodyDesc::dynamic(Shape::Plane, 1.0, DVec3::ZERO)),
        Err(PhysicsError::DynamicPlane)
    );
    assert!(
        w.add(BodyDesc::dynamic(
            Shape::Sphere { radius: 0.0 },
            1.0,
            DVec3::ZERO
        ))
        .is_err()
    );
    assert!(
        w.add(BodyDesc::dynamic(
            Shape::Sphere { radius: 1.0 },
            0.0,
            DVec3::ZERO
        ))
        .is_err()
    );
    assert!(w.add(ball(DVec3::new(f64::NAN, 0.0, 0.0))).is_err());
    let mut d = ball(DVec3::ZERO);
    d.orientation = DQuat::from_xyzw(0.0, 0.0, 0.0, 2.0);
    assert_eq!(w.add(d), Err(PhysicsError::NotUnit));
    assert!(w.bodies().is_empty());
}

#[test]
fn static_bodies_do_not_move_and_debug_draw_lists_every_shape() {
    let mut w = scene();
    let before = w.body(physics_core::BodyId(0)).copied().unwrap();
    for _ in 0..10 {
        w.step();
    }
    assert_eq!(w.body(physics_core::BodyId(0)).copied().unwrap(), before);
    let d = w.debug_draw();
    assert_eq!((d.spheres.len(), d.boxes.len(), d.planes.len()), (5, 1, 1));
}

#[test]
fn an_impulse_at_a_point_gives_velocity_and_spin_by_the_closed_form() {
    let mut w = World::new(WorldConfig {
        gravity: DVec3::ZERO,
        ..WorldConfig::default()
    });
    let id = w
        .add(BodyDesc::dynamic(
            Shape::Sphere { radius: 0.1 },
            2.0,
            DVec3::new(1.0, 2.0, 3.0),
        ))
        .unwrap();
    // J = 4 along +x applied 0.1 above the centre: v = J/m, w = (r x J) / I with I = 0.4 m R^2.
    let j = DVec3::new(4.0, 0.0, 0.0);
    w.apply_impulse(id, j, DVec3::new(1.0, 2.1, 3.0)).unwrap();
    let b = w.body(id).unwrap();
    let inertia = 0.4 * 2.0 * 0.1 * 0.1;
    assert_eq!(b.linear_velocity, DVec3::new(2.0, 0.0, 0.0));
    assert!((b.angular_velocity - DVec3::new(0.0, 0.0, -0.4 / inertia)).length() < 1e-12);
    assert!(
        w.apply_impulse(id, DVec3::new(f64::NAN, 0.0, 0.0), DVec3::ZERO)
            .is_err()
    );
}

#[test]
fn the_contact_log_sees_a_collision_inside_a_step_and_changes_nothing() {
    // Two balls head for each other fast enough to meet and part inside one step; contacts()
    // after the step sees nothing, the log has the touch.
    let scene = || {
        let mut w = World::new(WorldConfig {
            gravity: DVec3::ZERO,
            ..WorldConfig::default()
        });
        let a = w
            .add(BodyDesc {
                linear_velocity: DVec3::new(30.0, 0.0, 0.0),
                ..ball(DVec3::new(-0.52, 0.0, 0.0))
            })
            .unwrap();
        let b = w.add(ball(DVec3::new(0.52, 0.0, 0.0))).unwrap();
        (w, a, b)
    };
    let (mut plain, ..) = scene();
    let (mut logged, a, b) = scene();
    assert!(logged.contact_log().is_empty());
    logged.set_contact_log(true);
    for _ in 0..3 {
        plain.step();
        logged.step();
        assert_eq!(
            plain.state_hash(),
            logged.state_hash(),
            "logging is observation only"
        );
    }
    let log = logged.contact_log();
    assert!(!log.is_empty());
    assert!(log.iter().all(|l| (l.contact.a, l.contact.b) == (a, b)));
    assert!(log[0].substep < 64);
    assert!(
        logged.contacts().is_empty(),
        "the balls are apart again by the end of the step"
    );
    logged.clear_contact_log();
    assert!(logged.contact_log().is_empty());
    logged.set_contact_log(false);
    logged.step();
    assert!(logged.contact_log().is_empty());
}

/// FST-01: the first-contact record names the first dynamic body a body touched, ignores the
/// floor and near misses, can be cleared, and changes neither the state nor the hash.
#[test]
fn the_first_contact_record_names_the_first_ball_touched_and_is_not_state() {
    let build = || {
        let mut w = world();
        w.add(BodyDesc::fixed(Shape::Plane, DVec3::ZERO)).unwrap();
        let mut at = |x: f64, vx: f64| {
            let mut d = ball(DVec3::new(x, 0.5, 0.0));
            d.linear_velocity = DVec3::new(vx, 0.0, 0.0);
            w.add(d).unwrap()
        };
        let ids = [at(0.0, 3.0), at(2.0, 0.0), at(3.2, 0.0), at(-9.0, 0.0)];
        (w, ids)
    };
    let (mut w, [s, b1, b2, far]) = build();
    let (mut plain, _) = build();
    w.set_first_contact(true);
    for _ in 0..200 {
        w.step();
        plain.step();
    }
    assert_eq!(
        w.first_contact(s),
        Some(b1),
        "the striker met the nearer ball first"
    );
    assert_eq!(w.first_contact(b1), Some(s));
    assert_eq!(
        w.first_contact(b2),
        Some(b1),
        "the second ball was hit by the first"
    );
    assert_eq!(
        w.first_contact(far),
        None,
        "the floor and a miss are not contacts"
    );
    assert_eq!(w.state_hash(), plain.state_hash());
    w.clear_first_contacts();
    assert_eq!(w.first_contact(s), None);
    w.set_first_contact(false);
    assert_eq!(w.first_contact(b1), None);
}
