//! Phase 29 (DEC-02, DEC-03, RES-01..04): the tile decode kernel against its CPU twin on the
//! software and the hardware adapter, the resident slot store over several arrays, per-dispatch
//! timing and the CPU fallback. GPU tests skip on a missing adapter; hardware tests also skip
//! on software and paravirtual adapters.

mod support;

use engine_render::{
    ComputePath, Quant, RenderBackend, TileMode, compare_field, decode_tile_payload,
    encode_tile_payload, parse_tile_payload, tile_decode_tolerance,
};
use engine_render_wgpu::{TILE_DECODE_DISPATCH, TileStoreConfig, WgpuBackend};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// Payloads covering both layouts, auto and unit scales, constant tiles and large magnitudes.
fn payloads(seed: u64, n: u32, count: usize) -> Vec<Vec<u8>> {
    let mut rng = Rng(seed);
    (0..count)
        .map(|k| {
            let nn = n as usize;
            let off = (rng.unit() - 0.5) * 16_000.0;
            let amp = 10f32.powf(rng.unit() * 3.5);
            let samples: Vec<f32> = (0..nn * nn)
                .map(|i| {
                    let (x, y) = ((i % nn) as f32, (i / nn) as f32);
                    if k % 7 == 3 {
                        off
                    } else {
                        (off + amp * ((x * 0.05).sin() + (y * 0.04).cos()) + rng.unit()).round()
                    }
                })
                .collect();
            let (lo, hi) = samples
                .iter()
                .fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
            let quant = match k % 3 {
                0 => Quant::Auto,
                1 => Quant::Fixed {
                    base: lo,
                    scale: 1.0,
                },
                _ => Quant::Fixed {
                    base: lo,
                    scale: ((hi - lo) / 1500.0).max(0.01),
                },
            };
            encode_tile_payload(&samples, n, quant, k % 2 == 1).expect("encode")
        })
        .collect()
}

fn compare(
    label: &str,
    input: &[Vec<u8>],
    run: &[Result<Vec<f32>, engine_render::TilePayloadError>],
) {
    assert_eq!(input.len(), run.len());
    let mut worst = 0f64;
    for (p, got) in input.iter().zip(run) {
        let cpu = decode_tile_payload(p).expect("cpu");
        let max_abs = cpu.iter().fold(0f32, |m, v| m.max(v.abs())).max(1.0);
        let gpu = got.as_ref().expect("gpu tile");
        let c: Vec<f64> = cpu.iter().map(|v| f64::from(*v)).collect();
        let g: Vec<f64> = gpu.iter().map(|v| f64::from(*v)).collect();
        let rep = compare_field(&tile_decode_tolerance(max_abs), &c, &g);
        worst = worst.max(rep.max_abs_diff);
        assert!(
            rep.passed,
            "{label}: {} of {} outside tolerance (max {})",
            rep.bad, rep.total, rep.max_abs_diff
        );
    }
    println!(
        "{label}: {} tiles within tolerance, worst abs diff {worst}",
        input.len()
    );
}

fn parity(label: &str, b: &mut WgpuBackend) {
    for (seed, n, count) in [(1, 33, 12), (2, 257, 6), (3, 64, 20)] {
        let input = payloads(seed, n, count);
        let modes: Vec<_> = input
            .iter()
            .map(|p| parse_tile_payload(p).unwrap().0.mode)
            .collect();
        assert!(modes.contains(&TileMode::Absolute) && modes.contains(&TileMode::RowDelta8));
        let run = b.decode_tiles_gpu(&input).expect("kernel");
        println!("{label} n={n}: {:?} wall {:.2} ms", run.timing, run.wall_ms);
        assert_eq!(
            run.timing.as_ref().map(|t| t.name),
            Some(TILE_DECODE_DISPATCH)
        );
        compare(&format!("{label} n={n}"), &input, &run.tiles);
    }
}

#[test]
fn decode_matches_its_cpu_twin_on_the_software_adapter() {
    let Ok(mut b) = WgpuBackend::new_offscreen_software(32, 32) else {
        println!("SKIP tile_decode_gpu: no software adapter");
        return;
    };
    if !b.tile_decode_supported() {
        println!("SKIP tile_decode_gpu: software adapter cannot run the kernel");
        return;
    }
    println!("software adapter: {}", b.adapter_summary());
    parity("software", &mut b);
}

#[test]
fn decode_matches_its_cpu_twin_on_hardware() {
    let Some(mut b) = support::hardware(32, 32) else {
        println!("SKIP tile_decode_gpu: no hardware adapter");
        return;
    };
    if !b.tile_decode_supported() {
        println!("SKIP tile_decode_gpu: adapter cannot run the kernel");
        return;
    }
    println!("hardware adapter: {}", b.adapter_summary());
    parity("hardware", &mut b);
    let t = b
        .decode_tiles_gpu(&payloads(9, 257, 8))
        .unwrap()
        .timing
        .unwrap();
    assert_eq!(t.gpu, b.capabilities().timestamp_query, "{t:?}");
    assert_eq!(t.notice.is_some(), !t.gpu);
}

