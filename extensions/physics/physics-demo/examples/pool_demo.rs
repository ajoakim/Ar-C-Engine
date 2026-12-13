//! Writes the pool pictures: `pool_demo [--scene break|spin|pocket|<file.ron>] [--out <dir>]
//! [--frames <n>] [--every <steps>] [--size <w>x<h>] [--seed <n>]`.

use physics_demo::pool::{PoolGame, SceneDesc};
use physics_demo::pool_render::pool_frames;
use physics_demo::{Image, pool};

const USAGE: &str = "usage: pool_demo [--scene break|spin|pocket|<file.ron>] [--out <dir>] [--frames <1..60>] [--every <steps>] [--size <w>x<h>] [--seed <n>] [--camera <ex,ey,ez,tx,ty,tz,fov>] [--live] [--aim] [--save-session <file.replay.ron>] [--predict <0|1|2>] [--record <file.replay.ron>]
       pool_demo --verify <file.replay.ron>";
// With `--live` a window opens instead (Space plays the next shot, Enter resets, Esc quits).
// With `--aim` the window is played with a cue (ADR-0082) and `--save-session` writes the shots played;
// `--predict` sets how many interactions of the shot are drawn ahead (ADR-0086).

fn scene_text(name: &str) -> Result<String, String> {
    match name {
        "break" => Ok(pool::BREAK_SCENE.to_owned()),
        "spin" => Ok(pool::SPIN_SCENE.to_owned()),
        "pocket" => Ok(pool::POCKET_SCENE.to_owned()),
        path => std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}")),
    }
}

fn verify(path: &str) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let replay = physics_demo::replay::Replay::from_ron(&text).map_err(|e| e.to_string())?;
    replay.verify().map_err(|e| format!("{path}: {e}"))?;
    println!(
        "{path}: {} steps reproduced bit for bit",
        replay.hashes.len()
    );
    Ok(())
}

fn run() -> Result<(), String> {
    let (mut scene, mut out) = ("break".to_owned(), "docs/images/physics/pool".to_owned());
    let (mut frames, mut every, mut size, mut seed) = (12_u32, 20_u32, (640_u32, 360_u32), None);
    let mut camera = None;
    let mut live = false;
    let mut aim = false;
    let mut save = None;
    let mut predict = 2_u8;
    let mut record = None;
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        if flag == "--live" {
            live = true;
            continue;
        }
        if flag == "--aim" {
            aim = true;
            continue;
        }
        let value = args.next().ok_or(USAGE)?;
        match flag.as_str() {
            "--scene" => scene = value,
            "--out" => out = value,
            "--frames" => {
                frames = value
                    .parse()
                    .ok()
                    .filter(|n| (1..=60).contains(n))
                    .ok_or(USAGE)?;
            }
            "--every" => every = value.parse().ok().filter(|n| *n > 0).ok_or(USAGE)?,
            "--size" => {
                let (w, h) = value.split_once('x').ok_or(USAGE)?;
                size = (
                    w.parse().ok().filter(|n| *n >= 16).ok_or(USAGE)?,
                    h.parse().ok().filter(|n| *n >= 16).ok_or(USAGE)?,
                );
            }
            "--camera" => {
                let v: Vec<f64> = value.split(',').filter_map(|p| p.parse().ok()).collect();
                if v.len() != 7 || v[6] <= 0.0 {
                    return Err(USAGE.to_owned());
                }
                camera = Some(physics_demo::Camera {
                    eye: physics_core::DVec3::new(v[0], v[1], v[2]),
                    target: physics_core::DVec3::new(v[3], v[4], v[5]),
                    tan_half_fov: v[6],
                });
            }
            "--record" => record = Some(value),
            "--predict" => predict = value.parse().ok().filter(|n| *n <= 2).ok_or(USAGE)?,
            "--save-session" => save = Some(std::path::PathBuf::from(value)),
            "--verify" => return verify(&value),
            "--seed" => seed = Some(value.parse::<u64>().map_err(|_| USAGE)?),
            _ => return Err(USAGE.to_owned()),
        }
    }
    let text = scene_text(&scene)?;
    // A saved session is a scene too: its table and layout (and, played, its shots).
    let mut desc = match SceneDesc::from_ron(&text) {
        Ok(d) => d,
        Err(e) => physics_demo::replay::Replay::from_ron(&text)
            .map(|r| r.scene)
            .map_err(|_| e.to_string())?,
    };
    if let Some(s) = seed {
        desc.seed = s;
    }
    if let Some(path) = record {
        let r = physics_demo::replay::record(&desc).map_err(|e| e.to_string())?;
        std::fs::write(&path, r.to_ron()).map_err(|e| format!("{path}: {e}"))?;
        println!(
            "recorded {} steps, {} pocketed, to {path}",
            r.hashes.len(),
            r.pocketed.len()
        );
        return Ok(());
    }
    let mut game = PoolGame::new(&desc).map_err(|e| e.to_string())?;
    let cam = camera.unwrap_or_else(|| pool::scene_camera(&scene));
    if aim {
        return physics_demo::live::run_play_window(&desc, &cam, save, predict)
            .map_err(|e| e.to_string());
    }
    if live {
        return physics_demo::live::run_pool_window(game, desc.shots, &cam)
            .map_err(|e| e.to_string());
    }
    let images = pool_frames(&mut game, &desc.shots, &cam, frames, every, size, 2)
        .map_err(|e| e.to_string())?;
    let dir = std::path::Path::new(&out).join(&scene);
    let mut files = vec![("sheet.png".to_owned(), Image::sheet(&images, 3.min(frames)))];
    files.push(("first.png".to_owned(), images[0].clone()));
    for (i, f) in images.into_iter().enumerate() {
        files.push((format!("frame_{i:03}.png"), f));
    }
    for (name, image) in files {
        let path = dir.join(name);
        image.write_png(&path).map_err(|e| e.to_string())?;
        println!("wrote {}", path.display());
    }
    println!(
        "pocketed: {:?}",
        game.balls
            .iter()
            .zip(&game.pocketed)
            .filter_map(|(b, p)| p.map(|p| (b.0, p.pocket, p.step)))
            .collect::<Vec<_>>()
    );
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("pool_demo: {e}");
        std::process::exit(2);
    }
}
