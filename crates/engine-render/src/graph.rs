//! Minimal render graph: named passes with declared reads/writes, topologically sorted.

use crate::backend::{DrawCommand, FramePacket, PassPacket, REVERSE_Z_CLEAR_DEPTH, VertexLayout};
use crate::error::RenderError;
use crate::handles::{PipelineId, TextureId};
use crate::scene::RenderScene;

/// Imported surface color resource.
pub const BACKBUFFER: &str = "backbuffer";
/// Imported surface depth resource.
pub const DEPTH: &str = "depth";
/// Name of the P0 main pass.
pub const MAIN_PASS: &str = "main";

/// Render graph errors.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum GraphError {
    /// Graph has no passes.
    #[error("render graph has no passes")]
    Empty,
    /// Pass name used twice.
    #[error("duplicate pass {0}")]
    DuplicatePass(String),
    /// Import name used twice.
    #[error("duplicate import {0}")]
    DuplicateImport(String),
    /// Pass reads a resource nobody provides.
    #[error("pass {pass} reads unknown resource {resource}")]
    UnknownResource {
        /// Pass name.
        pass: String,
        /// Resource name.
        resource: String,
    },
    /// Resource name declared twice.
    #[error("duplicate resource {0}")]
    DuplicateResource(String),
    /// A flag or output was set on a pass that does not exist.
    #[error("unknown pass {0}")]
    UnknownPass(String),
    /// Dependency cycle.
    #[error("cycle among passes {passes:?}")]
    Cycle {
        /// Passes that could not be ordered.
        passes: Vec<String>,
    },
}

/// Size of a graph resource relative to the frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SizeClass {
    /// The frame size.
    Full,
    /// Half the frame size in each dimension.
    Half,
    /// A fixed size in texels.
    Fixed(u32, u32),
}

/// Texel format of a graph resource (engine vocabulary; the backend maps it to its own).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ResourceFormat {
    /// 8-bit RGBA.
    Rgba8,
    /// 16-bit float RGBA (HDR colour).
    Rgba16Float,
    /// 16-bit float RG.
    Rg16Float,
    /// 32-bit float, one channel.
    R32Float,
    /// 32-bit float depth.
    Depth32Float,
}

/// How long a resource lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Lifetime {
    /// Lives inside one frame; the backend pools it and compatible transients may share storage.
    Transient,
    /// Survives across frames and is owned by one pass family (for example exposure state).
    Persistent,
    /// Provided from outside the graph (the surface, the depth target).
    Imported,
    /// Two copies that swap every frame: last frame's result is readable (temporal denoiser).
    History,
}

/// A resource declaration: size, format and lifetime class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceDesc {
    /// Unique name, the one passes read and write.
    pub name: String,
    /// Size class.
    pub size: SizeClass,
    /// Format.
    pub format: ResourceFormat,
    /// Lifetime class.
    pub lifetime: Lifetime,
}

impl ResourceDesc {
    /// A resource of the given shape and lifetime.
    pub fn new(name: &str, size: SizeClass, format: ResourceFormat, lifetime: Lifetime) -> Self {
        Self {
            name: name.to_owned(),
            size,
            format,
            lifetime,
        }
    }
}

/// A pass declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PassDesc {
    /// Pass name.
    pub name: String,
    /// Resources read.
    pub reads: Vec<String>,
    /// Resources written.
    pub writes: Vec<String>,
    /// A disabled pass is removed at compile time, together with passes that only fed it.
    pub enabled: bool,
    /// Kept even when nothing reads its outputs (it has an effect outside the graph).
    pub side_effect: bool,
}

/// A slot of pooled storage shared by transient resources whose lifetimes do not overlap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransientSlot {
    /// Size class of the slot.
    pub size: SizeClass,
    /// Format of the slot.
    pub format: ResourceFormat,
    /// Resources assigned to the slot, in execution order.
    pub resources: Vec<String>,
}

/// Graph under construction.
#[derive(Debug, Clone, Default)]
pub struct RenderGraph {
    imports: Vec<String>,
    resources: Vec<ResourceDesc>,
    passes: Vec<PassDesc>,
}

impl RenderGraph {
    /// Empty graph.
    pub fn new() -> Self {
        Self::default()
    }

    /// Declare an externally provided resource.
    pub fn import(&mut self, name: &str) -> Result<(), GraphError> {
        if self.imports.iter().any(|i| i == name) {
            return Err(GraphError::DuplicateImport(name.to_owned()));
        }
        self.imports.push(name.to_owned());
        Ok(())
    }

