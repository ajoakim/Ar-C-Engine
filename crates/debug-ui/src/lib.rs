//! Debug overlay panel: draws an [`engine_diagnostics::DiagnosticsSnapshot`] with egui.
//!
//! Tier 4 crate. Pure `egui` plus the snapshot type: no GPU API and no windowing code, so the
//! panel and its tessellation are testable headless. Painting to a surface and input wiring live
//! in the application and backend crates, not here.

use egui::{Align2, ClippedPrimitive, Color32, Context, RawInput, Rect, Sense, Ui, Vec2, Window};
use engine_diagnostics::{
    DiagnosticsSnapshot, Histogram, PassClock, SettingItem, SettingValue, SpanLine,
};

/// Height of one histogram, in points.
const HIST_HEIGHT: f32 = 36.0;
/// Width of one histogram bar, in points.
const BAR_WIDTH: f32 = 8.0;
/// Most bins drawn per histogram; extra bins are ignored.
const MAX_BINS: usize = 64;
/// Most profiler rows drawn; the rest are cut (rows are sorted by total time within a parent).
const MAX_SPAN_ROWS: usize = 40;

/// Result of running the overlay for one headless frame.
pub struct FrameShapes {
    pub primitives: Vec<ClippedPrimitive>,
    /// Texture uploads the painter must apply (font atlas); call `clear()` to drop them
    /// deliberately, egui panics if they are dropped unapplied.
    pub textures_delta: egui::TexturesDelta,
    pub pixels_per_point: f32,
}

/// Text for a gauge or budget number: whole numbers print as integers (`593`), fractional ones
/// keep two decimals, non-finite values print `n/a`. A ratio that is exactly `1.0` therefore
/// prints as `1`; times use [`fmt_ms`] and always keep decimals.
fn fmt_count(v: f64) -> String {
    if !v.is_finite() {
        "n/a".to_string()
    } else if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v:.2}")
    }
}

/// Text for a duration in milliseconds: always two decimals, non-finite prints `n/a`.
fn fmt_ms(v: f64) -> String {
    if v.is_finite() {
        format!("{v:.2}")
    } else {
        "n/a".to_string()
    }
}

/// Header line of the panel (frame and prepare times).
fn header_text(snapshot: &DiagnosticsSnapshot) -> String {
    format!(
        "frame {} ms  prepare {} ms",
        fmt_ms(snapshot.frame_ms),
        fmt_ms(snapshot.prepare_ms)
    )
}

/// Text of one pass time row (times always keep decimals); `cpu` rows are the fallback clock.
fn pass_text(clock: PassClock, pass: &str, ms: f64) -> String {
    let clock = match clock {
        PassClock::Gpu => "gpu",
        PassClock::Cpu => "cpu",
    };
    format!("{clock} {pass}: {} ms", fmt_ms(ms))
}

/// Text of one gauge row.
fn gauge_text(label: &str, value: f64) -> String {
    format!("{label}: {}", fmt_count(value))
}

/// Draw the snapshot into `ui`: frame/prepare ms, gauges, one progress bar per budget and one
/// bar histogram per histogram. Non-finite numbers are sanitised, never laid out.
pub fn panel(ui: &mut Ui, snapshot: &DiagnosticsSnapshot) {
    ui.label(header_text(snapshot));
    for line in &snapshot.notes {
        ui.label(line);
    }
    for (label, value) in &snapshot.gauges {
        ui.label(gauge_text(label, *value));
    }
    for (pass, ms) in &snapshot.pass_ms {
        ui.label(pass_text(snapshot.pass_clock, pass, *ms));
    }
    for budget in &snapshot.budgets {
        let text = format!(
            "{}: {} / {}",
            budget.label,
            fmt_count(budget.used),
            fmt_count(budget.cap)
        );
        // `fraction()` is finite and within [0, 1] by construction.
        ui.add(egui::ProgressBar::new(budget.fraction() as f32).text(text));
    }
    for hist in &snapshot.histograms {
        histogram(ui, hist);
    }
    if !snapshot.spans.is_empty() {
        egui::CollapsingHeader::new("profiler (ms, per ring window)")
            .default_open(true)
            .show(ui, |ui| {
                for line in snapshot.spans.iter().take(MAX_SPAN_ROWS) {
                    ui.label(span_text(line));
                }
            });
    }
}

