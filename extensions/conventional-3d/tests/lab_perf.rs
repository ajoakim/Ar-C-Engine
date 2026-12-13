//! Phase 54 (PERF-01, PERF-02, ADR-0069): threaded rendering is byte-identical to one thread, and
//! the BVH returns exactly the brute-force hits. No timing here (see `lab_perf_bench.rs`).

use std::path::Path;
use std::sync::Arc;

use conventional_3d::lab::{
    Sheet, load_sheet, load_sheet_slots, render_jobs, render_sheet, render_sheet_jobs,
    sheet_materials_dir, sheet_models_dir,
};
use conventional_3d::lab_mesh::{LabMesh, LabVertex, default_model_mesh};
use engine_sdk::Vec3;

fn sheet(name: &str, w: u32, h: u32) -> (Sheet, Vec<conventional_3d::MaterialData>) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("assets/sheets")
        .join(format!("{name}.sheet.ron"));
    let mut s = load_sheet(&path).unwrap();
    s.resolution = (w, h);
    let mats = load_sheet_slots(
        &s,
        &sheet_materials_dir(&s, Some(&path)),
        &sheet_models_dir(&s, Some(&path)),
    )
    .unwrap();
    (s, mats)
}

#[test]
fn any_thread_count_gives_the_single_thread_image() {
    for (name, w, h) in [("reference", 300, 300), ("model", 450, 150)] {
        let (s, mats) = sheet(name, w, h);
        let single = render_sheet(&s, &mats).unwrap();
        let (s, mats) = (Arc::new(s), Arc::new(mats));
        for threads in [2, 3, 7] {
            let jobs = render_jobs(threads).unwrap();
            let img = render_sheet_jobs(&jobs, &s, &mats).unwrap();
            assert_eq!(img, single, "{name} with {threads} threads");
        }
    }
}

/// A deterministic soup of small triangles in the unit ball.
fn soup(n: usize) -> LabMesh {
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = move || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((state >> 40) as f32) / 16_777_216.0 * 2.0 - 1.0
    };
    let v = |p: [f32; 3]| LabVertex {
        p,
        n: [0.0, 0.0, 1.0],
        uv: [0.0, 0.0],
        t: [1.0, 0.0, 0.0, 1.0],
    };
    let tris = (0..n)
        .map(|_| {
            let c = [next() * 0.8, next() * 0.8, next() * 0.8];
            let mut p = || {
                [
                    c[0] + next() * 0.1,
                    c[1] + next() * 0.1,
                    c[2] + next() * 0.1,
                ]
            };
            [v(p()), v(p()), v(p())]
        })
        .collect();
    LabMesh::new(tris)
}

fn rays(n: usize) -> Vec<(Vec3, Vec3)> {
    let mut out = Vec::new();
    let o = Vec3::new(0.0, 0.0, 5.0);
    for i in 0..n {
        for j in 0..n {
            let (x, y) = (
                (i as f32 + 0.5) / n as f32 * 2.0 - 1.0,
                (j as f32 + 0.5) / n as f32 * 2.0 - 1.0,
            );
            out.push((o, Vec3::new(x * 0.25, y * 0.25, -1.0).normalize()));
        }
    }
    // Axis-aligned directions exercise the zero components of the slab test.
    for d in [Vec3::NEG_Z, Vec3::X, Vec3::NEG_Y] {
        out.push((d * -3.0 + Vec3::new(0.01, 0.02, 0.03) * (1.0 - d.abs()), d));
    }
    out
}

#[test]
fn bvh_matches_brute_force_on_a_soup_and_stays_small() {
    let mesh = soup(3000);
    let mut hits = 0;
    for (o, d) in rays(120) {
        let (a, b) = (mesh.closest(o, d), mesh.closest_brute(o, d));
        assert_eq!(a, b, "ray {o:?} {d:?}");
        hits += usize::from(a.is_some());
    }
    assert!(hits > 500, "the rays hit the soup: {hits}");
    // At most 2 nodes of 32 bytes and one 4-byte order entry per triangle: 68 bytes, in practice
    // about 20 (leaves of 2 to 4 triangles).
    assert!(
        mesh.bvh_bytes() <= 68 * mesh.tris.len(),
        "{}",
        mesh.bvh_bytes()
    );
}

#[test]
fn bvh_matches_brute_force_on_the_sample_model() {
    let mesh = default_model_mesh("rounded_cube.glb").unwrap();
    let mut hits = 0;
    for (o, d) in rays(160) {
        let (a, b) = (mesh.closest(o, d), mesh.closest_brute(o, d));
        assert_eq!(a, b, "ray {o:?} {d:?}");
        hits += usize::from(a.is_some());
    }
    assert!(hits > 3000, "the rays hit the model: {hits}");
    assert!(mesh.bvh_bytes() <= 68 * mesh.tris.len());
}
