//! Capability negotiation (CAP-01, CAP-02): the all-off set requests no optional feature, reports
//! every optional flag false and still runs the base compute path; the default set reports what
//! the device was opened with. Skips with a notice when no adapter exists.

use engine_render::{CullBound, CullFrame, RenderBackend};
use engine_render_wgpu::WgpuBackend;

fn one_cell() -> (CullFrame, Vec<CullBound>) {
    let r = 6_371_000.0_f32;
    let frame = CullFrame {
        planes: None,
        eye: [r + 1000.0, 0.0, 0.0],
        eye_radius: r + 1000.0,
        occluder_radius: r - 11_000.0,
    };
    let bound = CullBound {
        dir: [1.0, 0.0, 0.0],
        cos_delta: 0.999,
        sin_delta: 0.045,
        mid_radius: r,
        max_radius: r + 8000.0,
        bound_radius: 1000.0,
    };
    (frame, vec![bound])
}

#[test]
fn all_off_set_requests_no_optional_feature_and_the_base_path_still_runs() {
    let Ok(mut b) = WgpuBackend::new_offscreen_no_optional(64, 64) else {
        println!("SKIP caps_negotiation: no adapter");
        return;
    };
    let c = b.capabilities();
    println!("all-off: {:#?}", c.summary_lines());
    assert!(
        !c.timestamp_query
            && !c.indirect_first_instance
            && !c.multi_draw_indirect
            && !c.subgroups
            && !c.ray_query
            && !c.texture_bc
            && !c.texture_astc,
        "optional capability on in the all-off set: {c:?}"
    );
    assert_eq!(
        c.summary_lines()
            .iter()
            .filter(|l| l.starts_with("fallback:"))
            .count(),
        7
    );
    assert!(!c.adapter.is_empty() && !c.backend.is_empty());
    if c.gpu_cull() {
        let (f, bs) = one_cell();
        let run = b
            .run_cull_kernel(&f, &bs)
            .expect("kernel without optional features");
        assert_eq!(run.visible, vec![true]);
        assert!(run.gpu_ms.is_none(), "no timestamps in the all-off set");
    }
}

#[test]
fn default_set_reports_the_device_features() {
    let Ok(b) = WgpuBackend::new_offscreen(64, 64) else {
        println!("SKIP caps_negotiation: no adapter");
        return;
    };
    let c = b.capabilities();
    println!("negotiated: {:#?}", c.summary_lines());
    // DEC-05: block compression is negotiated and shown, either on or with its fallback.
    let text = c.summary_lines().join(
        "
",
    );
    assert!(text.contains("texture compression BC"), "{text}");
    assert!(text.contains("texture compression ASTC"), "{text}");
    assert_eq!(
        c.texture_bc,
        text.contains("optional on:") && !text.contains("fallback: texture compression BC")
    );
    assert!(!c.adapter.is_empty());
    // The flag comes from the adapter's device type; a name heuristic only works one way
    // (WARP is named "Microsoft Basic Render Driver").
    if b.adapter_summary().to_lowercase().contains("cpu") {
        assert!(c.software);
    }
}
