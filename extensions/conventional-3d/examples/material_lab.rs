//! Material lab: renders lit spheres on black to a PNG, on the CPU by default (no window, no GPU),
//! with the WGSL PBR pass behind `--gpu`, or in a window with `--live`.
//!
//! `material_lab --sheet <file.sheet.ron> --out <file.png> [--materials <dir>] [--gpu]`
//! `material_lab --material <name> --out <file.png> [--size <px>] [--materials <dir>] [--gpu]`
//! `material_lab --sheet matrix --out <file.png> [--gpu]` renders the built-in metallic x roughness
//! matrix (11 x 6 beige spheres, roughness 1.0 to 0.0 left to right, metallic 1.0 to 0.0 top to
//! bottom) and `--sheet all` the built-in sheet of 99 procedural materials with name labels
//! (ADR-0155); neither needs a file or a material folder.
//! `material_lab --live [--sheet <file.sheet.ron> | --material <name>] [--materials <dir>] [--gpu]`
//! `--threads <n>` sets the CPU render threads (default 0 = all cores; 1 = the calling thread; the
//! image is identical for any value).
//! `--filter <bilinear|trilinear>` and `--environment <off|studio|daylight>` override the sheet's
//! texture filtering (mip maps) and image-based lighting.
//! `--depth <standard|deep|displace>`, `--self-shadow <on|off>`, `--projection <latlong|sinusoidal>`,
//! `--auto-exposure <on|off>` and `--anti-tile <on|off>` (hex-tiled fetches, ADR-0150) override the sheet's relief depth, height-field self-shadowing,
//! sphere texture layout and metered exposure (ADR-0071).
//! `--preset <studio|photo-rim|overcast>` replaces the sheet's camera, lights, sky, ambient and
//! exposure by a named rig; `--labels <off|name|source>` draws the material name (and source) under
//! every sphere (both are also `lab.preset` and `lab.labels` live).
//! Exit codes: 0 success, 1 failure (bad sheet, material, adapter or write error), 2 usage error.
//! `--gpu` never falls back to the CPU: without an adapter that can run compute it fails.
//! Live keys: Up/Down sheet, Left/Right material, P preset, Enter labels, Space CPU/GPU, Esc quit;
//! `ARC_VARS` sets `lab.sheet`, `lab.material`, `lab.preset`, `lab.labels`, `lab.gpu`,
//! `lab.threads`, `lab.filter`, `lab.environment`, `lab.depth`, `lab.self_shadow`,
//! `lab.projection`, `lab.auto_exposure`, `lab.exposure`, `lab.ambient` at start.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use conventional_3d::lab::{self, FilterMode, LabError, LabelMode, Sheet};
use conventional_3d::lab_env::EnvMode;
use conventional_3d::lab_gpu::{GpuSheet, STORAGE_BUFFERS};
use conventional_3d::lab_live::{LabViewConfig, LabViewer};
use conventional_3d::lab_sheets;
use engine_sdk::{AppConfig, ComputeRunner, WindowConfig, run_app};

const USAGE: &str = "usage: material_lab (--sheet <file.sheet.ron|matrix|all> | --material <name> [--size <px>]) --out <file.png> [--materials <dir>] [--gpu] [--threads <n>] [--filter <bilinear|trilinear>] [--environment <off|studio|daylight>] [--depth <standard|deep|displace>] [--self-shadow <on|off>] [--projection <latlong|sinusoidal>] [--auto-exposure <on|off>] [--anti-tile <on|off>] [--preset <name>] [--labels <off|name|source>]\n       material_lab --live [--sheet <file.sheet.ron> | --material <name>] [--materials <dir>] [--gpu]";

