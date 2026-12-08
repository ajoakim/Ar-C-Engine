//! Phase 32 (STRM-03, STRM-04): the quantised tile stream through the resident tile store as a
//! budgeted, non-blocking stream at a fixed 60 Hz pace, cold (first run, pipeline compile
//! included) and warm, against decoding the same tiles inline on the render thread. Prints a
//! table; the assertions only check that nothing waited, residency stayed within its budget and
//! every uploaded tile became ready. Run on hardware with
//! `cargo test --release -p planetary-dataset --test tile_decode_stream_bench -- --nocapture`.

use std::path::Path;
use std::time::{Duration, Instant};

use engine_render::{FenceId, FenceState, RenderBackend, decode_tile_payload};
use engine_render_wgpu::{TileStoreConfig, WgpuBackend};
use planetary_core::PatchId;
use planetary_dataset::{Dataset, encode_quant_tile};

const FRAME: Duration = Duration::from_micros(16_667);
const TILES_PER_FRAME: usize = 2;

fn dataset() -> Dataset {
    let real = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target/earth/gebco-l6s");
    Dataset::open(&real).unwrap_or_else(|_| {
        Dataset::open(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures"))
            .expect("fixture")
    })
}

fn payloads(ds: &Dataset, want: usize) -> Vec<Vec<u8>> {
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
        .filter_map(|r| {
            let t = ds.tile(PatchId::from_raw(*r).ok()?)?;
            encode_quant_tile(&t, true).ok()
        })
        .collect()
}

struct Row {
    frames: Vec<f64>,
    work_ms: Vec<f64>,
    latency_frames: Vec<u32>,
    waits: u64,
}

fn run_gpu(b: &mut WgpuBackend, p: &[Vec<u8>], nodes: u32) -> Row {
    let slot = u64::from(nodes * nodes * 4);
    b.tile_store_create(TileStoreConfig {
        nodes,
        byte_budget: slot * 24,
        uploads_per_frame: TILES_PER_FRAME as u32,
        max_array_slots: 64,
    })
    .expect("store");
    let waits0 = b.timings_blocking_waits();
    let mut frames = Vec::new();
    let mut work = Vec::new();
    let mut lat = Vec::new();
    let mut pending: Vec<(FenceId, u32, usize)> = Vec::new();
    let mut next = 0usize;
    let total_frames = p.len() / TILES_PER_FRAME + 12;
    for f in 0..total_frames as u32 {
        let t0 = Instant::now();
        b.tile_store_begin_frame();
        if next < p.len() {
            let end = (next + TILES_PER_FRAME).min(p.len());
            let items: Vec<(u64, &[u8])> =
                (next..end).map(|i| (i as u64, p[i].as_slice())).collect();
            let r = b.tile_store_upload(&items).expect("store");
            assert!(r.denied.is_empty(), "denied {:?}", r.denied);
            let fence = b.queue_fence();
            pending.push((fence, f, end - next));
            next = end;
        }
        pending.retain(|(fence, sent, n)| match b.fence_state(*fence) {
            FenceState::Ready => {
                lat.extend(std::iter::repeat_n(f - sent, *n));
                false
            }
            _ => true,
        });
        let _ = b.tile_decode_timing();
        let st = b.tile_store_stats().expect("stats");
        assert!(st.resident_bytes <= st.byte_budget, "residency over budget");
        work.push(t0.elapsed().as_secs_f64() * 1000.0);
        let spent = t0.elapsed();
        if spent < FRAME {
            std::thread::sleep(FRAME - spent);
        }
        frames.push(t0.elapsed().as_secs_f64() * 1000.0);
    }
    assert!(pending.is_empty(), "every upload became ready");
    Row {
        frames,
        work_ms: work,
        latency_frames: lat,
        waits: b.timings_blocking_waits() - waits0,
    }
}

fn run_cpu_inline(p: &[Vec<u8>]) -> Row {
    let mut frames = Vec::new();
    let mut work = Vec::new();
    let mut next = 0usize;
    let total_frames = p.len() / TILES_PER_FRAME + 12;
    for _ in 0..total_frames {
        let t0 = Instant::now();
        if next < p.len() {
            let end = (next + TILES_PER_FRAME).min(p.len());
            for q in &p[next..end] {
                std::hint::black_box(decode_tile_payload(q).expect("decode"));
            }
            next = end;
        }
        work.push(t0.elapsed().as_secs_f64() * 1000.0);
        let spent = t0.elapsed();
        if spent < FRAME {
            std::thread::sleep(FRAME - spent);
        }
        frames.push(t0.elapsed().as_secs_f64() * 1000.0);
    }
    Row {
        frames,
        work_ms: work,
        latency_frames: Vec::new(),
        waits: 0,
    }
}

fn median(v: &[f64]) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    s.get(s.len() / 2).copied().unwrap_or(0.0)
}

fn hitches(frame_ms: &[f64]) -> usize {
    let m = median(frame_ms);
    frame_ms.iter().filter(|&&x| x > 2.0 * m).count()
}

fn show(label: &str, r: &Row) {
    let lat = if r.latency_frames.is_empty() {
        "n/a".to_string()
    } else {
        format!(
            "{:.1} frames (max {})",
            r.latency_frames.iter().map(|&x| f64::from(x)).sum::<f64>()
                / r.latency_frames.len() as f64,
            r.latency_frames.iter().max().unwrap_or(&0)
        )
    };
    println!(
        "{label:<22} frames {:>3}  median frame {:>6.2} ms  hitches {:>2}  render-thread work median {:>7.3} ms max {:>7.3} ms  tiles-to-resident {lat}  waits {}",
        r.frames.len(),
        median(&r.frames),
        hitches(&r.frames),
        median(&r.work_ms),
        r.work_ms.iter().copied().fold(0.0, f64::max),
        r.waits
    );
}

#[test]
fn decode_stream_cold_and_warm() {
    let Ok(mut b) = WgpuBackend::new_offscreen(32, 32) else {
        println!("SKIP tile_decode_stream_bench: no adapter");
        return;
    };
    if b.capabilities().software || b.adapter_summary().to_lowercase().contains("paravirtual") {
        println!("SKIP tile_decode_stream_bench: software or paravirtual adapter");
        return;
    }
    if !b.tile_decode_supported() {
        println!("SKIP tile_decode_stream_bench: tile decode not supported (CPU path runs)");
        return;
    }
    let ds = dataset();
    let p = payloads(&ds, 48);
    assert!(p.len() >= 16, "enough tiles");
    let nodes = decode_tile_payload(&p[0])
        .map(|v| (v.len() as f64).sqrt() as u32)
        .expect("tile");
    println!(
        "adapter {}  tiles {}  nodes {nodes}",
        b.adapter_summary(),
        p.len()
    );
    let cpu = run_cpu_inline(&p);
    let cold = run_gpu(&mut b, &p, nodes);
    let warm = run_gpu(&mut b, &p, nodes);
    show("CPU decode inline", &cpu);
    show("GPU decode cold", &cold);
    show("GPU decode warm", &warm);
    assert_eq!(
        cold.waits + warm.waits,
        0,
        "the stream never waited for the GPU"
    );
}
