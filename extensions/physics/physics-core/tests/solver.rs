//! SOL-01..03: stacking and sleeping, friction and restitution against closed forms, energy,
//! momentum, no tunnelling and the determinism gate (ADR-0076).

mod common;

use common::Rng;
use physics_core::{
    BodyDesc, BodyId, DQuat, DVec3, MaterialId, MaterialTable, PairEntry, PairProps, Shape, World,
    WorldConfig,
};

fn zero_g() -> World {
    World::new(WorldConfig {
        gravity: DVec3::ZERO,
        ..WorldConfig::default()
    })
}

fn floor(w: &mut World) -> BodyId {
    w.add(BodyDesc::fixed(Shape::Plane, DVec3::ZERO)).unwrap()
}

fn cube(half: f64, pos: DVec3) -> BodyDesc {
    BodyDesc::dynamic(
        Shape::Box {
            half_extents: DVec3::splat(half),
        },
        1.0,
        pos,
    )
}

fn sphere(r: f64, m: f64, pos: DVec3) -> BodyDesc {
    BodyDesc::dynamic(Shape::Sphere { radius: r }, m, pos)
}

fn props(mu_s: f64, mu_k: f64, e: f64) -> PairProps {
    PairProps {
        static_friction: mu_s,
        kinetic_friction: mu_k,
        restitution: e,
        restitution_fast: e,
        ..PairProps::default()
    }
}

fn table(p: PairProps) -> MaterialTable {
    MaterialTable {
        default: p,
        ..MaterialTable::default()
    }
}

fn run(w: &mut World, steps: u32) {
    for _ in 0..steps {
        w.step();
    }
}

#[test]
fn a_stack_of_boxes_settles_and_sleeps() {
    let mut w = World::new(WorldConfig::default());
    w.set_materials(table(props(0.6, 0.5, 0.0))).unwrap();
    floor(&mut w);
    let ids: Vec<BodyId> = (0..5)
        .map(|i| {
            w.add(cube(
                0.5,
                DVec3::new(0.0, 0.5 + f64::from(i) * 1.0 - 1e-5 * f64::from(i), 0.0),
            ))
            .unwrap()
        })
        .collect();
    run(&mut w, 240);
    for (i, &id) in ids.iter().enumerate() {
        let b = w.body(id).unwrap();
        assert!(b.asleep, "box {i} is asleep");
        let rest = 0.5 + i as f64;
        assert!(
            (b.position.y - rest).abs() < 2e-3 * (i as f64 + 1.0),
            "box {i} at {}",
            b.position.y
        );
        assert!(
            b.position.x.abs() < 2e-2 && b.position.z.abs() < 2e-2,
            "box {i} drifted {:?}",
            b.position
        );
        assert!(
            b.orientation.angle_between(DQuat::IDENTITY) < 5e-3,
            "box {i} tilted"
        );
    }
}

#[test]
fn a_sleeping_body_wakes_on_contact_and_everything_settles_again() {
    let mut w = World::new(WorldConfig::default());
    let p = PairProps {
        rolling_resistance: 0.02,
        spin_friction: 0.05,
        ..props(0.6, 0.5, 0.0)
    };
    w.set_materials(table(p)).unwrap();
    floor(&mut w);
    let crate_id = w.add(cube(0.5, DVec3::new(0.0, 0.5, 0.0))).unwrap();
    run(&mut w, 120);
    assert!(w.body(crate_id).unwrap().asleep);
    let ball = w.add(sphere(0.2, 1.0, DVec3::new(0.0, 3.0, 0.0))).unwrap();
    let mut woke = false;
    for _ in 0..120 {
        w.step();
        woke |= !w.body(crate_id).unwrap().asleep;
    }
    assert!(woke, "the falling ball wakes the box it lands on");
    run(&mut w, 600);
    let (b, c) = (w.body(ball).unwrap(), w.body(crate_id).unwrap());
    assert!(
        b.asleep && c.asleep,
        "ball {:?} v {:?}",
        b.position,
        b.linear_velocity
    );
    assert!((b.position.y - 1.2).abs() < 5e-3 || (b.position.y - 0.2).abs() < 5e-3);
}

#[test]
fn a_resting_sphere_does_not_jitter() {
    let mut w = World::new(WorldConfig::default());
    floor(&mut w);
    let id = w.add(sphere(0.5, 1.0, DVec3::new(0.0, 0.5, 0.0))).unwrap();
    let mut max_speed = 0.0_f64;
    for _ in 0..120 {
        w.step();
        max_speed = max_speed.max(w.body(id).unwrap().linear_velocity.length());
    }
    assert!(max_speed < 1e-9, "{max_speed}");
    assert!(w.body(id).unwrap().asleep);
}

