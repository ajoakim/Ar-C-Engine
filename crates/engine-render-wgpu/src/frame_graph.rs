//! The real frame as a render graph (Phase 22). The pass list, its resources and the per-frame
//! flags live here as plain data (no wgpu types); the backend executes the compiled order by
//! dispatching on the pass name, so no pass is recorded outside the graph.
//!
//! Resources are named per physical texture and versioned by declaration order: a pass that
//! rewrites a resource in place (the sky clearing `hdr-b`, then the glare adding to it) is
//! declared after the pass whose result it reads, and the graph orders readers of the old
//! version before the rewriter. Declaration order is today's recording order.

use engine_render::{
    BACKBUFFER, DEPTH, Lifetime, RenderGraph, ResourceDesc, ResourceFormat, SizeClass,
};

use crate::post::{PostPlan, bloom_levels, glare_levels};

pub(crate) const CULL: &str = "cull";
pub(crate) const INST_CULL: &str = "instance-cull";
pub(crate) const CLUSTER_CULL: &str = "cluster-cull";
pub(crate) const SHADOW: &str = "shadow-cascades";
pub(crate) const LOCAL_SHADOW: &str = "local-shadows";
pub(crate) const CLOUD_SHADOW: &str = "cloud-shadow";
pub(crate) const SCENE: &str = "scene";
pub(crate) const INST_DRAW: &str = "instance-draw";
pub(crate) const DEPTH_PYRAMID: &str = "depth-pyramid";
pub(crate) const OCC_CULL: &str = "occlusion-cull";
pub(crate) const INST_DRAW_LATE: &str = "instance-draw-late";
pub(crate) const CONTACT: &str = "contact-shadows";
pub(crate) const AO_DEPTH: &str = "ao-depth";
pub(crate) const AO: &str = "ao";
pub(crate) const AO_DENOISE: &str = "ao-denoise";
pub(crate) const AO_APPLY: &str = "ao-apply";
pub(crate) const AS_BUILD: &str = "as-build";
pub(crate) const FOG_INJECT: &str = "fog-inject";
pub(crate) const FOG_LIGHT: &str = "fog-light";
pub(crate) const FOG_INTEGRATE: &str = "fog-integrate";
pub(crate) const LUTS: &str = "atmosphere-luts";
pub(crate) const CLOUDS: &str = "clouds";
pub(crate) const RT_TRACE: &str = "rt-trace";
pub(crate) const DENOISE: &str = "denoise";
pub(crate) const SKY: &str = "sky";
pub(crate) const SSR: &str = "ssr";
pub(crate) const SHAFTS: &str = "light-shafts";
pub(crate) const WATER: &str = "water";
pub(crate) const FOG_APPLY: &str = "fog-apply";
pub(crate) const OIT_ACCUM: &str = "oit-accum";
pub(crate) const OIT_RESOLVE: &str = "oit-resolve";
pub(crate) const EXPOSURE_HIST: &str = "exposure-histogram";
pub(crate) const EXPOSURE: &str = "exposure";
pub(crate) const GLARE: &str = "glare";
pub(crate) const BLOOM: &str = "bloom";
pub(crate) const COMPOSITE: &str = "composite";
pub(crate) const VELOCITY: &str = "velocity";
pub(crate) const TAA: &str = "taa";
pub(crate) const DOF: &str = "dof";
pub(crate) const GRADE: &str = "grade";
pub(crate) const TEXT: &str = "text";
pub(crate) const OVERLAY: &str = "overlay";

/// Every pass name the frame can run, in declaration (recording) order.
const ALL: [&str; 42] = [
    CULL,
    INST_CULL,
    CLUSTER_CULL,
    SHADOW,
    LOCAL_SHADOW,
    CLOUD_SHADOW,
    SCENE,
    INST_DRAW,
    DEPTH_PYRAMID,
    OCC_CULL,
    INST_DRAW_LATE,
    CONTACT,
    AO_DEPTH,
    AO,
    AO_DENOISE,
    AO_APPLY,
    AS_BUILD,
    FOG_INJECT,
    FOG_LIGHT,
    FOG_INTEGRATE,
    LUTS,
    CLOUDS,
    RT_TRACE,
    DENOISE,
    SKY,
    SSR,
    WATER,
    FOG_APPLY,
    OIT_ACCUM,
    OIT_RESOLVE,
    SHAFTS,
    VELOCITY,
    EXPOSURE_HIST,
    EXPOSURE,
    GLARE,
    BLOOM,
    COMPOSITE,
    TAA,
    DOF,
    GRADE,
    TEXT,
    OVERLAY,
];

/// The finishing passes after `composite` (Phase 27): off by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct FinishPlan {
    /// The colour grade pass runs.
    pub grade: bool,
    /// Motion vectors and the TAA resolve (also the upscaler) run.
    pub taa: bool,
    /// The depth of field pass runs (v1.21).
    pub dof: bool,
}

