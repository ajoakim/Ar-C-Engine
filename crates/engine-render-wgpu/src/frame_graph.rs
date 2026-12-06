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
pub(crate) const SCENE: &str = "scene";
pub(crate) const AS_BUILD: &str = "as-build";
pub(crate) const LUTS: &str = "atmosphere-luts";
pub(crate) const CLOUDS: &str = "clouds";
pub(crate) const RT_TRACE: &str = "rt-trace";
pub(crate) const DENOISE: &str = "denoise";
pub(crate) const SKY: &str = "sky";
pub(crate) const EXPOSURE: &str = "exposure";
pub(crate) const GLARE: &str = "glare";
pub(crate) const BLOOM: &str = "bloom";
pub(crate) const COMPOSITE: &str = "composite";
pub(crate) const OVERLAY: &str = "overlay";

/// Every pass name the frame can run, in declaration (recording) order.
const ALL: [&str; 13] = [
    CULL, SCENE, AS_BUILD, LUTS, CLOUDS, RT_TRACE, DENOISE, SKY, EXPOSURE, GLARE, BLOOM, COMPOSITE,
    OVERLAY,
];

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
        res("denoise-history", SizeClass::Full, Lifetime::History),
        res("exposure", SizeClass::Fixed(1, 1), Lifetime::Persistent),
        res("atmo-luts", SizeClass::Fixed(0, 0), Lifetime::Persistent),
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
    // Declaration order is the recording order; resources are versioned by it.
    let passes: [(&str, &[&str], &[&str]); 13] = [
        (CULL, &[], &["draw-args"]),
        (SCENE, &["draw-args"], hdr_scene_writes),
        (AS_BUILD, &[], &["tlas"]),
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
        (
            EXPOSURE,
            &["hdr-b", "scene-hdr", DEPTH, "exposure"],
            &["exposure"],
        ),
        (GLARE, &["hdr-b", "exposure", DEPTH], &glare_writes),
        (BLOOM, &["hdr-b"], &bloom_writes),
        (COMPOSITE, &["hdr-b", "bloom-0", "exposure"], &[BACKBUFFER]),
        (OVERLAY, &[BACKBUFFER], &[BACKBUFFER]),
    ];
    for (name, reads, writes) in passes {
        ok(g.add_pass(name, reads, writes));
    }
    let p = flags.post;
    let on = |hdr_only: bool| flags.hdr && hdr_only;
    for (name, enabled) in [
        (CULL, flags.cull),
        (AS_BUILD, on(flags.rt)),
        (LUTS, on(p.atmosphere)),
        (CLOUDS, on(p.clouds)),
        (RT_TRACE, on(p.rt)),
        (DENOISE, on(p.denoise)),
        (SKY, flags.hdr),
        (EXPOSURE, on(p.exposure)),
        (GLARE, on(p.glare)),
        (BLOOM, on(p.bloom)),
        (COMPOSITE, flags.hdr),
        (OVERLAY, flags.overlay),
    ] {
        ok(g.set_enabled(name, enabled));
    }
    g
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
        glare: true,
        bloom: true,
    };
    let flags = FrameFlags {
        size,
        hdr: true,
        cull: false,
        rt: true,
        post: all,
        overlay: false,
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
            glare: true,
            bloom: true,
        }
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
        for bits in 0u32..(1 << 9) {
            let b = |i: u32| bits & (1 << i) != 0;
            let post = PostPlan {
                atmosphere: b(0),
                clouds: b(1),
                rt: b(2),
                denoise: b(3),
                exposure: b(4),
                glare: b(5),
                bloom: b(6),
            };
            let f = flags(true, b(7), b(8), post);
            let got = order(f);
            let mut expect: Vec<&str> = vec![];
            for (name, on) in [
                (CULL, f.cull),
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
    fn as_build_without_post_is_dead_and_removed() {
        assert_eq!(order(flags(false, false, true, all_post())), [SCENE]);
    }
}
