//! The lit shader's PBR lobes on real geometry (v1.43, ADR-0156): a metallic x roughness matrix of
//! spheres seen through a perspective camera, every pixel compared with the CPU twin
//! `engine_render::pbr_shade`, and a white furnace. `pbr_gpu` draws a flat quad whose view angle is
//! degenerate; here `n.v` runs from 1 at the middle of a sphere to 0 at its rim.
//!
//! `ARC_SCENE_PNG_DIR=<dir>` writes `engine_matrix.png`, `ARC_MATRIX_CELL=<pixels>` sets the size of
//! a cell (default 64; the picture of the docs is 160).

mod support;

use engine_render::{
    BufferDesc, BufferUsage, DirectionalLight, DistanceFog, DrawCommand, ExtractedLight,
    FramePacket, LightKind, Mat3, Mat4, MeshHandle, PassPacket, PbrMap, PbrMaterialDesc,
    PbrSurface, PipelineDesc, RenderBackend, ShaderId, TextureId, VertexLayout, VertexPosNormalUv,
    encode_indices, encode_lit_vertices, pbr_shade,
};
use engine_render_wgpu::WgpuBackend;
use glam::Vec3;

const FOV_Y: f32 = 20.0_f32.to_radians();
/// Distance of the sphere centres from the camera, metres.
const DEPTH: f32 = 10.0;
/// Rings and segments of the sphere mesh.
const RINGS: u32 = 128;
const SEGMENTS: u32 = 256;

fn encode_srgb(c: f32) -> f32 {
    support::encode(c)
}

fn decode_srgb(v: u8) -> f32 {
    support::decode(v)
}

/// Vertex `(ring, segment)` of the unit sphere mesh.
fn sphere_vertex(i: u32, j: u32) -> Vec3 {
    let t = std::f32::consts::PI * i as f32 / RINGS as f32;
    let p = std::f32::consts::TAU * j as f32 / SEGMENTS as f32;
    Vec3::new(t.sin() * p.cos(), t.cos(), t.sin() * p.sin())
}

/// A unit sphere of `rings` x `segments` quads, normals outward.
fn sphere(b: &mut WgpuBackend, rings: u32, segments: u32) -> MeshHandle {
    let mut verts = Vec::new();
    for i in 0..=rings {
        let t = std::f32::consts::PI * i as f32 / rings as f32;
        for j in 0..=segments {
            let p = std::f32::consts::TAU * j as f32 / segments as f32;
            let n = [t.sin() * p.cos(), t.cos(), t.sin() * p.sin()];
            verts.push(VertexPosNormalUv {
                position: n,
                normal: n,
                uv: [j as f32 / segments as f32, i as f32 / rings as f32],
            });
        }
    }
    let mut idx = Vec::new();
    for i in 0..rings {
        for j in 0..segments {
            let a = i * (segments + 1) + j;
            let c = a + segments + 1;
            idx.extend_from_slice(&[a, a + 1, c, a + 1, c + 1, c]);
        }
    }
    let vb = b
        .create_buffer(
            &BufferDesc {
                label: "sphere-vb",
                usage: BufferUsage::Vertex,
            },
            &encode_lit_vertices(&verts),
        )
        .unwrap();
    let ib = b
        .create_buffer(
            &BufferDesc {
                label: "sphere-ib",
                usage: BufferUsage::Index,
            },
            &encode_indices(&idx),
        )
        .unwrap();
    MeshHandle::new(VertexLayout::PosNormalUv, vb, verts.len() as u32)
        .with_indices(ib, idx.len() as u32)
}

/// What a scene is made of: spheres in a grid, one `(roughness, metallic)` per cell, row-major.
struct Grid<'a> {
    cells: &'a [(f32, f32)],
    cols: u32,
    rows: u32,
    /// sRGB base colour of every sphere.
    base: [u8; 3],
    sun: DirectionalLight,
    lights: Vec<ExtractedLight>,
    /// Pixels of a cell.
    cell: u32,
}