#[test]
fn without_optional_features_the_cpu_twin_decodes() {
    let Ok(mut b) = WgpuBackend::new_offscreen_no_optional(32, 32) else {
        println!("SKIP tile_decode_gpu: no adapter");
        return;
    };
    assert!(
        !b.tile_decode_supported(),
        "ARC_GPU_CAPS=none must select the CPU decode"
    );
    let input = payloads(4, 33, 5);
    let (out, path) = b.decode_tiles(&input);
    assert_eq!(path, ComputePath::Cpu);
    for (p, o) in input.iter().zip(&out) {
        assert_eq!(&decode_tile_payload(p).unwrap(), o.as_ref().unwrap());
    }
    let cfg = TileStoreConfig {
        nodes: 33,
        byte_budget: 1 << 20,
        uploads_per_frame: 4,
        max_array_slots: 4,
    };
    assert!(b.tile_store_create(cfg).is_err());
}

#[test]
fn a_bad_payload_degrades_to_the_cpu_result_for_that_tile() {
    let Some(mut b) =
        support::hardware(32, 32).or_else(|| WgpuBackend::new_offscreen_software(32, 32).ok())
    else {
        println!("SKIP tile_decode_gpu: no adapter");
        return;
    };
    let mut input = payloads(5, 33, 3);
    input[1][0] = b'X';
    let (out, path) = b.decode_tiles(&input);
    assert_eq!(
        path,
        ComputePath::Cpu,
        "an invalid payload falls back as a whole"
    );
    assert!(out[1].is_err() && out[0].is_ok() && out[2].is_ok());
}

fn store_checks(label: &str, b: &mut WgpuBackend) {
    let n = 33u32;
    let slot = u64::from(n * n * 4);
    // Ten slots, at most four per array: three arrays. Two uploads per frame.
    let cfg = TileStoreConfig {
        nodes: n,
        byte_budget: slot * 10 + 7,
        uploads_per_frame: 4,
        max_array_slots: 4,
    };
    b.tile_store_create(cfg).expect("store");
    let input = payloads(11, n, 25);
    let items = |r: std::ops::Range<usize>| -> Vec<(u64, &[u8])> {
        r.map(|i| (i as u64, input[i].as_slice())).collect()
    };
    let st = b.tile_store_stats().unwrap();
    assert_eq!((st.arrays, st.tiles), (3, 0));
    let mut next = 0;
    let mut denied_cap = 0;
    for _ in 0..8 {
        b.tile_store_begin_frame();
        let r = b
            .tile_store_upload(&items(next..(next + 6).min(25)))
            .unwrap();
        denied_cap += r.denied.len();
        next = (next + 4).min(25);
        let s = b.tile_store_stats().unwrap();
        assert!(
            s.resident_bytes <= s.byte_budget,
            "{label}: budget exceeded"
        );
        assert!(s.tiles <= 10);
    }
    assert!(
        denied_cap > 0,
        "{label}: the upload cap must have denied something"
    );
    assert!(b.tile_store_stats().unwrap().evictions > 0);
    // What is resident decodes to the CPU twin; evicted keys are gone.
    let mut resident = 0;
    #[allow(clippy::needless_range_loop)] // the index is also the store key
    for i in 0..25 {
        if let Some(got) = b.tile_store_read(i as u64).unwrap() {
            resident += 1;
            let cpu = decode_tile_payload(&input[i]).unwrap();
            let max_abs = cpu.iter().fold(0f32, |m, v| m.max(v.abs())).max(1.0);
            let c: Vec<f64> = cpu.iter().map(|v| f64::from(*v)).collect();
            let g: Vec<f64> = got.iter().map(|v| f64::from(*v)).collect();
            assert!(
                compare_field(&tile_decode_tolerance(max_abs), &c, &g).passed,
                "{label}: tile {i}"
            );
        }
    }
    assert_eq!(resident, 10, "{label}: the budget holds exactly ten tiles");
    // A pinned tile survives pressure.
    b.tile_store_begin_frame();
    let keep = (0..25u64)
        .find(|k| b.tile_store_read(*k).unwrap().is_some())
        .unwrap();
    b.tile_store_pin(keep, true);
    for f in 0..4 {
        b.tile_store_begin_frame();
        let lo = 12 + f * 3;
        b.tile_store_upload(&items(lo..lo + 3)).unwrap();
    }
    assert!(
        b.tile_store_read(keep).unwrap().is_some(),
        "{label}: a pinned tile was evicted"
    );
    // Timing is collected without blocking and carries a name; CPU timers carry the notice.
    for _ in 0..200 {
        if b.tile_decode_timing().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let t = b.tile_decode_timing().expect("a timing within a second");
    assert_eq!(t.name, TILE_DECODE_DISPATCH);
    assert_eq!(t.notice.is_some(), !t.gpu);
}

#[test]
fn the_store_spans_arrays_evicts_and_honours_the_budget_on_software() {
    let Ok(mut b) = WgpuBackend::new_offscreen_software(32, 32) else {
        println!("SKIP tile_decode_gpu: no software adapter");
        return;
    };
    if !b.tile_decode_supported() {
        println!("SKIP tile_decode_gpu: cannot run the kernel");
        return;
    }
    store_checks("software", &mut b);
}

#[test]
fn the_store_on_hardware_and_cpu_timers_when_timestamps_are_off() {
    let Some(mut b) = support::hardware(32, 32) else {
        println!("SKIP tile_decode_gpu: no hardware adapter");
        return;
    };
    if !b.tile_decode_supported() {
        return;
    }
    store_checks("hardware", &mut b);
    b.disable_kernel_timestamps();
    store_checks("hardware, CPU timers", &mut b);
    let t = b.tile_decode_timing().unwrap();
    assert!(
        !t.gpu && t.notice == Some(engine_render_wgpu::CPU_TIMER_NOTICE),
        "{t:?}"
    );
}
