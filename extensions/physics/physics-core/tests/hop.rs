//! HOP-01: a ball set down a few millimetres above the floor never rises above where it started
//! (ADR-0094). Before the fix the speculative restitution counted a substep of gravity in the
//! approach speed, so a ball released 1 to 5 mm up hopped higher than it fell.

use physics_core::{BodyDesc, DVec3, MaterialTable, PairProps, Shape, World, WorldConfig};

const R: f64 = 0.028_575;

fn world(e: f64) -> World {
    let mut w = World::new(WorldConfig {
        sleep_seconds: 1e9,
        ..WorldConfig::default()
    });
    w.set_materials(MaterialTable {
        default: PairProps {
            restitution: e,
            restitution_fast: e,
            ..PairProps::default()
        },
        ..MaterialTable::default()
    })
    .unwrap();
    w.add(BodyDesc::fixed(Shape::Plane, DVec3::ZERO)).unwrap();
    w
}

/// Highest the ball centre gets above its start after the first contact, for a drop of `h` m.
fn rise(h: f64, e: f64) -> f64 {
    let mut w = world(e);
    let id = w
        .add(BodyDesc::dynamic(
            Shape::Sphere { radius: R },
            0.17,
            DVec3::new(0.0, R + h, 0.0),
        ))
        .unwrap();
    let mut best = f64::MIN;
    let mut hit = false;
    for _ in 0..120 {
        w.step();
        let b = w.body(id).unwrap();
        hit |= b.linear_velocity.y >= 0.0;
        if hit {
            best = best.max(b.position.y - (R + h));
        }
    }
    best
}

#[test]
fn small_drops_do_not_gain_height() {
    let mut worst = f64::MIN;
    for e in [0.3, 0.8, 0.95] {
        for mm in [0.5, 1.0, 2.0, 3.0, 5.0, 8.0, 12.0, 20.0, 50.0] {
            let r = rise(mm * 1e-3, e);
            eprintln!("e={e} drop={mm}mm rise={:.3}mm", r * 1e3);
            worst = worst.max(r);
        }
    }
    assert!(worst <= 1e-6, "ball gained {worst} m");
}

/// A real drop still bounces: from half a metre a restitution 0.8 ball comes back up high (the
/// step's own energy loss at 60 Hz keeps it below e^2 of the drop).
#[test]
fn a_real_drop_still_bounces() {
    let h = 0.5;
    let mut w = world(0.8);
    let id = w
        .add(BodyDesc::dynamic(
            Shape::Sphere { radius: R },
            0.17,
            DVec3::new(0.0, R + h, 0.0),
        ))
        .unwrap();
    let (mut bounced, mut top) = (false, 0.0_f64);
    for _ in 0..120 {
        w.step();
        let b = w.body(id).unwrap();
        bounced |= b.linear_velocity.y > 0.5;
        if bounced {
            top = top.max(b.position.y - R);
        }
    }
    assert!(top > 0.15 * h && top < h, "rebound top {top}");
}
