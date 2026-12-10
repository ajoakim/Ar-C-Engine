//! Phase 32 (STRM-01, STRM-02, TER-02): the non-blocking stage surface of the backend. A program
//! writes a stream, a fence reports it without waiting, and the scatter kernel copies it into
//! the interleaved vertex buffer of a mesh on the GPU. Runs on the software and the hardware
//! adapter; skips when there is none. The blocking-wait counter must not move over the stage
//! calls (the final readback is a test tool and is excluded).

mod support;

use engine_render::{
    BufferDesc, BufferUsage, ComputeProgram, FenceState, PackScatterSpec, ProgramBinding,
    ProgramBuffer, ProgramPass, RenderBackend, ScatterSpec, pack_scatter_cpu,
};
use engine_render_wgpu::WgpuBackend;

const SRC: &str = "
@group(0) @binding(0) var<storage, read> xs: array<f32>;
@group(0) @binding(1) var<storage, read_write> ys: array<f32>;
@compute @workgroup_size(64)
fn stream(@builtin(global_invocation_id) g: vec3<u32>) {
    let i = g.x;
    if i < arrayLength(&ys) / 4u {
        ys[i * 4u] = xs[i];
        ys[i * 4u + 1u] = xs[i] * 2.0;
        ys[i * 4u + 2u] = xs[i] * 3.0;
        ys[i * 4u + 3u] = -1.0;
    }
}
";
const TILE_SRC: &str = "
@group(0) @binding(0) var<storage, read> xs: array<f32>;
@group(0) @binding(1) var<storage, read_write> ys: array<u32>;
@compute @workgroup_size(64)
fn tile(@builtin(global_invocation_id) g: vec3<u32>) {
    let i = g.x;
    if i < arrayLength(&ys) {
        ys[i] = 0xFF000000u | (i * 0x010203u & 0x00FFFFFFu);
    }
}
";
static TILE: ComputeProgram = ComputeProgram {
    name: "test_tile",
    wgsl: TILE_SRC,
    entry: "tile",
    bindings: &BINDINGS,
};
const BINDINGS: [ProgramBinding; 2] = [ProgramBinding::ReadOnly, ProgramBinding::ReadWrite];
static STREAM: ComputeProgram = ComputeProgram {
    name: "test_stream",
    wgsl: SRC,
    entry: "stream",
    bindings: &BINDINGS,
};

fn floats(b: &[u8]) -> Vec<f32> {
    b.as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect()
}

