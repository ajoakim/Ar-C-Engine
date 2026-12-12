//! Imports a scanned PBR texture pack: `import_material --pack <dir> --name <name> --out <dir>`.
//!
//! The pack is an unpacked folder (ambientCG style: `<id>_Color`, `_NormalGL`, `_Roughness`,
//! `_AmbientOcclusion`, `_Displacement`, `_Metalness`, PNG or JPEG). Options: `--source-url <url>`
//! (required, recorded with the licence), `--licence <id>` (default CC0-1.0), `--credit <text>`
//! (default ambientCG.com), `--pack-id <id>`, `--size <px>` (downscale the longer side to this),
//! `--max-dimension <px>` (default 2048) and `--max-total-mib <n>` (default 128).
//! Exit codes: 0 success, 1 import failure, 2 usage error.

use std::path::PathBuf;

use conventional_3d::material_import::{ImportOptions, import_pack};

const USAGE: &str = "usage: import_material --pack <dir> --name <name> --out <dir> --source-url <url> [--licence <id>] [--credit <text>] [--pack-id <id>] [--size <px>] [--max-dimension <px>] [--max-total-mib <n>]";

fn parse(args: &[String]) -> Result<(PathBuf, PathBuf, ImportOptions), String> {
    let (mut pack, mut out, mut name, mut url) = (None, None, None, None);
    let mut o = ImportOptions::new("", "");
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let mut value = || it.next().cloned().ok_or(format!("{flag} needs a value"));
        let num = |v: String| {
            v.parse::<u32>()
                .map_err(|_| format!("{flag} needs an integer"))
        };
        match flag.as_str() {
            "--pack" => pack = Some(PathBuf::from(value()?)),
            "--out" => out = Some(PathBuf::from(value()?)),
            "--name" => name = Some(value()?),
            "--source-url" => url = Some(value()?),
            "--licence" => o.licence = value()?,
            "--credit" => o.credit = value()?,
            "--pack-id" => o.pack = Some(value()?),
            "--size" => o.size = Some(num(value()?)?),
            "--max-dimension" => o.max_dimension = num(value()?)?,
            "--max-total-mib" => o.max_total_bytes = u64::from(num(value()?)?) * 1024 * 1024,
            other => return Err(format!("unknown argument {other}")),
        }
    }
    o.name = name.ok_or("--name is required")?;
    o.source_url = url.ok_or("--source-url is required")?;
    Ok((
        pack.ok_or("--pack is required")?,
        out.ok_or("--out is required")?,
        o,
    ))
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let (pack, out, opts) = match parse(&argv) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("import_material: {e}\n{USAGE}");
            std::process::exit(2);
        }
    };
    match import_pack(&pack, &out, &opts) {
        Ok(r) => {
            let maps: Vec<String> = r
                .maps
                .iter()
                .map(|(n, w, h)| format!("{n} {w}x{h}"))
                .collect();
            println!("wrote {} ({})", r.material.display(), maps.join(", "));
            for n in r.notes {
                println!("note: {n}");
            }
        }
        Err(e) => {
            eprintln!("import_material: {e}");
            std::process::exit(1);
        }
    }
}
