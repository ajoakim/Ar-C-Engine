//! Materials that behave (ADR-0091, ADR-0092): `material_demo [--scene slide|fracture|sheet]
//! [--out <dir>] [--ticks <n>] [--frames <1..24>] [--size <w>x<h>] [--script <file.rhai>]
//! [--record <trace.ron>]`, or `--verify <trace.ron>`. `slide` and `fracture` run a script on
//! the starter surface library and write a picture sheet of the run (colours from each body's
//! look, so wetness darkens and heat glows); `sheet` writes the PBR spheres of one surface at
//! several states.

use engine_sdk::Vars;
use physics_core::{BodyKind, DVec3, World, WorldConfig};
use physics_demo::{Camera, Image, render};
use physics_materials::{SurfaceLibrary, SurfaceState, Swatch, render_spheres};
use scripted_demos::{SceneTrace, ScriptedSim, SimHost, draw_world};
use std::path::Path;

const USAGE: &str = "usage: material_demo [--scene slide|fracture|sheet] [--out <dir>] [--ticks <n>] [--frames <1..24>] [--size <w>x<h>] [--script <file.rhai>] [--record <trace.ron>]\n       material_demo --verify <trace.ron>";

fn srgb(c: f32) -> u8 {
    (f64::from(c).clamp(0.0, 1.0).sqrt() * 255.0 + 0.5) as u8
}

/// The PBR sphere sheet: rows are surfaces, columns are states (dry and clean, wet, worn, hot).
fn sheet(out: &Path) -> Result<(), String> {
    let lib = SurfaceLibrary::starter();
    let dry = SurfaceState::default();
    let states = [
        dry,
        SurfaceState {
            wetness: 1.0,
            ..dry
        },
        SurfaceState { wear: 1.0, ..dry },
        SurfaceState { heat: 900.0, ..dry },
        SurfaceState { burnt: 1.0, ..dry },
    ];
    let swatches: Vec<Swatch> = lib
        .surfaces
        .iter()
        .flat_map(|s| states.iter().map(move |st| Swatch { look: s.look(st) }))
        .collect();
    let (w, h, rgb) = render_spheres(&swatches, states.len() as u32, 112);
    let path = out.join("material_sheet.png");
    Image {
        width: w,
        height: h,
        rgb,
    }
    .write_png(&path)
    .map_err(|e| e.to_string())?;
    println!(
        "wrote {} (rows: {}; columns: dry, wet, worn, hot, burnt)",
        path.display(),
        lib.surfaces
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    Ok(())
}

fn run() -> Result<(), String> {
    let (mut scene, mut out, mut ticks, mut frames, mut size) = (
        "slide".to_owned(),
        "docs/images/materials".to_owned(),
        0_u32,
        6_u32,
        (480_u32, 300_u32),
    );
    let (mut script, mut record) = (None, None);
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let v = args.next().ok_or(USAGE)?;
        match flag.as_str() {
            "--scene" => scene = v,
            "--out" => out = v,
            "--script" => script = Some(v),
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
            "--verify" => {
                let text = std::fs::read_to_string(&v).map_err(|e| format!("{v}: {e}"))?;
                let t = SceneTrace::from_ron(&text).map_err(|e| e.to_string())?;
                t.verify().map_err(|e| format!("{v}: {e}"))?;
                println!("{v}: {} steps reproduced bit for bit", t.hashes.len());
                return Ok(());
            }
            _ => return Err(USAGE.into()),
        }
    }
    let out = Path::new(&out);
    if scene == "sheet" {
        return sheet(out);
    }
    let (default_script, default_ticks, cam) = match scene.as_str() {
        "slide" => (
            "materials_slide.rhai",
            120,
            Camera {
                eye: DVec3::new(-0.5, 2.6, 1.9),
                target: DVec3::new(-0.5, 0.0, 0.0),
                tan_half_fov: 0.42,
            },
        ),
        "fracture" => (
            "materials_fracture.rhai",
            90,
            Camera {
                eye: DVec3::new(0.0, 1.5, 2.9),
                target: DVec3::new(0.0, 0.2, 0.0),
                tan_half_fov: 0.4,
            },
        ),
        _ => return Err(USAGE.into()),
    };
    let ticks = if ticks == 0 { default_ticks } else { ticks };
    let script = script.unwrap_or_else(|| {
        format!(
            "{}/assets/scripts/{default_script}",
            env!("CARGO_MANIFEST_DIR")
        )
    });
    let host = SimHost::new(World::new(WorldConfig::default()), Vars::new())
        .with_surfaces(SurfaceLibrary::starter())
        .map_err(|e| e.to_string())?;
    let mut sim = ScriptedSim::open(Path::new(&script), host, 1).map_err(|e| e.to_string())?;
    let every = (ticks / frames).max(1);
    let mut shots = Vec::new();
    for i in 0..ticks {
        // A picture of the state before tick `i` (the first is the start).
        if i % every == 0 && shots.len() < frames as usize {
            let h = sim.host.borrow();
            let draw = draw_world(&h.world, |b| {
                let Some(m) = &h.materials else {
                    return [200, 200, 200];
                };
                let (Some(s), Some(st)) = (m.surface_of(b.id), m.state(b.id)) else {
                    return [200, 200, 200];
                };
                let l = m.library().surfaces[s].look(&st);
                // Albedo lit by a fixed light; a glowing body shows the glow instead of its colour.
                let glow = l.emissive.iter().cloned().fold(0.0, f32::max).min(1.0);
                let lit = if b.kind == BodyKind::Static { 0.8 } else { 1.6 };
                [0, 1, 2].map(|k| srgb(l.albedo[k] * lit * (1.0 - glow) + l.emissive[k]))
            });
            shots.push(render(&draw, &cam, size.0, size.1));
        }
        sim.tick();
    }
    if let Some(e) = &sim.last_error {
        eprintln!("script error: {e}");
    }
    for l in &sim.log {
        println!("script: {l}");
    }
    let path = out.join(format!("materials_{scene}.png"));
    Image::sheet(&shots, 3)
        .write_png(&path)
        .map_err(|e| e.to_string())?;
    println!(
        "{} bodies, state hash {:#018x}; wrote {}",
        sim.host.borrow().world.bodies().len(),
        sim.hashes().last().copied().unwrap_or(0),
        path.display()
    );
    if let Some(p) = record {
        std::fs::write(&p, sim.trace().to_ron()).map_err(|e| format!("{p}: {e}"))?;
        println!("trace written to {p}");
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(if e.starts_with("usage") { 2 } else { 1 });
    }
}
