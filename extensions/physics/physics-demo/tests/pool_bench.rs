//! GAT-03 bench: time of one fixed step of the pool world (16 balls, about 70 static boxes)
//! during the break. Recorded, not asserted: run
//! `cargo test --release -p physics-demo --test pool_bench -- --nocapture`.

use physics_demo::pool::{BREAK_SCENE, PoolGame, SceneDesc};
use std::time::Instant;

#[test]
fn step_time_of_the_break() {
    let desc = SceneDesc::from_ron(BREAK_SCENE).unwrap();
    let mut game = PoolGame::new(&desc).unwrap();
    let mut micros = Vec::new();
    let mut last = Instant::now();
    game.play(&desc.shots, |_| {
        let now = Instant::now();
        micros.push((now - last).as_secs_f64() * 1e6);
        last = now;
    })
    .unwrap();
    let n = micros.len();
    let mean = micros.iter().sum::<f64>() / n as f64;
    let busy: Vec<f64> = micros.iter().copied().take(250).collect();
    micros.sort_by(f64::total_cmp);
    println!(
        "pool break: {} bodies ({} balls), {n} steps: mean {mean:7.1} us, median {:7.1}, p99 {:7.1}, max {:7.1}; first 250 steps mean {:7.1} us",
        game.world.bodies().len(),
        game.balls.len(),
        micros[n / 2],
        micros[(n as f64 * 0.99) as usize],
        micros[n - 1],
        busy.iter().sum::<f64>() / busy.len() as f64,
    );
    assert!(n > 100, "the break ran");
}
