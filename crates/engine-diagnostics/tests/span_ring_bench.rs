//! Cost of the span ring per span: no layer (baseline), layer disabled, layer enabled.
//! Budgets are generous so unoptimised CI builds pass; run with `--release -- --nocapture`
//! for the real numbers (recorded in ADR-0055).

use std::time::Instant;

use engine_diagnostics::SpanProfiler;
use tracing_subscriber::layer::SubscriberExt;

const N: u32 = 200_000;

fn per_span_ns(sub: impl tracing::Subscriber + Send + Sync + 'static) -> f64 {
    tracing::subscriber::with_default(sub, || {
        let t = Instant::now();
        for _ in 0..N {
            let s = tracing::info_span!("bench").entered();
            std::hint::black_box(&s);
        }
        t.elapsed().as_nanos() as f64 / f64::from(N)
    })
}

#[test]
fn ring_cost_per_span_is_within_budget() {
    let base = per_span_ns(tracing_subscriber::registry());
    let off = SpanProfiler::new(8192);
    let disabled = per_span_ns(tracing_subscriber::registry().with(off.layer()));
    let on = SpanProfiler::new(8192);
    on.set_enabled(true);
    let enabled = per_span_ns(tracing_subscriber::registry().with(on.layer()));
    println!(
        "span ring ns/span: baseline {base:.0}, disabled {disabled:.0} (+{:.0}), enabled {enabled:.0} (+{:.0})",
        disabled - base,
        enabled - base
    );
    assert!(off.records().is_empty());
    assert_eq!(on.records().len(), 8192);
    // Disabled: two relaxed loads on top of the registry's own span work.
    assert!(
        disabled - base < 1_000.0,
        "disabled adds {}",
        disabled - base
    );
    // Enabled: one clock read pair, one mutex push.
    assert!(enabled - base < 20_000.0, "enabled adds {}", enabled - base);
}
