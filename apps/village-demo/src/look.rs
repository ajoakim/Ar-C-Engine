//! What the village is made of: material packs and procedural maps turned into PBR materials, in
//! the state the weather and the fire have left them in (ADR-0106).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use conventional_3d::kit::Surface;
use conventional_3d::material_pbr::pack_maps;
use conventional_3d::procedural::{noise_texture, straw_textures};
use conventional_3d::{ImportedTexture, load_material_named};
use engine_sdk::{Material, MaterialId, PbrMap, PbrMaterialDesc, Resources, SceneState, SdkError};
use physics_materials::{SurfaceLibrary, SurfaceState};

/// The weather the village is shown in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weather {
    /// Dry dusk.
    Dry,
    /// After rain: darker, glossier surfaces (the wetness state of every surface).
    Wet,
    /// Snow on the roofs and the ground.
    Snow,
}

impl Weather {
    /// Parse a flag value.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "dry" => Some(Self::Dry),
            "wet" => Some(Self::Wet),
            "snow" => Some(Self::Snow),
            _ => None,
        }
    }

    /// The flag value.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Dry => "dry",
            Self::Wet => "wet",
            Self::Snow => "snow",
        }
    }
}

/// The starter library of the physics materials plus the village's surfaces.
///
/// # Panics
/// Never for the bundled files (a test loads them).
#[must_use]
pub fn village_library() -> SurfaceLibrary {
    let mut lib = SurfaceLibrary::starter();
    let extra = SurfaceLibrary::from_ron(include_str!("../assets/village_surfaces.ron"))
        .expect("the bundled village surfaces are valid");
    lib.surfaces.extend(extra.surfaces);
    lib
}

/// How one kit surface is drawn.
struct Def {
    /// Library surface that gives the weather states.
    surface: &'static str,
    /// Material pack in `extensions/conventional-3d/assets/materials`.
    pack: Option<&'static str>,
    /// Colour factor over the pack's albedo (or the flat colour without a pack).
    tint: [f32; 3],
    rough: f32,
    metal: f32,
    emissive: [f32; 3],
}

fn def(s: Surface) -> Def {
    let d = |surface, pack, tint, rough, metal, emissive| Def {
        surface,
        pack,
        tint,
        rough,
        metal,
        emissive,
    };
    match s {
        Surface::Plaster => d(
            "plaster",
            Some("plaster003"),
            [0.95, 0.86, 0.72],
            1.0,
            0.0,
            [0.0; 3],
        ),
        Surface::Timber => d(
            "wood",
            Some("wood066"),
            [0.55, 0.42, 0.32],
            1.0,
            0.0,
            [0.0; 3],
        ),
        Surface::Plank => d(
            "wood",
            Some("wood066"),
            [0.9, 0.72, 0.52],
            1.0,
            0.0,
            [0.0; 3],
        ),
        Surface::Thatch => d("thatch", None, [1.0, 0.95, 0.8], 1.0, 0.0, [0.0; 3]),
        Surface::Tile => d(
            "tile",
            Some("clay002"),
            [1.0, 0.62, 0.5],
            1.0,
            0.0,
            [0.0; 3],
        ),
        Surface::Stone => d(
            "stone",
            Some("rock030"),
            [0.9, 0.88, 0.85],
            1.0,
            0.0,
            [0.0; 3],
        ),
        Surface::Paving => d(
            "cobble",
            Some("pavingstones070"),
            [0.85, 0.82, 0.78],
            1.0,
            0.0,
            [0.0; 3],
        ),
        Surface::Iron => d("steel", None, [0.07, 0.07, 0.075], 0.55, 1.0, [0.0; 3]),
        Surface::Window => d(
            "glass",
            None,
            [0.05, 0.04, 0.03],
            0.3,
            0.0,
            [3.2, 1.9, 0.75],
        ),
        Surface::Cloth => d("cloth", None, [0.5, 0.1, 0.08], 0.95, 0.0, [0.0; 3]),
        Surface::Snow => d("plaster", None, [0.9, 0.93, 1.0], 0.9, 0.0, [0.0; 3]),
        Surface::Fire => d("wood", None, [0.2, 0.05, 0.0], 1.0, 0.0, [9.0, 3.0, 0.5]),
        Surface::Ceramic => d("ceramic", None, [0.55, 0.62, 0.7], 0.25, 0.0, [0.0; 3]),
    }
}

/// Where the packs are: the extension's assets next to the sources, or `ARC_ASSETS` if set.
#[must_use]
pub fn materials_dir() -> PathBuf {
    std::env::var_os("ARC_ASSETS").map_or_else(
        || {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../extensions/conventional-3d/assets/materials")
        },
        PathBuf::from,
    )
}

