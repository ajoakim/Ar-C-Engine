//! GPU twin of the material lab renderer (Phase 47, ADR-0062).
//!
//! [`GpuSheet`] packs a sheet and its materials into six storage buffers and describes one compute
//! pass (`lab_pbr.wgsl`) as a [`ComputeProgram`]; the caller runs it on any backend that offers
//! blocking compute programs (`run_blocking` takes the run function, like the planetary kernels).
//! Nothing here names a GPU type. The CPU renderer `lab::render_sheet` is the truth the GPU image
//! is compared with.

use engine_sdk::{
    ComputeProgram, ProgramBinding, ProgramBuffer, ProgramPass, ProgramRun, RenderError,
};

use crate::import::ImportedTexture;
use crate::lab::{
    FilterMode, LabError, Projection, RenderedImage, Scene, Sheet, cell_cover, half_extent,
    metered, relief_mode, relief_source, srgb_table,
};
use crate::lab_env::env_data;
use crate::lab_mesh::MAX_MESH_TRIANGLES;
use crate::material_file::MaterialData;

/// Storage buffers the program binds.
pub const STORAGE_BUFFERS: u32 = 6;
/// Words per material record in the materials buffer.
const MAT_STRIDE: usize = 40;
/// First params word of the per-cell coverage limits (three words per cell).
const COVER_BASE: usize = 56;
/// Bytes of one storage binding the backend allows by default (wgpu's 128 MiB limit).
const MAX_BINDING_BYTES: usize = 128 * 1024 * 1024;

static BINDINGS: [ProgramBinding; 6] = [
    ProgramBinding::ReadOnly,
    ProgramBinding::ReadOnly,
    ProgramBinding::ReadOnly,
    ProgramBinding::ReadOnly,
    ProgramBinding::ReadWrite,
    ProgramBinding::ReadOnly,
];

/// The PBR pass: one thread per output pixel.
pub static LAB_PROGRAM: ComputeProgram = ComputeProgram {
    name: "lab_pbr",
    wgsl: include_str!("lab_pbr.wgsl"),
    entry: "lab_main",
    bindings: &BINDINGS,
};

/// A sheet packed for the GPU pass.
pub struct GpuSheet {
    params: Vec<u8>,
    mats: Vec<u8>,
    texels: Vec<u8>,
    srgb: Vec<u8>,
    meshes: Vec<u8>,
    width: u32,
    height: u32,
    /// Grid and label text, composited over the readback so the pixels equal the CPU path's.
    grid: (u32, u32),
    labels: Vec<Vec<String>>,
}

fn words(v: &[u32]) -> Vec<u8> {
    v.iter().flat_map(|w| w.to_le_bytes()).collect()
}

fn fbits(v: f32) -> u32 {
    v.to_bits()
}

