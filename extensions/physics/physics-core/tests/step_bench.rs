//! GAT-03 bench: time of `World::step` for 1,000 bodies (and for 16 as a floor). Recorded, not
//! asserted: run `cargo test --release -p physics-core --test step_bench -- --nocapture` (CI does
//! in a release step). The only asserts are about the scene being what the numbers say it is.

mod common;
use common::Rng;
use physics_core::{BodyDesc, DVec3, MaterialTable, PairProps, Shape, World, WorldConfig};
use std::time::Instant;

/// `n` spheres dropped into an open box, so the first steps are free fall and then a pile forms.
fn pile(n: usize) -> World {
    let mut w = World::new(WorldConfig::default());
    w.set_materials(MaterialTable {
        default: PairProps {
            static_friction: 0.5,
            kinetic_friction: 0.4,
            restitution: 0.3,
            restitution_fast: 0.3,
            ..PairProps::default()
        },
        ..MaterialTable::default()
    })
    .unwrap();
    // A 2 x 2 m floor: 64 spheres per layer, so 1,000 bodies stand 16 layers (4 m) tall.
    let side = 1.0;
    w.add(BodyDesc::fixed(
        Shape::Box {
            half_extents: DVec3::new(side, 0.1, side),
        },
        DVec3::new(0.0, -0.1, 0.0),
    ))
    .unwrap();
    for (half, at) in [
        (
            DVec3::new(0.1, 3.0, side),
            DVec3::new(-side - 0.1, 3.0, 0.0),
        ),
        (DVec3::new(0.1, 3.0, side), DVec3::new(side + 0.1, 3.0, 0.0)),
        (
            DVec3::new(side, 3.0, 0.1),
            DVec3::new(0.0, 3.0, -side - 0.1),
        ),
        (DVec3::new(side, 3.0, 0.1), DVec3::new(0.0, 3.0, side + 0.1)),
    ] {
        w.add(BodyDesc::fixed(Shape::Box { half_extents: half }, at))
            .unwrap();
    }
    let mut rng = Rng(7);
    let per_layer = ((side * 2.0 / 0.25) as usize).pow(2).max(1);
    for i in 0..n {
        let (layer, k) = (i / per_layer, i % per_layer);
        let row = ((side * 2.0 / 0.25) as usize).max(1);
        let (x, z) = (
            (k % row) as f64 * 0.25 - side + 0.15,
            (k / row) as f64 * 0.25 - side + 0.15,
        );
        let y = 0.5 + layer as f64 * 0.25 + rng.f(0.0, 0.02);
        w.add(BodyDesc::dynamic(
            Shape::Sphere { radius: 0.1 },
            1.0,
            DVec3::new(x, y, z),
        ))
        .unwrap();
    }
    w
}

fn measure(n: usize, steps: usize) {
    let mut w = pile(n);
    let mut micros = Vec::with_capacity(steps);
    let mut all_asleep_at = None;
    for i in 0..steps {
        let t = Instant::now();
        w.step();
        micros.push(t.elapsed().as_secs_f64() * 1e6);
        if all_asleep_at.is_none() && w.bodies().iter().all(|b| b.asleep || b.mass == 0.0) {
            all_asleep_at = Some(i + 1);
        }
    }
    // The busy part: until everything slept (or the whole run).
    let busy = &micros[..all_asleep_at.unwrap_or(steps)];
    println!(
        "{n:5} dynamic bodies: {} busy steps, mean {:9.1} us",
        busy.len(),
        busy.iter().sum::<f64>() / busy.len() as f64
    );
    let mean = micros.iter().sum::<f64>() / steps as f64;
    micros.sort_by(f64::total_cmp);
    let pct = |p: f64| micros[((steps - 1) as f64 * p) as usize];
    println!(
        "{n:5} dynamic bodies, {steps} steps: mean {mean:9.1} us, median {:9.1}, p99 {:9.1}, max {:9.1} (sleeping at the end: {})",
        pct(0.5),
        pct(0.99),
        micros[steps - 1],
        w.bodies().iter().filter(|b| b.asleep).count()
    );
    // The scene is real: nothing fell out of the box.
    assert!(
        w.bodies().iter().all(|b| b.position.y > -0.5),
        "a body fell through"
    );
}

#[test]
fn step_time_for_16_and_1000_bodies() {
    measure(16, 300);
    measure(1000, 240);
}