/// The materials of one village, by kit surface, plus the ground and a charred set.
pub struct Looks {
    /// Normal (weather) variant per kit surface.
    pub surface: BTreeMap<Surface, MaterialId>,
    /// The same with `burnt = 1` (the barn).
    pub burnt: BTreeMap<Surface, MaterialId>,
    /// The terrain.
    pub ground: MaterialId,
    /// Trodden earth and road edges.
    pub mud: MaterialId,
}

fn map(t: &ImportedTexture) -> PbrMap<'_> {
    PbrMap {
        width: t.width,
        height: t.height,
        rgba8: &t.rgba8,
    }
}

/// Maps of a pack, loaded once.
struct Maps {
    base: ImportedTexture,
    normal: Option<ImportedTexture>,
    orm: Option<ImportedTexture>,
}

fn load_maps(dir: &Path, pack: &str, tile_normal: bool) -> Result<Maps, SdkError> {
    let m = load_material_named(dir, pack).map_err(|e| SdkError::App(format!("{pack}: {e}")))?;
    let p = pack_maps(&m).ok_or_else(|| SdkError::App(format!("{pack}: no albedo map")))?;
    let _ = tile_normal;
    Ok(Maps {
        base: p.base,
        normal: p.normal,
        orm: p.orm,
    })
}

/// Colour factor and roughness factor of `surface` in `state` relative to dry and clean.
fn state_factors(lib: &SurfaceLibrary, surface: &str, state: &SurfaceState) -> ([f32; 3], f32) {
    let Some(i) = lib.index(surface) else {
        return ([1.0; 3], 1.0);
    };
    let s = &lib.surfaces[i];
    let (dry, now) = (s.look(&SurfaceState::default()), s.look(state));
    let k = |c: usize| {
        if dry.albedo[c] > 1e-6 {
            now.albedo[c] / dry.albedo[c]
        } else {
            1.0
        }
    };
    (
        [k(0), k(1), k(2)],
        if dry.roughness > 1e-6 {
            now.roughness / dry.roughness
        } else {
            1.0
        },
    )
}

