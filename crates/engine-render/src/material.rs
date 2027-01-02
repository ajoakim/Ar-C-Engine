//! Backend-agnostic material, light and texture description types (no GPU types).

use crate::error::RenderError;
use crate::handles::TextureId;

/// Maximum width or height of a sampled texture.
pub const MAX_TEXTURE_DIMENSION: u32 = 8192;
/// Maximum number of materials in a table.
pub const MAX_MATERIALS: usize = 65_536;

/// Handle to a material in a [`MaterialTable`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MaterialId(u32);

impl MaterialId {
    /// The default (white, untextured) material.
    pub const DEFAULT: MaterialId = MaterialId(0);

    /// Raw numeric value.
    pub fn raw(self) -> u32 {
        self.0
    }
}

/// A surface material (glTF base-color semantics plus metallic-roughness PBR factors, ADR-0060).
///
/// The extra fields default to a rough dielectric with no emission and no maps, so every
/// base-colour-only user (glTF import, the lit shader) keeps its look; the GPU lit path ignores them
/// until the PBR pass (v1.9 Phase 47).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Material {
    /// Linear RGBA factor.
    pub base_color: [f32; 4],
    /// Optional sampled base color texture (sRGB).
    pub base_color_texture: Option<TextureId>,
    /// Perceptual roughness in `[0, 1]` (multiplies the roughness map).
    pub roughness: f32,
    /// Metallic factor in `[0, 1]` (multiplies the metallic map).
    pub metallic: f32,
    /// Linear emissive RGB (>= 0).
    pub emissive: [f32; 3],
    /// Optional tangent-space normal map (linear, +Y up).
    pub normal_texture: Option<TextureId>,
    /// Optional roughness map (linear).
    pub roughness_texture: Option<TextureId>,
    /// Optional metallic (R) and ambient-occlusion (G) map (linear).
    pub metallic_ao_texture: Option<TextureId>,
    /// Optional height map (linear, 1 = high), used for relief.
    pub height_texture: Option<TextureId>,
    /// Draw with weighted blended transparency even when the factor alpha is 1 (glTF `BLEND`: the
    /// alpha sits in the base-colour texture). A factor alpha below 1 always blends.
    pub alpha_blend: bool,
    /// Draw both faces (glTF `doubleSided`): no back-face culling, and the normal of a back face
    /// is flipped to face the viewer.
    pub double_sided: bool,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            base_color: [1.0; 4],
            base_color_texture: None,
            roughness: 1.0,
            metallic: 0.0,
            emissive: [0.0; 3],
            normal_texture: None,
            roughness_texture: None,
            metallic_ao_texture: None,
            height_texture: None,
            alpha_blend: false,
            double_sided: false,
        }
    }
}

/// Append-only material storage; ids are never reused.
#[derive(Debug, Clone)]
pub struct MaterialTable {
    materials: Vec<Material>,
    double_sided: bool,
}

impl MaterialTable {
    /// Table containing only the default material.
    pub fn new() -> Self {
        Self {
            materials: vec![Material::default()],
            double_sided: false,
        }
    }

    /// Whether any material draws both faces (the runtime builds the cull-free pipelines only then).
    pub fn has_double_sided(&self) -> bool {
        self.double_sided
    }

    /// Add a material.
    pub fn add(&mut self, m: Material) -> Result<MaterialId, RenderError> {
        if !m.base_color.iter().all(|c| c.is_finite()) {
            return Err(RenderError::NonFiniteTransform);
        }
        let factors_ok = m.roughness.is_finite()
            && m.metallic.is_finite()
            && m.emissive.iter().all(|c| c.is_finite() && *c >= 0.0);
        if !factors_ok {
            return Err(RenderError::NonFiniteTransform);
        }
        for t in [
            m.base_color_texture,
            m.normal_texture,
            m.roughness_texture,
            m.metallic_ao_texture,
            m.height_texture,
        ]
        .into_iter()
        .flatten()
        {
            if t.raw() < TextureId::FIRST_SAMPLED_RAW {
                return Err(RenderError::InvalidHandle {
                    kind: "texture",
                    id: t.raw(),
                });
            }
        }
        if self.materials.len() >= MAX_MATERIALS {
            return Err(RenderError::HandleExhausted);
        }
        let id = MaterialId(self.materials.len() as u32);
        self.double_sided |= m.double_sided;
        self.materials.push(m);
        Ok(id)
    }

    /// Look up a material.
    pub fn get(&self, id: MaterialId) -> Result<&Material, RenderError> {
        self.materials
            .get(id.0 as usize)
            .ok_or(RenderError::InvalidHandle {
                kind: "material",
                id: id.0,
            })
    }

