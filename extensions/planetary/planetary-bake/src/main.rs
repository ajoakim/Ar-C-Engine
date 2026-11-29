//! `planetary-bake` command line. See `--help`.

use std::path::PathBuf;
use std::process::ExitCode;

use planetary_bake::bake::{BakeOptions, SourceSpec, estimate_raw_bytes, run_bake};
use planetary_bake::catalog;
use planetary_bake::colour_bake::{ColourBakeOptions, run_bake_colour};
use planetary_bake::error::BakeError;
use planetary_bake::fetch::{FetchOutcome, FetchRequest, notice, run_fetch};
use planetary_bake::hash::sha256_file;
use planetary_bake::raster::{GridExtent, RowSource, TiffSource};
use planetary_bake::verify::verify_dir;

const HELP: &str = "planetary-bake: bake latitude/longitude elevation rasters into a cube-face tile pyramid

USAGE
  planetary-bake bake --out DIR --finest-level N (--source FILE.tif ... | --raw FILE --raw-size WxH --raw-extent W,S,E,N)
        [--extent W,S,E,N] [--raw-type i16|f32] [--nodata V] [--tile-intervals 256] [--workers N]
        [--fill-missing METRES] [--hash-sources] [--dataset ID] [--attribution TEXT]
  planetary-bake bake-colour --pack DIR --source IMAGE.tif [--extent W,S,E,N] [--finest-level 4] [--workers N]
        [--hash-source] [--dataset ID] [--attribution TEXT]
  planetary-bake inspect FILE.tif [--extent W,S,E,N]
  planetary-bake verify DIR
  planetary-bake hash FILE
  planetary-bake fetch --dataset ID [--cache DIR] [--sha256 HEX] [--download]
  planetary-bake list

`bake-colour` adds an RGB colour layer (colour.idx, colour.pack) beside an existing height pack
without touching the height files; the source must be a global 8-bit RGB GeoTIFF.

Nothing is downloaded unless `fetch` is given --download. NetCDF is not read (no pure-Rust HDF5
reader); use the GeoTIFF distribution of a dataset. Sources must cover the whole globe or
--fill-missing must be given.";

struct Args {
    pos: Vec<String>,
    opts: Vec<(String, String)>,
    flags: Vec<String>,
}

impl Args {
    fn parse(raw: &[String]) -> Args {
        const FLAGS: [&str; 3] = ["download", "hash-sources", "hash-source"];
        let mut a = Args {
            pos: vec![],
            opts: vec![],
            flags: vec![],
        };
        let mut i = 0;
        while i < raw.len() {
            if let Some(k) = raw[i].strip_prefix("--") {
                if FLAGS.contains(&k) {
                    a.flags.push(k.to_string());
                } else if i + 1 < raw.len() {
                    a.opts.push((k.to_string(), raw[i + 1].clone()));
                    i += 1;
                } else {
                    a.opts.push((k.to_string(), String::new()));
                }
            } else {
                a.pos.push(raw[i].clone());
            }
            i += 1;
        }
        a
    }

    fn all(&self, k: &str) -> Vec<&str> {
        self.opts
            .iter()
            .filter(|(n, _)| n == k)
            .map(|(_, v)| v.as_str())
            .collect()
    }

    fn one(&self, k: &str) -> Option<&str> {
        self.all(k).into_iter().next_back()
    }

    fn flag(&self, k: &str) -> bool {
        self.flags.iter().any(|f| f == k)
    }

    fn parsed<T: std::str::FromStr>(&self, k: &str) -> Result<Option<T>, BakeError> {
        self.one(k)
            .map(|v| {
                v.parse::<T>()
                    .map_err(|_| BakeError::Config(format!("bad value `{v}` for --{k}")))
            })
            .transpose()
    }
}