/// Build the materials. `weather` sets the wetness of every surface and the colour of the ground.
///
/// # Errors
/// A pack that does not load, or an upload the backend refuses.
pub fn build(
    res: &mut Resources<'_>,
    scene: &mut SceneState,
    dir: &Path,
    weather: Weather,
) -> Result<Looks, SdkError> {
    let lib = village_library();
    let wet = SurfaceState {
        wetness: if weather == Weather::Wet { 1.0 } else { 0.0 },
        ..SurfaceState::default()
    };
    let burnt = SurfaceState {
        burnt: 1.0,
        wetness: wet.wetness,
        ..SurfaceState::default()
    };
    let mut packs: BTreeMap<&str, Maps> = BTreeMap::new();
    let (straw_base, straw_normal) = straw_textures(128, [200, 165, 95]);
    let mut surface = BTreeMap::new();
    let mut burnt_map = BTreeMap::new();
    let all = [
        Surface::Plaster,
        Surface::Timber,
        Surface::Plank,
        Surface::Thatch,
        Surface::Tile,
        Surface::Stone,
        Surface::Paving,
        Surface::Iron,
        Surface::Window,
        Surface::Cloth,
        Surface::Snow,
        Surface::Fire,
        Surface::Ceramic,
    ];
    let white = [255u8; 4];
    let flat_base = ImportedTexture {
        width: 1,
        height: 1,
        rgba8: white.to_vec(),
    };
    for s in all {
        let d = def(s);
        if let Some(p) = d.pack
            && !packs.contains_key(p)
        {
            packs.insert(p, load_maps(dir, p, true)?);
        }
        for (state, out) in [(&wet, &mut surface), (&burnt, &mut burnt_map)] {
            if std::ptr::eq(state, &burnt)
                && !matches!(
                    s,
                    Surface::Plaster
                        | Surface::Timber
                        | Surface::Plank
                        | Surface::Thatch
                        | Surface::Tile
                        | Surface::Stone
                )
            {
                continue;
            }
            let (mut tint, mut rough_k) = state_factors(&lib, d.surface, state);
            if std::ptr::eq(state, &burnt) {
                // Soot over the char.
                tint = tint.map(|t| t * 0.6);
            }
            if weather == Weather::Snow && s == Surface::Paving {
                // A dusting of snow on the cobbles: lighter, matt.
                tint = [2.4, 2.5, 2.8];
                rough_k = 1.0;
            }
            let pack = d.pack.map(|p| &packs[p]);
            let (base, normal, orm) = match (pack, s) {
                (Some(m), _) => (&m.base, m.normal.as_ref(), m.orm.as_ref()),
                (None, Surface::Thatch) => (&straw_base, Some(&straw_normal), None),
                _ => (&flat_base, None, None),
            };
            let id = res.create_pbr_material(&PbrMaterialDesc {
                label: "village",
                base: map(base),
                normal: normal.map(map),
                orm: orm.map(map),
                roughness: (d.rough * rough_k).clamp(0.02, 1.0),
                metallic: d.metal,
                clearcoat: 0.0,
                clearcoat_roughness: 0.1,
                reflectance: 0.5,
                normal_strength: if s == Surface::Thatch { 1.4 } else { 1.0 },
                occlusion_strength: 1.0,
                emissive: d.emissive,
            })?;
            let m = scene.add_material(Material {
                base_color: [
                    d.tint[0] * tint[0],
                    d.tint[1] * tint[1],
                    d.tint[2] * tint[2],
                    1.0,
                ],
                base_color_texture: Some(id),
                roughness: d.rough,
                metallic: d.metal,
                emissive: d.emissive,
                ..Material::default()
            })?;
            out.insert(s, m);
        }
    }
    // The ground: mossy earth, white under snow, darker when wet.
    let g = load_maps(dir, "ground037", true)?;
    let (gt, gr) = state_factors(&lib, "ground", &wet);
    let snow = weather == Weather::Snow;
    let ground_tint = if snow {
        [2.6, 2.7, 3.0]
    } else {
        [0.8 * gt[0], 0.78 * gt[1], 0.7 * gt[2]]
    };
    let gid = res.create_pbr_material(&PbrMaterialDesc {
        label: "ground",
        base: map(&g.base),
        normal: g.normal.as_ref().map(map),
        orm: g.orm.as_ref().map(map),
        roughness: if snow { 0.85 } else { gr },
        metallic: 0.0,
        clearcoat: 0.0,
        clearcoat_roughness: 0.1,
        reflectance: 0.5,
        normal_strength: 1.0,
        occlusion_strength: 1.0,
        emissive: [0.0; 3],
    })?;
    let ground = scene.add_material(Material {
        base_color: [
            ground_tint[0].min(1.0),
            ground_tint[1].min(1.0),
            ground_tint[2].min(1.0),
            1.0,
        ],
        base_color_texture: Some(gid),
        ..Material::default()
    })?;
    let mud_tex = noise_texture(64, [70, 52, 36], 20);
    let mid = res.create_pbr_material(&PbrMaterialDesc {
        label: "mud",
        base: map(&mud_tex),
        normal: None,
        orm: None,
        roughness: 0.9 * gr,
        metallic: 0.0,
        clearcoat: 0.0,
        clearcoat_roughness: 0.1,
        reflectance: 0.5,
        normal_strength: 1.0,
        occlusion_strength: 1.0,
        emissive: [0.0; 3],
    })?;
    let mud = scene.add_material(Material {
        base_color: if snow {
            [0.8, 0.82, 0.88, 1.0]
        } else {
            [gt[0], gt[1], gt[2], 1.0]
        },
        base_color_texture: Some(mid),
        ..Material::default()
    })?;
    Ok(Looks {
        surface,
        burnt: burnt_map,
        ground,
        mud,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_library_has_every_surface_the_look_needs() {
        let lib = village_library();
        for s in [
            Surface::Plaster,
            Surface::Timber,
            Surface::Plank,
            Surface::Thatch,
            Surface::Tile,
            Surface::Stone,
            Surface::Paving,
            Surface::Iron,
            Surface::Window,
            Surface::Cloth,
            Surface::Snow,
            Surface::Fire,
            Surface::Ceramic,
        ] {
            assert!(lib.index(def(s).surface).is_some(), "{s:?}");
        }
        assert!(lib.index("ground").is_some());
    }

    #[test]
    fn wet_darkens_and_glosses_and_burnt_darkens_more() {
        let lib = village_library();
        let wet = SurfaceState {
            wetness: 1.0,
            ..SurfaceState::default()
        };
        let char = SurfaceState {
            burnt: 1.0,
            ..SurfaceState::default()
        };
        let (t, r) = state_factors(&lib, "plaster", &wet);
        assert!(t[0] < 0.7 && r < 0.6, "{t:?} {r}");
        let (tc, _) = state_factors(&lib, "thatch", &char);
        assert!(tc[0] < 0.15, "{tc:?}");
        assert_eq!(
            state_factors(&lib, "plaster", &SurfaceState::default()).0,
            [1.0; 3]
        );
    }

    #[test]
    fn weather_names_round_trip() {
        for w in [Weather::Dry, Weather::Wet, Weather::Snow] {
            assert_eq!(Weather::parse(w.name()), Some(w));
        }
        assert_eq!(Weather::parse("fog"), None);
    }
}