    /// Add a pass.
    pub fn add_pass(
        &mut self,
        name: &str,
        reads: &[&str],
        writes: &[&str],
    ) -> Result<(), GraphError> {
        if self.passes.iter().any(|p| p.name == name) {
            return Err(GraphError::DuplicatePass(name.to_owned()));
        }
        self.passes.push(PassDesc {
            name: name.to_owned(),
            reads: reads.iter().map(|s| (*s).to_owned()).collect(),
            writes: writes.iter().map(|s| (*s).to_owned()).collect(),
            enabled: true,
            side_effect: false,
        });
        Ok(())
    }

    /// Declare a resource with its size, format and lifetime class. Names used only by
    /// `add_pass` stay valid (untyped); declaring one adds the information pooling needs.
    pub fn declare(&mut self, desc: ResourceDesc) -> Result<(), GraphError> {
        if self.resources.iter().any(|r| r.name == desc.name) {
            return Err(GraphError::DuplicateResource(desc.name));
        }
        self.resources.push(desc);
        Ok(())
    }

    /// Enable or disable a pass. A disabled pass and any pass that only fed it are removed from
    /// the compiled graph; passes that read its outputs stay (they see the stale resource).
    pub fn set_enabled(&mut self, pass: &str, enabled: bool) -> Result<(), GraphError> {
        self.pass_mut(pass)?.enabled = enabled;
        Ok(())
    }

    /// Mark a pass as having an effect outside the graph, so it is never culled as dead.
    pub fn set_side_effect(&mut self, pass: &str) -> Result<(), GraphError> {
        self.pass_mut(pass)?.side_effect = true;
        Ok(())
    }

    fn pass_mut(&mut self, name: &str) -> Result<&mut PassDesc, GraphError> {
        self.passes
            .iter_mut()
            .find(|p| p.name == name)
            .ok_or_else(|| GraphError::UnknownPass(name.to_owned()))
    }

    /// Validate and topologically sort (Kahn, lowest insertion index first).
    pub fn compile(&self) -> Result<CompiledGraph, GraphError> {
        if self.passes.is_empty() {
            return Err(GraphError::Empty);
        }
        for p in &self.passes {
            for r in &p.reads {
                let known = self.imports.contains(r)
                    || self.resources.iter().any(|d| &d.name == r)
                    || self.passes.iter().any(|w| w.writes.contains(r));
                if !known {
                    return Err(GraphError::UnknownResource {
                        pass: p.name.clone(),
                        resource: r.clone(),
                    });
                }
            }
        }
        let (kept, dead, disabled) = self.live_passes();
        let deps = self.dependencies(&kept);
        let idx: Vec<usize> = (0..self.passes.len())
            .filter(|&i| kept.get(i).copied().unwrap_or(false))
            .collect();
        let mut done = vec![false; self.passes.len()];
        let mut ordered = Vec::with_capacity(idx.len());
        while ordered.len() < idx.len() {
            // Lowest insertion index first among the passes whose dependencies are done.
            let next = idx.iter().copied().find(|&i| {
                !done.get(i).copied().unwrap_or(true)
                    && deps
                        .get(i)
                        .is_some_and(|d| d.iter().all(|&w| done.get(w).copied().unwrap_or(false)))
            });
            let Some(i) = next else {
                let passes = idx
                    .iter()
                    .filter(|&&i| !done.get(i).copied().unwrap_or(true))
                    .filter_map(|&i| self.passes.get(i))
                    .map(|p| p.name.clone())
                    .collect();
                return Err(GraphError::Cycle { passes });
            };
            if let (Some(d), Some(p)) = (done.get_mut(i), self.passes.get(i)) {
                *d = true;
                ordered.push(p.clone());
            }
        }
        let (transient_slots, history) = self.plan_resources(&ordered);
        Ok(CompiledGraph {
            ordered,
            dead,
            disabled,
            transient_slots,
            history,
        })
    }

    /// Whether some pass declared before `i` (enabled or not) writes `name`: then `i` reads a
    /// version of it and never a later writer's.
    fn declared_earlier(&self, i: usize, name: &str) -> bool {
        self.passes
            .iter()
            .take(i)
            .any(|p| p.writes.iter().any(|x| x == name))
    }

    /// Passes whose version of `name` pass `i` reads: the nearest earlier live writer; with no
    /// earlier writer declared at all (a forward reference, as with `post` declared before
    /// `main`), every other live writer. Versioning by declaration order is what lets one
    /// physical resource be rewritten in place (clear, then read, then load-add) without the
    /// writer and reader forming a cycle, and a reader whose earlier writer is disabled simply
    /// sees the stale contents.
    fn producers(&self, alive: &[bool], i: usize, name: &str) -> Vec<usize> {
        let writers = |range: std::ops::Range<usize>| -> Vec<usize> {
            range
                .filter(|&w| {
                    w != i
                        && alive.get(w).copied().unwrap_or(false)
                        && self
                            .passes
                            .get(w)
                            .is_some_and(|p| p.writes.iter().any(|x| x == name))
                })
                .collect()
        };
        if self.declared_earlier(i, name) {
            writers(0..i).last().map_or_else(Vec::new, |&w| vec![w])
        } else {
            writers(0..self.passes.len())
        }
    }