impl FinishPlan {
    /// `composite` writes the LDR intermediate instead of the display target.
    pub(crate) fn any(self) -> bool {
        self.grade || self.taa || self.dof
    }
}

/// Instance passes of the frame (Phase 24): all off without instance buckets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct InstPlan {
    /// Instance buckets are drawn.
    pub draw: bool,
    /// The cull runs on the GPU (indirect draws).
    pub gpu_cull: bool,
    /// Two-phase occlusion culling with a depth pyramid.
    pub occlusion: bool,
}

/// What decides which passes run this frame. Equal flags give the same compiled order, so the
/// compiled order is cached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct FrameFlags {
    /// Frame size (the pyramid resources are sized from it).
    pub size: (u32, u32),
    /// HDR post chain active (the scene renders to `scene-hdr`, composite writes the target).
    pub hdr: bool,
    /// GPU culling inputs are present.
    pub cull: bool,
    /// Ray tracing wants acceleration structures this frame.
    pub rt: bool,
    /// The post passes the settings ask for (ignored without `hdr`).
    pub post: PostPlan,
    /// Overlay data is staged: the egui overlay is drawn over the finished target.
    pub overlay: bool,
    /// Text is staged: glyph quads are drawn over the finished target, under the overlay.
    pub text: bool,
    /// Instance buckets (drawn after the scene pass).
    pub inst: InstPlan,
    /// The cascaded shadow pass runs before the scene.
    pub shadow: bool,
    /// The contact shadow pass runs after the scene and instance draws.
    pub contact: bool,
    /// The cluster-cull compute pass runs before the scene (Phase 26).
    pub cluster: bool,
    /// The local light shadow atlas pass runs before the scene (Phase 26).
    pub local_shadow: bool,
    /// The ambient occlusion passes run after the contact shadows (Phase 26).
    pub ao: bool,
    /// The finishing passes after the composite (Phase 27).
    pub finish: FinishPlan,
    /// Transparent draws are accumulated and resolved onto the composited image (Phase 27).
    pub oit: bool,
    /// The froxel fog passes run (Phase 28): three compute kernels and the apply pass.
    pub fog: bool,
    /// The water plane pass runs (Phase 87).
    pub water: bool,
    /// The screen-space reflection pass runs between the sky and the water (v1.22).
    pub ssr: bool,
    /// The light shaft pass runs after the fog and the transparent resolve (v1.22).
    pub shafts: bool,
}

