//! Phase 29 (DEC-04): bytes and decode time per tile of the quantised GPU-decodable payload
//! against the current LZ4 codec, on real dataset tiles when `target/earth/gebco-l6s` exists
//! (else the in-repo fixture). Also dumps height and normal PNGs of the CPU decode, the GPU
//! decode and their difference to `target/phase29/` for a visual check. Prints a table; the
//! assertions only check parity and that the numbers were measured.

use std::path::{Path, PathBuf};
use std::time::Instant;

use engine_render::{decode_tile_payload, tile_decode_tolerance};
use engine_render_wgpu::WgpuBackend;
use planetary_core::PatchId;
use planetary_dataset::{Dataset, Tile, decode_tile, encode_quant_tile, encode_tile};

fn dataset() -> (Dataset, &'static str) {
    let real = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/earth/gebco-l6s");
    if let Ok(d) = Dataset::open(&real) {
        return (d, "target/earth/gebco-l6s");
    }
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    (
        Dataset::open(&fixture).expect("fixture"),
        "planetary-dataset fixture",
    )
}

/// Up to `want` non-constant tiles of the finest level, spread over the index.
fn tiles(ds: &Dataset, want: usize) -> Vec<(u64, Tile)> {
    let finest = ds.index().header().finest_level;
    let all: Vec<u64> = ds
        .index()
        .entries()
        .iter()
        .filter(|e| e.flags == 0 && e.min != e.max)
        .map(|e| e.raw)
        .filter(|r| PatchId::from_raw(*r).is_ok_and(|id| id.level() == finest))
        .collect();
    let step = (all.len() / want).max(1);
    all.iter()
        .step_by(step)
        .take(want)
        .filter_map(|r| Some((*r, (*ds.tile(PatchId::from_raw(*r).ok()?)?).clone())))
        .collect()
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

fn shade_height(h: &[f32], n: usize) -> Vec<u8> {
    let (lo, hi) = h
        .iter()
        .fold((f32::MAX, f32::MIN), |(l, u), v| (l.min(*v), u.max(*v)));
    h.iter()
        .flat_map(|v| {
            let g = ((v - lo) / (hi - lo).max(1e-3) * 255.0) as u8;
            [g, g, g, 255]
        })
        .take(n * n * 4)
        .collect()
}

fn shade_normals(h: &[f32], n: usize, step_m: f32) -> Vec<u8> {
    let at = |i: usize, j: usize| h[j.min(n - 1) * n + i.min(n - 1)];
    let mut out = Vec::with_capacity(n * n * 4);
    for j in 0..n {
        for i in 0..n {
            let dx = (at(i + 1, j) - at(i.saturating_sub(1), j)) / (2.0 * step_m);
            let dy = (at(i, j + 1) - at(i, j.saturating_sub(1))) / (2.0 * step_m);
            let l = (dx * dx + dy * dy + 1.0).sqrt();
            for c in [-dx / l, -dy / l, 1.0 / l] {
                out.push(((c * 0.5 + 0.5) * 255.0) as u8);
            }
            out.push(255);
        }
    }
    out
}

fn write_png(path: &PathBuf, rgba: &[u8], n: u32) {
    let f = std::fs::File::create(path).expect("png file");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), n, n);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .and_then(|mut w| w.write_image_data(rgba))
        .expect("png");
}

