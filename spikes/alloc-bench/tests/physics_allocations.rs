//! GAT-03: the physics step is allocation-stable after warm-up (ADR-0079): it still allocates
//! temporaries (about 70 per step here), but the count is flat and nothing accumulates. Sixteen nearly
//! elastic balls in a closed box in zero gravity never come to rest, so the contact count keeps
//! changing; the bytes alive must not grow and the allocation count per step must stay in a band
//! over consecutive windows (slow balls, so every step is one substep: the allocations scale with
//! the substeps and the contacts, not with time). Run with `-- --nocapture` for the numbers.

use alloc_bench::{Counting, snapshot};
use physics_core::{BodyDesc, DVec3, MaterialTable, PairProps, Shape, World, WorldConfig};

#[global_allocator]
static A: Counting = Counting;

fn world() -> World {
    let mut w = World::new(WorldConfig {
        gravity: DVec3::ZERO,
        sleep_seconds: 1e9,
        ..WorldConfig::default()
    });
    w.set_materials(MaterialTable {
        default: PairProps {
            static_friction: 0.0,
            kinetic_friction: 0.0,
            restitution: 1.0,
            restitution_fast: 1.0,
            ..PairProps::default()
        },
        ..MaterialTable::default()
    })
    .unwrap();
    // Six walls of a 2 x 1 x 1 m box.
    for (half, at) in [
        (DVec3::new(1.0, 0.1, 0.5), DVec3::new(0.0, -0.1, 0.0)),
        (DVec3::new(1.0, 0.1, 0.5), DVec3::new(0.0, 1.1, 0.0)),
        (DVec3::new(0.1, 0.6, 0.5), DVec3::new(-1.1, 0.5, 0.0)),
        (DVec3::new(0.1, 0.6, 0.5), DVec3::new(1.1, 0.5, 0.0)),
        (DVec3::new(1.2, 0.6, 0.1), DVec3::new(0.0, 0.5, -0.6)),
        (DVec3::new(1.2, 0.6, 0.1), DVec3::new(0.0, 0.5, 0.6)),
    ] {
        w.add(BodyDesc::fixed(Shape::Box { half_extents: half }, at))
            .unwrap();
    }
    for i in 0..16 {
        let (x, z) = (f64::from(i % 4) * 0.3 - 0.45, f64::from(i / 4) * 0.2 - 0.3);
        let mut b = BodyDesc::dynamic(Shape::Sphere { radius: 0.05 }, 0.17, DVec3::new(x, 0.5, z));
        b.linear_velocity = DVec3::new(
            0.3 + 0.05 * f64::from(i % 5),
            0.05 * f64::from(i % 3),
            0.25 - 0.05 * f64::from(i % 4),
        );
        w.add(b).unwrap();
    }
    w
}

#[test]
fn the_step_does_not_grow_memory_and_allocates_a_steady_amount() {
    let mut w = world();
    for _ in 0..4000 {
        w.step();
    }
    let mut per_step = Vec::new();
    let start = snapshot();
    for _ in 0..10 {
        let s0 = snapshot();
        for _ in 0..200 {
            w.step();
        }
        let s1 = snapshot();
        let vmax = w
            .bodies()
            .iter()
            .skip(6)
            .map(|b| b.linear_velocity.length())
            .fold(0.0, f64::max);
        // One substep per step needs every ball under 0.025 m per 1/60 s (1.5 m/s).
        assert!(vmax < 1.4, "vmax {vmax}");
        per_step.push((s1.allocs - s0.allocs) as f64 / 200.0);
    }
    let end = snapshot();
    println!("allocations per step in ten windows of 200: {per_step:?}");
    println!(
        "live bytes drift over 2000 steps: {} (start {}, end {})",
        end.live - start.live,
        start.live,
        end.live
    );
    // The balls kept moving the whole time (a still world would allocate trivially).
    assert!(
        w.bodies()
            .iter()
            .skip(6)
            .any(|b| b.linear_velocity.length() > 0.3)
    );
    assert!(
        (end.live - start.live).abs() < 1024,
        "live bytes grew by {}",
        end.live - start.live
    );
    let (lo, hi) = per_step
        .iter()
        .fold((f64::MAX, 0.0_f64), |(l, h), x| (l.min(*x), h.max(*x)));
    assert!(
        lo > 0.0 && hi <= 1.1 * lo,
        "allocations per step {per_step:?}"
    );
}
