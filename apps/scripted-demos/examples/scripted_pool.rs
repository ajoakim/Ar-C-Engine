//! A pool game whose rules are a script (ADR-0090): `scripted_pool [--script <file.rhai>]
//! [--shots <n>] [--out <dir>] [--size <w>x<h>] [--record <file.replay.ron>] [--live]
//! [--autoplay]`, or `--verify <file.replay.ron>`.

use physics_demo::Image;
use physics_demo::live::{LiveCamera, PhysicsLive};
use physics_demo::play::PlaySession;
use physics_demo::pool::{SceneDesc, scene_camera};
use physics_demo::pool_render::render_pool;
use physics_demo::replay::Replay;
use scripted_demos::{PoolScripting, ScriptedLive};
use std::path::Path;

const USAGE: &str = "usage: scripted_pool [--script <file.rhai>] [--shots <n>] [--out <dir>] [--size <w>x<h>] [--record <file.replay.ron>] [--live] [--autoplay]\n       scripted_pool --verify <file.replay.ron>";

fn run() -> Result<(), String> {
    let mut script = format!("{}/assets/scripts/pool.rhai", env!("CARGO_MANIFEST_DIR"));
    let (mut shots, mut out, mut size) = (
        6_usize,
        "docs/images/scripting".to_owned(),
        (640_u32, 360_u32),
    );
    let (mut record, mut live, mut autoplay) = (None, false, false);
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--live" => live = true,
            "--autoplay" => autoplay = true,
            "--script" | "--shots" | "--out" | "--size" | "--record" | "--verify" => {
                let v = args.next().ok_or(USAGE)?;
                match flag.as_str() {
                    "--script" => script = v,
                    "--shots" => shots = v.parse().ok().filter(|n| *n > 0).ok_or(USAGE)?,
                    "--out" => out = v,
                    "--size" => {
                        let (w, h) = v.split_once('x').ok_or(USAGE)?;
                        size = (
                            w.parse().ok().filter(|n| *n >= 16).ok_or(USAGE)?,
                            h.parse().ok().filter(|n| *n >= 16).ok_or(USAGE)?,
                        );
                    }
                    "--record" => record = Some(v),
                    _ => {
                        let text = std::fs::read_to_string(&v).map_err(|e| format!("{v}: {e}"))?;
                        let r = Replay::from_ron(&text).map_err(|e| e.to_string())?;
                        r.verify().map_err(|e| format!("{v}: {e}"))?;
                        println!("{v}: {} steps reproduced bit for bit", r.hashes.len());
                        return Ok(());
                    }
                }
            }
            _ => return Err(USAGE.into()),
        }
    }
    let mut sc = PoolScripting::open(Path::new(&script), 30).map_err(|e| e.to_string())?;
    sc.autoplay = autoplay || !live;
    let cam = scene_camera("break");
    if live {
        let inner = PhysicsLive::play(
            &SceneDesc::default(),
            LiveCamera {
                eye: cam.eye,
                target: cam.target,
                tan_half_fov: cam.tan_half_fov,
            },
            None,
        )
        .map_err(|e| e.to_string())?;
        let app = ScriptedLive::new(inner, sc);
        return engine_sdk::run_app(
            app,
            engine_sdk::AppConfig {
                window: engine_sdk::WindowConfig {
                    title: "scripted pool".into(),
                    width: 1280,
                    height: 720,
                },
                ..Default::default()
            },
        )
        .map_err(|e| e.to_string());
    }
    let mut s = PlaySession::new(&SceneDesc::default()).map_err(|e| e.to_string())?;
    sc.attach(&mut s);
    let mut pictures: Vec<Image> = vec![render_pool(&s.game, &cam, size.0, size.1, 2)];
    for _ in 0..2_000_000 {
        for _ in 0..4 {
            s.tick();
        }
        sc.drive(&mut s);
        if s.shots().len() >= shots {
            break;
        }
    }
    pictures.push(render_pool(&s.game, &cam, size.0, size.1, 2));
    if let Some(e) = &sc.last_error {
        eprintln!("script error: {e}");
    }
    for l in &sc.log {
        println!("script: {l}");
    }
    println!("{} shots, {}", s.shots().len(), sc.status);
    let dir = Path::new(&out);
    pictures[1]
        .write_png(&dir.join("pool_scripted_end.png"))
        .map_err(|e| e.to_string())?;
    if let Some(path) = record {
        std::fs::write(&path, s.replay().to_ron()).map_err(|e| format!("{path}: {e}"))?;
        println!("trace written to {path}; `scripted_pool --verify {path}` reproduces it");
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(if e.starts_with("usage") { 2 } else { 1 });
    }
}