/// Text of one profiler row: indent by tree depth, name, call count, total and self time; roots
/// also name their thread.
fn span_text(line: &SpanLine) -> String {
    let indent = "  ".repeat(usize::from(line.depth.min(16)));
    let ms = |ns: u64| fmt_ms(ns as f64 / 1.0e6);
    let thread = if line.depth == 0 {
        format!(" [t{}]", line.thread)
    } else {
        String::new()
    };
    format!(
        "{indent}{}{thread} x{}  {} / self {}",
        line.name,
        line.count,
        ms(line.total_ns),
        ms(line.self_ns)
    )
}

fn histogram(ui: &mut Ui, hist: &Histogram) {
    ui.label(&hist.label);
    let bins = &hist.bins[..hist.bins.len().min(MAX_BINS)];
    let width = BAR_WIDTH * bins.len().max(1) as f32;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, HIST_HEIGHT), Sense::hover());
    let max = bins.iter().copied().max().unwrap_or(0).max(1) as f32;
    let painter = ui.painter_at(rect);
    for (i, &count) in bins.iter().enumerate() {
        let h = HIST_HEIGHT * (count as f32 / max).clamp(0.0, 1.0);
        let x = rect.left() + BAR_WIDTH * i as f32;
        let bar = Rect::from_min_max(
            egui::pos2(x + 1.0, rect.bottom() - h),
            egui::pos2(x + BAR_WIDTH - 1.0, rect.bottom()),
        );
        painter.rect_filled(bar, 0.0, Color32::from_rgb(120, 180, 240));
    }
}

/// Show the overlay as a fixed, non-interactive window at the top-left of `ctx`.
pub fn overlay(ctx: &Context, snapshot: &DiagnosticsSnapshot) {
    Window::new("diagnostics")
        .title_bar(false)
        .resizable(false)
        .movable(false)
        .interactable(false)
        .collapsible(false)
        .anchor(Align2::LEFT_TOP, Vec2::new(8.0, 8.0))
        .show(ctx, |ui| panel(ui, snapshot));
}

/// Draw `items` as rows (checkbox, radio row, slider, label) and return the ids whose value
/// changed this frame. Disabled items are greyed with their reason and never report a change.
pub fn settings_panel(ui: &mut Ui, items: &mut [SettingItem]) -> Vec<&'static str> {
    let mut changed = Vec::new();
    for item in items.iter_mut() {
        let enabled = item.disabled.is_none();
        let id = item.id;
        let label = item.label;
        let reason = item.disabled;
        let hit = ui
            .horizontal(|ui| {
                let hit = ui
                    .add_enabled_ui(enabled, |ui| setting_row(ui, label, &mut item.value))
                    .inner;
                // Same row: the reason must stay visible when the list scrolls.
                if let Some(reason) = reason {
                    ui.weak(egui::RichText::new(format!("({reason})")).small());
                }
                hit
            })
            .inner;
        if enabled && hit && !changed.contains(&id) {
            changed.push(id);
        }
    }
    changed
}

/// One row's widget; true when the user changed the value.
fn setting_row(ui: &mut Ui, label: &str, value: &mut SettingValue) -> bool {
    match value {
        SettingValue::Bool(b) => ui.checkbox(b, label).changed(),
        SettingValue::Choice { options, selected } => {
            ui.label(label);
            *selected = (*selected).min(options.len().saturating_sub(1));
            let mut hit = false;
            for (i, name) in options.iter().enumerate() {
                hit |= ui.radio_value(selected, i, *name).changed();
            }
            hit
        }
        SettingValue::Slider { value, min, max } => {
            ui.label(label);
            if value.is_finite() && min.is_finite() && max.is_finite() && *min <= *max {
                *value = value.clamp(*min, *max);
                ui.add(egui::Slider::new(value, *min..=*max)).changed()
            } else {
                ui.add_enabled(false, egui::Label::new("n/a"));
                false
            }
        }
        SettingValue::Label(text) => {
            ui.label(format!("{label}: {text}"));
            false
        }
    }
}