struct Args {
    sheet: Option<PathBuf>,
    material: Option<String>,
    out: Option<PathBuf>,
    materials: Option<PathBuf>,
    size: u32,
    gpu: bool,
    live: bool,
    preset: Option<String>,
    labels: Option<LabelMode>,
    /// CPU render threads; 0 = all cores.
    threads: usize,
    filter: Option<FilterMode>,
    environment: Option<EnvMode>,
    /// `--depth`, `--self-shadow`, `--projection`, `--auto-exposure` as (name, value).
    options: Vec<(&'static str, String)>,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args {
        sheet: None,
        material: None,
        out: None,
        materials: None,
        size: 512,
        gpu: false,
        live: false,
        preset: None,
        labels: None,
        threads: 0,
        filter: None,
        environment: None,
        options: Vec::new(),
    };
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let mut value = || it.next().ok_or(format!("{flag} needs a value"));
        match flag.as_str() {
            "--sheet" => a.sheet = Some(PathBuf::from(value()?)),
            "--material" => a.material = Some(value()?.clone()),
            "--out" => a.out = Some(PathBuf::from(value()?)),
            "--materials" => a.materials = Some(PathBuf::from(value()?)),
            "--size" => {
                a.size = value()?
                    .parse()
                    .map_err(|_| "--size needs an integer".to_owned())?;
            }
            "--preset" => a.preset = Some(value()?.clone()),
            "--labels" => {
                a.labels =
                    Some(LabelMode::parse(value()?).ok_or("--labels needs off, name or source")?);
            }
            "--threads" => {
                a.threads = value()?
                    .parse()
                    .map_err(|_| "--threads needs an integer (0 = all cores)".to_owned())?;
            }
            "--filter" => {
                a.filter = Some(
                    FilterMode::parse(value()?).ok_or("--filter needs bilinear or trilinear")?,
                );
            }
            "--environment" => {
                a.environment = Some(
                    EnvMode::parse(value()?)
                        .ok_or("--environment needs off, studio or daylight")?,
                );
            }
            "--depth" | "--self-shadow" | "--projection" | "--auto-exposure" | "--anti-tile" => {
                let name = &flag[2..];
                let name = [
                    "depth",
                    "self-shadow",
                    "projection",
                    "auto-exposure",
                    "anti-tile",
                ]
                .into_iter()
                .find(|n| *n == name)
                .ok_or("unreachable option")?;
                let value = value()?.clone();
                Sheet::single("x", 16)
                    .set_option(name, &value)
                    .map_err(|e| format!("--{name}: {e}"))?;
                a.options.push((name, value));
            }
            "--gpu" => a.gpu = true,
            "--live" => a.live = true,
            other => return Err(format!("unknown argument {other}")),
        }
    }
    if a.sheet.is_some() && a.material.is_some() {
        return Err("give at most one of --sheet and --material".to_owned());
    }
    if a.live {
        if a.out.is_some() {
            return Err("--live shows a window; --out is for the offscreen render".to_owned());
        }
    } else {
        if a.sheet.is_none() == a.material.is_none() {
            return Err("give exactly one of --sheet and --material".to_owned());
        }
        if a.out.is_none() {
            return Err("--out is required".to_owned());
        }
    }
    Ok(a)
}

fn render_gpu(
    sheet: &Sheet,
    materials: &[conventional_3d::material_file::MaterialData],
) -> Result<(lab::RenderedImage, String), LabError> {
    let mut runner = ComputeRunner::new().map_err(|e| LabError::Gpu(e.to_string()))?;
    if !runner.supports(STORAGE_BUFFERS) {
        return Err(LabError::Gpu(format!(
            "{} cannot run compute programs with {STORAGE_BUFFERS} storage buffers",
            runner.adapter()
        )));
    }
    let adapter = runner.adapter();
    let (img, run) =
        GpuSheet::new(sheet, materials)?.run_blocking(|b, p, r| runner.run(b, p, r))?;
    Ok((img, format!("gpu {adapter}, {:.1} ms", run.wall_ms)))
}

