//! Phase 31 (COL-03, COL-05): the generic tile array. Upload and readback round trip, the WGSL
//! sampling kernel against the CPU twin, a synthesising test kernel through both outputs (storage
//! texture and buffer copy) with identical bytes, the per-adapter output choice and the draw
//! texture hand-off. Runs on the software adapter too (no hardware-only numbers asserted).

mod support;

use engine_render::{
    ComputeProgram, ProgramBinding, ProgramBuffer, ProgramPass, RenderBackend, TileArray,
    TileArrayDesc, TileOutput, choose_tile_output, edge_aligned_uv,
};
use engine_render_wgpu::WgpuBackend;

const SIZE: u32 = 64;
// The texture entry lives in its own module: a binding index cannot be two kinds in one module.
const SRC_TEX: &str = "
@group(0) @binding(0) var<storage, read> params: array<u32>;
@group(0) @binding(1) var out_tex: texture_storage_2d_array<rgba8unorm, write>;
@compute @workgroup_size(64)
fn fill_tex(@builtin(global_invocation_id) g: vec3<u32>) {
    let t = g.x;
    if t >= 64u * 64u { return; }
    let x = t % 64u;
    let y = t / 64u;
    let c = vec4<f32>(f32(x * 4u) / 255.0, f32(y * 4u) / 255.0, f32((g.y + params[0]) * 30u) / 255.0, 1.0);
    textureStore(out_tex, vec2<i32>(i32(x), i32(y)), i32(g.y), c);
}
";
const BUF_BINDINGS: [ProgramBinding; 2] = [ProgramBinding::ReadOnly, ProgramBinding::ReadWrite];
const TEX_BINDINGS: [ProgramBinding; 1] = [ProgramBinding::ReadOnly];
static FILL_BUF: ComputeProgram = ComputeProgram {
    name: "test_tile_fill_buf",
    wgsl: SRC_BUF,
    entry: "fill_buf",
    bindings: &BUF_BINDINGS,
};
static FILL_TEX: ComputeProgram = ComputeProgram {
    name: "test_tile_fill_tex",
    wgsl: SRC_TEX,
    entry: "fill_tex",
    bindings: &TEX_BINDINGS,
};
const SRC_BUF: &str = "
@group(0) @binding(0) var<storage, read> params: array<u32>;
@group(0) @binding(1) var<storage, read_write> out_buf: array<u32>;
@compute @workgroup_size(64)
fn fill_buf(@builtin(global_invocation_id) g: vec3<u32>) {
    let t = g.x;
    if t >= 64u * 64u { return; }
    let x = t % 64u;
    let y = t / 64u;
    let r = x * 4u;
    let gg = y * 4u;
    let b = (g.y + params[0]) * 30u;
    out_buf[g.y * 4096u + t] = r | (gg << 8u) | (b << 16u) | (255u << 24u);
}
";

/// Any adapter except a paravirtual one (CI macOS), software included: the kernels are WARP-safe.
fn adapter() -> Option<WgpuBackend> {
    let b = support::any(64, 64)?;
    if b.adapter_summary().to_lowercase().contains("paravirtual") {
        return None;
    }
    Some(b)
}

fn desc(layers: u32) -> TileArrayDesc {
    TileArrayDesc { size: SIZE, layers }
}

fn expected(layer: u32, base: u32) -> Vec<u8> {
    let mut v = Vec::new();
    for y in 0..SIZE {
        for x in 0..SIZE {
            v.extend_from_slice(&[
                (x * 4) as u8,
                (y * 4) as u8,
                ((layer + base) * 30) as u8,
                255,
            ]);
        }
    }
    v
}

fn wait(b: &mut WgpuBackend, key: u64, layer: u32, want: &[u8]) -> Vec<u8> {
    // Readback is blocking but the fill may still be queued: poll boundedly.
    let mut got = Vec::new();
    for _ in 0..50 {
        got = b.tile_array_read(key, layer).expect("read");
        if got == want {
            break;
        }
    }
    got
}

#[test]
fn upload_and_read_round_trip_and_bad_input_is_refused() {
    let Some(mut b) = adapter() else {
        println!("SKIP tile_array_gpu: no adapter");
        return;
    };
    b.tile_array_create(1, desc(3)).expect("create");
    let tile = expected(2, 0);
    b.tile_array_upload(1, 2, &tile).expect("upload");
    assert!(b.tile_array_read(1, 2).expect("read") == tile);
    assert!(b.tile_array_read(1, 0).expect("read")[..4] == [0, 0, 0, 0]);
    assert!(b.tile_array_upload(1, 3, &tile).is_err());
    assert!(b.tile_array_upload(1, 0, &tile[..8]).is_err());
    assert!(
        b.tile_array_create(
            2,
            TileArrayDesc {
                size: 48,
                layers: 1
            }
        )
        .is_err()
    );
    assert!(b.tile_array_release(1));
    assert!(b.tile_array_read(1, 0).is_err());
}

