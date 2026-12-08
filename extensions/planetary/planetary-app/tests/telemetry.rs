//! Deterministic telemetry tests (SimClock only).

use engine_sdk::{Engine, EngineConfig, NullBackend, Runtime};
use planetary_app::telemetry::{csv_columns, csv_header, csv_row};
use planetary_app::{
    ALTITUDE_BANDS, AppSettings, Clock, FrameSample, PlanetaryApp, SimClock, band_of, summarize,
};

const MASTER_HEADER: &str = "frame,sim_time_s,frame_ms,prepare_ms,gpu_frame_ms,prep_select_ms,prep_closure_ms,prep_score_ms,prep_cull_ms,prep_setbuild_ms,prep_requests_ms,reselect_skipped,prep_lookups,altitude_m,nominal_altitude_m,center_distance_m,nodes_visited,leaves,wanted_leaves,drawn_leaves,held_meshes,pending,in_flight,awaiting_upload,started,completions,uploads,uploaded_bytes,evicted,cancelled,destroyed,upload_rejects,pending_requests,draw_items,culled_draws,tau_eff,forced_splits,trimmed_splits,culled_horizon,culled_frustum,node_budget_hit,leaf_budget_hit,level_changes,drawn_appeared,drawn_disappeared,cull_toggles,overlap_pairs,flipflops,flipflops_unexplained,morph_min,morph_mean,morph_first_frame_defects,handover_gap_max,multi_level_handovers,rt_update_ms,rt_tick_ms,rt_gpu_frame_ms,rt_extract_ms,rt_packet_ms,rt_submit_ms,be_hdr_compile_ms,be_uniforms_ms,be_scene_encode_ms,be_post_encode_ms,be_queue_submit_ms,be_acquire_present_ms,gpu_scene_ms,gpu_sky_ms,gpu_bloom_ms,gpu_composite_ms,gpu_clouds_ms,gpu_total_ms,gf_upload_ms,gf_effective_ms,gf_draws_ms,gf_bookkeeping_ms,gpu_cull_ms,cull_total,cull_visible,ds_height_hits,ds_height_misses,ds_colour_hits,ds_colour_misses,ds_water_hits,ds_water_misses,ds_resident_bytes,ds_missing_lookups";

#[test]
fn gpu_total_ignores_the_appended_fields() {
    let g = engine_sdk::GpuPassTimings {
        glare_ms: 1.0,
        rt_ms: 2.0,
        as_build_ms: 3.0,
        denoise_ms: 4.0,
        ..Default::default()
    };
    assert_eq!(g.total_ms(), 0.0);
}

#[test]
fn p95_nearest_rank() {
    assert_eq!(summarize(&[]).count, 0);
    let v: Vec<f64> = (1..=100).map(f64::from).collect();
    let s = summarize(&v);
    assert_eq!(s.count, 100);
    assert!((s.avg_ms - 50.5).abs() < 1e-9);
    assert!((s.p95_ms - 95.0).abs() < 1e-9);
    assert!((s.max_ms - 100.0).abs() < 1e-9);
    assert!((s.fps - 1000.0 / 50.5).abs() < 1e-9);
}

#[test]
fn band_edges() {
    assert_eq!(band_of(2_000_000.0), 0);
    assert_eq!(band_of(500_000.0), 1);
    assert_eq!(band_of(50_000.0), 2);
    assert_eq!(band_of(5_000.0), 3);
    assert_eq!(band_of(500.0), 4);
    assert_eq!(band_of(50.0), 5);
    assert_eq!(band_of(-10.0), 5);
    assert_eq!(ALTITUDE_BANDS.len(), 6);
}

#[test]
fn sim_clock_steps() {
    let mut c = SimClock::new(1_000);
    assert_eq!(c.now_ns(), 0);
    assert_eq!(c.now_ns(), 1_000);
    assert_eq!(c.now_ns(), 2_000);
}

#[test]
fn csv_columns_match_header() {
    let row = csv_row(&FrameSample::default());
    let n = csv_header().split(',').count();
    assert_eq!(row.split(',').count(), n);
    assert_eq!(csv_columns(), n);
    assert!(csv_header().starts_with("frame,sim_time_s,frame_ms"));
    // Every master column keeps its position; new columns are only appended.
    assert!(csv_header().starts_with(MASTER_HEADER));
    assert!(
        csv_header()
            .contains(",gpu_glare_ms,gpu_rt_ms,gpu_as_build_ms,gpu_denoise_ms,gpu_decode_ms")
    );
    assert!(csv_header().contains("gpu_frame_ms,prep_select_ms,prep_closure_ms,prep_score_ms,prep_cull_ms,prep_setbuild_ms,prep_requests_ms,reselect_skipped,prep_lookups,altitude_m"));
    let churn = [
        "level_changes",
        "drawn_appeared",
        "drawn_disappeared",
        "cull_toggles",
        "overlap_pairs",
        "flipflops",
        "flipflops_unexplained",
    ];
    let cols: Vec<&str> = csv_header().split(',').collect();
    // The churn and morph columns end at `multi_level_handovers`; the runtime, backend, GPU and
    // `gpu_frame` timing columns (plan 16) are appended after it.
    let end = cols
        .iter()
        .position(|c| *c == "multi_level_handovers")
        .expect("multi_level_handovers")
        + 1;
    assert_eq!(&cols[end - 12..end - 5], &churn);
    assert_eq!(
        &cols[end - 5..end],
        &[
            "morph_min",
            "morph_mean",
            "morph_first_frame_defects",
            "handover_gap_max",
            "multi_level_handovers"
        ]
    );
    let s = FrameSample {
        level_changes: 1,
        drawn_appeared: 2,
        drawn_disappeared: 3,
        cull_toggles: 4,
        overlap_pairs: 5,
        flipflops: 6,
        flipflops_unexplained: 7,
        morph_min: 0.25,
        morph_mean: 0.5,
        morph_first_frame_defects: 8,
        handover_gap_max: 0.75,
        multi_level_handovers: 9,
        ..FrameSample::default()
    };
    let row = csv_row(&s);
    let cells: Vec<&str> = row.split(',').collect();
    let end = csv_header()
        .split(',')
        .position(|c| c == "multi_level_handovers")
        .expect("multi_level_handovers")
        + 1;
    assert_eq!(
        &cells[end - 12..end],
        &[
            "1", "2", "3", "4", "5", "6", "7", "0.2500", "0.5000", "8", "0.7500", "9"
        ]
    );
}

