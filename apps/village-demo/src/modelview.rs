//! A generic model viewer: any external `.glb`/`.gltf` goes through the same import, PBR upload,
//! sky, sun and post chain as the village, framed from its bounds, so the renderer can be judged
//! on a model it was not tuned for (`village --model <file>`).

use std::path::PathBuf;

use conventional_3d::{
    ImportError, ImportLimits, ImportedModel, SceneBuilder, import_gltf_path_with,
};
use engine_sdk::prelude::*;
use engine_sdk::{DepthOfField, Engine, EngineConfig, Runtime, Transform};

use crate::headless::{Frame, backend};
use crate::scene::{Options, look_at};
use crate::sky;

/// What to show of a model.
#[derive(Debug, Clone)]
pub struct ModelOptions {
    /// The `.glb`/`.gltf` file.
    pub path: PathBuf,
    /// Camera azimuth around the model in degrees (0 looks at the +Z side, glTF's front).
    pub yaw_deg: f32,
    /// Camera distance from the bounds' centre in metres; `None` frames the bounds.
    pub dist: Option<f32>,
    /// Longest side of a texture in pixels (larger ones are averaged down on import).
    pub max_tex: u32,
    /// Nodes whose name contains one of these (and everything below them) are not drawn: a model
    /// that carries its levels of detail and collision proxies side by side.
    pub hide: Vec<String>,
    /// Metallic factor given to every material (`None` keeps the file's). A metallic-roughness map
    /// still multiplies it.
    pub metallic: Option<f32>,
    /// Exposure offset in stops added to the sky's exposure, so a bare model and its ground can be
    /// judged without a re-tuned palette.
    pub exposure_ev: f32,
}

/// Empty the meshes of every node whose name contains a term, or whose parent is hidden; returns
/// how many nodes were hidden.
pub fn hide(model: &mut ImportedModel, terms: &[String]) -> usize {
    let mut hidden = vec![false; model.nodes.len()];
    for i in 0..model.nodes.len() {
        let by_name = model.nodes[i]
            .name
            .as_ref()
            .is_some_and(|n| terms.iter().any(|t| n.contains(t.as_str())));
        hidden[i] = by_name || model.nodes[i].parent.is_some_and(|p| hidden[p]);
        if hidden[i] {
            model.nodes[i].meshes.clear();
        }
    }
    hidden.iter().filter(|h| **h).count()
}

/// Import limits for an external file: no size cap (the user chose the file), textures larger than
/// the engine's cap are averaged down to `max_tex`.
#[must_use]
pub fn limits(max_tex: u32) -> ImportLimits {
    ImportLimits {
        max_file_bytes: u64::MAX,
        max_image_alloc: 2 * 1024 * 1024 * 1024,
        max_texture_dimension: 16_384,
        max_nodes: 1_000_000,
        max_depth: 512,
        downscale_to: Some(max_tex),
        ..ImportLimits::default()
    }
}

/// Axis-aligned bounds of the model in the root node's frame, from every node's world transform.
fn bounds(model: &ImportedModel, items: &[RenderItem], order: &[usize]) -> Option<(DVec3, DVec3)> {
    let (mut lo, mut hi) = (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN));
    for (item, mesh) in items.iter().zip(order) {
        for v in &model.meshes[*mesh].vertices {
            let p = item.position.local()
                + DVec3::from(item.rotation * (Vec3::from_array(v.position) * item.scale));
            lo = lo.min(p);
            hi = hi.max(p);
        }
    }
    (lo.x <= hi.x).then_some((lo, hi))
}

struct ModelView {
    model: Option<ImportedModel>,
    view: ModelOptions,
    opts: Options,
    eye: DVec3,
    /// Triangles drawn, set by `setup`.
    triangles: usize,
}