#[test]
fn restitution_gives_the_curve_value_and_never_more_than_the_impact_speed() {
    let curve = PairProps {
        restitution: 0.9,
        restitution_fast: 0.3,
        restitution_speed: 2.0,
        ..PairProps::default()
    };
    for v in [0.5, 1.0, 2.0, 5.0, 20.0] {
        let mut w = zero_g();
        w.set_materials(table(curve)).unwrap();
        floor(&mut w);
        let mut d = sphere(0.1, 1.0, DVec3::new(0.0, 0.3, 0.0));
        d.linear_velocity = DVec3::new(0.0, -v, 0.0);
        let id = w.add(d).unwrap();
        run(&mut w, 30);
        let out = w.body(id).unwrap().linear_velocity.y;
        let e = 0.3 + (0.9 - 0.3) * 2.0 / (2.0 + v);
        assert!((out - e * v).abs() < 1e-9, "v {v}: {out} vs {}", e * v);
    }
}

#[test]
fn head_on_equal_balls_follow_the_restitution_law_and_conserve_momentum() {
    for e in [0.0, 0.5, 0.95, 1.0] {
        let mut w = zero_g();
        w.set_materials(table(props(0.0, 0.0, e))).unwrap();
        let mut a = sphere(0.1, 2.0, DVec3::new(-0.5, 0.0, 0.0));
        a.linear_velocity = DVec3::new(3.0, 0.0, 0.0);
        let ia = w.add(a).unwrap();
        let ib = w.add(sphere(0.1, 2.0, DVec3::new(0.5, 0.0, 0.0))).unwrap();
        run(&mut w, 60);
        let (va, vb) = (
            w.body(ia).unwrap().linear_velocity.x,
            w.body(ib).unwrap().linear_velocity.x,
        );
        assert!((va - 1.5 * (1.0 - e)).abs() < 1e-9, "e {e}: {va}");
        assert!((vb - 1.5 * (1.0 + e)).abs() < 1e-9, "e {e}: {vb}");
        assert!((2.0 * (va + vb) - 6.0).abs() < 1e-9);
    }
}

#[test]
fn a_box_on_a_slope_sticks_or_slides_by_coulomb() {
    // Plane tilted by 30 degrees about z; the box starts flat on it.
    let theta: f64 = std::f64::consts::FRAC_PI_6;
    let (s, c) = (theta.sin(), theta.cos());
    let tilt = DQuat::from_rotation_z(-theta);
    let up = DVec3::new(s, c, 0.0); // plane normal
    let down = DVec3::new(c, -s, 0.0); // down-slope direction
    let place = |w: &mut World| {
        w.add(BodyDesc {
            orientation: tilt,
            ..BodyDesc::fixed(Shape::Plane, DVec3::ZERO)
        })
        .unwrap();
        let mut d = cube(0.25, up * (0.25 - 1e-5));
        d.orientation = tilt;
        w.add(d).unwrap()
    };
    // tan 30 = 0.577: mu_s = 0.7 holds it, mu_k = 0.3 slides it with a = g (sin - mu_k cos).
    let mut stuck = World::new(WorldConfig::default());
    stuck.set_materials(table(props(0.7, 0.3, 0.0))).unwrap();
    let id = place(&mut stuck);
    run(&mut stuck, 120);
    let b = stuck.body(id).unwrap();
    assert!(
        (b.position - up * (0.25 - 1e-5)).length() < 2e-3,
        "{:?}",
        b.position
    );

    let mut slide = World::new(WorldConfig::default());
    slide.set_materials(table(props(0.35, 0.3, 0.0))).unwrap();
    let id = place(&mut slide);
    run(&mut slide, 60);
    let b = slide.body(id).unwrap();
    let t = slide.time();
    let a = 9.81 * (s - 0.3 * c);
    let travelled = (b.position - up * (0.25 - 1e-5)).dot(down);
    let exact = 0.5 * a * t * t;
    assert!(
        (travelled - exact).abs() / exact < 0.02,
        "{travelled} vs {exact}"
    );
    assert!((b.linear_velocity.dot(down) - a * t).abs() / (a * t) < 0.02);
}