    /// Number of materials (including the default).
    pub fn len(&self) -> usize {
        self.materials.len()
    }

    /// Always false: the default material always exists.
    pub fn is_empty(&self) -> bool {
        false
    }
}

impl Default for MaterialTable {
    fn default() -> Self {
        Self::new()
    }
}

/// World-fixed cracked-surface detail of the lit textured (non-PBR) draws (ADR-0178): grooves with
/// raised lips at several scales, each fading out once it is under a few pixels, evaluated per
/// fragment from the world position modulo [`SurfaceCracks::PERIOD_M`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceCracks {
    /// Camera world position modulo [`SurfaceCracks::PERIOD_M`] per axis, refreshed every frame
    /// (added to the camera-relative position it gives a world-fixed coordinate).
    pub anchor: [f32; 3],
    /// Depth of the grooves and relief (`0..=1`; 0 draws nothing).
    pub strength: f32,
    /// Linear RGB factor on the albedo near the camera (all scales visible), fading with distance.
    pub tint: [f32; 3],
    /// Linear RGB factor on the albedo in the bottom of a groove.
    pub groove: [f32; 3],
    /// Albedo gain on the raised lips (0 leaves them unchanged).
    pub lip: f32,
}

impl SurfaceCracks {
    /// Repeat length of the pattern in metres.
    pub const PERIOD_M: f64 = 131_072.0;
}

/// Directional light. `direction` is the unit vector the light travels (light -> scene).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DirectionalLight {
    /// Travel direction in world axes.
    pub direction: glam::Vec3,
    /// Linear RGB color.
    pub color: [f32; 3],
    /// Intensity multiplier (>= 0).
    pub intensity: f32,
    /// Linear RGB ambient term.
    pub ambient: [f32; 3],
    /// Specular strength of lit surfaces (>= 0): a Blinn-Phong highlight of the light colour added
    /// by the lit textured shader. 0 (the default) draws none, so existing renders are unchanged.
    pub specular: f32,
}

impl Default for DirectionalLight {
    fn default() -> Self {
        Self {
            direction: glam::Vec3::new(-0.4, -1.0, -0.3).normalize(),
            color: [1.0; 3],
            intensity: 1.0,
            ambient: [0.1; 3],
            specular: 0.0,
        }
    }
}

impl DirectionalLight {
    /// Check all values are finite and in range.
    pub fn validate(&self) -> Result<(), RenderError> {
        if !self.direction.is_finite()
            || !self.color.iter().all(|c| c.is_finite())
            || !self.ambient.iter().all(|c| c.is_finite())
            || !self.intensity.is_finite()
            || !self.specular.is_finite()
            || self.specular < 0.0
        {
            return Err(RenderError::InvalidLight("non-finite light value"));
        }
        if self.direction.length() <= 1e-6 {
            return Err(RenderError::InvalidLight("zero light direction"));
        }
        if self.intensity < 0.0 {
            return Err(RenderError::InvalidLight("negative intensity"));
        }
        if self.color.iter().any(|c| *c < 0.0) || self.ambient.iter().any(|c| *c < 0.0) {
            return Err(RenderError::InvalidLight("negative color component"));
        }
        Ok(())
    }

    /// CPU reference Lambert term: `max(dot(n, -direction), 0)`.
    pub fn lambert(&self, normal: glam::Vec3) -> f32 {
        normal.normalize().dot(-self.direction.normalize()).max(0.0)
    }
}

/// Distance fog toward a colour; density 0 disables.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DistanceFog {
    /// Linear RGB fog colour.
    pub color: [f32; 3],
    /// Density (>= 0); 0 disables the fog.
    pub density: f32,
}

impl DistanceFog {
    /// Check all values are finite and the density is not negative.
    pub fn validate(&self) -> Result<(), RenderError> {
        if !self.color.iter().all(|c| c.is_finite()) || !self.density.is_finite() {
            return Err(RenderError::InvalidLight("non-finite fog value"));
        }
        if self.density < 0.0 {
            return Err(RenderError::InvalidLight("negative fog density"));
        }
        Ok(())
    }
}

/// Fog blend factor in [0, 1) for a squared distance: `d2*k / (1 + d2*k)`, `k = density^2`.
///
/// Uses only `+ - * /`, so it is exactly reproducible. 0 at distance 0 and for density 0.
pub fn fog_factor(distance2: f32, density: f32) -> f32 {
    let x = distance2 * (density * density);
    x / (1.0 + x)
}