    /// `deps[i]` = passes that must run before `i` among the `alive` ones: read-after-write on
    /// the bound producer, write-after-write on the nearest earlier writer, and write-after-read
    /// on earlier readers of the previous version.
    fn dependencies(&self, alive: &[bool]) -> Vec<Vec<usize>> {
        let n = self.passes.len();
        (0..n)
            .map(|i| {
                let Some(p) = self
                    .passes
                    .get(i)
                    .filter(|_| alive.get(i).copied().unwrap_or(false))
                else {
                    return Vec::new();
                };
                let mut d: Vec<usize> = Vec::new();
                for r in &p.reads {
                    d.extend(self.producers(alive, i, r));
                }
                for r in &p.writes {
                    // Nearest earlier writer (chain keeps the older ones ordered).
                    if let Some(&w) = (0..i)
                        .filter(|&w| {
                            alive.get(w).copied().unwrap_or(false)
                                && self.passes.get(w).is_some_and(|q| q.writes.contains(r))
                        })
                        .collect::<Vec<_>>()
                        .last()
                    {
                        d.push(w);
                    }
                    // Earlier readers that read the previous version must finish first.
                    for k in 0..i {
                        let reads_prev = alive.get(k).copied().unwrap_or(false)
                            && self.passes.get(k).is_some_and(|q| q.reads.contains(r))
                            && self.declared_earlier(k, r);
                        if reads_prev {
                            d.push(k);
                        }
                    }
                }
                d.sort_unstable();
                d.dedup();
                d.retain(|&w| w != i);
                d
            })
            .collect()
    }

    /// Which passes survive: enabled ones reachable backwards from the roots (passes writing an
    /// import or marked `side_effect`). Without any root nothing is dead, only disabled passes go.
    /// Returns the keep mask plus the names of dead and disabled passes.
    fn live_passes(&self) -> (Vec<bool>, Vec<String>, Vec<String>) {
        let is_root =
            |p: &PassDesc| p.side_effect || p.writes.iter().any(|w| self.imports.contains(w));
        let has_roots = self.passes.iter().any(|p| p.enabled && is_root(p));
        let mut kept: Vec<bool> = self
            .passes
            .iter()
            .map(|p| p.enabled && (!has_roots || is_root(p)))
            .collect();
        let alive: Vec<bool> = self.passes.iter().map(|p| p.enabled).collect();
        let mut work: Vec<usize> = (0..kept.len())
            .filter(|&i| kept.get(i).copied().unwrap_or(false))
            .collect();
        while has_roots && let Some(i) = work.pop() {
            let Some(p) = self.passes.get(i) else {
                continue;
            };
            for r in &p.reads {
                for w in self.producers(&alive, i, r) {
                    if let Some(k) = kept.get_mut(w)
                        && !*k
                    {
                        *k = true;
                        work.push(w);
                    }
                }
            }
        }
        let names = |want: &dyn Fn(&PassDesc, bool) -> bool| {
            self.passes
                .iter()
                .zip(&kept)
                .filter(|(p, k)| want(p, **k))
                .map(|(p, _)| p.name.clone())
                .collect::<Vec<_>>()
        };
        let dead = names(&|p, k| p.enabled && !k);
        let disabled = names(&|p, _| !p.enabled);
        (kept, dead, disabled)
    }

    /// Transient slot assignment (greedy interval colouring over the executed order) and the
    /// history resources the executed passes touch.
    fn plan_resources(&self, ordered: &[PassDesc]) -> (Vec<TransientSlot>, Vec<String>) {
        let span = |name: &str| {
            let mut hits = ordered
                .iter()
                .enumerate()
                .filter(|(_, p)| p.reads.iter().chain(&p.writes).any(|r| r == name))
                .map(|(i, _)| i);
            let first = hits.next()?;
            Some((first, hits.next_back().unwrap_or(first)))
        };
        let mut slots: Vec<(TransientSlot, usize)> = Vec::new();
        let mut history = Vec::new();
        for r in &self.resources {
            let Some((first, last)) = span(&r.name) else {
                continue;
            };
            match r.lifetime {
                Lifetime::History => history.push(r.name.clone()),
                Lifetime::Transient => {
                    let fit = slots
                        .iter_mut()
                        .find(|(s, end)| s.size == r.size && s.format == r.format && *end < first);
                    if let Some((s, end)) = fit {
                        s.resources.push(r.name.clone());
                        *end = last;
                    } else {
                        slots.push((
                            TransientSlot {
                                size: r.size,
                                format: r.format,
                                resources: vec![r.name.clone()],
                            },
                            last,
                        ));
                    }
                }
                _ => {}
            }
        }
        (slots.into_iter().map(|(s, _)| s).collect(), history)
    }