fn mechanical_energy(w: &World) -> f64 {
    let g = -w.config().gravity.y;
    w.bodies()
        .iter()
        .filter(|b| b.mass > 0.0)
        .map(|b| {
            let wl = b.orientation.inverse() * b.angular_velocity;
            0.5 * b.mass * b.linear_velocity.length_squared()
                + 0.5 * wl.dot(b.inertia * wl)
                + b.mass * g * b.position.y
        })
        .sum()
}

#[test]
fn an_elastic_free_scene_never_gains_energy() {
    let mut w = World::new(WorldConfig::default());
    w.set_materials(table(props(0.6, 0.5, 0.0))).unwrap();
    floor(&mut w);
    w.add(BodyDesc::fixed(
        Shape::Box {
            half_extents: DVec3::new(2.0, 0.1, 0.1),
        },
        DVec3::new(0.0, 0.1, -1.5),
    ))
    .unwrap();
    let mut rng = Rng(11);
    for i in 0..12 {
        let pos = DVec3::new(rng.f(-1.5, 1.5), 0.6 + 0.7 * f64::from(i), rng.f(-1.0, 1.0));
        let mut d = if i % 3 == 0 {
            cube(0.25, pos)
        } else {
            sphere(0.25, 1.0, pos)
        };
        d.linear_velocity = rng.vec(-2.0, 2.0);
        d.angular_velocity = rng.vec(-3.0, 3.0);
        w.add(d).unwrap();
    }
    let start = mechanical_energy(&w);
    let mut highest = start;
    for _ in 0..600 {
        w.step();
        highest = highest.max(mechanical_energy(&w));
    }
    // The projection that removes penetration lifts a body by up to the penetration depth in a
    // later substep than the one that dissipated its impact energy, so single steps may gain a
    // little; the total never exceeds where it started.
    assert!(
        highest <= start + 1e-9,
        "energy rose from {start} to {highest}"
    );
    assert!(
        mechanical_energy(&w) < 0.5 * start,
        "ends at {}",
        mechanical_energy(&w)
    );
}

#[test]
fn contact_resolution_conserves_momentum_between_free_bodies() {
    let mut w = zero_g();
    w.set_materials(table(props(0.4, 0.3, 0.7))).unwrap();
    let mut rng = Rng(5);
    for i in 0..8u32 {
        // The corners of a cube of side 1.2 m: no initial overlap, random velocities.
        let corner = DVec3::new(f64::from(i & 1), f64::from((i >> 1) & 1), f64::from(i >> 2)) - 0.5;
        let mut d = sphere(0.3, rng.f(0.5, 2.0), corner * 1.2);
        d.linear_velocity = rng.vec(-2.0, 2.0);
        d.angular_velocity = rng.vec(-2.0, 2.0);
        w.add(d).unwrap();
    }
    let p = |w: &World| {
        w.bodies()
            .iter()
            .fold(DVec3::ZERO, |s, b| s + b.linear_velocity * b.mass)
    };
    let l = |w: &World| {
        w.bodies().iter().fold(DVec3::ZERO, |s, b| {
            s + b.position.cross(b.linear_velocity * b.mass) + b.inertia.x * b.angular_velocity
        })
    };
    let (p0, l0) = (p(&w), l(&w));
    run(&mut w, 300);
    assert!((p(&w) - p0).length() < 1e-9, "{:?}", p(&w) - p0);
    // Contact impulses are equal and opposite, so linear momentum is exact. About the origin the
    // lever arm of a sphere that sank in is `n R`, not the contact point, which leaves
    // `penetration * impulse` per impact (penetration is at most half a radius per substep, and
    // the position projection moves bodies too): bound 0.15 kg m^2/s here, measured about 0.1.
    assert!((l(&w) - l0).length() < 0.15, "{:?}", l(&w) - l0);
}

#[test]
fn fast_balls_are_stopped_by_thin_cushions() {
    for v in [10.0, 50.0, 150.0] {
        let mut w = zero_g();
        w.add(BodyDesc::fixed(
            Shape::Box {
                half_extents: DVec3::new(0.01, 0.05, 1.0),
            },
            DVec3::new(1.0, 0.0, 0.0),
        ))
        .unwrap();
        let mut d = sphere(0.028_575, 0.17, DVec3::new(0.3, 0.0, 0.0));
        d.linear_velocity = DVec3::new(v, 0.0, 0.0);
        let id = w.add(d).unwrap();
        for _ in 0..60 {
            w.step();
            assert!(
                w.body(id).unwrap().position.x < 1.0,
                "v {v} passed the cushion"
            );
        }
        assert!(w.body(id).unwrap().linear_velocity.x < 0.0, "v {v} bounced");
    }
}

