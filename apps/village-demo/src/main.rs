//! `village`: the demonstration village. Headless by default (`--out <dir>` writes pictures); with
//! `--live` it opens a window.
//!
//! `village [--shot <name|all>] [--out <dir>] [--size <w>x<h>] [--weather dry|wet|snow]
//! [--sun <degrees>] [--azimuth <degrees>] [--time <seconds>] [--frames <n>] [--assets <dir>] [--script <file.rhai>] [--tour <file.ron>] [--no-bump] [--tonemap aces|filmic|neutral|reinhard] [--grain <0..0.5>] [--aberration <0..0.05>] [--dof <0..12>] [--ssr <0..1>] [--pom <0..4>] [--ao <0..2>] [--bounce <0..2>] [--shafts <0..2>] [--cloud-shadow <km 0..20>] [--wind <0..2>] [--detail <0..2>] [--props <0..1>] [--procedural-textures] [--photo-assets <dir>] [--model <file.glb> [--model-yaw <degrees>] [--model-dist <metres>] [--model-max-tex <pixels>] [--model-hide <name,name>] [--model-metallic <0..1>] [--model-exposure <stops>]] [--live] [--profile] [--timer] [--no-timer] [--trace <file> [--trace-secs <s>]] [--no-cull] [--no-shadow-cache] [--no-shadow-lod] [--occlusion] [--bench <file> [--bench-frames <n>]] [--closeups <file|default>] [--street-audit] [--tour-frames <file.ron>] [--walk <file|default> [--walk-budget <ms>] [--walk-max <ms>]] [--flicker <file|default> [--flicker-max <share>] [--flicker-compare [--flicker-ss]]]`
#![allow(clippy::result_large_err)]

use std::path::{Path, PathBuf};

use engine_sdk::{AppConfig, Tonemap, WindowConfig, run_app};
use village_demo::headless::{render, write_png};
use village_demo::look::Weather;
use village_demo::scene::{Options, SHOTS, Village};

const USAGE: &str = "usage: village [--shot <name|all>] [--out <dir>] [--size <w>x<h>] [--weather dry|wet|snow] [--sun <degrees>] [--azimuth <degrees>] [--time <seconds>] [--frames <n>] [--assets <dir>] [--no-bump] [--tonemap aces|filmic|neutral|reinhard] [--grain <0..0.5>] [--aberration <0..0.05>] [--dof <0..12>] [--ssr <0..1>] [--pom <0..4>] [--ao <0..2>] [--bounce <0..2>] [--shafts <0..2>] [--cloud-shadow <km 0..20>] [--wind <0..2>] [--detail <0..2>] [--props <0..1>] [--procedural-textures] [--photo-assets <dir>] [--model <file.glb> [--model-yaw <degrees>] [--model-dist <metres>] [--model-max-tex <pixels>] [--model-hide <name,name>] [--model-metallic <0..1>] [--model-exposure <stops>]] [--live] [--profile] [--timer] [--no-timer] [--trace <file> [--trace-secs <s>]] [--no-cull] [--no-shadow-cache] [--no-shadow-lod] [--occlusion] [--bench <file> [--bench-frames <n>]] [--closeups <file|default>] [--street-audit] [--tour-frames <file.ron>] [--walk <file|default> [--walk-budget <ms>] [--walk-max <ms>]] [--flicker <file|default> [--flicker-max <share>] [--flicker-compare [--flicker-ss]]]";

fn default_model() -> village_demo::modelview::ModelOptions {
    village_demo::modelview::ModelOptions {
        path: PathBuf::new(),
        yaw_deg: 0.0,
        dist: None,
        max_tex: 2048,
        hide: Vec::new(),
        metallic: None,
        exposure_ev: 0.0,
    }
}

fn args_have_sun() -> bool {
    args_have("--sun")
}

fn args_have(flag: &str) -> bool {
    std::env::args().any(|a| a == flag)
}

