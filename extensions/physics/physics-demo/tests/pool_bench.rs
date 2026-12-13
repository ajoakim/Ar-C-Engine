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

/// Phase 69 bench: what a prediction costs on the racked table (16 balls, about 70 static boxes).
/// Recorded, not asserted, except that a slice is `SLICE_STEPS` steps of work.
#[test]
fn prediction_cost_on_the_rack() {
    use physics_demo::cue::CueState;
    use physics_demo::predict::{Predictor, SLICE_STEPS};
    let desc = SceneDesc::default();
    let game = PoolGame::new(&desc).unwrap();
    let mut cue = CueState::new(0);
    let mut p = Predictor::new();
    for (name, aim, power) in [
        ("break", (1.0, 0.0), 1.0),
        ("soft", (1.0, 0.02), 0.35),
        ("cushion", (0.0, 1.0), 0.8),
    ] {
        cue.aim = aim;
        cue.power = power;
        let shot = cue.shot(None);
        let t = Instant::now();
        p.start(&game, &shot, 2).unwrap();
        let start = t.elapsed().as_secs_f64() * 1e6;
        let (mut slices, mut worst) = (0, 0.0_f64);
        let t = Instant::now();
        loop {
            let s = Instant::now();
            let done = p.advance(SLICE_STEPS);
            worst = worst.max(s.elapsed().as_secs_f64() * 1e6);
            slices += 1;
            if done {
                break;
            }
        }
        let total = t.elapsed().as_secs_f64() * 1e6;
        let n = f64::from(p.prediction().steps.max(1));
        println!(
            "predict {name}: start {start:6.1} us, {} steps in {slices} slices, {total:8.1} us total ({:5.1} us/step), worst slice {worst:7.1} us, {} legs {} events",
            p.prediction().steps,
            total / n,
            p.prediction().legs.len(),
            p.prediction().events.len(),
        );
    }
}