    /// The P0 graph: one main pass writing backbuffer and depth.
    pub fn main_p0() -> Self {
        Self {
            imports: vec![BACKBUFFER.to_owned(), DEPTH.to_owned()],
            resources: Vec::new(),
            passes: vec![PassDesc {
                name: MAIN_PASS.to_owned(),
                reads: Vec::new(),
                writes: vec![BACKBUFFER.to_owned(), DEPTH.to_owned()],
                enabled: true,
                side_effect: false,
            }],
        }
    }
}

/// Maps a vertex layout to the pipeline that draws it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PipelineSet {
    entries: Vec<(VertexLayout, PipelineId)>,
    two_sided: Vec<(VertexLayout, PipelineId)>,
}

impl PipelineSet {
    /// Empty set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a pipeline for a layout, replacing any existing entry.
    pub fn insert(&mut self, layout: VertexLayout, pipeline: PipelineId) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.0 == layout) {
            e.1 = pipeline;
        } else {
            self.entries.push((layout, pipeline));
        }
    }

    /// Register the cull-free pipeline for a layout, used by double-sided materials.
    pub fn insert_two_sided(&mut self, layout: VertexLayout, pipeline: PipelineId) {
        if let Some(e) = self.two_sided.iter_mut().find(|e| e.0 == layout) {
            e.1 = pipeline;
        } else {
            self.two_sided.push((layout, pipeline));
        }
    }

    /// Whether any cull-free pipeline is registered.
    pub fn has_two_sided(&self) -> bool {
        !self.two_sided.is_empty()
    }

    /// Pipeline for a layout.
    pub fn get(&self, layout: VertexLayout) -> Result<PipelineId, RenderError> {
        self.entries
            .iter()
            .find(|e| e.0 == layout)
            .map(|e| e.1)
            .ok_or(RenderError::MissingPipeline(
                "no pipeline registered for vertex layout",
            ))
    }
}

/// A sorted, validated graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledGraph {
    ordered: Vec<PassDesc>,
    dead: Vec<String>,
    disabled: Vec<String>,
    transient_slots: Vec<TransientSlot>,
    history: Vec<String>,
}

impl CompiledGraph {
    /// Whether the pass survived compilation (enabled and not dead).
    pub fn contains(&self, pass: &str) -> bool {
        self.ordered.iter().any(|p| p.name == pass)
    }

    /// Passes removed because a flag disabled them.
    pub fn disabled(&self) -> &[String] {
        &self.disabled
    }

    /// Enabled passes removed because nothing live reads their outputs.
    pub fn dead(&self) -> &[String] {
        &self.dead
    }

    /// Pooled storage slots for the transient resources of the executed passes.
    pub fn transient_slots(&self) -> &[TransientSlot] {
        &self.transient_slots
    }

    /// History resources used by the executed passes.
    pub fn history(&self) -> &[String] {
        &self.history
    }

    /// Which of a history resource's two copies a frame reads and writes: `(read, write)`.
    pub fn history_parity(frame: u64) -> (usize, usize) {
        let w = (frame % 2) as usize;
        (1 - w, w)
    }

    /// Pass names in execution order.
    pub fn pass_names(&self) -> Vec<&str> {
        self.ordered.iter().map(|p| p.name.as_str()).collect()
    }

    /// Turn a scene into a frame packet.
    pub fn build_frame_packet(
        &self,
        scene: &RenderScene,
        pipelines: &PipelineSet,
        clear_color: [f32; 4],
    ) -> Result<FramePacket, RenderError> {
        let mut passes = Vec::with_capacity(self.ordered.len());
        for p in &self.ordered {
            if !p.writes.iter().any(|w| w == BACKBUFFER) {
                return Err(RenderError::UnsupportedPassTarget {
                    pass: p.name.clone(),
                });
            }
            let depth_target = p
                .writes
                .iter()
                .any(|w| w == DEPTH)
                .then_some(TextureId::DEPTH);
            let draws = convert_draws(&scene.draws, scene.view_proj, pipelines)?;
            passes.push(PassPacket {
                name: p.name.clone(),
                color_target: TextureId::BACKBUFFER,
                depth_target,
                clear_color,
                clear_depth: REVERSE_Z_CLEAR_DEPTH,
                draws,
            });
        }
        Ok(FramePacket {
            frame_index: scene.frame_index,
            light: scene.light,
            fog: scene.fog,
            passes,
            rt_only_draws: convert_draws(&scene.rt_only, scene.view_proj, pipelines)?,
        })
    }
}