/// Declare the frame for `flags`.
pub(crate) fn declare(flags: FrameFlags) -> RenderGraph {
    let mut g = RenderGraph::new();
    let ok = |r: Result<(), engine_render::GraphError>| debug_assert!(r.is_ok(), "{r:?}");
    let (w, h) = flags.size;
    let hdr_fmt = ResourceFormat::Rgba16Float;
    ok(g.import(BACKBUFFER));
    ok(g.import(DEPTH));
    let res = |n: &str, size, life| ok_desc(n, size, hdr_fmt, life);
    let levels = |prefix: &str, count: usize, shift: u32| -> Vec<ResourceDesc> {
        (0..count)
            .map(|k| {
                let sh = k as u32 + shift;
                let size = SizeClass::Fixed((w >> sh).max(1), (h >> sh).max(1));
                res(&format!("{prefix}{k}"), size, Lifetime::Transient)
            })
            .collect()
    };
    // Glare level k and bloom chain level k+1 have the same size: the planner may give them one
    // texture, because the glare pass is finished before the bloom chain starts.
    let glare: Vec<ResourceDesc> = levels("glare-", glare_levels(w, h), 2);
    let bloom: Vec<ResourceDesc> = levels("bloom-", bloom_levels(w, h) as usize, 1)
        .into_iter()
        .skip(1)
        .collect();
    let glare_names: Vec<String> = glare.iter().map(|d| d.name.clone()).collect();
    let bloom_names: Vec<String> = bloom.iter().map(|d| d.name.clone()).collect();
    for d in glare.into_iter().chain(bloom) {
        ok(g.declare(d));
    }
    for d in [
        res("scene-hdr", SizeClass::Full, Lifetime::Transient),
        res("gbuf", SizeClass::Full, Lifetime::Transient),
        res("hdr-b", SizeClass::Full, Lifetime::Transient),
        // Bloom level 0 doubles as the cloud target; the deeper levels live and die with it.
        res("bloom-0", SizeClass::Half, Lifetime::Transient),
        res(
            "glare-chain",
            SizeClass::Fixed(w >> 2, h >> 2),
            Lifetime::Transient,
        ),
        res("rt-vis", SizeClass::Full, Lifetime::Transient),
        ok_desc(
            "ldr-a",
            SizeClass::Full,
            ResourceFormat::Rgba8,
            Lifetime::Transient,
        ),
        res("denoise-history", SizeClass::Full, Lifetime::History),
        res("exposure", SizeClass::Fixed(1, 1), Lifetime::Persistent),
        res("atmo-luts", SizeClass::Fixed(0, 0), Lifetime::Persistent),
        ok_desc(
            "inst-args",
            SizeClass::Fixed(0, 0),
            ResourceFormat::R32Float,
            Lifetime::Persistent,
        ),
        ok_desc(
            "inst-args-late",
            SizeClass::Fixed(0, 0),
            ResourceFormat::R32Float,
            Lifetime::Persistent,
        ),
        ok_desc(
            "depth-pyramid",
            SizeClass::Fixed(0, 0),
            ResourceFormat::R32Float,
            Lifetime::Persistent,
        ),
        ok_desc(
            "oit-accum",
            SizeClass::Fixed(0, 0),
            ResourceFormat::R32Float,
            Lifetime::Persistent,
        ),
        ok_desc(
            "oit-reveal",
            SizeClass::Fixed(0, 0),
            ResourceFormat::R32Float,
            Lifetime::Persistent,
        ),
        ok_desc(
            "velocity",
            SizeClass::Fixed(0, 0),
            ResourceFormat::Rg16Float,
            Lifetime::Persistent,
        ),
        ok_desc(
            "taa-history",
            SizeClass::Fixed(0, 0),
            ResourceFormat::Rgba16Float,
            Lifetime::Persistent,
        ),
        ok_desc(
            "ldr-b",
            SizeClass::Full,
            ResourceFormat::Rgba8,
            Lifetime::Transient,
        ),
        ok_desc(
            "exposure-hist",
            SizeClass::Fixed(0, 0),
            ResourceFormat::R32Float,
            Lifetime::Persistent,
        ),
        ok_desc(
            "cluster-lists",
            SizeClass::Fixed(0, 0),
            ResourceFormat::R32Float,
            Lifetime::Persistent,
        ),
        ok_desc(
            "local-shadow-map",
            SizeClass::Fixed(0, 0),
            ResourceFormat::R32Float,
            Lifetime::Persistent,
        ),
        ok_desc(
            "ao-lin",
            SizeClass::Fixed(0, 0),
            ResourceFormat::R32Float,
            Lifetime::Persistent,
        ),
        ok_desc(
            "ao-raw",
            SizeClass::Fixed(0, 0),
            ResourceFormat::R32Float,
            Lifetime::Persistent,
        ),
        ok_desc(
            "ao-den",
            SizeClass::Fixed(0, 0),
            ResourceFormat::R32Float,
            Lifetime::Persistent,
        ),
        ok_desc(
            "cloud-shadow",
            SizeClass::Fixed(0, 0),
            ResourceFormat::R32Float,
            Lifetime::Persistent,
        ),
        ok_desc(
            "shadow-map",
            SizeClass::Fixed(0, 0),
            ResourceFormat::R32Float,
            Lifetime::Persistent,
        ),
        ok_desc(
            "fog-media",
            SizeClass::Fixed(0, 0),
            ResourceFormat::R32Float,
            Lifetime::Persistent,
        ),
        ok_desc(
            "fog-light",
            SizeClass::Fixed(0, 0),
            ResourceFormat::R32Float,
            Lifetime::Persistent,
        ),
        ok_desc(
            "fog-volume",
            SizeClass::Fixed(0, 0),
            ResourceFormat::R32Float,
            Lifetime::Persistent,
        ),
        ok_desc(
            "draw-args",
            SizeClass::Fixed(0, 0),
            ResourceFormat::R32Float,
            Lifetime::Persistent,
        ),
    ] {
        ok(g.declare(d));
    }
    let hdr_scene_writes: &[&str] = if flags.hdr {
        &["scene-hdr", "gbuf", DEPTH]
    } else {
        &[BACKBUFFER, DEPTH]
    };
    let glare_writes: Vec<&str> = std::iter::once("hdr-b")
        .chain(glare_names.iter().map(String::as_str))
        .collect();
    let bloom_writes: Vec<&str> = std::iter::once("bloom-0")
        .chain(bloom_names.iter().map(String::as_str))
        .collect();
    // The instance draws add to what the scene pass wrote: they read and write the same targets.
    let inst_reads: Vec<&str> = ["inst-args", "shadow-map", "cloud-shadow"]
        .into_iter()
        .chain(hdr_scene_writes.iter().copied())
        .collect();
    let inst_late_reads: Vec<&str> = ["inst-args-late", "shadow-map", "cloud-shadow"]
        .into_iter()
        .chain(hdr_scene_writes.iter().copied())
        .collect();
    let contact_reads = inst_reads_contact(flags.hdr);
    // Contact shadows read the depth and darken the colour target in place.
    let contact_writes: &[&str] = if flags.hdr {
        &["scene-hdr"]
    } else {
        &[BACKBUFFER]
    };
    let ao_apply_reads: Vec<&str> = std::iter::once("ao-den")
        .chain(contact_writes.iter().copied())
        .collect();
    // Declaration order is the recording order; resources are versioned by it.
    let composite_out: &[&str] = if flags.hdr && flags.finish.any() {
        &["ldr-a"]
    } else {
        &[BACKBUFFER]
    };
    let taa_out: &[&str] = if flags.finish.grade || flags.finish.dof {
        &["ldr-b"]
    } else {
        &[BACKBUFFER]
    };
    let taa_or_ldr: &[&str] = if flags.finish.taa {
        &["ldr-b"]
    } else {
        &["ldr-a"]
    };
    let dof_reads: &[&str] = if flags.finish.taa {
        &["ldr-b", DEPTH]
    } else {
        &["ldr-a", DEPTH]
    };
    let dof_out: &[&str] = if flags.finish.grade {
        &["ldr-c"]
    } else {
        &[BACKBUFFER]
    };
    let grade_in: &[&str] = if flags.finish.dof && flags.finish.grade {
        &["ldr-c"]
    } else {
        taa_or_ldr
    };
    let passes: [(&str, &[&str], &[&str]); 42] = [
        (CULL, &[], &["draw-args"]),
        (INST_CULL, &[], &["inst-args"]),
        (CLUSTER_CULL, &[], &["cluster-lists"]),
        (SHADOW, &[], &["shadow-map"]),
        (LOCAL_SHADOW, &[], &["local-shadow-map"]),
        (CLOUD_SHADOW, &[], &["cloud-shadow"]),
        (
            SCENE,
            &[
                "draw-args",
                "shadow-map",
                "cluster-lists",
                "local-shadow-map",
                "cloud-shadow",
            ],
            hdr_scene_writes,
        ),
        (INST_DRAW, &inst_reads, hdr_scene_writes),
        (DEPTH_PYRAMID, &[DEPTH], &["depth-pyramid"]),
        (
            OCC_CULL,
            &["depth-pyramid", "inst-args"],
            &["inst-args-late"],
        ),
        (INST_DRAW_LATE, &inst_late_reads, hdr_scene_writes),
        (CONTACT, &contact_reads, contact_writes),
        (AO_DEPTH, &[DEPTH], &["ao-lin"]),
        (AO, &["ao-lin"], &["ao-raw"]),
        (AO_DENOISE, &["ao-raw", "ao-lin"], &["ao-den"]),
        (AO_APPLY, &ao_apply_reads, contact_writes),
        (AS_BUILD, &[], &["tlas"]),
        (FOG_INJECT, &[], &["fog-media"]),
        (
            FOG_LIGHT,
            &["fog-media", "shadow-map", "cluster-lists"],
            &["fog-light"],
        ),
        (FOG_INTEGRATE, &["fog-light"], &["fog-volume"]),
        (LUTS, &[], &["atmo-luts"]),
        (CLOUDS, &["scene-hdr", DEPTH, "atmo-luts"], &["bloom-0"]),
        (RT_TRACE, &[DEPTH, "gbuf", "tlas"], &["rt-vis"]),
        (
            DENOISE,
            &[DEPTH, "gbuf", "rt-vis", "denoise-history"],
            &["rt-vis", "denoise-history"],
        ),
        (
            SKY,
            &["scene-hdr", "bloom-0", DEPTH, "atmo-luts", "rt-vis"],
            &["hdr-b"],
        ),
        (SSR, &[DEPTH, "gbuf", "hdr-b"], &["hdr-b"]),
        (WATER, &[DEPTH, "hdr-b"], &["hdr-b"]),
        (FOG_APPLY, &["fog-volume", DEPTH, "hdr-b"], &["hdr-b"]),
        (
            OIT_ACCUM,
            &[
                DEPTH,
                "shadow-map",
                "cluster-lists",
                "local-shadow-map",
                "cloud-shadow",
            ],
            &["oit-accum", "oit-reveal"],
        ),
        (
            OIT_RESOLVE,
            &["oit-accum", "oit-reveal", "hdr-b"],
            &["hdr-b"],
        ),
        (SHAFTS, &[DEPTH, "hdr-b"], &["hdr-b"]),
        (VELOCITY, &[DEPTH], &["velocity"]),
        (EXPOSURE_HIST, &["hdr-b"], &["exposure-hist"]),
        (
            EXPOSURE,
            &["hdr-b", "scene-hdr", DEPTH, "exposure", "exposure-hist"],
            &["exposure"],
        ),
        (GLARE, &["hdr-b", "exposure", DEPTH], &glare_writes),
        (BLOOM, &["hdr-b"], &bloom_writes),
        (COMPOSITE, &["hdr-b", "bloom-0", "exposure"], composite_out),
        (TAA, &["ldr-a", "velocity", "taa-history"], taa_out),
        (DOF, dof_reads, dof_out),
        (GRADE, grade_in, &[BACKBUFFER]),
        (TEXT, &[BACKBUFFER], &[BACKBUFFER]),
        (OVERLAY, &[BACKBUFFER], &[BACKBUFFER]),
    ];
    for (name, reads, writes) in passes {
        ok(g.add_pass(name, reads, writes));
    }
    let p = flags.post;
    let on = |hdr_only: bool| flags.hdr && hdr_only;
    let i = flags.inst;
    for (name, enabled) in [
        (CULL, flags.cull),
        (INST_CULL, i.draw && i.gpu_cull),
        (INST_DRAW, i.draw),
        (DEPTH_PYRAMID, i.draw && i.gpu_cull && i.occlusion),
        (OCC_CULL, i.draw && i.gpu_cull && i.occlusion),
        (INST_DRAW_LATE, i.draw && i.gpu_cull && i.occlusion),
        (SHADOW, flags.shadow),
        (LOCAL_SHADOW, flags.local_shadow),
        (CLOUD_SHADOW, on(p.cloud_shadow)),
        (CLUSTER_CULL, flags.cluster),
        (CONTACT, flags.contact),
        (AO_DEPTH, flags.ao),
        (AO, flags.ao),
        (AO_DENOISE, flags.ao),
        (AO_APPLY, flags.ao),
        (AS_BUILD, on(flags.rt)),
        (LUTS, on(p.atmosphere)),
        (CLOUDS, on(p.clouds)),
        (RT_TRACE, on(p.rt)),
        (DENOISE, on(p.denoise)),
        (SKY, flags.hdr),
        (FOG_INJECT, flags.fog),
        (FOG_LIGHT, flags.fog),
        (FOG_INTEGRATE, flags.fog),
        (SSR, flags.ssr),
        (SHAFTS, flags.shafts),
        (WATER, flags.water),
        (FOG_APPLY, flags.fog),
        (VELOCITY, on(flags.finish.taa)),
        (TAA, on(flags.finish.taa)),
        (OIT_ACCUM, on(flags.oit)),
        (OIT_RESOLVE, on(flags.oit)),
        (EXPOSURE_HIST, on(p.exposure_hist)),
        (EXPOSURE, on(p.exposure)),
        (GLARE, on(p.glare)),
        (BLOOM, on(p.bloom)),
        (COMPOSITE, flags.hdr),
        (DOF, on(flags.finish.dof)),
        (GRADE, on(flags.finish.grade)),
        (TEXT, flags.text),
        (OVERLAY, flags.overlay),
    ] {
        ok(g.set_enabled(name, enabled));
    }
    g
}