fn run(raw: Vec<String>) -> Result<(), BakeError> {
    let Some(cmd) = raw.first().cloned() else {
        println!("{HELP}");
        return Ok(());
    };
    let a = Args::parse(&raw[1..]);
    match cmd.as_str() {
        "help" | "--help" | "-h" => println!("{HELP}"),
        "list" => {
            for d in catalog::CATALOG {
                println!("{}: {}", d.id, notice(d));
            }
        }
        "hash" => {
            let f = a
                .pos
                .first()
                .ok_or_else(|| BakeError::Config("hash needs a file".into()))?;
            println!("{}  {f}", sha256_file(&PathBuf::from(f))?);
        }
        "inspect" => {
            let f = a
                .pos
                .first()
                .ok_or_else(|| BakeError::Config("inspect needs a file".into()))?;
            let ext = a.one("extent").map(GridExtent::parse).transpose()?;
            let t = TiffSource::open(&PathBuf::from(f), ext)?;
            println!("{f}: {}", t.info);
            println!(
                "cell size: {} x {} degrees",
                (t.extent().east - t.extent().west) / t.width() as f64,
                (t.extent().north - t.extent().south) / t.height() as f64
            );
        }
        "verify" => {
            let d = a
                .pos
                .first()
                .ok_or_else(|| BakeError::Config("verify needs a directory".into()))?;
            let r = verify_dir(&PathBuf::from(d))?;
            println!(
                "ok: {} tiles, {} shared edge nodes agree, heights {}..{} m, hashes checked: {}",
                r.tiles, r.shared_nodes, r.min_height, r.max_height, r.hashes_checked
            );
            if let Some(c) = r.colour {
                println!(
                    "ok: colour layer {} tiles, {} shared edge nodes agree, hashes checked: {}",
                    c.tiles, c.shared_nodes, c.hashes_checked
                );
            }
        }
        "fetch" => {
            let id = a
                .one("dataset")
                .ok_or_else(|| BakeError::Config("fetch needs --dataset ID (see `list`)".into()))?;
            let spec = catalog::find(id)
                .ok_or_else(|| BakeError::Config(format!("unknown dataset `{id}`")))?;
            println!("{}", notice(spec));
            let req = FetchRequest {
                spec,
                cache_dir: PathBuf::from(a.one("cache").unwrap_or("target/earth-cache")),
                download: a.flag("download"),
                sha256: a.one("sha256").map(str::to_string),
                exact_size: None,
            };
            match run_fetch(&req)? {
                FetchOutcome::DryRun { text } => println!("{text}"),
                FetchOutcome::Present {
                    path,
                    sha256,
                    pinned,
                }
                | FetchOutcome::Downloaded {
                    path,
                    sha256,
                    pinned,
                } => {
                    println!(
                        "file: {}\nsha256: {sha256}\nchecksum verified against a pin: {pinned}",
                        path.display()
                    );
                    if !pinned {
                        println!(
                            "No hash was pinned: compare this value with the publisher's, and pass it as --sha256 next time."
                        );
                    }
                }
            }
        }
        "bake-colour" => {
            let pack = PathBuf::from(
                a.one("pack")
                    .ok_or_else(|| BakeError::Config("bake-colour needs --pack DIR".into()))?,
            );
            let source =
                PathBuf::from(a.one("source").ok_or_else(|| {
                    BakeError::Config("bake-colour needs --source FILE.tif".into())
                })?);
            let opts = ColourBakeOptions {
                pack,
                source,
                extent: a.one("extent").map(GridExtent::parse).transpose()?,
                finest_level: a.parsed("finest-level")?.unwrap_or(4),
                workers: a
                    .parsed("workers")?
                    .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, usize::from)),
                hash_source: a.flag("hash-source"),
                dataset_id: a.one("dataset").unwrap_or("unnamed").to_string(),
                attribution: a.one("attribution").unwrap_or("").to_string(),
            };
            println!(
                "baking colour from {} into {} (finest colour level {})",
                opts.source.display(),
                opts.pack.display(),
                opts.finest_level
            );
            let r = run_bake_colour(&opts)?;
            println!(
                "done: {} colour tiles per layer (land {} constant, water {} constant), colour.pack {:.1} MB + colour_water.pack {:.1} MB, colour.idx {} bytes, pack sha256 {}",
                r.tiles,
                r.constant_tiles,
                r.water_constant_tiles,
                r.pack_bytes as f64 / 1e6,
                r.water_pack_bytes as f64 / 1e6,
                r.index_bytes,
                r.pack_sha256
            );
        }
        "bake" => {
            let out = PathBuf::from(
                a.one("out")
                    .ok_or_else(|| BakeError::Config("bake needs --out DIR".into()))?,
            );
            let finest_level: u8 = a
                .parsed("finest-level")?
                .ok_or_else(|| BakeError::Config("bake needs --finest-level N".into()))?;
            let tile_intervals: u32 = a.parsed("tile-intervals")?.unwrap_or(256);
            let extent = a.one("extent").map(GridExtent::parse).transpose()?;
            let mut sources: Vec<SourceSpec> = a
                .all("source")
                .into_iter()
                .map(|p| SourceSpec::Tiff {
                    path: PathBuf::from(p),
                    extent,
                })
                .collect();
            if let Some(p) = a.one("raw") {
                let size = a
                    .one("raw-size")
                    .ok_or_else(|| BakeError::Config("--raw needs --raw-size WxH".into()))?;
                let (w, h) = size
                    .split_once('x')
                    .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
                    .ok_or_else(|| BakeError::Config(format!("bad --raw-size `{size}`")))?;
                let ext = GridExtent::parse(a.one("raw-extent").ok_or_else(|| {
                    BakeError::Config("--raw needs --raw-extent W,S,E,N".into())
                })?)?;
                sources.push(SourceSpec::Raw {
                    path: PathBuf::from(p),
                    width: w,
                    height: h,
                    extent: ext,
                    float32: a.one("raw-type") == Some("f32"),
                    nodata: a.parsed("nodata")?,
                });
            }
            let opts = BakeOptions {
                out,
                sources,
                finest_level,
                tile_intervals,
                workers: a
                    .parsed("workers")?
                    .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, usize::from)),
                fill_missing: a.parsed("fill-missing")?,
                hash_sources: a.flag("hash-sources"),
                attribution: a
                    .one("attribution")
                    .unwrap_or("See the licence of each source dataset.")
                    .to_string(),
                dataset_id: a.one("dataset").unwrap_or("unnamed").to_string(),
            };
            println!(
                "baking {} source file(s) to {} (raw int16 size before compression: about {:.2} GB)",
                opts.sources.len(),
                opts.out.display(),
                estimate_raw_bytes(opts.finest_level, opts.tile_intervals) as f64 / 1e9
            );
            let r = run_bake(&opts)?;
            println!(
                "done: {} tiles, tiles.pack {:.1} MB, index.bin {} bytes, pack sha256 {}",
                r.tiles,
                r.pack_bytes as f64 / 1e6,
                r.index_bytes,
                r.pack_sha256
            );
        }
        other => {
            return Err(BakeError::Config(format!(
                "unknown command `{other}`; try --help"
            )));
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match run(std::env::args().skip(1).collect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
