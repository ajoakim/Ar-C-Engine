//! COL-01 bench: sweep-and-prune against brute force at 16 and 1,000 bodies. Prints timings;
//! run `cargo test --release -p physics-core --test broadphase_bench -- --nocapture`.

mod common;
use common::Rng;
use physics_core::{BodyDesc, Shape, World, WorldConfig, broadphase_pairs, brute_force_pairs};
use std::time::Instant;

fn scene(n: usize, side: f64) -> World {
    let mut rng = Rng(42);
    let mut w = World::new(WorldConfig::default());
    for _ in 0..n {
        let p = rng.vec(0.0, side);
        w.add(BodyDesc::dynamic(Shape::Sphere { radius: 0.5 }, 1.0, p))
            .unwrap();
    }
    w
}

fn best_of(reps: u32, mut f: impl FnMut() -> usize) -> (f64, usize) {
    let mut best = f64::INFINITY;
    let mut n = 0;
    for _ in 0..reps {
        let t = Instant::now();
        n = f();
        best = best.min(t.elapsed().as_secs_f64() * 1e6);
    }
    (best, n)
}

#[test]
fn sweep_and_prune_versus_brute_force() {
    // 16 balls on a pool table scale, 1,000 bodies in a 30 m cube (about one body per 27 m^3).
    for (n, side, reps) in [(16, 2.0, 2000), (1000, 30.0, 20)] {
        let w = scene(n, side);
        let (sap, k1) = best_of(reps, || broadphase_pairs(w.bodies()).len());
        let (brute, k2) = best_of(reps, || brute_force_pairs(w.bodies()).len());
        assert_eq!(k1, k2);
        println!("n = {n:5}: sweep-and-prune {sap:9.1} us, brute force {brute:9.1} us, {k1} pairs");
    }
}