fn inst_reads_contact(hdr: bool) -> Vec<&'static str> {
    if hdr {
        vec!["scene-hdr", "gbuf", DEPTH]
    } else {
        vec![BACKBUFFER, DEPTH]
    }
}

fn ok_desc(name: &str, size: SizeClass, format: ResourceFormat, life: Lifetime) -> ResourceDesc {
    ResourceDesc::new(name, size, format, life)
}

/// For each glare pyramid level, the bloom chain level (index into the chain) whose texture it
/// can share, from the transient slot plan of the full frame (every pass on). `None` where the
/// planner found no match; the caller then allocates the level itself.
pub(crate) fn glare_bloom_sharing(size: (u32, u32)) -> Vec<Option<usize>> {
    let all = PostPlan {
        atmosphere: true,
        clouds: true,
        rt: true,
        denoise: true,
        exposure: true,
        exposure_hist: false,
        glare: true,
        bloom: true,
        cloud_shadow: false,
    };
    let flags = FrameFlags {
        size,
        hdr: true,
        cull: false,
        rt: true,
        post: all,
        overlay: false,
        text: false,
        inst: InstPlan::default(),
        shadow: false,
        contact: false,
        cluster: false,
        local_shadow: false,
        ao: false,
        finish: FinishPlan::default(),
        oit: false,
        fog: false,
        water: false,
        ssr: false,
        shafts: false,
    };
    let Ok(compiled) = declare(flags).compile() else {
        return vec![None; glare_levels(size.0, size.1)];
    };
    (0..glare_levels(size.0, size.1))
        .map(|k| {
            let g = format!("glare-{k}");
            compiled
                .transient_slots()
                .iter()
                .find(|s| s.resources.contains(&g))
                .and_then(|s| {
                    s.resources.iter().find_map(|r| {
                        // "bloom-j" is index j of the chain (index 0 is half the frame size).
                        r.strip_prefix("bloom-")?.parse::<usize>().ok()
                    })
                })
        })
        .collect()
}