impl Grid<'_> {
    fn size(&self) -> (u32, u32) {
        (self.cols * self.cell, self.rows * self.cell)
    }

    /// Spacing of the sphere centres: the rows fill 98 percent of the picture's height.
    fn spacing(&self) -> f32 {
        0.98 * 2.0 * DEPTH * (FOV_Y * 0.5).tan() / self.rows as f32
    }

    /// Centre of cell `(c, r)` in camera space (the camera looks along -z).
    fn centre(&self, c: u32, r: u32) -> Vec3 {
        let s = self.spacing();
        Vec3::new(
            (c as f32 + 0.5 - self.cols as f32 * 0.5) * s,
            (self.rows as f32 * 0.5 - r as f32 - 0.5) * s,
            -DEPTH,
        )
    }

    fn radius(&self) -> f32 {
        0.45 * self.spacing()
    }

    /// Camera-space ray direction of pixel `(px, py)` (centre of the pixel).
    fn ray(&self, px: f32, py: f32) -> Vec3 {
        let (w, h) = self.size();
        let t = (FOV_Y * 0.5).tan();
        let x = ((px + 0.5) / w as f32 * 2.0 - 1.0) * t * (w as f32 / h as f32);
        let y = (1.0 - (py + 0.5) / h as f32 * 2.0) * t;
        Vec3::new(x, y, -1.0).normalize()
    }

    /// Position, normal and view vector where the ray of the pixel meets sphere `(c, r)`.
    fn hit(&self, c: u32, r: u32, px: f32, py: f32) -> Option<(Vec3, Vec3, Vec3)> {
        let (d, centre, rad) = (self.ray(px, py), self.centre(c, r), self.radius());
        let b = d.dot(centre);
        let disc = b * b - (centre.dot(centre) - rad * rad);
        if disc <= 0.0 {
            return None;
        }
        let p = d * (b - disc.sqrt());
        Some((p, (p - centre) / rad, -d))
    }

    /// Like [`Grid::hit`], but on the faceted mesh the rasteriser draws: the point where the pixel's
    /// ray meets the flat triangle, the normal the rasteriser interpolates there (the normals are
    /// the vertex positions, so it is that point normalised) and the view vector from it. The
    /// analytic hit finds the cell; its neighbours are tried too, since a facet lies inside the
    /// sphere and the ray can leave the cell.
    fn facet_hit(&self, c: u32, r: u32, px: f32, py: f32) -> Option<(Vec3, Vec3, Vec3)> {
        let (_, q, _) = self.hit(c, r, px, py)?;
        let (d, centre, rad) = (self.ray(px, py), self.centre(c, r), self.radius());
        let o = -centre / rad;
        let ring = (q.y.clamp(-1.0, 1.0).acos() / std::f32::consts::PI * RINGS as f32) as i32;
        let seg = (q.z.atan2(q.x).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU
            * SEGMENTS as f32) as i32;
        let mut best: Option<(f32, Vec3)> = None;
        for di in -1..=1 {
            for dj in -1..=1 {
                let i = (ring + di).clamp(0, RINGS as i32 - 1) as u32;
                let j = (seg + dj).rem_euclid(SEGMENTS as i32) as u32;
                let (a, b, e, f) = (
                    sphere_vertex(i, j),
                    sphere_vertex(i, j + 1),
                    sphere_vertex(i + 1, j),
                    sphere_vertex(i + 1, j + 1),
                );
                for (v0, v1, v2) in [(a, b, e), (b, f, e)] {
                    // Moller-Trumbore, the ray from `o` along `d` in sphere space.
                    let (e1, e2) = (v1 - v0, v2 - v0);
                    let pv = d.cross(e2);
                    let det = e1.dot(pv);
                    if det.abs() < 1e-12 {
                        continue;
                    }
                    let tv = o - v0;
                    let u = tv.dot(pv) / det;
                    let qv = tv.cross(e1);
                    let w = d.dot(qv) / det;
                    let t = e2.dot(qv) / det;
                    let eps = -1e-5;
                    if u >= eps && w >= eps && u + w <= 1.0 - eps && t > 0.0 {
                        let hit = o + d * t;
                        if best.is_none_or(|(bt, _)| t < bt) {
                            best = Some((t, hit));
                        }
                    }
                }
            }
        }
        let (_, local) = best?;
        let p = centre + rad * local;
        Some((p, local.normalize(), -p.normalize()))
    }

    fn surface(&self, c: u32, r: u32) -> PbrSurface {
        let (roughness, metallic) = self.cells[(r * self.cols + c) as usize];
        PbrSurface {
            albedo: Vec3::new(
                decode_srgb(self.base[0]),
                decode_srgb(self.base[1]),
                decode_srgb(self.base[2]),
            ),
            roughness,
            metallic,
            ..PbrSurface::default()
        }
    }

    /// Radiance and direction of every light on the surface, for the twin.
    fn light_set(&self) -> Vec<(Vec3, Vec3)> {
        let mut set = vec![(
            -self.sun.direction,
            Vec3::from(self.sun.color) * self.sun.intensity,
        )];
        for l in &self.lights {
            assert_eq!(l.kind, LightKind::Directional);
            set.push((-l.direction, Vec3::from(l.color)));
        }
        set
    }
}