/// 200 bodies in a walled box: spheres and cubes of a few materials.
fn crowd(order: &[usize]) -> World {
    let mut w = World::new(WorldConfig::default());
    let mut t = MaterialTable {
        materials: vec!["a".into(), "b".into()],
        default: PairProps {
            rolling_resistance: 0.02,
            spin_friction: 0.05,
            ..props(0.6, 0.5, 0.3)
        },
        pairs: vec![],
    };
    t.pairs.push(PairEntry {
        a: "a".into(),
        b: "b".into(),
        props: props(0.4, 0.3, 0.7),
    });
    w.set_materials(t).unwrap();
    floor(&mut w);
    for (pos, normal) in [
        (DVec3::new(-3.0, 0.0, 0.0), DVec3::X),
        (DVec3::new(3.0, 0.0, 0.0), -DVec3::X),
        (DVec3::new(0.0, 0.0, -3.0), DVec3::Z),
        (DVec3::new(0.0, 0.0, 3.0), -DVec3::Z),
    ] {
        w.add(BodyDesc {
            orientation: DQuat::from_rotation_arc(DVec3::Y, normal),
            ..BodyDesc::fixed(Shape::Plane, pos)
        })
        .unwrap();
    }
    let mut rng = Rng(2024);
    let descs: Vec<BodyDesc> = (0..200)
        .map(|i| {
            // Five by five per layer, eight layers: at most 4.5 m of fall.
            let (col, row, layer) = (i % 5, (i / 5) % 5, i / 25);
            let pos = DVec3::new(
                -2.0 + f64::from(col as u32) + rng.f(-0.1, 0.1),
                0.5 + 0.5 * (layer as f64),
                -2.0 + f64::from(row as u32) + rng.f(-0.1, 0.1),
            );
            let mut d = if i % 4 == 0 {
                cube(0.18, pos)
            } else {
                sphere(0.2, 0.5, pos)
            };
            d.material = MaterialId((i % 2) as u16);
            d.linear_velocity = rng.vec(-1.0, 1.0);
            d.angular_velocity = rng.vec(-2.0, 2.0);
            d
        })
        .collect();
    for &i in order {
        w.add(descs[i]).unwrap();
    }
    w
}

const IDENTITY_ORDER: std::ops::Range<usize> = 0..200;

#[test]
fn two_hundred_bodies_for_2000_steps_hash_identically_and_match_the_golden() {
    let order: Vec<usize> = IDENTITY_ORDER.collect();
    let (mut a, mut b) = (crowd(&order), crowd(&order));
    run(&mut a, 2000);
    run(&mut b, 2000);
    assert_eq!(a.state_hash(), b.state_hash());
    assert_eq!(a, b);
    assert_eq!(a.state_hash(), GOLDEN_CROWD, "got {:#018x}", a.state_hash());
}
const GOLDEN_CROWD: u64 = 0x80282e89d1531275;

#[test]
fn shuffling_insertion_order_is_detected_and_the_physics_stays_equivalent() {
    // Gauss-Seidel visits contacts in body-id order, so a different insertion order is a different
    // (equally valid) solution: not bit-equal, and the hash says so (ADR-0076).
    let order: Vec<usize> = IDENTITY_ORDER.collect();
    let mut shuffled = order.clone();
    let mut rng = Rng(77);
    for i in (1..shuffled.len()).rev() {
        shuffled.swap(i, (rng.u64() % (i as u64 + 1)) as usize);
    }
    let (mut a, mut b) = (crowd(&order), crowd(&shuffled));
    run(&mut a, 600);
    run(&mut b, 600);
    assert_ne!(a.state_hash(), b.state_hash());
    // Equivalent in aggregate: the crowd stays inside the walls and has lost similar energy.
    let (ea, eb) = (mechanical_energy(&a), mechanical_energy(&b));
    assert!((ea - eb).abs() / ea.abs().max(1.0) < 0.35, "{ea} vs {eb}");
    for w in [&a, &b] {
        for body in w.bodies().iter().filter(|b| b.mass > 0.0) {
            assert!(
                body.position.x.abs() < 3.0 && body.position.z.abs() < 3.0 && body.position.y > 0.0
            );
        }
    }
}
