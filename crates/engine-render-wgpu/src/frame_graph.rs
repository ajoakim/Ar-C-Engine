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

pub(crate) const CULL: &str = "cull";
pub(crate) const SCENE: &str = "scene";
pub(crate) const AS_BUILD: &str = "as-build";
pub(crate) const POST: &str = "post";

/// Every pass name the frame can run, in declaration (recording) order.
const ALL: [&str; 4] = [CULL, SCENE, AS_BUILD, POST];

/// What decides which passes run this frame. Equal flags give the same compiled order, so the
/// compiled order is cached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct FrameFlags {
    /// HDR post chain active (the scene renders to `scene-hdr`, composite writes the target).
    pub hdr: bool,
    /// GPU culling inputs are present.
    pub cull: bool,
    /// Ray tracing wants acceleration structures this frame.
    pub rt: bool,
}

/// Declare the frame for `flags`.
pub(crate) fn declare(flags: FrameFlags) -> RenderGraph {
    let mut g = RenderGraph::new();
    let ok = |r: Result<(), engine_render::GraphError>| debug_assert!(r.is_ok(), "{r:?}");
    ok(g.import(BACKBUFFER));
    ok(g.import(DEPTH));
    let full =
        |n: &str, f: ResourceFormat| ResourceDesc::new(n, SizeClass::Full, f, Lifetime::Transient);
    ok(g.declare(full("scene-hdr", ResourceFormat::Rgba16Float)));
    ok(g.declare(ResourceDesc::new(
        "draw-args",
        SizeClass::Fixed(0, 0),
        ResourceFormat::R32Float,
        Lifetime::Persistent,
    )));
    ok(g.add_pass(CULL, &[], &["draw-args"]));
    if flags.hdr {
        ok(g.add_pass(SCENE, &["draw-args"], &["scene-hdr", DEPTH]));
    } else {
        ok(g.add_pass(SCENE, &["draw-args"], &[BACKBUFFER, DEPTH]));
    }
    ok(g.add_pass(AS_BUILD, &[], &["tlas"]));
    ok(g.add_pass(POST, &["scene-hdr", DEPTH, "tlas"], &[BACKBUFFER]));
    ok(g.set_enabled(CULL, flags.cull));
    ok(g.set_enabled(AS_BUILD, flags.rt));
    ok(g.set_enabled(POST, flags.hdr));
    g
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

    fn order(hdr: bool, cull: bool, rt: bool) -> Vec<&'static str> {
        FrameGraph::default()
            .order(FrameFlags { hdr, cull, rt })
            .expect("compiles")
    }

    #[test]
    fn ldr_frame_is_scene_only_unless_culling() {
        assert_eq!(order(false, false, false), [SCENE]);
        assert_eq!(order(false, true, false), [CULL, SCENE]);
    }

    #[test]
    fn hdr_frame_keeps_the_recording_order() {
        assert_eq!(order(true, true, true), [CULL, SCENE, AS_BUILD, POST]);
        assert_eq!(order(true, false, false), [SCENE, POST]);
    }

    #[test]
    fn as_build_without_post_is_dead_and_removed() {
        // Ray tracing flagged but no HDR chain: the build feeds only the post chain, so it goes.
        assert_eq!(order(false, false, true), [SCENE]);
    }
}