fn run() -> Result<(), String> {
    let mut opts = Options::default();
    let (mut out, mut all, mut frames, mut live) =
        (PathBuf::from("docs/images/village"), false, 3_u32, false);
    let mut model: Option<village_demo::modelview::ModelOptions> = None;
    let mut shot_given = false;
    let (mut bench, mut bench_frames): (Option<PathBuf>, u32) = (None, 3000);
    let mut closeups: Option<PathBuf> = None;
    let mut tour_frames: Option<PathBuf> = None;
    let (mut walk, mut walk_budget, mut walk_max): (Option<PathBuf>, f64, Option<f64>) =
        (None, 1000.0 / 60.0, None);
    let (mut flicker, mut flicker_max): (Option<PathBuf>, Option<f32>) = (None, None);
    let (mut flicker_compare, mut flicker_ss) = (false, false);
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        if flag == "--live" {
            live = true;
            continue;
        }
        if flag == "--timer" {
            opts.timer_shot = true;
            continue;
        }
        if flag == "--no-timer" {
            opts.timer = false;
            continue;
        }
        if flag == "--profile" {
            opts.profile = true;
            continue;
        }
        if flag == "--no-cull" {
            opts.cull = false;
            continue;
        }
        if flag == "--no-shadow-cache" {
            opts.shadow_cache = false;
            continue;
        }
        if flag == "--flicker-ss" {
            flicker_ss = true;
            continue;
        }
        if flag == "--street-audit" {
            // CPU only: no window, no adapter.
            let (text, n) = village_demo::qa::street_audit();
            print!("{text}");
            return if n == 0 {
                Ok(())
            } else {
                Err(format!("the street audit has {n} blocker(s)"))
            };
        }
        if flag == "--flicker-compare" {
            flicker_compare = true;
            continue;
        }
        if flag == "--no-shadow-lod" {
            opts.shadow_lod = false;
            continue;
        }
        if flag == "--occlusion" {
            opts.occlusion = true;
            continue;
        }
        if flag == "--no-bump" {
            opts.bump = false;
            continue;
        }
        if flag == "--procedural-textures" {
            opts.photo = None;
            continue;
        }
        let v = args.next().ok_or(USAGE)?;
        match flag.as_str() {
            "--shot" if v == "all" => all = true,
            "--shot" => {
                opts.shot = v;
                shot_given = true;
            }
            "--model" => {
                model = Some(village_demo::modelview::ModelOptions {
                    path: PathBuf::from(v),
                    ..model.take().unwrap_or_else(default_model)
                });
            }
            "--model-yaw" => {
                model.get_or_insert_with(default_model).yaw_deg = v
                    .parse()
                    .ok()
                    .filter(|d: &f32| d.is_finite())
                    .ok_or(USAGE)?;
            }
            "--model-dist" => {
                model.get_or_insert_with(default_model).dist = Some(
                    v.parse()
                        .ok()
                        .filter(|d: &f32| d.is_finite() && *d > 0.0)
                        .ok_or(USAGE)?,
                );
            }
            "--model-hide" => {
                model.get_or_insert_with(default_model).hide = v
                    .split(',')
                    .filter(|t| !t.is_empty())
                    .map(str::to_owned)
                    .collect();
            }
            "--model-metallic" => {
                model.get_or_insert_with(default_model).metallic = Some(
                    v.parse()
                        .ok()
                        .filter(|m: &f32| (0.0..=1.0).contains(m))
                        .ok_or(USAGE)?,
                );
            }
            "--model-exposure" => {
                model.get_or_insert_with(default_model).exposure_ev = v
                    .parse()
                    .ok()
                    .filter(|e: &f32| (-8.0..=8.0).contains(e))
                    .ok_or(USAGE)?;
            }
            "--model-max-tex" => {
                model.get_or_insert_with(default_model).max_tex = v
                    .parse()
                    .ok()
                    .filter(|n| (16..=16_384).contains(n))
                    .ok_or(USAGE)?;
            }
            "--out" => out = PathBuf::from(v),
            "--closeups" => {
                closeups = Some(if v == "default" {
                    village_demo::qa::default_set()
                } else {
                    PathBuf::from(v)
                });
            }
            "--tour-frames" => tour_frames = Some(PathBuf::from(v)),
            "--walk" => {
                walk = Some(if v == "default" {
                    village_demo::qa::default_walk()
                } else {
                    PathBuf::from(v)
                });
            }
            "--walk-budget" => {
                walk_budget = v.parse().ok().filter(|b: &f64| *b > 0.0).ok_or(USAGE)?;
            }
            "--walk-max" => {
                walk_max = Some(v.parse().ok().filter(|b: &f64| *b > 0.0).ok_or(USAGE)?)
            }
            "--flicker" => {
                flicker = Some(if v == "default" {
                    village_demo::flicker::default_path()
                } else {
                    PathBuf::from(v)
                });
            }
            "--flicker-max" => {
                flicker_max = Some(v.parse().ok().filter(|b: &f32| *b >= 0.0).ok_or(USAGE)?)
            }
            "--bench" => bench = Some(PathBuf::from(v)),
            "--bench-frames" => bench_frames = v.parse().ok().filter(|n| *n >= 1).ok_or(USAGE)?,
            "--size" => {
                let (w, h) = v.split_once('x').ok_or(USAGE)?;
                opts.size = (
                    w.parse().ok().filter(|n| *n >= 64).ok_or(USAGE)?,
                    h.parse().ok().filter(|n| *n >= 64).ok_or(USAGE)?,
                );
            }
            "--weather" => opts.weather = Weather::parse(&v).ok_or(USAGE)?,
            "--sun" => {
                opts.sun_deg = v
                    .parse()
                    .ok()
                    .filter(|d: &f32| (-6.0..=60.0).contains(d))
                    .ok_or(USAGE)?
            }
            "--azimuth" => {
                opts.azimuth_deg = v
                    .parse()
                    .ok()
                    .filter(|d: &f32| d.is_finite())
                    .ok_or(USAGE)?
            }
            "--time" => {
                opts.start_s = v
                    .parse()
                    .ok()
                    .filter(|t: &f32| t.is_finite() && *t >= 0.0)
                    .ok_or(USAGE)?
            }
            "--frames" => frames = v.parse().ok().filter(|n| *n >= 1).ok_or(USAGE)?,
            "--tonemap" => {
                opts.tonemap = match v.as_str() {
                    "aces" => Tonemap::Aces,
                    "filmic" => Tonemap::Filmic,
                    "neutral" => Tonemap::Neutral,
                    "reinhard" => Tonemap::Reinhard,
                    _ => return Err(USAGE.into()),
                }
            }
            "--grain" => {
                opts.grain = v
                    .parse()
                    .ok()
                    .filter(|g| (0.0..=0.5).contains(g))
                    .ok_or(USAGE)?;
            }
            "--dof" => {
                opts.dof = v
                    .parse()
                    .ok()
                    .filter(|g| (0.0..=12.0).contains(g))
                    .ok_or(USAGE)?;
            }
            "--pom" => {
                opts.pom = v
                    .parse()
                    .ok()
                    .filter(|g| (0.0..=4.0).contains(g))
                    .ok_or(USAGE)?;
            }
            "--ao" => {
                opts.ao = v
                    .parse()
                    .ok()
                    .filter(|g| (0.0..=2.0).contains(g))
                    .ok_or(USAGE)?;
            }
            "--bounce" => {
                opts.bounce = v
                    .parse()
                    .ok()
                    .filter(|g| (0.0..=2.0).contains(g))
                    .ok_or(USAGE)?;
            }
            "--ssr" => {
                opts.ssr = v
                    .parse()
                    .ok()
                    .filter(|g| (0.0..=1.0).contains(g))
                    .ok_or(USAGE)?;
            }
            "--props" => {
                opts.props = v
                    .parse()
                    .ok()
                    .filter(|g| (0.0..=1.0).contains(g))
                    .ok_or(USAGE)?;
            }
            "--shafts" => {
                opts.shafts = v
                    .parse()
                    .ok()
                    .filter(|g| (0.0..=2.0).contains(g))
                    .ok_or(USAGE)?;
            }
            "--detail" => {
                opts.detail = v
                    .parse()
                    .ok()
                    .filter(|g| (0.0..=2.0).contains(g))
                    .ok_or(USAGE)?;
            }
            "--wind" => {
                opts.wind = v
                    .parse()
                    .ok()
                    .filter(|g| (0.0..=2.0).contains(g))
                    .ok_or(USAGE)?;
            }
            "--cloud-shadow" => {
                opts.cloud_shadow_km = v
                    .parse()
                    .ok()
                    .filter(|g| (0.0..=20.0).contains(g))
                    .ok_or(USAGE)?;
            }
            "--aberration" => {
                opts.aberration = v
                    .parse()
                    .ok()
                    .filter(|g| (0.0..=0.05).contains(g))
                    .ok_or(USAGE)?;
            }
            "--assets" => opts.assets = PathBuf::from(v),
            "--photo-assets" => opts.photo = Some(PathBuf::from(v)),
            "--script" => opts.script = PathBuf::from(v),
            "--tour" => {
                opts.tour = Some(if v == "default" {
                    village_demo::tour::street_tour()
                } else {
                    PathBuf::from(v)
                })
            }
            "--trace" => opts.trace = Some(PathBuf::from(v)),
            "--trace-secs" => {
                opts.trace_secs = Some(v.parse().ok().filter(|s: &f64| *s > 0.0).ok_or(USAGE)?)
            }
            _ => return Err(USAGE.into()),
        }
    }
    if let Some(path) = flicker {
        // Fly the slow path and fail when the share of flickering pixels is over `--flicker-max`.
        let frames = args_have("--bench-frames").then_some(bench_frames);
        if flicker_compare {
            let r = village_demo::flicker::compare(opts, &path, frames, Some(&out), flicker_ss)
                .map_err(|e| e.to_string())?;
            print!("{}", r.text);
            return match flicker_max {
                Some(max) if r.worst_diff > max => Err(format!(
                    "the worst pass differs from the reference by {:.4}, over the {max} limit",
                    r.worst_diff
                )),
                _ => Ok(()),
            };
        }
        let r = village_demo::flicker::flicker(opts, &path, frames, Some(&out))
            .map_err(|e| e.to_string())?;
        print!("{}", r.text);
        if let Some(max) = flicker_max
            && r.worst_pass > max
        {
            return Err(format!(
                "the worst pass has a flicker share {:.4}, over the {max} limit",
                r.worst_pass
            ));
        }
        return Ok(());
    }
    if let Some(path) = walk {
        // Walk the path offscreen and fail when the worst frame (p99 and max of the larger of the
        // CPU and GPU time) is over `--walk-max`.
        let frames = args_have("--bench-frames").then_some(bench_frames);
        let r = village_demo::bench::walk(opts, &path, frames, walk_budget)
            .map_err(|e| e.to_string())?;
        print!("{}", r.text);
        if let Some(max) = walk_max
            && (r.frame.max > max || r.cpu.max > max)
        {
            return Err(format!(
                "the walk has a frame of {:.1} ms (cpu {:.1}), over the {max} ms limit",
                r.frame.max, r.cpu.max
            ));
        }
        return Ok(());
    }
    if let Some(path) = tour_frames {
        // One picture at every key of a walk file, in one session (the acceptance walk).
        let tour = village_demo::tour::Tour::load(&path)?;
        let poses = village_demo::qa::tour_poses(&tour);
        let pictures = village_demo::headless::render_poses(opts, &poses, frames, 1.0 / 60.0)
            .map_err(|e| e.to_string())?;
        for (name, frame) in pictures {
            let file = out.join(format!("{name}.png"));
            write_png(Path::new(&file), &frame)?;
            println!("{}", file.display());
        }
        return Ok(());
    }
    if let Some(path) = closeups {
        // Every subject at 0.5, 2 and 10 m and the free views, in one session.
        let set = village_demo::qa::CloseupSet::load(&path)?;
        let pictures = village_demo::headless::render_poses(opts, &set.poses(), frames, 1.0 / 60.0)
            .map_err(|e| e.to_string())?;
        for (name, frame) in pictures {
            let file = out.join(format!("{name}.png"));
            write_png(Path::new(&file), &frame)?;
            println!("{}", file.display());
        }
        return Ok(());
    }
    if let Some(path) = bench {
        let text =
            village_demo::bench::run_to(opts, bench_frames, &path).map_err(|e| e.to_string())?;
        println!(
            "{text}
written to {}",
            path.display()
        );
        return Ok(());
    }
    if let Some(m) = model {
        if m.path.as_os_str().is_empty() {
            return Err(USAGE.into());
        }
        // A model is judged by day unless the sun is given; the village's default is the blue hour.
        if !args_have_sun() {
            opts.sun_deg = 38.0;
        }
        let name = if shot_given {
            opts.shot.clone()
        } else {
            m.path
                .file_stem()
                .map_or("model".into(), |s| s.to_string_lossy().into_owned())
        };
        let (frame, tris) = village_demo::modelview::render_model(m, opts, frames)?;
        let path = out.join(format!("{name}.png"));
        write_png(Path::new(&path), &frame)?;
        println!(
            "{} ({}x{}, {tris} triangles)",
            path.display(),
            frame.size.0,
            frame.size.1
        );
        return Ok(());
    }
    if live {
        opts.live_window = true;
        let config = AppConfig {
            window: WindowConfig {
                title: "village".into(),
                width: opts.size.0,
                height: opts.size.1,
            },
            // A profile is read against the real frame time, so it must not wait for the vsync.
            present: engine_sdk::PresentConfig {
                mode: if opts.profile {
                    engine_sdk::PresentModeSetting::Immediate
                } else {
                    engine_sdk::PresentModeSetting::default()
                },
                ..engine_sdk::PresentConfig::default()
            },
            ..AppConfig::default()
        };
        return run_app(Village::live(opts), config).map_err(|e| e.to_string());
    }
    if let Some(path) = opts.tour.clone() {
        // One picture at every key of the tour.
        let tour = village_demo::tour::Tour::load(&path)?;
        for (i, k) in tour.keys.iter().enumerate() {
            let o = Options {
                start_s: k.t as f32,
                ..opts.clone()
            };
            let (_, frame) = render(o, frames, 1.0 / 60.0).map_err(|e| e.to_string())?;
            let file = out.join(format!("tour_{i:02}.png"));
            write_png(Path::new(&file), &frame)?;
            println!("{} (key {i} at {} s)", file.display(), k.t);
        }
        return Ok(());
    }
    let shots: Vec<String> = if all {
        SHOTS.iter().map(|s| (*s).to_owned()).collect()
    } else {
        vec![opts.shot.clone()]
    };
    for s in shots {
        let o = Options {
            shot: s.clone(),
            ..opts.clone()
        };
        let (_, frame) = render(o, frames, 1.0 / 60.0).map_err(|e| e.to_string())?;
        let path = out.join(format!("{s}.png"));
        write_png(Path::new(&path), &frame)?;
        println!(
            "{} ({}x{}{})",
            path.display(),
            frame.size.0,
            frame.size.1,
            if frame.software {
                ", software adapter"
            } else {
                ""
            }
        );
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(if e.starts_with("usage") { 2 } else { 1 });
    }
}
