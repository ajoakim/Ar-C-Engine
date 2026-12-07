//! Phase 30 (TER-02, TER-06): the generic program runner against a CPU computation on the
//! software and the hardware adapter, resident outputs (no readback, byte budget, release),
//! per-program timing and the unsupported path. GPU tests skip on a missing adapter; the
//! hardware test also skips on software and paravirtual adapters.

mod support;

use engine_render::{ComputeProgram, ProgramBinding, ProgramBuffer, ProgramPass, RenderBackend};
use engine_render_wgpu::WgpuBackend;

const SRC: &str = "
@group(0) @binding(0) var<storage, read> xs: array<f32>;
@group(0) @binding(1) var<storage, read_write> ys: array<f32>;
@group(0) @binding(2) var<storage, read_write> zs: array<f32>;
@compute @workgroup_size(64)
fn scale(@builtin(global_invocation_id) g: vec3<u32>) {
    if g.x < arrayLength(&xs) { ys[g.x] = xs[g.x] * 2.0 + 1.0; }
}
@compute @workgroup_size(64)
fn chain(@builtin(global_invocation_id) g: vec3<u32>) {
    if g.x < arrayLength(&xs) { zs[g.x] = ys[g.x] - xs[g.x]; }
}
";
const BINDINGS: [ProgramBinding; 3] = [
    ProgramBinding::ReadOnly,
    ProgramBinding::ReadWrite,
    ProgramBinding::ReadWrite,
];
static SCALE: ComputeProgram = ComputeProgram {
    name: "test_scale",
    wgsl: SRC,
    entry: "scale",
    bindings: &BINDINGS,
};
static CHAIN: ComputeProgram = ComputeProgram {
    name: "test_chain",
    wgsl: SRC,
    entry: "chain",
    bindings: &BINDINGS,
};

fn passes(n: usize) -> Vec<ProgramPass> {
    let groups = [(n as u32).div_ceil(64), 1, 1];
    vec![
        ProgramPass {
            program: &SCALE,
            buffers: vec![0, 1, 2],
            groups,
        },
        ProgramPass {
            program: &CHAIN,
            buffers: vec![0, 1, 2],
            groups,
        },
    ]
}

fn input(n: usize) -> Vec<u8> {
    (0..n)
        .flat_map(|i| (i as f32 * 0.25 - 7.0).to_le_bytes())
        .collect()
}

fn check(b: &mut WgpuBackend) {
    let n = 1000;
    let xs = input(n);
    let bytes = (n * 4) as u64;
    let bufs = [
        ProgramBuffer::Input(&xs),
        ProgramBuffer::Output(bytes),
        ProgramBuffer::Output(bytes),
    ];
    let run = b.run_program(&bufs, &passes(n), &[1, 2]).expect("run");
    let f = |v: &[u8]| -> Vec<f32> {
        v.as_chunks::<4>()
            .0
            .iter()
            .map(|c| f32::from_le_bytes(*c))
            .collect()
    };
    let (ys, zs) = (f(&run.read[0]), f(&run.read[1]));
    for i in 0..n {
        let x = i as f32 * 0.25 - 7.0;
        assert!((ys[i] - (x * 2.0 + 1.0)).abs() <= 1e-4, "ys[{i}]");
        // The second pass sees the first pass's writes.
        assert!((zs[i] - (x + 1.0)).abs() <= 1e-3, "zs[{i}]");
    }
    let t = run.timing.expect("timing");
    println!("program timing {t:?} wall {:.2} ms", run.wall_ms);
    assert!(
        t.gpu || t.notice.is_some(),
        "CPU timers carry the visible notice"
    );

    // Resident: kept outputs, budget, no readback needed to hold them.
    b.set_program_resident_budget(2 * bytes + 100);
    b.submit_program_resident(7, &bufs, &passes(n), &[1, 2])
        .expect("resident");
    let s = b.program_resident_stats();
    assert_eq!((s.sets, s.bytes), (1, 2 * bytes));
    let again = b.program_resident_read(7, 2).expect("read").expect("kept");
    assert_eq!(f(&again), zs);
    // Replacing the key does not double count; a second key over the budget is refused.
    b.submit_program_resident(7, &bufs, &passes(n), &[1, 2])
        .expect("replace");
    assert_eq!(b.program_resident_stats().bytes, 2 * bytes);
    assert!(
        b.submit_program_resident(8, &bufs, &passes(n), &[1])
            .is_err()
    );
    assert!(b.program_resident_release(7));
    assert_eq!(b.program_resident_stats().bytes, 0);
    assert!(b.program_resident_read(7, 2).unwrap().is_none());
    // Bounded wait for the resident timing (it lags by a frame).
    b.set_program_resident_budget(1 << 20);
    b.submit_program_resident(9, &bufs, &passes(n), &[1])
        .expect("resident");
    let mut seen = None;
    for _ in 0..200 {
        seen = b.program_timing();
        if seen.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(seen.is_some(), "resident timing arrives");
    // Invalid input is an error, not a panic.
    let bad = [ProgramBuffer::Input(&xs[..3])];
    assert!(b.run_program(&bad, &passes(n), &[0]).is_err());
}

#[test]
fn program_runner_software_adapter() {
    let Ok(mut b) = WgpuBackend::new_offscreen_software(32, 32) else {
        println!("SKIP program_gpu: no software adapter");
        return;
    };
    if !b.program_supported(3) {
        println!("SKIP program_gpu: software adapter cannot run programs");
        return;
    }
    check(&mut b);
}

#[test]
fn program_runner_hardware() {
    let Some(mut b) = support::hardware(32, 32) else {
        println!("SKIP program_gpu: no hardware adapter");
        return;
    };
    if !b.program_supported(3) {
        println!("SKIP program_gpu: adapter cannot run programs");
        return;
    }
    check(&mut b);
    println!("hardware {}", b.adapter_summary());
}

#[test]
fn programs_are_unsupported_without_compute() {
    let Some(mut b) = support::any(32, 32) else {
        println!("SKIP program_gpu: no adapter");
        return;
    };
    b.disable_kernel_timestamps();
    // `ARC_GPU_CAPS=none` runs this suite with programs off; both outcomes are checked.
    let xs = input(8);
    let bufs = [
        ProgramBuffer::Input(&xs),
        ProgramBuffer::Output(32),
        ProgramBuffer::Output(32),
    ];
    let r = b.run_program(&bufs, &passes(8), &[1]);
    if b.program_supported(3) {
        let r = r.expect("run");
        let t = r.timing.expect("timing");
        assert!(
            !t.gpu && t.notice.is_some(),
            "no timestamps: CPU timers and the notice"
        );
    } else {
        assert!(r.is_err());
        assert!(
            b.submit_program_resident(1, &bufs, &passes(8), &[1])
                .is_err()
        );
    }
    let _ = b.capabilities();
}
