//! Phase 54 (PERF-03): timing of the CPU renderer, informational (no timing gate; run with
//! `cargo test --release -p conventional-3d --test lab_perf_bench -- --nocapture`). The only
//! assertion is that every thread count gives the same image.

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use conventional_3d::lab::{
    load_sheet, load_sheet_slots, render_jobs, render_sheet, render_sheet_jobs,
    sheet_materials_dir, sheet_models_dir,
};
use conventional_3d::lab_mesh::default_model_mesh;
use engine_sdk::Vec3;

#[test]
fn two_k_reference_sheet_by_thread_count() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/sheets/reference.sheet.ron");
    let mut sheet = load_sheet(&path).unwrap();
    sheet.resolution = (2048, 2048);
    let mats = load_sheet_slots(
        &sheet,
        &sheet_materials_dir(&sheet, Some(&path)),
        &sheet_models_dir(&sheet, Some(&path)),
    )
    .unwrap();
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    println!("2048x2048 nine-material reference sheet, {cores} logical cores");
    let t = Instant::now();
    let single = render_sheet(&sheet, &mats).unwrap();
    println!(
        "  1 thread (render_sheet): {:.2} s",
        t.elapsed().as_secs_f64()
    );
    let (sheet, mats) = (Arc::new(sheet), Arc::new(mats));
    for threads in [2, 4, cores.max(2)] {
        let jobs = render_jobs(threads).unwrap();
        let t = Instant::now();
        let img = render_sheet_jobs(&jobs, &sheet, &mats).unwrap();
        println!("  {threads} threads: {:.2} s", t.elapsed().as_secs_f64());
        assert_eq!(img, single, "{threads} threads");
    }
}

#[test]
fn bvh_against_brute_force_on_the_sample_model() {
    let mesh = default_model_mesh("rounded_cube.glb").unwrap();
    let n = 400;
    let o = Vec3::new(0.0, 0.0, 5.0);
    let rays: Vec<Vec3> = (0..n * n)
        .map(|k| {
            let (i, j) = ((k % n) as f32, (k / n) as f32);
            let (x, y) = (i / n as f32 * 2.0 - 1.0, j / n as f32 * 2.0 - 1.0);
            Vec3::new(x * 0.25, y * 0.25, -1.0).normalize()
        })
        .collect();
    let t = Instant::now();
    let a: Vec<_> = rays.iter().map(|d| mesh.closest(o, *d)).collect();
    let bvh = t.elapsed().as_secs_f64();
    let t = Instant::now();
    let b: Vec<_> = rays.iter().map(|d| mesh.closest_brute(o, *d)).collect();
    let brute = t.elapsed().as_secs_f64();
    println!(
        "{} triangles, {} rays: bvh {:.3} s, brute force {:.3} s ({:.0}x), bvh {} KiB",
        mesh.tris.len(),
        rays.len(),
        bvh,
        brute,
        brute / bvh.max(1e-9),
        mesh.bvh_bytes() / 1024
    );
    assert_eq!(a, b);
}