fn run(a: &Args) -> Result<String, LabError> {
    let out = a.out.as_deref().expect("checked in parse");
    // `--sheet matrix` and `--sheet all` are built in: the sheet and its materials are made in memory.
    let built_in = match a.sheet.as_deref().and_then(Path::to_str) {
        Some(name) => lab_sheets::builtin(name)?,
        None => None,
    };
    let (sheet, dir, models) = match (&a.sheet, &a.material) {
        _ if built_in.is_some() => (
            built_in.as_ref().map(|b| b.0.clone()).expect("checked"),
            PathBuf::new(),
            PathBuf::new(),
        ),
        (Some(p), _) => {
            let s = lab::load_sheet(p)?;
            let dir = a
                .materials
                .clone()
                .unwrap_or_else(|| lab::sheet_materials_dir(&s, Some(p)));
            let models = lab::sheet_models_dir(&s, Some(p));
            (s, dir, models)
        }
        (None, Some(name)) => {
            let s = Sheet::single(name, a.size);
            s.validate()?;
            (
                s,
                a.materials
                    .clone()
                    .unwrap_or_else(lab::default_materials_dir),
                lab::default_models_dir(),
            )
        }
        (None, None) => unreachable!("checked in parse"),
    };
    let mut sheet = sheet;
    if let Some(p) = &a.preset {
        sheet.apply_preset(p)?;
    }
    if let Some(l) = a.labels {
        sheet.labels = l;
    }
    if let Some(f) = a.filter {
        sheet.filter = f;
    }
    if let Some(e) = a.environment {
        sheet.environment = e;
    }
    for (name, value) in &a.options {
        sheet.set_option(name, value)?;
    }
    let materials = match built_in {
        Some((_, m)) => m,
        None => lab::load_sheet_slots(&sheet, &dir, &models)?,
    };
    let (img, how) = if a.gpu {
        render_gpu(&sheet, &materials)?
    } else {
        if a.threads == 1 {
            (
                lab::render_sheet(&sheet, &materials)?,
                "cpu, 1 thread".to_owned(),
            )
        } else {
            let jobs = lab::render_jobs(a.threads)?;
            let img = lab::render_sheet_jobs(&jobs, &Arc::new(sheet), &Arc::new(materials))?;
            (img, format!("cpu, {} threads", jobs.worker_count() + 1))
        }
    };
    img.write_png(Path::new(out))?;
    Ok(format!(
        "wrote {}x{} to {} ({how})",
        img.width,
        img.height,
        out.display()
    ))
}

fn live(a: &Args) -> Result<(), String> {
    let mut cfg = LabViewConfig {
        gpu: a.gpu,
        ..LabViewConfig::default()
    };
    if let Some(d) = &a.materials {
        cfg.materials_dir = d.clone();
    }
    if let Some(p) = &a.sheet {
        let stem = p
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix(".sheet.ron"))
            .ok_or("--sheet must be a *.sheet.ron file")?;
        cfg.sheet = stem.to_owned();
        cfg.sheets_dir = p.parent().unwrap_or(Path::new(".")).to_path_buf();
    }
    if let Some(m) = &a.material {
        cfg.material = m.clone();
    }
    cfg.preset = a.preset.clone().unwrap_or_default();
    cfg.filter = a
        .filter
        .map(|f| format!("{f:?}").to_lowercase())
        .unwrap_or_default();
    cfg.environment = a
        .environment
        .map(|e| e.name().to_owned())
        .unwrap_or_default();
    for (name, value) in &a.options {
        match *name {
            "depth" => cfg.depth.clone_from(value),
            "self-shadow" => cfg.self_shadow.clone_from(value),
            "projection" => cfg.projection.clone_from(value),
            "anti-tile" => cfg.anti_tile.clone_from(value),
            _ => cfg.auto_exposure.clone_from(value),
        }
    }
    cfg.labels = a
        .labels
        .map(|l| format!("{l:?}").to_lowercase())
        .unwrap_or_default();
    let window = cfg.window;
    run_app(
        LabViewer::new(cfg),
        AppConfig {
            window: WindowConfig {
                title: "material lab".into(),
                width: window.0,
                height: window.1,
            },
            ..Default::default()
        },
    )
    .map_err(|e| e.to_string())
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let args = match parse(&argv) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("material_lab: {e}\n{USAGE}");
            std::process::exit(2);
        }
    };
    if args.live {
        if let Err(e) = live(&args) {
            eprintln!("material_lab: {e}");
            std::process::exit(1);
        }
        return;
    }
    match run(&args) {
        Ok(msg) => println!("{msg}"),
        Err(e) => {
            eprintln!("material_lab: {e}");
            std::process::exit(1);
        }
    }
}