/// Render the grid through the lit shader; the image is RGBA8 of `grid.size()`.
fn render(grid: &Grid, test: &str) -> Option<Vec<u8>> {
    let (w, h) = grid.size();
    let mut b = support::any_or_skip(w, h, test)?;
    let mesh = sphere(&mut b, RINGS, SEGMENTS);
    let pipeline = b
        .create_pipeline(&PipelineDesc {
            double_sided: false,
            label: "lit",
            shader: ShaderId::LitTextured,
            vertex_layout: VertexLayout::PosNormalUv,
        })
        .unwrap();
    let proj = glam::camera::rh::proj::directx::perspective_infinite_reverse(
        FOV_Y,
        w as f32 / h as f32,
        0.1,
    );
    let base = [grid.base[0], grid.base[1], grid.base[2], 255].repeat(4);
    let mut draws = Vec::new();
    for r in 0..grid.rows {
        for c in 0..grid.cols {
            let (roughness, metallic) = grid.cells[(r * grid.cols + c) as usize];
            let tex = b
                .create_pbr_material(&PbrMaterialDesc {
                    alpha_cutoff: 0.0,
                    parallax: 0.0,
                    sway: 0.0,
                    anti_tile: 0.0,
                    detail: 0.0,
                    detail_metres: [1.0, 1.0],
                    casts_shadow: true,
                    label: "matrix",
                    base: PbrMap {
                        width: 2,
                        height: 2,
                        rgba8: &base,
                    },
                    normal: None,
                    orm: None,
                    roughness,
                    metallic,
                    clearcoat: 0.0,
                    clearcoat_roughness: 0.1,
                    reflectance: 0.5,
                    normal_strength: 1.0,
                    occlusion_strength: 1.0,
                    emissive: [0.0; 3],
                })
                .unwrap();
            let model = Mat4::from_translation(grid.centre(c, r))
                * Mat4::from_scale(Vec3::splat(grid.radius()));
            draws.push(DrawCommand {
                blend: false,
                pipeline,
                mesh,
                mvp: proj * model,
                model,
                normal: Mat3::IDENTITY,
                base_color: [1.0; 4],
                texture: Some(tex),
                morph: 0.0,
            });
        }
    }
    let packet = FramePacket {
        frame_index: 0,
        light: grid.sun,
        fog: DistanceFog::default(),
        passes: vec![PassPacket {
            name: "main".into(),
            color_target: TextureId::BACKBUFFER,
            depth_target: Some(TextureId::DEPTH),
            clear_color: [0.0, 0.0, 0.0, 1.0],
            clear_depth: 0.0,
            draws,
        }],
        ..Default::default()
    };
    b.set_lights(&grid.lights);
    b.submit(&packet).unwrap();
    let rgba = b.read_offscreen_rgba8().unwrap();
    Some(rgba)
}

/// The rig of the lab's matrix, in the engine's units (the lab's radiance 4.0 and 2.2 divided by pi, which the engine's convention drops from the lobes): a warm key
/// from the upper left, a cool fill from the lower right, a dim sky.
fn matrix_grid(cells: &[(f32, f32)], cell: u32) -> Grid<'_> {
    Grid {
        cells,
        cols: 11,
        rows: 6,
        base: [225, 208, 183],
        sun: DirectionalLight {
            direction: Vec3::new(0.55, -0.55, -0.63).normalize(),
            color: [1.0, 0.92, 0.80],
            intensity: 4.0 / std::f32::consts::PI,
            ambient: [0.06, 0.07, 0.09],
            specular: 0.0,
        },
        lights: vec![ExtractedLight {
            kind: LightKind::Directional,
            position: Vec3::ZERO,
            direction: Vec3::new(-0.7, 0.4, -0.59).normalize(),
            color: [
                0.55 * 2.2 / std::f32::consts::PI,
                0.68 * 2.2 / std::f32::consts::PI,
                2.2 / std::f32::consts::PI,
            ],
            range: 0.0,
            cos_inner: 1.0,
            cos_outer: 1.0,
        }],
        cell,
    }
}

fn matrix_cells() -> Vec<(f32, f32)> {
    (0..6)
        .flat_map(|r| (0..11).map(move |c| (1.0 - c as f32 / 10.0, 1.0 - r as f32 / 5.0)))
        .collect()
}