/// Compiles the frame graph when the flags change and hands out the pass order.
#[derive(Default)]
pub(crate) struct FrameGraph {
    cached: Option<(FrameFlags, Vec<&'static str>)>,
}

impl FrameGraph {
    /// Pass names to execute for `flags`, in order.
    pub(crate) fn order(&mut self, flags: FrameFlags) -> Result<Vec<&'static str>, String> {
        if let Some((f, order)) = &self.cached
            && *f == flags
        {
            return Ok(order.clone());
        }
        let compiled = declare(flags).compile().map_err(|e| e.to_string())?;
        let order: Vec<&'static str> = compiled
            .pass_names()
            .into_iter()
            .map(|n| {
                ALL.iter()
                    .copied()
                    .find(|a| *a == n)
                    .ok_or_else(|| format!("unknown frame pass {n}"))
            })
            .collect::<Result<_, _>>()?;
        self.cached = Some((flags, order.clone()));
        Ok(order)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flags(hdr: bool, cull: bool, rt: bool, post: PostPlan) -> FrameFlags {
        FrameFlags {
            size: (128, 96),
            hdr,
            cull,
            rt,
            post,
            overlay: false,
            text: false,
            inst: InstPlan::default(),
            shadow: false,
            contact: false,
            cluster: false,
            local_shadow: false,
            ao: false,
            finish: FinishPlan::default(),
            oit: false,
            fog: false,
            water: false,
            ssr: false,
            shafts: false,
        }
    }