#[test]
fn gpu_sampling_matches_the_cpu_twin() {
    let Some(mut b) = adapter() else {
        println!("SKIP tile_array_gpu: no adapter");
        return;
    };
    if !b.program_supported(4) {
        return;
    }
    let mut cpu = TileArray::new(desc(2)).expect("cpu array");
    b.tile_array_create(7, desc(2)).expect("create");
    for l in 0..2 {
        // not a smooth image: a hashed pattern, so interpolation errors show
        let tile: Vec<u8> = (0..SIZE * SIZE * 4)
            .map(|i| (i.wrapping_mul(2_654_435_761).rotate_left(l * 7 + 3) >> 24) as u8)
            .collect();
        cpu.set_layer(l, &tile).expect("cpu layer");
        b.tile_array_upload(7, l, &tile).expect("upload");
    }
    let mut q = Vec::new();
    for i in 0..300u32 {
        let u = (i * 37 % 101) as f32 / 100.0;
        let v = (i * 53 % 97) as f32 / 96.0;
        q.push([(i % 2) as f32, u, v]);
    }
    q.push([1.0, edge_aligned_uv(0.0, SIZE), edge_aligned_uv(1.0, SIZE)]);
    q.push([0.0, -0.2, 1.3]);
    let gpu = b.tile_array_sample(7, &q).expect("sample");
    let mut worst = 0f32;
    for (qq, g) in q.iter().zip(&gpu) {
        let c = cpu.sample(qq[0] as u32, qq[1], qq[2]);
        for k in 0..4 {
            worst = worst.max((c[k] - g[k]).abs());
        }
    }
    assert!(
        worst < 0.01,
        "worst channel difference {worst} (0..255 units)"
    );
}

#[test]
fn storage_texture_and_buffer_outputs_agree_and_the_choice_follows_the_adapter() {
    let Some(mut b) = adapter() else {
        println!("SKIP tile_array_gpu: no adapter");
        return;
    };
    let caps = b.capabilities();
    if !b.program_supported(4) {
        return;
    }
    let tiles = 3u32;
    let params = 5u32.to_le_bytes();
    // buffer path (always available): kernel output kept resident, copied into the array
    b.tile_array_create(10, desc(tiles)).expect("create");
    let bytes = u64::from(SIZE * SIZE * 4 * tiles);
    b.submit_program_resident(
        99,
        &[ProgramBuffer::Input(&params), ProgramBuffer::Output(bytes)],
        &[ProgramPass {
            program: &FILL_BUF,
            buffers: vec![0, 1],
            groups: [SIZE * SIZE / 64, tiles, 1],
        }],
        &[1],
    )
    .expect("buffer kernel");
    b.tile_array_copy_from_resident(10, 0, tiles, 99, 1)
        .expect("copy");
    for l in 0..tiles {
        let want = expected(l, 5);
        assert!(wait(&mut b, 10, l, &want) == want, "buffer path layer {l}");
    }
    // texture path where the adapter offers it
    let choice = choose_tile_output(&caps);
    println!("tile output on {}: {choice:?}", caps.adapter);
    assert_eq!(
        choice == TileOutput::StorageTexture,
        caps.compute && caps.storage_rgba8
    );
    if choice == TileOutput::StorageTexture {
        b.tile_array_create(11, desc(tiles)).expect("create tex");
        b.tile_array_run_texture_program(11, &FILL_TEX, &[&params], [SIZE * SIZE / 64, tiles, 1])
            .expect("texture kernel");
        for l in 0..tiles {
            let want = expected(l, 5);
            assert!(wait(&mut b, 11, l, &want) == want, "texture path layer {l}");
        }
        // the program binding rules are enforced
        assert!(
            b.tile_array_run_texture_program(11, &FILL_BUF, &[&params], [1, 1, 1])
                .is_err()
        );
    }
    // a layer becomes a draw texture without a readback
    let id = b.tile_array_texture(10, 1, "tile").expect("draw texture");
    b.destroy_texture(id).expect("destroy");
}

#[test]
fn the_all_off_capability_set_selects_the_buffer_output() {
    let Ok(mut b) = WgpuBackend::new_offscreen_no_optional(64, 64) else {
        println!("SKIP tile_array_gpu: no adapter");
        return;
    };
    let caps = b.capabilities();
    assert!(
        !caps.storage_rgba8,
        "no optional output under the all-off set"
    );
    assert_eq!(choose_tile_output(&caps), TileOutput::Buffer);
    assert!(
        b.tile_array_run_texture_program(1, &FILL_TEX, &[&[0, 0, 0, 0]], [1, 1, 1])
            .is_err()
    );
}
