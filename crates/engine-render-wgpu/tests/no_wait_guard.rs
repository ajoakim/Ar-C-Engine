//! Phase 32 (STRM-02): the streaming stage never waits for the GPU. Source guard in the style of
//! `banned_ops.rs`: blocking waits (`PollType::Wait`, `wait_indefinitely`, `map_wait(`) exist only
//! in the pinned tool and test APIs below, never in the stage or the host implementation. A new
//! wait anywhere changes a count and fails this test until its owner decides where it may live.

use std::path::Path;

/// `(file, blocking waits)`: readbacks for tests, tools and offscreen capture, and the one-off
/// setup paths. None is called by the `ComputeHost` methods or by `gpu_frame`.
const PINNED: &[(&str, usize)] = &[
    ("ao.rs", 1),
    ("backend.rs", 9), // one is the frame pacer: waits for the submission 3 frames back, never the current one
    ("cloud_shape.rs", 1), // test readback
    ("instancing.rs", 1),
    ("post.rs", 1), // test readback of the cloud-shadow mask
    ("program.rs", 4),
    ("shader_reload.rs", 1), // the test readback only; reload itself never waits on the GPU
    ("tile_array.rs", 2),
    ("test_util.rs", 1), // test readback helper
    ("tile_decode.rs", 1),
    ("rt/gpu_tests.rs", 4),
];

fn count(text: &str) -> usize {
    ["PollType::Wait", "wait_indefinitely", "map_wait("]
        .iter()
        .map(|p| text.matches(p).count())
        .sum()
}

fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(dir).expect("dir") {
        let p = e.expect("entry").path();
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

#[test]
fn waits_are_pinned_to_tool_apis() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    walk(&src, &mut files);
    for f in files {
        let rel = f
            .strip_prefix(&src)
            .expect("rel")
            .to_string_lossy()
            .replace('\\', "/");
        let n = count(&std::fs::read_to_string(&f).expect("read"));
        let want = PINNED
            .iter()
            .find(|(p, _)| *p == rel)
            .map_or(0, |(_, n)| *n);
        assert_eq!(
            n, want,
            "{rel}: blocking waits changed ({n}, pinned {want}); the stage path must not wait"
        );
    }
}

#[test]
fn stage_and_host_impl_have_no_waits() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let stage = std::fs::read_to_string(src.join("stage.rs")).expect("stage.rs");
    assert_eq!(count(&stage), 0);
    let backend = std::fs::read_to_string(src.join("backend.rs")).expect("backend.rs");
    let i = backend
        .find("impl engine_render::ComputeHost for WgpuBackend")
        .expect("host impl");
    assert_eq!(
        count(&backend[i..]),
        0,
        "the ComputeHost impl must not wait"
    );
}
