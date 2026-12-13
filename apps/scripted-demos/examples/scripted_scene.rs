//! Runs a scene script against the physics world and writes pictures: `scripted_scene [--script
//! <file.rhai>] [--out <dir>] [--ticks <n>] [--frames <1..24>] [--size <w>x<h>] [--record
//! <trace.ron>]`, or `--verify <trace.ron>` (ADR-0089).

use engine_sdk::{VarDef, Vars};
use physics_core::{DVec3, World, WorldConfig};
use physics_demo::{Camera, Image, render};
use scripted_demos::{SceneTrace, ScriptedSim, SimHost, default_color, draw_world};
use std::path::Path;

const USAGE: &str = "usage: scripted_scene [--script <file.rhai>] [--out <dir>] [--ticks <n>] [--frames <1..24>] [--size <w>x<h>] [--record <trace.ron>]\n       scripted_scene --verify <trace.ron>";

fn run() -> Result<(), String> {
    let mut script = format!("{}/assets/scripts/scene.rhai", env!("CARGO_MANIFEST_DIR"));
    let (mut out, mut ticks, mut frames, mut size) = (
        "docs/images/scripting".to_owned(),
        600_u32,
        6_u32,
        (480_u32, 300_u32),
    );
    let (mut record, mut verify) = (None, None);
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let v = args.next().ok_or(USAGE)?;
        match flag.as_str() {
            "--script" => script = v,
            "--out" => out = v,
            "--ticks" => ticks = v.parse().ok().filter(|n| *n > 0).ok_or(USAGE)?,
            "--frames" => {
                frames = v
                    .parse()
                    .ok()
                    .filter(|n| (1..=24).contains(n))
                    .ok_or(USAGE)?
            }
            "--size" => {
                let (w, h) = v.split_once('x').ok_or(USAGE)?;
                size = (
                    w.parse().ok().filter(|n| *n >= 16).ok_or(USAGE)?,
                    h.parse().ok().filter(|n| *n >= 16).ok_or(USAGE)?,
                );
            }
            "--record" => record = Some(v),
            "--verify" => verify = Some(v),
            _ => return Err(USAGE.into()),
        }
    }
    if let Some(path) = verify {
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
        let t = SceneTrace::from_ron(&text).map_err(|e| e.to_string())?;
        t.verify().map_err(|e| format!("{path}: {e}"))?;
        println!("{path}: {} steps reproduced bit for bit", t.hashes.len());
        return Ok(());
    }
    let mut vars = Vars::new();
    vars.register(VarDef::int(
        "scene.spawn_every",
        "ticks between spawns",
        30,
        1,
        600,
    ))
    .map_err(|e| e.to_string())?;
    let host = SimHost::new(World::new(WorldConfig::default()), vars);
    let mut sim = ScriptedSim::open(Path::new(&script), host, 1).map_err(|e| e.to_string())?;
    let cam = Camera {
        eye: DVec3::new(2.3, 1.7, 2.9),
        target: DVec3::new(0.0, 0.5, 0.0),
        tan_half_fov: 0.36,
    };
    let every = (ticks / frames).max(1);
    let mut shots = Vec::new();
    for i in 1..=ticks {
        sim.tick();
        if i % every == 0 && shots.len() < frames as usize {
            let draw = draw_world(&sim.host.borrow().world, |b| match b.kind {
                physics_core::BodyKind::Static if b.position.y < 0.0 => [88, 96, 110],
                physics_core::BodyKind::Static => [176, 138, 92],
                physics_core::BodyKind::Dynamic => default_color(b),
            });
            shots.push(render(&draw, &cam, size.0, size.1));
        }
    }
    if let Some(e) = &sim.last_error {
        eprintln!("script error: {e}");
    }
    for l in &sim.log {
        println!("script: {l}");
    }
    let dir = Path::new(&out);
    Image::sheet(&shots, 3)
        .write_png(&dir.join("scene_sheet.png"))
        .map_err(|e| e.to_string())?;
    println!(
        "{} bodies after {ticks} ticks, state hash {:#018x}; wrote {}",
        sim.host.borrow().world.bodies().len(),
        sim.hashes().last().copied().unwrap_or(0),
        dir.join("scene_sheet.png").display()
    );
    if let Some(path) = record {
        std::fs::write(&path, sim.trace().to_ron()).map_err(|e| format!("{path}: {e}"))?;
        println!("trace written to {path}");
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(if e.starts_with("usage") { 2 } else { 1 });
    }
}