/// Sampled texture description; data is RGBA8 sRGB, `width*height*4` bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextureDesc {
    /// Debug label.
    pub label: &'static str,
    /// Width in texels.
    pub width: u32,
    /// Height in texels.
    pub height: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fog_factor_properties() {
        for k in [0.0, 0.5, 1.0, 10.0] {
            assert_eq!(fog_factor(0.0, k), 0.0);
        }
        for d2 in [0.0, 1.0, 1e6, 1e30] {
            assert_eq!(fog_factor(d2, 0.0), 0.0);
        }
        let mut prev = 0.0;
        for i in 0..50 {
            let f = fog_factor(i as f32 * 3.0, 0.2);
            assert!((prev..=1.0).contains(&f));
            prev = f;
        }
        let mut prev = 0.0;
        for i in 0..50 {
            let f = fog_factor(7.0, i as f32 * 0.1);
            assert!((prev..=1.0).contains(&f));
            prev = f;
        }
        assert!(fog_factor(1e30, 1.0) > 0.999);
    }

    #[test]
    fn fog_validate_rejects_bad_values() {
        assert!(DistanceFog::default().validate().is_ok());
        let ok = DistanceFog {
            color: [0.5; 3],
            density: 0.1,
        };
        assert!(ok.validate().is_ok());
        for bad in [
            DistanceFog {
                density: -1.0,
                ..ok
            },
            DistanceFog {
                density: f32::NAN,
                ..ok
            },
            DistanceFog {
                density: f32::INFINITY,
                ..ok
            },
            DistanceFog {
                color: [f32::NAN, 0.0, 0.0],
                ..ok
            },
        ] {
            assert!(matches!(bad.validate(), Err(RenderError::InvalidLight(_))));
        }
    }

    #[test]
    fn material_table_default_is_white() {
        let t = MaterialTable::new();
        assert_eq!(*t.get(MaterialId::DEFAULT).unwrap(), Material::default());
        assert_eq!(Material::default().roughness, 1.0);
        assert_eq!(t.len(), 1);
    }

    #[test]
    fn material_table_ids_sequential() {
        let mut t = MaterialTable::new();
        assert_eq!(t.add(Material::default()).unwrap().raw(), 1);
        assert_eq!(t.add(Material::default()).unwrap().raw(), 2);
    }

    #[test]
    fn material_table_rejects_non_finite() {
        let mut t = MaterialTable::new();
        let m = Material {
            base_color: [f32::NAN, 1.0, 1.0, 1.0],
            base_color_texture: None,
            ..Material::default()
        };
        assert_eq!(t.add(m), Err(RenderError::NonFiniteTransform));
        let m = Material {
            emissive: [-1.0, 0.0, 0.0],
            ..Material::default()
        };
        assert_eq!(t.add(m), Err(RenderError::NonFiniteTransform));
    }

    #[test]
    fn material_table_rejects_surface_normal_texture() {
        let mut t = MaterialTable::new();
        let m = Material {
            normal_texture: Some(TextureId::BACKBUFFER),
            ..Material::default()
        };
        assert!(t.add(m).is_err());
    }

    #[test]
    fn material_table_rejects_surface_texture() {
        let mut t = MaterialTable::new();
        let m = Material {
            base_color: [1.0; 4],
            base_color_texture: Some(TextureId::BACKBUFFER),
            ..Material::default()
        };
        assert_eq!(
            t.add(m),
            Err(RenderError::InvalidHandle {
                kind: "texture",
                id: 1
            })
        );
    }

    #[test]
    fn material_table_unknown_id() {
        let mut a = MaterialTable::new();
        a.add(Material::default()).unwrap();
        let id = a.add(Material::default()).unwrap();
        assert_eq!(id.raw(), 2);
        let b = MaterialTable::new();
        assert_eq!(
            b.get(id),
            Err(RenderError::InvalidHandle {
                kind: "material",
                id: 2
            })
        );
    }

    #[test]
    fn light_default_validates_and_lambert() {
        let l = DirectionalLight::default();
        assert!(l.validate().is_ok());
        assert!((l.lambert(-l.direction) - 1.0).abs() < 1e-5);
        assert_eq!(l.lambert(l.direction), 0.0);
    }

    #[test]
    fn light_rejects_bad() {
        let l = DirectionalLight {
            direction: glam::Vec3::ZERO,
            ..DirectionalLight::default()
        };
        assert!(matches!(l.validate(), Err(RenderError::InvalidLight(_))));
        let l = DirectionalLight {
            color: [f32::NAN, 1.0, 1.0],
            ..DirectionalLight::default()
        };
        assert!(matches!(l.validate(), Err(RenderError::InvalidLight(_))));
        let l = DirectionalLight {
            intensity: -1.0,
            ..DirectionalLight::default()
        };
        assert!(matches!(l.validate(), Err(RenderError::InvalidLight(_))));
    }
}