fn cell_px() -> u32 {
    std::env::var("ARC_MATRIX_CELL")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(64)
}

/// The matrix against the twin, at every roughness and metallic of the grid: a pixel that sees a
/// sphere at `n.v` of at least 0.15 equals the twin within 3 levels of 255 (the bound of `pbr_gpu`).
/// The twin is evaluated where the rasteriser shades, on the faceted mesh ([`Grid::facet_hit`]): at
/// the smoothest roughness the highlight is a few pixels wide and a point of the analytic sphere
/// 1e-4 rad from the facet's own normal already moves its flank by more than 3 levels.
#[test]
fn the_metallic_roughness_matrix_matches_the_twin() {
    let cells = matrix_cells();
    let grid = matrix_grid(&cells, cell_px());
    let Some(rgba) = render(&grid, "pbr_matrix_gpu") else {
        return;
    };
    let (w, _) = grid.size();
    if let Ok(dir) = std::env::var("ARC_SCENE_PNG_DIR") {
        let (w, h) = grid.size();
        support::save_png(&format!("{dir}/engine_matrix.png"), w, h, &rgba);
    }
    let set = grid.light_set();
    let ambient = Vec3::from(grid.sun.ambient);
    let (mut pixels, mut worst) = (0u32, 0.0f32);
    for r in 0..grid.rows {
        for c in 0..grid.cols {
            let s = grid.surface(c, r);
            for y in 0..grid.cell {
                for x in 0..grid.cell {
                    let (px, py) = (c * grid.cell + x, r * grid.cell + y);
                    let Some((_, n, v)) = grid.facet_hit(c, r, px as f32, py as f32) else {
                        continue;
                    };
                    if n.dot(v) < 0.15 {
                        continue;
                    }
                    let lin = pbr_shade(&s, n, v, &set, ambient);
                    for k in 0..3 {
                        let want = encode_srgb(lin[k]);
                        let got = f32::from(rgba[((py * w + px) * 4) as usize + k]);
                        let d = (want - got).abs();
                        pixels += 1;
                        worst = worst.max(d);
                        assert!(d <= 3.0, "r{r} c{c} ({x},{y}) k{k}: gpu {got} cpu {want}");
                    }
                }
            }
        }
    }
    println!("matrix: {pixels} pixel channels within {worst:.2} levels");
}

/// White furnace (ADR-0156): white spheres under a white ambient and no light come out white at
/// every view angle, metal or not. On the horizontal midline of a sphere at the height of the
/// camera the reflected direction is horizontal, where the hemispheric environment of `pbr_shade`
/// (`0.5 + 1.0 (0.5 + 0.5 r.y)`) is exactly the ambient; the rows either side of the middle average
/// to it.
#[test]
fn a_white_furnace_stays_white_on_the_engine_path() {
    let mut cells = Vec::new();
    for rough in [0.1, 0.5, 1.0] {
        for metal in [0.0, 0.5, 1.0] {
            cells.push((rough, metal));
        }
    }
    let grid = Grid {
        cells: &cells,
        cols: 9,
        rows: 1,
        base: [255; 3],
        sun: DirectionalLight {
            intensity: 0.0,
            ambient: [1.0; 3],
            ..DirectionalLight::default()
        },
        lights: vec![],
        cell: cell_px().max(64),
    };
    let Some(rgba) = render(&grid, "pbr_matrix_gpu furnace") else {
        return;
    };
    let (w, h) = grid.size();
    let at = |x: u32, y: u32, k: usize| decode_srgb(rgba[((y * w + x) * 4) as usize + k]);
    let mut checked = 0;
    for c in 0..grid.cols {
        for x in 0..grid.cell {
            let px = c * grid.cell + x;
            let (Some((_, n, v)), Some(_)) = (
                grid.hit(c, 0, px as f32, (h / 2) as f32),
                grid.hit(c, 0, px as f32, (h / 2 - 1) as f32),
            ) else {
                continue;
            };
            let nv = n.dot(v);
            if nv < 0.2 {
                continue;
            }
            for k in 0..3 {
                let mean = 0.5 * (at(px, h / 2 - 1, k) + at(px, h / 2, k));
                let (rough, metal) = cells[c as usize];
                assert!(
                    (mean - 1.0).abs() <= 0.03,
                    "roughness {rough}, metallic {metal}, n.v {nv}: {mean}"
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 1000, "{checked}");
}