/// Show `items` in a centred "Settings (F1)" window; returns the changed ids.
pub fn settings_window(ctx: &Context, items: &mut [SettingItem]) -> Vec<&'static str> {
    let max_h = ctx.content_rect().height() * 0.85;
    Window::new("Settings (F1)")
        .default_height(max_h)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .resizable(false)
        .collapsible(false)
        .show(ctx, |ui| {
            // Solid bar: the floating style draws nothing visible until hovered.
            ui.style_mut().spacing.scroll = egui::style::ScrollStyle::solid();
            egui::ScrollArea::vertical()
                .max_height(max_h)
                // A visible bar tells the user the list continues (long list at 720p).
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                .show(ui, |ui| settings_panel(ui, items))
                .inner
        })
        .and_then(|r| r.inner)
        .unwrap_or_default()
}

/// Result of [`frame_shapes_with`].
pub struct FrameOutput {
    pub shapes: FrameShapes,
    /// Ids of settings changed this frame (deduplicated over both passes).
    pub changed: Vec<&'static str>,
    /// egui wants the pointer (over a window or dragging a widget).
    pub wants_pointer: bool,
    /// A widget has keyboard focus.
    pub wants_keyboard: bool,
}

/// Run one headless egui frame of the overlay and tessellate it. `size` is the screen size in
/// physical pixels, `scale_factor` the window scale (pixels per point; invalid values fall back
/// to 1.0, capped at 8.0) and `time` the frame time in seconds; all are sanitised when not
/// finite.
#[must_use]
pub fn frame_shapes(
    ctx: &Context,
    size: [f32; 2],
    scale_factor: f32,
    time: f64,
    snapshot: &DiagnosticsSnapshot,
) -> FrameShapes {
    frame_shapes_observed(ctx, size, scale_factor, time, snapshot, |_| {})
}

/// [`frame_shapes`] that reports the clock egui sees at the start of each pass to `on_pass`.
fn frame_shapes_observed(
    ctx: &Context,
    size: [f32; 2],
    scale_factor: f32,
    time: f64,
    snapshot: &DiagnosticsSnapshot,
    mut on_pass: impl FnMut(f64),
) -> FrameShapes {
    run_passes(ctx, size, scale_factor, time, Vec::new(), |ctx| {
        on_pass(ctx.input(|i| i.time));
        overlay(ctx, snapshot);
        Vec::new()
    })
    .shapes
}

/// [`frame_shapes`] with an optional interactive settings window. `events` (already in points)
/// are delivered to the first pass only, so a click or wheel step applies once.
#[must_use]
pub fn frame_shapes_with(
    ctx: &Context,
    size: [f32; 2],
    scale_factor: f32,
    time: f64,
    events: Vec<egui::Event>,
    snapshot: Option<&DiagnosticsSnapshot>,
    mut settings: Option<&mut [SettingItem]>,
) -> FrameOutput {
    run_passes(ctx, size, scale_factor, time, events, |ctx| {
        if let Some(s) = snapshot {
            overlay(ctx, s);
        }
        settings
            .as_deref_mut()
            .map_or_else(Vec::new, |items| settings_window(ctx, items))
    })
}

