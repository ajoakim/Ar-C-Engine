//! Regression for the FXC unsigned-carry miscompile (GPB-05): `splitmix(ext(i))` and
//! `splitmix(ext(i + 1))` in one shader must both equal the CPU u64 hash for negative lattice
//! coordinates. FXC (the DX12 shader compiler when `dxcompiler.dll` is absent, as on the hosted
//! Windows runners) folded the carry test `(x + 1 + K) < (x + 1)` to false, dropping the carry of
//! the u64 add in the second instance. Runs on the software adapter; skips only without one. The
//! software constructor defaults the DX12 compiler to FXC, so the regression is live on every
//! machine; `WGPU_DX12_COMPILER=dxc` runs it under DXC, where the test passes without the fix.

use engine_render::{ComputeProgram, ProgramBinding, ProgramBuffer, ProgramPass};
use engine_render_wgpu::WgpuBackend;

static BINDINGS: [ProgramBinding; 6] = [
    ProgramBinding::ReadOnly,
    ProgramBinding::ReadOnly,
    ProgramBinding::ReadOnly,
    ProgramBinding::ReadWrite,
    ProgramBinding::ReadWrite,
    ProgramBinding::ReadWrite,
];

static PROBE: ComputeProgram = ComputeProgram {
    name: "u64-hash-probe",
    wgsl: concat!(
        include_str!("../src/gpu_detail.wgsl"),
        r#"
@compute @workgroup_size(64)
fn probe(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    let iz = bitcast<i32>(descs[i]);
    let s0 = splitmix(ext(iz));
    let s1 = splitmix(ext(iz + 1));
    heights[4u * i] = bitcast<f32>(s0.x);
    heights[4u * i + 1u] = bitcast<f32>(s0.y);
    heights[4u * i + 2u] = bitcast<f32>(s1.x);
    heights[4u * i + 3u] = bitcast<f32>(s1.y);
}
"#
    ),
    entry: "probe",
    bindings: &BINDINGS,
};

fn splitmix(z: u64) -> u64 {
    let mut x = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

#[test]
fn splitmix_of_sign_extended_coordinates_matches_the_cpu() {
    let Ok(mut b) = WgpuBackend::new_offscreen_software(32, 32) else {
        println!("SKIP gpu_u64_hash: no software adapter");
        return;
    };
    let zs: Vec<i32> = vec![
        -203,
        -1,
        -2,
        0,
        5,
        -30,
        100,
        -675,
        i32::MIN,
        i32::MAX,
        -65_536,
    ];
    let words: Vec<u8> = zs.iter().flat_map(|z| z.to_le_bytes()).collect();
    let dummy = [0u8; 16];
    let bufs = [
        ProgramBuffer::Input(&words),
        ProgramBuffer::Input(&dummy),
        ProgramBuffer::Input(&dummy),
        ProgramBuffer::Output(zs.len() as u64 * 16),
        ProgramBuffer::Output(16),
        ProgramBuffer::Output(16),
    ];
    let pass = ProgramPass {
        program: &PROBE,
        buffers: vec![0, 1, 2, 3, 4, 5],
        groups: [(zs.len() as u32).div_ceil(64), 1, 1],
    };
    let run = b.run_program(&bufs, &[pass], &[3]).expect("run");
    let out: Vec<u32> = run.read[0]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect();
    for (k, z) in zs.iter().enumerate() {
        let got = |o: usize| u64::from(out[4 * k + o]) | u64::from(out[4 * k + o + 1]) << 32;
        let ext = |v: i32| i64::from(v) as u64;
        assert_eq!(got(0), splitmix(ext(*z)), "splitmix(ext({z}))");
        assert_eq!(
            got(2),
            splitmix(ext(z.wrapping_add(1))),
            "splitmix(ext({z} + 1))"
        );
    }
}
