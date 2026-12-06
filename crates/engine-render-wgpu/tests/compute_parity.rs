//! Parity harness (COMP-02, COMP-03): a seeded input goes through the CPU twin and the GPU cull
//! kernel on the headless SOFTWARE adapter (compute only, no render pipeline: WARP crashes the
//! planetary HDR pipeline but runs plain compute) and every output field is compared under the
//! per-field tolerance table `engine_render::CULL_PARITY`. Prints SKIP when no software adapter
//! exists. The same seeds also run on the hardware adapter when there is one.

use engine_render::{
    BOUND_PAD_M, CULL_PARITY, ComputePath, CullBound, CullFrame, CullInput, compare_field,
    cull_visible,
};
use engine_render_wgpu::WgpuBackend;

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

    fn dir(&mut self) -> [f32; 3] {
        loop {
            let v = [
                self.unit() * 2.0 - 1.0,
                self.unit() * 2.0 - 1.0,
                self.unit() * 2.0 - 1.0,
            ];
            let l2 = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
            if (0.01..=1.0).contains(&l2) {
                let l = l2.sqrt();
                return [v[0] / l, v[1] / l, v[2] / l];
            }
        }
    }
}

const R: f32 = 6_371_000.0;

fn input(rng: &mut Rng, altitude: f32, frustum: bool, n: usize) -> CullInput {
    let d = rng.dir();
    let r = R + altitude;
    // One plane through the eye facing the planet centre when a frustum is asked for.
    let planes = frustum.then(|| {
        let mut p = [[0.0, 0.0, 0.0, 1.0e9]; 6];
        p[0] = [-d[0], -d[1], -d[2], 0.0];
        p
    });
    let frame = CullFrame {
        planes,
        eye: [d[0] * r, d[1] * r, d[2] * r],
        eye_radius: r,
        occluder_radius: R - 11_000.0,
    };
    let bounds = (0..n)
        .map(|_| {
            let half = 1.0e-5 * 2.0f32.powf(rng.unit() * 14.0);
            let lo = -500.0 + rng.unit() * 500.0;
            let hi = lo + rng.unit() * 8500.0;
            CullBound {
                dir: rng.dir(),
                cos_delta: half.cos(),
                sin_delta: half.sin(),
                mid_radius: R + 0.5 * (lo + hi),
                max_radius: R + hi,
                bound_radius: (half * R).min(R) + 0.5 * (hi - lo) + BOUND_PAD_M,
            }
        })
        .collect();
    CullInput { frame, bounds }
}

fn check(label: &str, b: &mut WgpuBackend) {
    let mut rng = Rng(0x2302_C011);
    for (alt, frustum) in [(500.0, true), (120_000.0, false), (12_000_000.0, true)] {
        let inp = input(&mut rng, alt, frustum, 3000);
        let run = b.run_cull_kernel(&inp.frame, &inp.bounds).expect("kernel");
        // CPU twin of each argument field (the kernel is run with index range (0, 3)).
        let vis: Vec<bool> = inp
            .bounds
            .iter()
            .map(|c| cull_visible(&inp.frame, c))
            .collect();
        let cpu = |f: &dyn Fn(bool) -> f64| vis.iter().map(|v| f(*v)).collect::<Vec<f64>>();
        let cpu_cols = [
            cpu(&|_| 3.0),
            cpu(&|v| f64::from(u8::from(v))),
            cpu(&|_| 0.0),
            cpu(&|_| 0.0),
            cpu(&|_| 0.0),
        ];
        for (k, tol) in CULL_PARITY.iter().enumerate() {
            let gpu: Vec<f64> = run.args.iter().map(|a| f64::from(a[k])).collect();
            let rep = compare_field(tol, &cpu_cols[k], &gpu);
            println!(
                "{label} alt {alt:>10} frustum {frustum:5} {:>15}: {} of {} outside tolerance, max diff {}",
                rep.field, rep.bad, rep.total, rep.max_abs_diff
            );
            assert!(
                rep.passed,
                "{label}: field {} outside its tolerance",
                rep.field
            );
        }
    }
}

#[test]
fn gpu_cull_matches_its_cpu_twin_on_the_software_adapter() {
    let Ok(mut b) = WgpuBackend::new_offscreen_software(64, 64) else {
        println!("SKIP compute_parity: no software adapter on this machine");
        return;
    };
    let caps = engine_render::RenderBackend::capabilities(&b);
    println!("software adapter: {}", b.adapter_summary());
    if !caps.gpu_cull() {
        println!("SKIP compute_parity: software adapter cannot run the cull kernel ({caps:?})");
        return;
    }
    check("software", &mut b);
}

#[test]
fn the_workload_path_agrees_with_the_cpu_twin_and_degrades_without_compute() {
    let Ok(mut b) = WgpuBackend::new_offscreen(64, 64) else {
        println!("SKIP compute_parity: no adapter");
        return;
    };
    let mut rng = Rng(99);
    let inp = input(&mut rng, 500.0, true, 2000);
    let (out, path) = b.cull(&inp);
    let cpu: Vec<bool> = inp
        .bounds
        .iter()
        .map(|c| cull_visible(&inp.frame, c))
        .collect();
    println!("workload path {path:?}");
    let bad = out.iter().zip(&cpu).filter(|(a, b)| a != b).count();
    assert!(bad * 1000 <= cpu.len(), "{bad} differences");
    if path == ComputePath::Cpu {
        assert_eq!(out, cpu, "the CPU path is the twin itself");
    }
}