/// The wait counter is process wide: the two adapters' tests must not overlap.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn run(b: &mut WgpuBackend) {
    let _guard = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let n = 100usize;
    let host_ok = b.compute_host().is_some();
    if !host_ok {
        println!("SKIP stage_gpu: adapter has no compute");
        return;
    }
    // A vertex buffer of 100 vertices x 8 words, position at words 0..3, normal at 3..6.
    let init: Vec<u8> = (0..n * 8).flat_map(|_| 7.0f32.to_le_bytes()).collect();
    let vb = b
        .create_buffer(
            &BufferDesc {
                label: "stage-vb",
                usage: BufferUsage::Vertex,
            },
            &init,
        )
        .expect("vertex buffer");
    let xs: Vec<u8> = (0..n).flat_map(|i| (i as f32).to_le_bytes()).collect();
    let bufs = [
        ProgramBuffer::Input(&xs),
        ProgramBuffer::Output((n * 16) as u64),
    ];
    let passes = [ProgramPass {
        program: &STREAM,
        buffers: vec![0, 1],
        groups: [(n as u32).div_ceil(64), 1, 1],
    }];
    let waits0 = b.compute_host().expect("host").blocking_waits();
    let host = b.compute_host().expect("host");
    let fence = host
        .submit(1, "dispatch:test_stream", &bufs, &passes, &[1])
        .expect("submit");
    // Poll without waiting; a bounded number of non-blocking polls with a sleep between.
    let mut state = FenceState::Pending;
    for _ in 0..2000 {
        state = host.fence(fence);
        if state != FenceState::Pending {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert_eq!(state, FenceState::Ready, "fence became ready");
    host.scatter(
        1,
        1,
        vb,
        ScatterSpec {
            count: n as u32,
            comps: 3,
            dst_stride: 8,
            dst_offset: 0,
            src_stride: 4,
            src_offset: 0,
        },
    )
    .expect("scatter");
    // The normal slot gets the same stream from word 3: a second scatter with another offset.
    host.scatter(
        1,
        1,
        vb,
        ScatterSpec {
            count: 10,
            comps: 3,
            dst_stride: 8,
            dst_offset: 3,
            src_stride: 4,
            src_offset: 40,
        },
    )
    .expect("scatter 2");
    assert!(
        host.scatter(
            1,
            1,
            vb,
            ScatterSpec {
                count: 1000,
                comps: 3,
                dst_stride: 8,
                dst_offset: 0,
                src_stride: 4,
                src_offset: 0
            }
        )
        .is_err(),
        "range check"
    );
    let waits1 = host.blocking_waits();
    assert_eq!(waits0, waits1, "no blocking wait on the stage path");
    // Timings by name arrive without waiting.
    let mut named = false;
    for _ in 0..2000 {
        let t = b.timings();
        if t.kernels
            .as_slice()
            .iter()
            .any(|(n, _)| *n == "dispatch:test_stream")
        {
            named = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(named, "named kernel timing");
    let out = floats(&b.vertex_buffer_read(vb).expect("read"));
    for i in 0..n {
        let v = &out[i * 8..i * 8 + 8];
        let x = i as f32;
        assert_eq!(&v[0..3], &[x, 2.0 * x, 3.0 * x], "position {i}");
        if i < 10 {
            let y = (i + 10) as f32;
            assert_eq!(&v[3..6], &[y, 2.0 * y, 3.0 * y], "normal {i}");
        } else {
            assert_eq!(&v[3..6], &[7.0, 7.0, 7.0], "untouched {i}");
        }
        assert_eq!(&v[6..8], &[7.0, 7.0], "uv untouched {i}");
    }
    assert!(b.compute_host().expect("host").release(1));
    assert_eq!(b.compute_host().expect("host").resident().bytes, 0);
    pack_scatter(b);
}

/// Phase 33 (DRAW-01): the pack-scatter kernel against its CPU twin, bit for bit.
fn pack_scatter(b: &mut WgpuBackend) {
    let (cells, tile_n, stride) = (7u32, 16u32, 20u32);
    let nv = ((cells + 1) * (cells + 1)) as usize;
    let seed: Vec<u32> = (0..nv * stride as usize)
        .map(|i| 0x4000_0000 | ((i as u32 * 7919) & 0x00FF_FFFF))
        .collect();
    let init: Vec<u8> = seed.iter().flat_map(|w| w.to_le_bytes()).collect();
    let vb = b
        .create_buffer(
            &BufferDesc {
                label: "pack-vb",
                usage: BufferUsage::Vertex,
            },
            &init,
        )
        .expect("vertex buffer");
    let n = (tile_n * tile_n) as usize;
    let xs = vec![0u8; n * 4];
    let bufs = [
        ProgramBuffer::Input(&xs),
        ProgramBuffer::Output((n * 4) as u64),
    ];
    let passes = [ProgramPass {
        program: &TILE,
        buffers: vec![0, 1],
        groups: [(n as u32).div_ceil(64), 1, 1],
    }];
    let host = b.compute_host().expect("host");
    let fence = host
        .submit(2, "dispatch:test_tile", &bufs, &passes, &[1])
        .expect("submit");
    let mut state = FenceState::Pending;
    for _ in 0..2000 {
        state = host.fence(fence);
        if state != FenceState::Pending {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert_eq!(state, FenceState::Ready);
    let spec = PackScatterSpec {
        cells,
        tile: tile_n,
        src_offset: 0,
        dst_stride: stride,
        dst_offset: 13,
    };
    host.scatter_pack(2, 1, vb, spec).expect("pack scatter");
    let bad = PackScatterSpec {
        dst_offset: 19 * 1000,
        ..spec
    };
    assert!(host.scatter_pack(2, 1, vb, bad).is_err(), "range check");
    let tile: Vec<u32> = (0..n as u32)
        .map(|i| 0xFF00_0000 | ((i * 0x01_0203) & 0x00FF_FFFF))
        .collect();
    let mut expect = seed.clone();
    pack_scatter_cpu(&tile, &mut expect, spec).expect("twin");
    let got: Vec<u32> = b
        .vertex_buffer_read(vb)
        .expect("read")
        .chunks(4)
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    assert_eq!(got, expect, "GPU pack scatter equals its CPU twin");
    assert!(b.compute_host().expect("host").release(2));
}

#[test]
fn stage_surface_software_adapter() {
    let Ok(mut b) = WgpuBackend::new_offscreen_software(32, 32) else {
        println!("SKIP stage_gpu: no software adapter");
        return;
    };
    run(&mut b);
}

#[test]
fn stage_surface_hardware() {
    let Some(mut b) = support::hardware(32, 32) else {
        println!("SKIP stage_gpu: no hardware adapter");
        return;
    };
    run(&mut b);
    println!("hardware {}", b.adapter_summary());
}

#[test]
fn no_host_without_compute_policy() {
    // `ARC_GPU_CAPS=none` runs this suite with compute off: no host, so callers stay on the CPU.
    let Some(mut b) = support::any(32, 32) else {
        println!("SKIP stage_gpu: no adapter");
        return;
    };
    let caps_none = std::env::var("ARC_GPU_CAPS").is_ok_and(|v| v == "none");
    if caps_none {
        assert!(b.compute_host().is_none());
    }
}