fn convert_draws(
    items: &[crate::scene::DrawItem],
    view_proj: glam::Mat4,
    pipelines: &PipelineSet,
) -> Result<Vec<DrawCommand>, RenderError> {
    items
        .iter()
        .map(|d| {
            Ok(DrawCommand {
                // A layout without a cull-free variant (the unlit one) draws one-sided either way.
                pipeline: if d.material.double_sided {
                    pipelines
                        .two_sided
                        .iter()
                        .find(|e| e.0 == d.mesh.layout)
                        .map_or_else(|| pipelines.get(d.mesh.layout), |e| Ok(e.1))?
                } else {
                    pipelines.get(d.mesh.layout)?
                },
                mesh: d.mesh,
                mvp: view_proj * d.model,
                model: d.model,
                normal: d.normal,
                base_color: d.material.base_color,
                texture: d.material.base_color_texture,
                morph: d.morph,
                blend: d.material.alpha_blend,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{
        BufferDesc, BufferUsage, PipelineDesc, RenderBackend, ShaderId, VertexLayout,
        VertexPosColor, encode_vertices,
    };
    use crate::camera::Camera;
    use crate::handles::{BufferId, MeshHandle};
    use crate::material::{DirectionalLight, DistanceFog, Material, MaterialTable};
    use crate::null::NullBackend;
    use crate::scene::{DrawItem, RenderItem, extract};
    use engine_math::{FrameRegistry, WorldPos};
    use glam::{Mat3, Mat4};

    fn names(g: &RenderGraph) -> Vec<String> {
        g.compile()
            .unwrap()
            .pass_names()
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    fn rd(name: &str, size: SizeClass, life: Lifetime) -> ResourceDesc {
        ResourceDesc::new(name, size, ResourceFormat::Rgba16Float, life)
    }

    /// scene -> hdr; glare-src -> glare (feeds only glare); sky(hdr, glare) -> out; out is imported.
    fn frame() -> RenderGraph {
        let mut g = RenderGraph::new();
        g.import(BACKBUFFER).unwrap();
        g.add_pass("scene", &[], &["hdr"]).unwrap();
        g.add_pass("glare", &["hdr"], &["glare-acc"]).unwrap();
        g.add_pass("exposure", &["hdr"], &["ev"]).unwrap();
        g.add_pass("composite", &["hdr", "glare-acc", "ev"], &[BACKBUFFER])
            .unwrap();
        g
    }

    #[test]
    fn disabling_a_pass_removes_it_without_errors_and_keeps_readers() {
        let mut g = frame();
        g.set_enabled("glare", false).unwrap();
        let c = g.compile().unwrap();
        assert_eq!(c.pass_names(), ["scene", "exposure", "composite"]);
        assert_eq!(c.disabled(), ["glare"]);
        assert!(c.dead().is_empty());
    }

    #[test]
    fn a_pass_that_only_fed_a_disabled_pass_is_culled() {
        let mut g = RenderGraph::new();
        g.import(BACKBUFFER).unwrap();
        g.add_pass("as-build", &[], &["tlas"]).unwrap();
        g.add_pass("rt-trace", &["tlas"], &["rt-vis"]).unwrap();
        g.add_pass("sky", &["rt-vis"], &[BACKBUFFER]).unwrap();
        g.add_pass("tonemap", &[], &[BACKBUFFER]).unwrap();
        g.set_enabled("sky", false).unwrap();
        let c = g.compile().unwrap();
        assert_eq!(c.pass_names(), ["tonemap"]);
        assert_eq!(c.dead(), ["as-build", "rt-trace"]);
        assert_eq!(c.disabled(), ["sky"]);
    }

    #[test]
    fn side_effect_passes_survive_without_readers() {
        let mut g = frame();
        g.add_pass("cull", &[], &["draw-args"]).unwrap();
        assert!(!g.compile().unwrap().contains("cull"));
        g.set_side_effect("cull").unwrap();
        assert!(g.compile().unwrap().contains("cull"));
        assert_eq!(
            g.set_side_effect("nope").unwrap_err(),
            GraphError::UnknownPass("nope".into())
        );
    }

    #[test]
    fn a_graph_without_outputs_culls_nothing() {
        let mut g = RenderGraph::new();
        g.add_pass("a", &[], &["x"]).unwrap();
        g.add_pass("b", &[], &["y"]).unwrap();
        assert_eq!(g.compile().unwrap().pass_names(), ["a", "b"]);
    }

    #[test]
    fn transients_with_disjoint_lifetimes_and_equal_shape_share_a_slot() {
        let mut g = RenderGraph::new();
        g.import(BACKBUFFER).unwrap();
        for (n, s) in [
            ("a", SizeClass::Half),
            ("b", SizeClass::Half),
            ("c", SizeClass::Full),
        ] {
            g.declare(rd(n, s, Lifetime::Transient)).unwrap();
        }
        g.add_pass("p1", &[], &["a"]).unwrap();
        g.add_pass("p2", &["a"], &["c"]).unwrap();
        g.add_pass("p3", &[], &["b"]).unwrap();
        g.add_pass("p4", &["b", "c"], &[BACKBUFFER]).unwrap();
        let c = g.compile().unwrap();
        let shared: Vec<&Vec<String>> = c.transient_slots().iter().map(|s| &s.resources).collect();
        // a (p1..p2) and b (p3..p4) share; c has another size and overlaps both.
        assert!(
            shared.contains(&&vec!["a".to_owned(), "b".to_owned()]),
            "{shared:?}"
        );
        assert_eq!(c.transient_slots().len(), 2);
    }

    #[test]
    fn overlapping_transients_do_not_share() {
        let mut g = RenderGraph::new();
        g.import(BACKBUFFER).unwrap();
        g.declare(rd("a", SizeClass::Full, Lifetime::Transient))
            .unwrap();
        g.declare(rd("b", SizeClass::Full, Lifetime::Transient))
            .unwrap();
        g.add_pass("p1", &[], &["a"]).unwrap();
        g.add_pass("p2", &["a"], &["b"]).unwrap();
        g.add_pass("p3", &["b"], &[BACKBUFFER]).unwrap();
        // a is last read by p2, which also writes b: they must not alias.
        assert_eq!(g.compile().unwrap().transient_slots().len(), 2);
    }

    #[test]
    fn history_resources_are_reported_and_alternate() {
        let mut g = RenderGraph::new();
        g.import(BACKBUFFER).unwrap();
        g.declare(rd("denoise-history", SizeClass::Full, Lifetime::History))
            .unwrap();
        g.declare(rd("unused-history", SizeClass::Full, Lifetime::History))
            .unwrap();
        g.add_pass("denoise", &["denoise-history"], &["denoise-history", "vis"])
            .unwrap();
        g.add_pass("sky", &["vis"], &[BACKBUFFER]).unwrap();
        let c = g.compile().unwrap();
        assert_eq!(c.history(), ["denoise-history"]);
        assert_eq!(CompiledGraph::history_parity(0), (1, 0));
        assert_eq!(CompiledGraph::history_parity(1), (0, 1));
        assert_eq!(CompiledGraph::history_parity(7), (0, 1));
    }

    #[test]
    fn declared_names_are_known_and_duplicates_rejected() {
        let mut g = RenderGraph::new();
        g.declare(rd("x", SizeClass::Full, Lifetime::Persistent))
            .unwrap();
        assert_eq!(
            g.declare(rd("x", SizeClass::Half, Lifetime::Transient))
                .unwrap_err(),
            GraphError::DuplicateResource("x".into())
        );
        g.add_pass("p", &["x"], &[]).unwrap();
        assert!(g.compile().is_ok());
    }

    #[test]
    fn compile_order_is_deterministic_with_flags() {
        for _ in 0..50 {
            let mut g = frame();
            g.set_enabled("exposure", false).unwrap();
            assert_eq!(
                g.compile().unwrap().pass_names(),
                ["scene", "glare", "composite"]
            );
        }
    }

    #[test]
    fn a_reader_of_a_rewritten_resource_binds_to_the_earlier_version() {
        // clouds writes x, sky reads x, bloom (reads sky's output) rewrites x, composite reads x.
        let mut g = RenderGraph::new();
        g.import(BACKBUFFER).unwrap();
        g.add_pass("clouds", &[], &["x"]).unwrap();
        g.add_pass("sky", &["x"], &["y"]).unwrap();
        g.add_pass("bloom", &["y"], &["x"]).unwrap();
        g.add_pass("composite", &["y", "x"], &[BACKBUFFER]).unwrap();
        assert_eq!(
            g.compile().unwrap().pass_names(),
            ["clouds", "sky", "bloom", "composite"]
        );
        // With the earlier writer disabled sky still reads the stale x and runs before bloom.
        g.set_enabled("clouds", false).unwrap();
        assert_eq!(
            g.compile().unwrap().pass_names(),
            ["sky", "bloom", "composite"]
        );
    }

    #[test]
    fn graph_main_p0_compiles_to_single_main_pass() {
        assert_eq!(names(&RenderGraph::main_p0()), ["main"]);
    }

    #[test]
    fn graph_orders_writer_before_reader() {
        let mut g = RenderGraph::new();
        g.import(BACKBUFFER).unwrap();
        g.import(DEPTH).unwrap();
        g.add_pass("post", &["hdr"], &[BACKBUFFER]).unwrap();
        g.add_pass("main", &[], &["hdr", DEPTH]).unwrap();
        assert_eq!(names(&g), ["main", "post"]);
    }

    #[test]
    fn graph_tie_break_is_insertion_order() {
        let mut g = RenderGraph::new();
        g.add_pass("a", &[], &["x"]).unwrap();
        g.add_pass("b", &[], &["y"]).unwrap();
        for _ in 0..100 {
            assert_eq!(names(&g), ["a", "b"]);
        }
    }

    #[test]
    fn graph_rejects_cycle() {
        let mut g = RenderGraph::new();
        g.add_pass("a", &["x"], &["y"]).unwrap();
        g.add_pass("b", &["y"], &["x"]).unwrap();
        match g.compile() {
            Err(GraphError::Cycle { passes }) => {
                assert!(passes.contains(&"a".to_owned()) && passes.contains(&"b".to_owned()));
            }
            other => panic!("expected cycle, got {other:?}"),
        }
    }

    #[test]
    fn graph_rejects_unknown_resource() {
        let mut g = RenderGraph::new();
        g.add_pass("p", &["gbuffer"], &[]).unwrap();
        assert_eq!(
            g.compile().unwrap_err(),
            GraphError::UnknownResource {
                pass: "p".into(),
                resource: "gbuffer".into()
            }
        );
    }

    #[test]
    fn graph_rejects_duplicate_pass_and_import() {
        let mut g = RenderGraph::new();
        g.add_pass("main", &[], &[]).unwrap();
        assert_eq!(
            g.add_pass("main", &[], &[]),
            Err(GraphError::DuplicatePass("main".into()))
        );
        g.import("depth").unwrap();
        assert_eq!(
            g.import("depth"),
            Err(GraphError::DuplicateImport("depth".into()))
        );
    }

    #[test]
    fn graph_rejects_empty() {
        assert_eq!(RenderGraph::new().compile().unwrap_err(), GraphError::Empty);
    }

    fn handle() -> MeshHandle {
        MeshHandle::new(VertexLayout::PosColor, BufferId::from_raw(1), 3)
    }

    #[test]
    fn graph_build_packet_main_pass() {
        let v = Mat4::from_translation(glam::Vec3::new(1.0, 2.0, 3.0));
        let m1 = Mat4::from_scale(glam::Vec3::splat(2.0));
        let m2 = Mat4::from_translation(glam::Vec3::new(0.0, 5.0, 0.0));
        let scene = RenderScene {
            frame_index: 7,
            view_proj: v,
            light: DirectionalLight::default(),
            fog: DistanceFog {
                color: [0.25, 0.5, 0.75],
                density: 0.5,
            },
            draws: vec![
                DrawItem {
                    mesh: handle(),
                    model: m1,
                    normal: Mat3::IDENTITY,
                    material: Material::default(),
                    morph: 0.0,
                },
                DrawItem {
                    mesh: handle(),
                    model: m2,
                    normal: Mat3::IDENTITY,
                    material: Material::default(),
                    morph: 0.5,
                },
            ],
            rt_only: vec![DrawItem {
                mesh: handle(),
                model: m2,
                normal: Mat3::IDENTITY,
                material: Material::default(),
                morph: 0.0,
            }],
            lights: Vec::new(),
        };
        let pipe = PipelineId::from_raw(3);
        let mut set = PipelineSet::new();
        set.insert(VertexLayout::PosColor, pipe);
        let pk = RenderGraph::main_p0()
            .compile()
            .unwrap()
            .build_frame_packet(&scene, &set, [0.1, 0.2, 0.3, 1.0])
            .unwrap();
        assert_eq!(pk.frame_index, 7);
        assert_eq!(pk.passes.len(), 1);
        let p = &pk.passes[0];
        assert_eq!(p.name, "main");
        assert_eq!(p.color_target, TextureId::BACKBUFFER);
        assert_eq!(p.depth_target, Some(TextureId::DEPTH));
        assert_eq!(p.clear_depth, REVERSE_Z_CLEAR_DEPTH);
        assert_eq!(pk.rt_only_draws.len(), 1);
        assert_eq!(pk.rt_only_draws[0].mvp, v * m2);
        assert_eq!(pk.rt_only_draws[0].pipeline, pipe);
        assert_eq!(p.draws[0].mvp, v * m1);
        assert_eq!(p.draws[1].mvp, v * m2);
        assert_eq!(p.draws[0].pipeline, pipe);
        assert_eq!(p.draws[0].morph, 0.0);
        assert_eq!(p.draws[1].morph, 0.5);
        assert_eq!(pk.fog, scene.fog);
    }

    #[test]
    fn graph_build_packet_rejects_pass_without_backbuffer() {
        let mut g = RenderGraph::new();
        g.add_pass("t", &[], &["tmp"]).unwrap();
        let r = g.compile().unwrap().build_frame_packet(
            &RenderScene::default(),
            &PipelineSet::new(),
            [0.0; 4],
        );
        assert_eq!(
            r,
            Err(RenderError::UnsupportedPassTarget { pass: "t".into() })
        );
    }

    #[test]
    fn graph_packet_accepted_by_null_backend() {
        let mut be = NullBackend::new();
        let data = encode_vertices(&[VertexPosColor::default(); 3]);
        let buf = be
            .create_buffer(
                &BufferDesc {
                    label: "tri",
                    usage: BufferUsage::Vertex,
                },
                &data,
            )
            .unwrap();
        let pipe = be
            .create_pipeline(&PipelineDesc {
                double_sided: false,
                label: "p",
                shader: ShaderId::UnlitVertexColor,
                vertex_layout: VertexLayout::PosColor,
            })
            .unwrap();
        let mut set = PipelineSet::new();
        set.insert(VertexLayout::PosColor, pipe);
        let f = FrameRegistry::new();
        let cam = Camera::new(WorldPos::from_xyz(f.root(), 0.0, 0.0, 0.0).unwrap());
        let item = RenderItem::new(
            MeshHandle::new(VertexLayout::PosColor, buf, 3),
            WorldPos::from_xyz(f.root(), 0.0, 0.0, -5.0).unwrap(),
        );
        let scene = extract(
            &f,
            &cam,
            16.0 / 9.0,
            &[item],
            0,
            &MaterialTable::new(),
            &DirectionalLight::default(),
        )
        .unwrap();
        let pk = RenderGraph::main_p0()
            .compile()
            .unwrap()
            .build_frame_packet(&scene, &set, [0.0, 0.0, 0.0, 1.0])
            .unwrap();
        be.submit(&pk).unwrap();
        assert_eq!(be.frames().len(), 1);
    }

    #[test]
    fn pipeline_set_lookup() {
        let mut s = PipelineSet::new();
        assert!(matches!(
            s.get(VertexLayout::PosColor),
            Err(RenderError::MissingPipeline(_))
        ));
        s.insert(VertexLayout::PosColor, PipelineId::from_raw(1));
        s.insert(VertexLayout::PosNormalUv, PipelineId::from_raw(2));
        assert_eq!(
            s.get(VertexLayout::PosNormalUv).unwrap(),
            PipelineId::from_raw(2)
        );
        s.insert(VertexLayout::PosNormalUv, PipelineId::from_raw(5));
        assert_eq!(
            s.get(VertexLayout::PosNormalUv).unwrap(),
            PipelineId::from_raw(5)
        );
    }

    #[test]
    fn packet_per_layout_pipeline() {
        let (p1, p2) = (PipelineId::from_raw(1), PipelineId::from_raw(2));
        let mut set = PipelineSet::new();
        set.insert(VertexLayout::PosColor, p1);
        set.insert(VertexLayout::PosNormalUv, p2);
        let tex = TextureId::from_raw(3);
        let lit_mat = Material {
            base_color: [0.5, 0.6, 0.7, 1.0],
            base_color_texture: Some(tex),
            ..Material::default()
        };
        let model = Mat4::from_translation(glam::Vec3::new(1.0, 0.0, 0.0));
        let light = DirectionalLight {
            intensity: 4.0,
            ..DirectionalLight::default()
        };
        let scene = RenderScene {
            frame_index: 1,
            view_proj: Mat4::from_scale(glam::Vec3::splat(2.0)),
            light,
            fog: DistanceFog::default(),
            draws: vec![
                DrawItem {
                    mesh: handle(),
                    model: Mat4::IDENTITY,
                    normal: Mat3::IDENTITY,
                    material: Material::default(),
                    morph: 0.0,
                },
                DrawItem {
                    mesh: MeshHandle::new(VertexLayout::PosNormalUv, BufferId::from_raw(2), 4),
                    model,
                    normal: Mat3::from_diagonal(glam::Vec3::splat(0.5)),
                    material: lit_mat,
                    morph: 0.0,
                },
            ],
            ..Default::default()
        };
        let pk = RenderGraph::main_p0()
            .compile()
            .unwrap()
            .build_frame_packet(&scene, &set, [0.0; 4])
            .unwrap();
        assert_eq!(pk.light, light);
        let d = &pk.passes[0].draws;
        assert_eq!(d[0].pipeline, p1);
        assert_eq!(d[1].pipeline, p2);
        assert_eq!(d[1].texture, Some(tex));
        assert_eq!(d[1].base_color, [0.5, 0.6, 0.7, 1.0]);
        assert_eq!(d[1].model, model);
        assert_eq!(d[1].normal, scene.draws[1].normal);
        assert_eq!(d[1].mvp, scene.view_proj * model);
        assert_eq!(d[0].texture, None);

        let mut only = PipelineSet::new();
        only.insert(VertexLayout::PosColor, p1);
        let r = RenderGraph::main_p0()
            .compile()
            .unwrap()
            .build_frame_packet(&scene, &only, [0.0; 4]);
        assert!(matches!(r, Err(RenderError::MissingPipeline(_))));
    }
}
