//! Material lab: renders lit spheres on black to a PNG on the CPU, with no window and no GPU.
//!
//! `material_lab --sheet <file.sheet.ron> --out <file.png> [--materials <dir>]`
//! `material_lab --material <name> --out <file.png> [--size <px>] [--materials <dir>]`
//! Exit codes: 0 success, 1 failure (bad sheet, material or write error), 2 usage error.

use std::path::{Path, PathBuf};

use conventional_3d::lab::{self, LabError, Sheet};

const USAGE: &str = "usage: material_lab (--sheet <file.sheet.ron> | --material <name> [--size <px>]) --out <file.png> [--materials <dir>]";

struct Args {
    sheet: Option<PathBuf>,
    material: Option<String>,
    out: PathBuf,
    materials: Option<PathBuf>,
    size: u32,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let (mut sheet, mut material, mut out, mut materials, mut size) = (None, None, None, None, 512);
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let mut value = || it.next().ok_or(format!("{flag} needs a value"));
        match flag.as_str() {
            "--sheet" => sheet = Some(PathBuf::from(value()?)),
            "--material" => material = Some(value()?.clone()),
            "--out" => out = Some(PathBuf::from(value()?)),
            "--materials" => materials = Some(PathBuf::from(value()?)),
            "--size" => {
                size = value()?
                    .parse()
                    .map_err(|_| "--size needs an integer".to_owned())?;
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    if sheet.is_some() == material.is_some() {
        return Err("give exactly one of --sheet and --material".to_owned());
    }
    let out = out.ok_or("--out is required")?;
    Ok(Args {
        sheet,
        material,
        out,
        materials,
        size,
    })
}

fn run(a: &Args) -> Result<String, LabError> {
    let (sheet, dir) = match (&a.sheet, &a.material) {
        (Some(p), _) => {
            let s = lab::load_sheet(p)?;
            let dir = a
                .materials
                .clone()
                .unwrap_or_else(|| lab::sheet_materials_dir(&s, Some(p)));
            (s, dir)
        }
        (None, Some(name)) => {
            let s = Sheet::single(name, a.size);
            s.validate()?;
            (
                s,
                a.materials
                    .clone()
                    .unwrap_or_else(lab::default_materials_dir),
            )
        }
        (None, None) => unreachable!("checked in parse"),
    };
    let materials = lab::load_sheet_materials(&sheet, &dir)?;
    let img = lab::render_sheet(&sheet, &materials)?;
    img.write_png(Path::new(&a.out))?;
    Ok(format!(
        "wrote {}x{} to {}",
        img.width,
        img.height,
        a.out.display()
    ))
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
    match run(&args) {
        Ok(msg) => println!("{msg}"),
        Err(e) => {
            eprintln!("material_lab: {e}");
            std::process::exit(1);
        }
    }
}