#[test]
fn quantised_payload_versus_the_lz4_codec() {
    let (ds, src) = dataset();
    let tiles = tiles(&ds, 16);
    assert!(!tiles.is_empty(), "no tiles in {src}");
    let intervals = ds.index().header().tile_intervals;
    let n = tiles[0].1.nodes();
    let count = tiles.len() as f64;

    let mut lz4_bytes = 0usize;
    let mut abs_bytes = 0usize;
    let mut delta_bytes = 0usize;
    let mut delta_tiles = 0;
    let mut abs_payloads = Vec::new();
    let mut delta_payloads = Vec::new();
    let mut lz4_cpu = Vec::new();
    let mut quant_cpu = Vec::new();
    for (_, t) in &tiles {
        let (flags, p) = encode_tile(t);
        lz4_bytes += p.len();
        let entry = planetary_dataset::IndexEntry {
            raw: 0,
            offset: 0,
            len: p.len() as u32,
            min: 0,
            max: 0,
            flags,
            mip_error: 0,
        };
        let t0 = Instant::now();
        let back = decode_tile(intervals, &entry, &p).expect("lz4 decode");
        lz4_cpu.push(t0.elapsed().as_secs_f64() * 1000.0);
        assert_eq!(&back, t);
        let a = encode_quant_tile(t, false).unwrap();
        let d = encode_quant_tile(t, true).unwrap();
        abs_bytes += a.len();
        delta_bytes += d.len();
        delta_tiles += usize::from(d.len() < a.len());
        let t0 = Instant::now();
        let cpu = decode_tile_payload(&d).unwrap();
        quant_cpu.push(t0.elapsed().as_secs_f64() * 1000.0);
        assert_eq!(cpu.len(), n * n);
        abs_payloads.push(a);
        delta_payloads.push(d);
    }
    println!("source {src}: {} tiles of {n}x{n} nodes", tiles.len());
    println!(
        "bytes per tile   : lz4 codec {:>7.0}  quant absolute {:>7.0}  quant delta {:>7.0} ({delta_tiles} of {} tiles use the delta layout)",
        lz4_bytes as f64 / count,
        abs_bytes as f64 / count,
        delta_bytes as f64 / count,
        tiles.len()
    );
    println!(
        "cpu decode ms    : lz4 codec {:.3}  quant twin {:.3} (median per tile)",
        median(lz4_cpu),
        median(quant_cpu)
    );

    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/phase29");
    std::fs::create_dir_all(&out).ok();
    let mut adapters: Vec<(&str, Option<WgpuBackend>)> =
        vec![("hardware", WgpuBackend::new_offscreen(32, 32).ok())];
    adapters.push(("software", WgpuBackend::new_offscreen_software(32, 32).ok()));
    for (label, b) in adapters {
        let Some(mut b) = b else {
            println!("{label}: no adapter");
            continue;
        };
        if !b.tile_decode_supported() {
            println!("{label}: kernel unsupported");
            continue;
        }
        let paravirtual = b.adapter_summary().to_lowercase().contains("paravirtual");
        if paravirtual {
            println!("{label}: skipped (paravirtual)");
            continue;
        }
        let name = b.adapter_summary();
        for (mode, payloads) in [("absolute", &abs_payloads), ("delta", &delta_payloads)] {
            // Warm up (pipeline compile), then median of five runs.
            b.decode_tiles_gpu(payloads).expect("warm");
            let mut gpu = Vec::new();
            let mut wall = Vec::new();
            let mut last = None;
            for _ in 0..5 {
                let r = b.decode_tiles_gpu(payloads).expect("gpu");
                gpu.push(r.timing.as_ref().map_or(f64::NAN, |t| t.ms));
                wall.push(r.wall_ms);
                last = Some(r);
            }
            let run = last.unwrap();
            let clock = run.timing.as_ref().map_or("none", |t| {
                if t.gpu {
                    "gpu timestamps"
                } else {
                    "cpu timers"
                }
            });
            println!(
                "{label} ({name}) {mode}: gpu decode {:.4} ms per batch of {} = {:.5} ms per tile ({clock}); wall incl. readback {:.2} ms per batch",
                median(gpu.clone()),
                tiles.len(),
                median(gpu) / count,
                median(wall)
            );
            let mut worst = 0f32;
            for (p, got) in payloads.iter().zip(&run.tiles) {
                let cpu = decode_tile_payload(p).unwrap();
                let gpu = got.as_ref().unwrap();
                let max_abs = cpu.iter().fold(1f32, |m, v| m.max(v.abs()));
                let tol = tile_decode_tolerance(max_abs).abs as f32;
                for (a, b) in cpu.iter().zip(gpu) {
                    worst = worst.max((a - b).abs());
                    assert!((a - b).abs() <= tol, "{label} {mode}: {a} vs {b}");
                }
            }
            println!("{label} {mode}: worst abs difference to the CPU twin {worst} m");
            if mode == "delta" && label == "hardware" {
                let cpu = decode_tile_payload(&delta_payloads[0]).unwrap();
                let gpu = run.tiles[0].as_ref().unwrap();
                let step = 1.0e5 / 256.0; // nominal node spacing for the normal shading only
                let diff: Vec<f32> = cpu
                    .iter()
                    .zip(gpu)
                    .map(|(a, b)| (a - b).abs() * 1.0e4 + 0.0)
                    .collect();
                write_png(
                    &out.join("height_cpu.png"),
                    &shade_height(&cpu, n),
                    n as u32,
                );
                write_png(&out.join("height_gpu.png"), &shade_height(gpu, n), n as u32);
                write_png(
                    &out.join("normal_cpu.png"),
                    &shade_normals(&cpu, n, step),
                    n as u32,
                );
                write_png(
                    &out.join("normal_gpu.png"),
                    &shade_normals(gpu, n, step),
                    n as u32,
                );
                write_png(
                    &out.join("diff_x1e4.png"),
                    &shade_height(&diff, n),
                    n as u32,
                );
                println!("dumped PNGs to {}", out.display());
            }
        }
    }
}