    fn order(f: FrameFlags) -> Vec<&'static str> {
        FrameGraph::default().order(f).expect("compiles")
    }

    fn all_post() -> PostPlan {
        PostPlan {
            atmosphere: true,
            clouds: true,
            rt: true,
            denoise: true,
            exposure: true,
            exposure_hist: false,
            glare: true,
            bloom: true,
            cloud_shadow: false,
        }
    }

    #[test]
    fn the_histogram_pass_runs_between_the_sky_and_the_exposure_state_and_only_when_asked() {
        let mut post = all_post();
        let plain = order(flags(true, false, false, post));
        assert!(!plain.contains(&EXPOSURE_HIST));
        post.exposure_hist = true;
        let o = order(flags(true, false, false, post));
        let at = |n| o.iter().position(|p| *p == n).expect(n);
        assert!(at(SKY) < at(EXPOSURE_HIST) && at(EXPOSURE_HIST) < at(EXPOSURE));
    }

    #[test]
    fn the_grade_pass_follows_the_composite_and_redirects_it_to_the_intermediate() {
        let mut f = flags(true, false, false, all_post());
        assert!(!order(f).contains(&GRADE));
        f.finish = FinishPlan {
            grade: true,
            taa: false,
            dof: false,
        };
        let o = order(f);
        let at = |n| o.iter().position(|p| *p == n).expect(n);
        assert!(at(COMPOSITE) < at(GRADE));
        f.hdr = false;
        assert!(!order(f).contains(&GRADE), "no grade without the hdr chain");
    }

    #[test]
    fn the_taa_passes_run_the_velocity_after_the_scene_and_the_resolve_between_composite_and_grade()
    {
        let mut f = flags(true, false, false, all_post());
        assert!(!order(f).contains(&TAA) && !order(f).contains(&VELOCITY));
        f.finish = FinishPlan {
            grade: true,
            taa: true,
            dof: false,
        };
        let o = order(f);
        let at = |n| o.iter().position(|p| *p == n).expect(n);
        assert!(at(SCENE) < at(VELOCITY) && at(VELOCITY) < at(TAA));
        assert!(at(COMPOSITE) < at(TAA) && at(TAA) < at(GRADE));
        f.hdr = false;
        assert!(!order(f).contains(&TAA), "no taa without the hdr chain");
    }

    #[test]
    fn the_depth_of_field_runs_between_the_resolve_and_the_grade_with_or_without_either() {
        let mut f = flags(true, false, false, all_post());
        for (grade, taa) in [(false, false), (true, false), (false, true), (true, true)] {
            f.finish = FinishPlan {
                grade,
                taa,
                dof: true,
            };
            let o = order(f);
            let at = |n| o.iter().position(|p| *p == n).expect(n);
            assert!(at(SCENE) < at(DOF) && at(COMPOSITE) < at(DOF));
            if taa {
                assert!(at(TAA) < at(DOF));
            }
            assert_eq!(o.contains(&GRADE), grade);
            if grade {
                assert!(at(DOF) < at(GRADE));
            }
        }
    }