impl GpuSheet {
    /// Pack `sheet` and its materials (`materials[i]` fills cell `i`, as in `render_sheet`).
    ///
    /// # Errors
    /// An invalid sheet, a material count that differs from the sheet or textures that do not fit
    /// one storage binding.
    pub fn new(sheet: &Sheet, materials: &[MaterialData]) -> Result<Self, LabError> {
        sheet.validate()?;
        if materials.len() != sheet.materials.len() {
            return Err(LabError::BadValue(
                "material count does not match the sheet",
            ));
        }
        let sheet = &*metered(sheet, materials);
        let scene = Scene::new(sheet);
        let (w, h) = sheet.resolution;
        let mut p = vec![0u32; COVER_BASE + 3 * (sheet.columns * sheet.rows) as usize];
        p[0] = w;
        p[1] = h;
        p[2] = sheet.columns;
        p[3] = sheet.rows;
        p[4] = sheet.supersample;
        p[5] = fbits(sheet.tiling as f32);
        p[6] = scene.lights.len() as u32;
        p[7] = materials.len() as u32;
        p[8] = fbits(sheet.exposure);
        p[9] = fbits(half_extent(sheet));
        p[10] = fbits(sheet.camera.distance);
        p[11] = fbits(sheet.ambient);
        for (k, c) in sheet.sky.top.iter().chain(&sheet.sky.bottom).enumerate() {
            p[12 + k] = fbits(*c);
        }
        for (k, (dir, radiance)) in scene.lights.iter().enumerate() {
            for (i, c) in [dir.x, dir.y, dir.z].into_iter().enumerate() {
                p[18 + 8 * k + i] = fbits(c);
            }
            for (i, c) in [radiance.x, radiance.y, radiance.z].into_iter().enumerate() {
                p[22 + 8 * k + i] = fbits(c);
            }
        }

        // Per cell: the integer coverage limit (`lab::CellCover`) of its pixel size.
        for cell in 0..sheet.columns * sheet.rows {
            let (col, row) = (cell % sheet.columns, cell / sheet.columns);
            let cw = (col + 1) * w / sheet.columns - col * w / sheet.columns;
            let ch = (row + 1) * h / sheet.rows - row * h / sheet.rows;
            let c = cell_cover(sheet, cw, ch);
            let at = COVER_BASE + 3 * cell as usize;
            (p[at], p[at + 1], p[at + 2]) = (c.t_int as u32, fbits(c.frac), fbits(c.inv_t));
        }
        let trilinear = sheet.filter == FilterMode::Trilinear;
        p[50] = u32::from(trilinear);
        p[52] = u32::from(sheet.projection == Projection::Sinusoidal);
        if let Some(env) = env_data(sheet.environment) {
            p[51] = p.len() as u32;
            p.extend(env.words());
        }

        let mut mats = vec![0u32; MAT_STRIDE * materials.len()];
        let mut texels: Vec<u32> = Vec::new();
        let mut mesh_words: Vec<u32> = Vec::new();
        for (i, m) in materials.iter().enumerate() {
            let rec = &mut mats[i * MAT_STRIDE..(i + 1) * MAT_STRIDE];
            if let Some(mesh) = &m.mesh {
                if mesh.tris.len() > MAX_MESH_TRIANGLES {
                    return Err(LabError::BadValue("mesh has too many triangles"));
                }
                rec[38] = mesh.tris.len() as u32;
                rec[39] = mesh_words.len() as u32;
                for v in mesh.tris.iter().flatten() {
                    mesh_words.extend(
                        v.p.iter()
                            .chain(&v.n)
                            .chain(&v.uv)
                            .chain(&v.t)
                            .map(|c| fbits(*c)),
                    );
                }
            }
            let f = &m.file;
            for (k, c) in f.base_color.iter().enumerate() {
                rec[k] = fbits(*c);
            }
            rec[3] = fbits(f.roughness);
            rec[4] = fbits(f.metallic);
            for (k, c) in f.emissive.iter().enumerate() {
                rec[5 + k] = fbits(*c);
            }
            rec[8] = fbits(f.height_scale);
            rec[9] = fbits(f.normal_strength);
            rec[10] = fbits(f.parallax_scale);
            rec[11] = relief_source(m) as u32;
            rec[36] = u32::from(f.use_ao);
            // Depth mode (0 standard, 1 deep, 2 displace) and the self-shadow switch.
            let (depth, shadow) = relief_mode(sheet, m);
            rec[37] = depth as u32
                | (u32::from(shadow) << 8)
                | (u32::from(crate::lab::anti_tile(sheet, m)) << 16);
            let maps: [&Option<ImportedTexture>; 6] = [
                &m.albedo,
                &m.normal,
                &m.roughness,
                &m.metallic,
                &m.ao,
                &m.height,
            ];
            let chains = trilinear.then(|| m.mips.get(m));
            let pack = |texels: &mut Vec<u32>, rgba8: &[u8]| {
                texels.extend(
                    rgba8
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|px| u32::from_le_bytes(*px)),
                );
            };
            for (k, tex) in maps.into_iter().enumerate() {
                if let Some(t) = tex {
                    rec[12 + 4 * k] = texels.len() as u32;
                    rec[13 + 4 * k] = t.width;
                    rec[14 + 4 * k] = t.height;
                    pack(&mut texels, &t.rgba8);
                    if let Some(chain) = chains.and_then(|c| c.maps[k].as_ref()) {
                        rec[15 + 4 * k] = chain.levels.len() as u32;
                        for level in &chain.levels {
                            pack(&mut texels, &level.rgba8);
                        }
                    }
                }
            }
        }
        if texels.is_empty() {
            texels.push(0);
        }
        if mesh_words.is_empty() {
            mesh_words.push(0);
        }
        if texels.len() * 4 > MAX_BINDING_BYTES {
            return Err(LabError::BadValue(
                "material maps do not fit one GPU storage binding",
            ));
        }
        Ok(Self {
            params: words(&p),
            mats: words(&mats),
            texels: words(&texels),
            srgb: srgb_table().iter().flat_map(|v| v.to_le_bytes()).collect(),
            meshes: words(&mesh_words),
            width: w,
            height: h,
            grid: (sheet.columns, sheet.rows),
            labels: crate::lab_label::label_lines(sheet, materials),
        })
    }

    /// The six program buffers: params, materials, texels, sRGB table, output, meshes.
    pub fn buffers(&self) -> [ProgramBuffer<'_>; 6] {
        [
            ProgramBuffer::Input(&self.params),
            ProgramBuffer::Input(&self.mats),
            ProgramBuffer::Input(&self.texels),
            ProgramBuffer::Input(&self.srgb),
            ProgramBuffer::Output(u64::from(self.width) * u64::from(self.height) * 4),
            ProgramBuffer::Input(&self.meshes),
        ]
    }

    /// The single pass, one 8x8 workgroup per tile of the image.
    pub fn passes(&self) -> Vec<ProgramPass> {
        vec![ProgramPass {
            program: &LAB_PROGRAM,
            buffers: vec![0, 1, 2, 3, 4, 5],
            groups: [self.width.div_ceil(8), self.height.div_ceil(8), 1],
        }]
    }

    /// Run the pass with `run` (for example `|b, p, r| backend.run_program(b, p, r)`) and decode
    /// the image.
    ///
    /// # Errors
    /// Whatever `run` reports, or a short readback.
    pub fn run_blocking(
        &self,
        run: impl FnOnce(
            &[ProgramBuffer<'_>],
            &[ProgramPass],
            &[usize],
        ) -> Result<ProgramRun, RenderError>,
    ) -> Result<(RenderedImage, ProgramRun), LabError> {
        let r =
            run(&self.buffers(), &self.passes(), &[4]).map_err(|e| LabError::Gpu(e.to_string()))?;
        let bytes = r
            .read
            .first()
            .ok_or_else(|| LabError::Gpu("the pass returned no data".into()))?;
        let n = self.width as usize * self.height as usize;
        if bytes.len() != n * 4 {
            return Err(LabError::Gpu("the pass returned a short image".into()));
        }
        let mut rgb = Vec::with_capacity(n * 3);
        for px in bytes.as_chunks::<4>().0 {
            rgb.extend_from_slice(&px[..3]);
        }
        let mut img = RenderedImage {
            width: self.width,
            height: self.height,
            rgb,
        };
        crate::lab_label::draw_labels(&mut img, self.grid.0, self.grid.1, &self.labels);
        Ok((img, r))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lab::{
        BUMP_REF_WIDTH, DEEP_MIN_VZ, DEEP_REFINE, DEEP_STEPS, DISPLACE_REFINE, DISPLACE_STEPS,
        PARALLAX_MIN_VZ, PARALLAX_STEPS, SHADOW_GAIN, SHADOW_MIN_LZ, SHADOW_STEPS,
    };

    /// The WGSL constants are copies of the CPU ones; a drift would only show as a parity failure
    /// on parallax or bump materials, so pin them here.
    #[test]
    fn wgsl_constants_match_the_cpu_twin() {
        let src = LAB_PROGRAM.wgsl;
        for (name, value) in [
            ("PARALLAX_STEPS: u32", format!("{PARALLAX_STEPS}u")),
            ("PARALLAX_MIN_VZ: f32", format!("{PARALLAX_MIN_VZ:?}")),
            ("BUMP_REF_WIDTH: f32", format!("{BUMP_REF_WIDTH:?}")),
            ("DEEP_STEPS: u32", format!("{DEEP_STEPS}u")),
            ("DEEP_REFINE: u32", format!("{DEEP_REFINE}u")),
            ("DEEP_MIN_VZ: f32", format!("{DEEP_MIN_VZ:?}")),
            ("DISPLACE_STEPS: u32", format!("{DISPLACE_STEPS}u")),
            ("DISPLACE_REFINE: u32", format!("{DISPLACE_REFINE}u")),
            ("SHADOW_STEPS: u32", format!("{SHADOW_STEPS}u")),
            ("SHADOW_GAIN: f32", format!("{SHADOW_GAIN:?}")),
            ("SHADOW_MIN_LZ: f32", format!("{SHADOW_MIN_LZ:?}")),
        ] {
            let want = format!("const {name} = {value};");
            assert!(src.contains(&want), "missing `{want}`");
        }
    }

    #[test]
    fn packing_checks_counts_and_sizes() {
        let sheet = Sheet::single("x", 32);
        assert!(GpuSheet::new(&sheet, &[]).is_err());
    }
}