impl App for ModelView {
    fn setup(&mut self, res: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        let model = self
            .model
            .take()
            .ok_or_else(|| SdkError::App("no model".into()))?;
        let up = conventional_3d::upload_model(res, scene, &model)?;
        let mut builder = SceneBuilder::new(scene.frames.root());
        builder.spawn_model(&model, &up, Transform::IDENTITY)?;
        builder.flush(&mut scene.items)?;
        let order: Vec<usize> = model.nodes.iter().flat_map(|n| n.meshes.clone()).collect();
        let (lo, hi) = bounds(&model, &scene.items, &order)
            .ok_or_else(|| SdkError::App("the model has no triangles".into()))?;
        // A ground under the model, so there are shadows to see and no black below the horizon; its
        // albedo is the 18 percent grey of a photographer's card, so it does not blow out by day.
        let ground =
            conventional_3d::procedural::plane_mesh(((hi - lo).length() * 100.0).max(1e-2) as f32);
        let gm = res.create_lit_mesh("ground", &ground.vertices, &ground.indices)?;
        let gmat = scene.add_material(Material {
            base_color: [0.18, 0.18, 0.18, 1.0],
            roughness: 0.95,
            metallic: 0.0,
            ..Material::default()
        })?;
        let at = WorldPos::new(
            scene.frames.root(),
            DVec3::new(centre_xz(lo, hi).x, lo.y, centre_xz(lo, hi).z),
        )?;
        scene
            .items
            .push(RenderItem::new(gm, at).with_material(gmat));
        self.triangles = order
            .iter()
            .map(|m| model.meshes[*m].indices.len() / 3)
            .sum();
        let (centre, radius) = ((lo + hi) * 0.5, ((hi - lo).length() * 0.5).max(1e-3));
        let fov = scene.camera.fov_y_radians;
        let dist = self
            .view
            .dist
            .map_or(radius / f64::from((fov * 0.5).sin()) * 1.05, |d| {
                f64::from(d).max(1e-3)
            });
        let (yaw, pitch) = (f64::from(self.view.yaw_deg.to_radians()), 0.26_f64);
        self.eye = centre
            + DVec3::new(
                yaw.sin() * pitch.cos(),
                pitch.sin(),
                yaw.cos() * pitch.cos(),
            ) * dist;

        sky::setup(
            scene,
            self.opts.sun_deg,
            self.opts.azimuth_deg,
            false,
            false,
        )?;
        scene.instancing.gpu_cull = true;
        scene.oit.enabled = true;
        // Sky lighting and shadows reach as far as the model is big, not the village's 180 m.
        let reach = (dist + radius * 2.0) as f32;
        scene.shadows.max_distance = reach * 1.5;
        scene.shadows.caster_distance = reach * 1.5;
        scene.clusters.max_distance = reach * 1.5;
        scene.camera = Camera::new(WorldPos::new(scene.frames.root(), self.eye)?);
        scene.camera.orientation = look_at(self.eye, centre);
        scene.camera.z_near = (radius as f32 * 0.01).clamp(0.001, 0.1);
        if let Some(post) = scene.post.as_mut() {
            post.tonemap = self.opts.tonemap;
            post.exposure_ev += self.view.exposure_ev;
            post.grade.grain = self.opts.grain;
            post.grade.chromatic = self.opts.aberration;
            post.fog = None; // the village's haze is tuned in tens of metres
            if self.opts.ssr > 0.0 {
                post.ssr = Some(engine_sdk::ScreenSpaceReflections {
                    intensity: self.opts.ssr,
                    ..engine_sdk::ScreenSpaceReflections::default()
                });
            }
            if self.opts.dof > 0.0 {
                post.dof = Some(DepthOfField {
                    focus_m: dist as f32,
                    radius_px: (self.opts.dof * self.opts.size.1 as f32 / 720.0).min(12.0),
                });
            }
        }
        Ok(())
    }

    fn update(&mut self, dt: f64, scene: &mut SceneState) -> AppControl {
        let _ = dt;
        sky::refresh(
            scene,
            self.eye,
            0.0,
            self.opts.sun_deg,
            self.opts.azimuth_deg,
        );
        if let Some(post) = scene.post.as_mut() {
            post.water = None; // no water plane under a model
        }
        AppControl::Continue
    }
}

/// Import `view.path`, frame it and render `frames` frames; returns the last picture and the
/// triangle count.
///
/// # Errors
/// An import error (as text), no adapter, a failed setup or frame.
pub fn render_model(
    view: ModelOptions,
    opts: Options,
    frames: u32,
) -> Result<(Frame, usize), String> {
    let model = import_gltf_path_with(&view.path, &limits(view.max_tex))
        .map_err(|e: ImportError| format!("{}: {e}", view.path.display()))?;
    eprintln!(
        "imported: {} nodes, {} meshes, {} materials, {} textures",
        model.nodes.len(),
        model.meshes.len(),
        model.materials.len(),
        model.textures.len()
    );
    let mut model = model;
    if let Some(metallic) = view.metallic {
        for material in &mut model.materials {
            material.metallic = metallic;
        }
    }
    if !view.hide.is_empty() {
        eprintln!("hidden: {} nodes", hide(&mut model, &view.hide));
    }
    let size = opts.size;
    let (backend, software) = backend(size).map_err(|e| e.to_string())?;
    let mut app = ModelView {
        model: Some(model),
        view,
        opts,
        eye: DVec3::ZERO,
        triangles: 0,
    };
    let mut rt =
        Runtime::new(Engine::new(EngineConfig::default()), backend).map_err(|e| e.to_string())?;
    rt.setup(&mut app).map_err(|e| e.to_string())?;
    for _ in 0..frames {
        rt.frame(&mut app, 1.0 / 60.0).map_err(|e| e.to_string())?;
    }
    let rgba = rt
        .backend()
        .read_offscreen_rgba8()
        .map_err(|e| e.to_string())?;
    let device = rt.backend().describe_device();
    Ok((
        Frame {
            rgba,
            size,
            software,
            device,
        },
        app.triangles,
    ))
}

fn centre_xz(lo: DVec3, hi: DVec3) -> DVec3 {
    DVec3::new((lo.x + hi.x) * 0.5, 0.0, (lo.z + hi.z) * 0.5)
}