    #[test]
    fn the_fog_passes_run_after_the_shadows_and_apply_after_the_sky_and_only_when_asked() {
        let mut f = flags(true, false, false, all_post());
        assert!(!order(f).contains(&FOG_INJECT) && !order(f).contains(&FOG_APPLY));
        f.fog = true;
        f.shadow = true;
        let o = order(f);
        let at = |n| o.iter().position(|p| *p == n).expect(n);
        assert!(at(SHADOW) < at(FOG_LIGHT) && at(SCENE) < at(FOG_INJECT));
        assert!(at(FOG_INJECT) < at(FOG_LIGHT) && at(FOG_LIGHT) < at(FOG_INTEGRATE));
        assert!(at(FOG_INTEGRATE) < at(SKY) && at(SKY) < at(FOG_APPLY));
        assert!(at(FOG_APPLY) < at(COMPOSITE));
        f.hdr = false;
        assert!(
            !order(f).contains(&FOG_APPLY),
            "no fog without the hdr chain"
        );
    }

    #[test]
    fn the_water_pass_runs_between_the_sky_and_the_fog_and_only_with_the_hdr_chain() {
        let mut f = flags(true, false, false, all_post());
        assert!(!order(f).contains(&WATER));
        f.water = true;
        f.fog = true;
        let o = order(f);
        let at = |n| o.iter().position(|p| *p == n).expect(n);
        assert!(at(SKY) < at(WATER) && at(WATER) < at(FOG_APPLY) && at(FOG_APPLY) < at(COMPOSITE));
        f.hdr = false;
        assert!(!order(f).contains(&WATER), "no water without the hdr chain");
    }

    #[test]
    fn the_ssr_pass_runs_after_the_sky_before_the_water_and_only_with_the_hdr_chain() {
        let mut f = flags(true, false, false, all_post());
        assert!(!order(f).contains(&SSR));
        f.ssr = true;
        f.water = true;
        f.fog = true;
        let o = order(f);
        let at = |n| o.iter().position(|p| *p == n).expect(n);
        assert!(at(SKY) < at(SSR) && at(SSR) < at(WATER) && at(SSR) < at(FOG_APPLY));
        assert!(at(SSR) < at(COMPOSITE));
        f.hdr = false;
        assert!(
            !order(f).contains(&SSR),
            "no reflections without the hdr chain"
        );
    }

    #[test]
    fn the_shaft_pass_runs_after_the_fog_and_the_transparent_resolve_before_the_exposure() {
        let mut f = flags(true, false, false, all_post());
        assert!(!order(f).contains(&SHAFTS));
        f.shafts = true;
        f.fog = true;
        f.oit = true;
        let o = order(f);
        let at = |n| o.iter().position(|p| *p == n).expect(n);
        assert!(at(FOG_APPLY) < at(SHAFTS) && at(OIT_RESOLVE) < at(SHAFTS));
        assert!(at(SHAFTS) < at(EXPOSURE) && at(SHAFTS) < at(COMPOSITE));
        f.hdr = false;
        assert!(
            !order(f).contains(&SHAFTS),
            "no shafts without the hdr chain"
        );
    }

    #[test]
    fn ldr_frame_is_scene_only_unless_culling() {
        assert_eq!(order(flags(false, false, false, all_post())), [SCENE]);
        assert_eq!(order(flags(false, true, false, all_post())), [CULL, SCENE]);
    }

    #[test]
    fn full_hdr_frame_keeps_the_recording_order() {
        assert_eq!(
            order(flags(true, true, true, all_post())),
            [
                CULL, SCENE, AS_BUILD, LUTS, CLOUDS, RT_TRACE, DENOISE, SKY, EXPOSURE, GLARE,
                BLOOM, COMPOSITE
            ]
        );
    }

    /// Every flag combination compiles without errors, and the executed order is the recording
    /// order with exactly the disabled passes (and the passes only they fed) removed.
    #[test]
    fn every_flag_combination_keeps_recording_order_without_errors() {
        for bits in 0u32..(1 << 10) {
            let b = |i: u32| bits & (1 << i) != 0;
            let post = PostPlan {
                atmosphere: b(0),
                clouds: b(1),
                rt: b(2),
                denoise: b(3),
                exposure: b(4),
                exposure_hist: false,
                glare: b(5),
                bloom: b(6),
                cloud_shadow: b(9),
            };
            let f = flags(true, b(7), b(8), post);
            let got = order(f);
            let mut expect: Vec<&str> = vec![];
            for (name, on) in [
                (CULL, f.cull),
                (CLOUD_SHADOW, post.cloud_shadow),
                (SCENE, true),
                (AS_BUILD, f.rt && post.rt),
                (LUTS, post.atmosphere),
                (CLOUDS, post.clouds),
                (RT_TRACE, post.rt),
                (DENOISE, post.denoise),
                (SKY, true),
                (EXPOSURE, post.exposure),
                (GLARE, post.glare),
                (BLOOM, post.bloom),
                (COMPOSITE, true),
            ] {
                if on {
                    expect.push(name);
                }
            }
            // as-build only feeds rt-trace: a build nobody traces is dead, a trace without a
            // build still runs (and does nothing).
            assert_eq!(got, expect, "flags {bits:#b}");
        }
    }