/// Two passes (egui lays a new window out invisibly on its first), `draw` once per pass.
fn run_passes(
    ctx: &Context,
    size: [f32; 2],
    scale_factor: f32,
    time: f64,
    events: Vec<egui::Event>,
    mut draw: impl FnMut(&Context) -> Vec<&'static str>,
) -> FrameOutput {
    let sane = |v: f32| if v.is_finite() && v > 1.0 { v } else { 1.0 };
    let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor.min(8.0)
    } else {
        1.0
    };
    ctx.set_pixels_per_point(scale);
    let screen = Rect::from_min_size(
        egui::Pos2::ZERO,
        Vec2::new(sane(size[0]) / scale, sane(size[1]) / scale),
    );
    let time = if time.is_finite() { time } else { 0.0 };
    // Both passes use the same `time`: offsetting the second by a fixed step would run egui's
    // clock ahead of the caller's next frame whenever its dt is shorter than that step.
    let mut events = Some(events);
    let mut textures_delta = egui::TexturesDelta::default();
    let mut pixels_per_point = 1.0;
    let mut primitives = Vec::new();
    let mut changed: Vec<&'static str> = Vec::new();
    for _pass in 0..2 {
        let input = RawInput {
            screen_rect: Some(screen),
            time: Some(time),
            events: events.take().unwrap_or_default(),
            ..RawInput::default()
        };
        let output = ctx.run_ui(input, |ui| {
            for id in draw(ui.ctx()) {
                if !changed.contains(&id) {
                    changed.push(id);
                }
            }
        });
        pixels_per_point = output.pixels_per_point;
        primitives = ctx.tessellate(output.shapes, pixels_per_point);
        textures_delta.append(output.textures_delta);
    }
    FrameOutput {
        shapes: FrameShapes {
            primitives,
            textures_delta,
            pixels_per_point,
        },
        changed,
        wants_pointer: ctx.egui_wants_pointer_input() || ctx.is_pointer_over_egui(),
        wants_keyboard: ctx.egui_wants_keyboard_input(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn span_rows_indent_and_show_times() {
        let line = |depth, name| SpanLine {
            depth,
            name,
            thread: 2,
            count: 3,
            total_ns: 1_500_000,
            self_ns: 500_000,
        };
        assert_eq!(
            span_text(&line(0, "frame")),
            "frame [t2] x3  1.50 / self 0.50"
        );
        assert_eq!(span_text(&line(2, "job")), "    job x3  1.50 / self 0.50");
    }

    #[test]
    fn profiler_rows_draw_only_when_present() {
        let verts = |s: &DiagnosticsSnapshot| {
            let ctx = Context::default();
            let mut out = frame_shapes(&ctx, [400.0, 300.0], 1.0, 0.0, s);
            out.textures_delta.clear();
            out.primitives
                .iter()
                .map(|p| match &p.primitive {
                    egui::epaint::Primitive::Mesh(m) => m.vertices.len(),
                    egui::epaint::Primitive::Callback(_) => 0,
                })
                .sum::<usize>()
        };
        let mut s = snapshot();
        let without = verts(&s);
        s.spans.push(SpanLine {
            depth: 0,
            name: "frame",
            thread: 0,
            count: 1,
            total_ns: 1_000_000,
            self_ns: 1_000_000,
        });
        assert!(verts(&s) > without);
    }

    fn snapshot() -> DiagnosticsSnapshot {
        let mut s = DiagnosticsSnapshot::default()
            .gauge("drawn", 120.0)
            .budget("held meshes (base+detail)", 900.0, 1500.0)
            .histogram("LOD drawn", vec![0, 3, 9, 27]);
        s.frame_ms = 8.3;
        s.prepare_ms = 1.2;
        s
    }

    #[test]
    fn non_empty_snapshot_tessellates() {
        let ctx = Context::default();
        let mut out = frame_shapes(&ctx, [800.0, 600.0], 1.0, 0.0, &snapshot());
        assert!(!out.primitives.is_empty());
        out.textures_delta.clear();
    }

    #[test]
    fn clock_never_goes_backwards_at_144hz() {
        let ctx = Context::default();
        let dt = 1.0 / 144.0;
        let snap = snapshot();
        let mut time = 0.0;
        let mut last = f64::NEG_INFINITY;
        let mut passes = 0;
        for _ in 0..200 {
            time += dt;
            let mut out = frame_shapes_observed(&ctx, [800.0, 600.0], 1.0, time, &snap, |t| {
                assert!(t >= last, "egui clock went backwards: {last} -> {t}");
                last = t;
                passes += 1;
            });
            out.textures_delta.clear();
        }
        assert_eq!(passes, 400);
    }

    #[test]
    fn non_finite_values_do_not_panic() {
        let ctx = Context::default();
        let mut s = DiagnosticsSnapshot::default()
            .gauge("nan", f64::NAN)
            .gauge("inf", f64::INFINITY)
            .budget("b", f64::NAN, f64::INFINITY)
            .budget("zero", 1.0, 0.0)
            .histogram("big", vec![u32::MAX, 0, 1])
            .histogram("empty", Vec::new())
            .histogram("long", vec![1; 10_000]);
        s.frame_ms = f64::NEG_INFINITY;
        s.prepare_ms = f64::NAN;
        let mut out = frame_shapes(&ctx, [f32::NAN, f32::INFINITY], f32::NAN, f64::NAN, &s);
        assert!(!out.primitives.is_empty());
        out.textures_delta.clear();
    }

    #[test]
    fn counts_are_integers_times_keep_decimals() {
        assert_eq!(fmt_count(593.0), "593");
        assert_eq!(fmt_count(0.0), "0");
        assert_eq!(fmt_count(2.5), "2.50");
        assert_eq!(fmt_count(-3.0), "-3");
        assert_eq!(fmt_count(f64::NAN), "n/a");
        assert_eq!(fmt_count(f64::INFINITY), "n/a");
        let big = fmt_count(1e20);
        assert!(
            big.contains('.'),
            "large values must not use a lossy cast: {big}"
        );
        assert_eq!(fmt_ms(8.3), "8.30");
        assert_eq!(fmt_ms(8.0), "8.00");
        assert_eq!(fmt_ms(f64::NAN), "n/a");
    }

    #[test]
    fn row_text_uses_integer_counts() {
        assert_eq!(gauge_text("selected", 593.0), "selected: 593");
        assert_eq!(pass_text(PassClock::Gpu, "sky", 1.0), "gpu sky: 1.00 ms");
        assert_eq!(pass_text(PassClock::Cpu, "sky", 1.0), "cpu sky: 1.00 ms");
        assert_eq!(header_text(&snapshot()), "frame 8.30 ms  prepare 1.20 ms");
    }

    #[test]
    fn scale_factor_scales_layout_and_ppp() {
        let first_x = |scale: f32, size: [f32; 2]| {
            let ctx = Context::default();
            let mut out = frame_shapes(&ctx, size, scale, 0.0, &snapshot());
            out.textures_delta.clear();
            let x = out
                .primitives
                .iter()
                .find_map(|p| match &p.primitive {
                    egui::epaint::Primitive::Mesh(m) => m.vertices.first().map(|v| v.pos.x),
                    egui::epaint::Primitive::Callback(_) => None,
                })
                .expect("a mesh");
            (out.pixels_per_point, x)
        };
        let (p1, x1) = first_x(1.0, [800.0, 600.0]);
        let (p2, x2) = first_x(2.0, [1600.0, 1200.0]);
        assert!((p1 - 1.0).abs() < 1e-6);
        assert!((p2 - 2.0).abs() < 1e-6);
        // Tessellated vertices are in points (the painter multiplies by pixels_per_point), so
        // the same 800x600-point screen gives the same point layout at both scales.
        assert!((x2 - x1).abs() < 0.5, "x1 {x1} x2 {x2}");
        for bad in [f32::NAN, 0.0, -2.0, f32::INFINITY] {
            let (p, _) = first_x(bad, [800.0, 600.0]);
            assert!((p - 1.0).abs() < 1e-6, "scale {bad} -> ppp {p}");
        }
    }

    fn items() -> Vec<SettingItem> {
        vec![
            SettingItem {
                id: "clouds",
                label: "Clouds",
                value: SettingValue::Bool(false),
                disabled: None,
            },
            SettingItem {
                id: "quality",
                label: "Quality",
                value: SettingValue::Choice {
                    options: &["low", "high"],
                    selected: 0,
                },
                disabled: None,
            },
            SettingItem {
                id: "exposure",
                label: "Exposure",
                value: SettingValue::Slider {
                    value: 0.0,
                    min: -4.0,
                    max: 4.0,
                },
                disabled: None,
            },
            SettingItem {
                id: "dataset",
                label: "Dataset",
                value: SettingValue::Label("procedural".into()),
                disabled: Some("restart needed"),
            },
        ]
    }

    /// Run a settings frame at 800x600 points; returns the output and the first row's position.
    fn settings_frame(
        ctx: &Context,
        items: &mut [SettingItem],
        events: Vec<egui::Event>,
    ) -> (FrameOutput, egui::Pos2) {
        let mut first = egui::Pos2::ZERO;
        let mut out = run_passes(ctx, [800.0, 600.0], 1.0, 0.0, events, |ctx| {
            let w = Window::new("t")
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    first = ui.next_widget_position();
                    settings_panel(ui, items)
                });
            w.and_then(|r| r.inner).unwrap_or_default()
        });
        out.shapes.textures_delta.clear();
        (out, first)
    }

    fn click(p: egui::Pos2) -> Vec<egui::Event> {
        let btn = |pressed| egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        vec![egui::Event::PointerMoved(p), btn(true), btn(false)]
    }

    #[test]
    fn settings_tessellate_without_events() {
        let ctx = Context::default();
        let mut it = items();
        let mut out =
            frame_shapes_with(&ctx, [800.0, 600.0], 1.0, 0.0, vec![], None, Some(&mut it));
        assert!(!out.shapes.primitives.is_empty());
        assert!(out.changed.is_empty());
        out.shapes.textures_delta.clear();
    }

    #[test]
    fn click_flips_a_bool_exactly_once() {
        let ctx = Context::default();
        let mut it = items();
        let (_, first) = settings_frame(&ctx, &mut it, vec![]);
        let (out, _) = settings_frame(&ctx, &mut it, click(first + Vec2::new(6.0, 8.0)));
        assert_eq!(out.changed, vec!["clouds"]);
        assert_eq!(it[0].value, SettingValue::Bool(true));
    }

    #[test]
    fn click_on_disabled_item_changes_nothing() {
        let ctx = Context::default();
        let mut it = items();
        it[0].disabled = Some("restart needed");
        let (_, first) = settings_frame(&ctx, &mut it, vec![]);
        let (out, _) = settings_frame(&ctx, &mut it, click(first + Vec2::new(6.0, 8.0)));
        assert!(out.changed.is_empty());
        assert_eq!(it[0].value, SettingValue::Bool(false));
    }

    #[test]
    fn bad_slider_and_choice_do_not_panic() {
        let ctx = Context::default();
        let mut it = items();
        it[1].value = SettingValue::Choice {
            options: &["a"],
            selected: 9,
        };
        it[2].value = SettingValue::Slider {
            value: f32::NAN,
            min: 4.0,
            max: -4.0,
        };
        let mut out =
            frame_shapes_with(&ctx, [800.0, 600.0], 1.0, 0.0, vec![], None, Some(&mut it));
        assert!(out.changed.is_empty());
        out.shapes.textures_delta.clear();
        assert_eq!(
            it[1].value,
            SettingValue::Choice {
                options: &["a"],
                selected: 0
            }
        );
    }

    #[test]
    fn wants_pointer_only_over_the_window() {
        let ctx = Context::default();
        let mut it = items();
        let over = |ctx: &Context, it: &mut [SettingItem], p| {
            let mut out = frame_shapes_with(
                ctx,
                [800.0, 600.0],
                1.0,
                0.0,
                vec![egui::Event::PointerMoved(p)],
                None,
                Some(it),
            );
            out.shapes.textures_delta.clear();
            out.wants_pointer
        };
        let _ = over(&ctx, &mut it, egui::pos2(400.0, 300.0));
        assert!(over(&ctx, &mut it, egui::pos2(400.0, 300.0)));
        assert!(!over(&ctx, &mut it, egui::pos2(2.0, 2.0)));
    }

    #[test]
    fn long_list_window_uses_most_of_the_screen() {
        let ctx = Context::default();
        let mut many: Vec<SettingItem> = (0..40)
            .map(|_| SettingItem {
                id: "x",
                label: "Row",
                value: SettingValue::Bool(true),
                disabled: None,
            })
            .collect();
        let mut h = 0.0_f32;
        for k in 0..20 {
            let mut out = frame_shapes_with(
                &ctx,
                [1280.0, 720.0],
                1.0,
                f64::from(k) / 60.0,
                vec![],
                None,
                Some(&mut many),
            );
            out.shapes.textures_delta.clear();
            let (mut lo, mut hi) = (f32::MAX, f32::MIN);
            for p in &out.shapes.primitives {
                if let egui::epaint::Primitive::Mesh(m) = &p.primitive {
                    for v in &m.vertices {
                        lo = lo.min(v.pos.y);
                        hi = hi.max(v.pos.y);
                    }
                }
            }
            h = hi - lo;
        }
        assert!(h > 720.0 * 0.7, "window only {h} tall");
    }
}
