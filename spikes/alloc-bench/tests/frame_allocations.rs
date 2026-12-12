//! Allocations per headless frame (`NullBackend`, one mesh, one draw): the baseline recorded in
//! ADR-0054 before any per-frame arena. Run `cargo test -p alloc-bench -- --nocapture`.
#![allow(unsafe_code, clippy::result_large_err)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering};

use engine_sdk::prelude::*;
use engine_sdk::{Engine, EngineConfig, NullBackend, Runtime};

struct Counting;
static ALLOCS: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);

// SAFETY: forwards every call unchanged to `System`; the counters are relaxed atomics.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        BYTES.fetch_add(l.size() as u64, Ordering::Relaxed);
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        BYTES.fetch_add(n as u64, Ordering::Relaxed);
        unsafe { System.realloc(p, l, n) }
    }
}

#[global_allocator]
static A: Counting = Counting;

struct Tri;
impl App for Tri {
    fn setup(&mut self, res: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        let v = |p: [f32; 3]| VertexPosColor {
            position: p,
            color: [1.0; 3],
        };
        let mesh = res.create_mesh(
            "tri",
            &[
                v([-0.5, -0.4, 0.0]),
                v([0.5, -0.4, 0.0]),
                v([0.0, 0.5, 0.0]),
            ],
        )?;
        let root = scene.frames.root();
        scene.camera = Camera::new(WorldPos::from_xyz(root, 0.0, 0.0, 2.0)?);
        scene.items.push(RenderItem::new(
            mesh,
            WorldPos::from_xyz(root, 0.0, 0.0, 0.0)?,
        ));
        Ok(())
    }
    fn update(&mut self, _: f64, _: &mut SceneState) -> AppControl {
        AppControl::Continue
    }
}

#[test]
fn per_frame_allocations_are_counted() {
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new()).unwrap();
    let mut app = Tri;
    rt.setup(&mut app).unwrap();
    for _ in 0..20 {
        rt.frame(&mut app, 0.016).unwrap();
    }
    const N: u64 = 200;
    let (a0, b0) = (
        ALLOCS.load(Ordering::Relaxed),
        BYTES.load(Ordering::Relaxed),
    );
    for _ in 0..N {
        rt.frame(&mut app, 0.016).unwrap();
    }
    let allocs = ALLOCS.load(Ordering::Relaxed) - a0;
    let bytes = BYTES.load(Ordering::Relaxed) - b0;
    println!("per frame: {} allocations, {} bytes", allocs / N, bytes / N);
    // NullBackend keeps every frame it records, so its own growth is part of this number.
    assert!(allocs > 0, "the counting allocator is not installed");
}