    #[test]
    fn overlay_is_the_last_pass_and_only_with_staged_data() {
        let mut f = flags(true, false, false, all_post());
        assert!(!order(f).contains(&OVERLAY));
        f.overlay = true;
        assert_eq!(order(f).last(), Some(&OVERLAY));
        let mut ldr = flags(false, false, false, all_post());
        ldr.overlay = true;
        assert_eq!(order(ldr), [SCENE, OVERLAY]);
    }

    #[test]
    fn glare_levels_share_textures_with_the_bloom_chain() {
        // Glare level k (a quarter of the frame at k = 0) is the size of bloom chain index k + 1.
        let plan = glare_bloom_sharing((1280, 720));
        assert_eq!(plan.len(), glare_levels(1280, 720));
        assert_eq!(plan.first(), Some(&Some(1)));
        for (k, shared) in plan.iter().enumerate() {
            if let Some(j) = shared {
                assert_eq!(*j, k + 1, "same-size level only");
            }
        }
    }

    #[test]
    fn instance_passes_follow_the_scene_and_only_with_buckets() {
        let mut f = flags(true, false, false, PostPlan::default());
        assert_eq!(order(f), [SCENE, SKY, COMPOSITE]);
        f.inst = InstPlan {
            draw: true,
            ..InstPlan::default()
        };
        assert_eq!(order(f), [SCENE, INST_DRAW, SKY, COMPOSITE]);
        f.inst.gpu_cull = true;
        assert_eq!(order(f), [INST_CULL, SCENE, INST_DRAW, SKY, COMPOSITE]);
        f.inst.occlusion = true;
        assert_eq!(
            order(f),
            [
                INST_CULL,
                SCENE,
                INST_DRAW,
                DEPTH_PYRAMID,
                OCC_CULL,
                INST_DRAW_LATE,
                SKY,
                COMPOSITE
            ]
        );
        // Without the GPU cull the occlusion flag does nothing.
        f.inst.gpu_cull = false;
        assert_eq!(order(f), [SCENE, INST_DRAW, SKY, COMPOSITE]);
        // The LDR frame draws buckets over the backbuffer too.
        let mut ldr = flags(false, false, false, PostPlan::default());
        ldr.inst.draw = true;
        assert_eq!(order(ldr), [SCENE, INST_DRAW]);
    }

    #[test]
    fn shadow_and_contact_passes_wrap_the_scene_and_only_when_asked() {
        let mut f = flags(true, false, false, PostPlan::default());
        f.shadow = true;
        assert_eq!(order(f), [SHADOW, SCENE, SKY, COMPOSITE]);
        f.contact = true;
        assert_eq!(order(f), [SHADOW, SCENE, CONTACT, SKY, COMPOSITE]);
        f.inst.draw = true;
        f.inst.gpu_cull = true;
        assert_eq!(
            order(f),
            [INST_CULL, SHADOW, SCENE, INST_DRAW, CONTACT, SKY, COMPOSITE]
        );
        // LDR: the contact pass darkens the backbuffer after every scene draw.
        let mut ldr = flags(false, false, false, PostPlan::default());
        ldr.shadow = true;
        ldr.contact = true;
        ldr.inst.draw = true;
        assert_eq!(order(ldr), [SHADOW, SCENE, INST_DRAW, CONTACT]);
        // Ambient occlusion: four passes after the contact shadows, before the sky.
        f.ao = true;
        assert_eq!(
            order(f),
            [
                INST_CULL, SHADOW, SCENE, INST_DRAW, CONTACT, AO_DEPTH, AO, AO_DENOISE, AO_APPLY,
                SKY, COMPOSITE
            ]
        );
        ldr.ao = true;
        assert_eq!(
            order(ldr),
            [
                SHADOW, SCENE, INST_DRAW, CONTACT, AO_DEPTH, AO, AO_DENOISE, AO_APPLY
            ]
        );
        // Off by default: the orders of the other tests are unchanged.
        assert_eq!(
            order(flags(false, false, false, PostPlan::default())),
            [SCENE]
        );
    }

    #[test]
    fn cluster_cull_runs_before_the_scene_and_only_when_asked() {
        let mut f = flags(true, false, false, PostPlan::default());
        assert_eq!(order(f), [SCENE, SKY, COMPOSITE]);
        f.cluster = true;
        assert_eq!(order(f), [CLUSTER_CULL, SCENE, SKY, COMPOSITE]);
        f.shadow = true;
        assert_eq!(order(f), [CLUSTER_CULL, SHADOW, SCENE, SKY, COMPOSITE]);
        f.local_shadow = true;
        assert_eq!(
            order(f),
            [CLUSTER_CULL, SHADOW, LOCAL_SHADOW, SCENE, SKY, COMPOSITE]
        );
    }

    #[test]
    fn as_build_without_post_is_dead_and_removed() {
        assert_eq!(order(flags(false, false, true, all_post())), [SCENE]);
    }
}