#[test]
fn churn_counters_default_to_zero_without_diagnostics() {
    for s in run() {
        assert_eq!(
            (
                s.level_changes,
                s.drawn_appeared,
                s.drawn_disappeared,
                s.cull_toggles,
                s.overlap_pairs,
                s.flipflops,
                s.flipflops_unexplained
            ),
            (0, 0, 0, 0, 0, 0, 0)
        );
    }
}

fn run() -> Vec<FrameSample> {
    let mut settings = AppSettings::default();
    settings.terrain.settle_each_frame = true;
    settings.terrain.cells_per_edge = 8;
    let mut app = PlanetaryApp::new(settings).unwrap();
    let mut rt = Runtime::new(Engine::new(EngineConfig::default()), NullBackend::new()).unwrap();
    rt.setup(&mut app).unwrap();
    for _ in 0..20 {
        rt.frame(&mut app, 1.0 / 60.0).unwrap();
    }
    let out: Vec<FrameSample> = app.telemetry().recent().cloned().collect();
    assert_eq!(app.frames_recorded(), 20);
    app.shutdown();
    rt.shutdown().unwrap();
    out
}

#[test]
fn headless_samples_are_deterministic() {
    // The runtime stage timings (`prev`) are real wall-clock measurements; everything else is
    // driven by the simulated telemetry clock and must repeat exactly.
    let strip = |mut v: Vec<FrameSample>| {
        for s in &mut v {
            s.prev = Default::default();
        }
        v
    };
    let a = strip(run());
    let b = strip(run());
    assert_eq!(a.len(), 20);
    let frames: Vec<u64> = a.iter().map(|s| s.frame).collect();
    assert_eq!(frames, (1..=20).collect::<Vec<u64>>());
    assert_eq!(a, b);
}

#[test]
fn morph_columns_are_fed_from_the_terrain_report() {
    for s in run() {
        assert!((0.0..=1.0).contains(&s.morph_min), "{}", s.morph_min);
        assert!(
            (s.morph_min..=1.0).contains(&s.morph_mean),
            "{}",
            s.morph_mean
        );
        assert!((0.0..=1.0).contains(&s.handover_gap_max));
        assert_eq!(s.morph_first_frame_defects, 0);
    }
}

#[test]
fn scope_columns_are_fed_in_scope_order_and_deterministic() {
    let s = FrameSample {
        prep_scope_ms: [1.0, 2.0, 3.0, 4.0, 5.0, 6.0],
        ..FrameSample::default()
    };
    let row = csv_row(&s);
    let cols: Vec<&str> = csv_header().split(',').collect();
    let cells: Vec<&str> = row.split(',').collect();
    let at = cols.iter().position(|c| *c == "prep_select_ms").unwrap();
    assert_eq!(
        &cells[at..at + 6],
        &["1.000", "2.000", "3.000", "4.000", "5.000", "6.000"]
    );
    // Under the simulated clock every scope costs a deterministic number of ticks.
    let strip = |mut v: Vec<FrameSample>| {
        for s in &mut v {
            s.prev = Default::default();
        }
        v
    };
    let a = strip(run());
    assert!(a.iter().skip(2).all(|f| f.prep_scope_ms[0] > 0.0));
    assert_eq!(a, strip(run()));
}

/// STRM-03: a hitch is a frame over twice the median; the count is a pure function.
#[test]
fn hitch_count_is_frames_over_twice_the_median() {
    use planetary_app::telemetry::hitch_count;
    assert_eq!(hitch_count(&[]), 0);
    assert_eq!(hitch_count(&[10.0; 20]), 0);
    let mut v = vec![10.0; 20];
    v[3] = 25.0; // above 20 ms
    v[7] = 20.0; // exactly twice: not a hitch
    v[11] = 100.0;
    assert_eq!(hitch_count(&v), 2);
    // Even length: the median is the mean of the two middle values.
    assert_eq!(hitch_count(&[10.0, 10.0, 10.0, 31.0]), 1);
}

/// Phase 32: the GPU stage columns are appended, in order, at the end of the header and the row.
#[test]
fn gpu_stage_columns_are_appended() {
    let h = csv_header();
    assert!(h.ends_with(
        "gpu_decode_ms,gpu_detail_ms,gpu_colour_ms,gpu_stage_resident_bytes,gpu_stage_peak_bytes,gpu_promoted,gpu_colour_tiles,gpu_fallbacks,gpu_submitted"
    ));
    let mut s = FrameSample::default();
    s.gpu.promoted = 7;
    s.gpu.resident_bytes = 1234;
    let row = csv_row(&s);
    assert_eq!(row.split(',').count(), h.split(',').count());
    let cols: Vec<&str> = row.split(',').collect();
    let n = cols.len();
    assert_eq!(cols[n - 4], "7", "gpu_promoted");
    assert_eq!(cols[n - 6], "1234", "gpu_stage_resident_bytes");
}
