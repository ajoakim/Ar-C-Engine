//! Shadowed local lights (Phase 26, CLUS-04, ADR-0038): which point and spot lights cast shadows
//! and the matrices of their shadow atlas tiles. Pure CPU functions, no GPU API types.
//!
//! A spot light renders one perspective tile along its axis; a point light renders six cube-face
//! tiles (+x, -x, +y, -y, +z, -z in world axes). Tiles are layers of one depth array (the atlas).
//! At most [`MAX_LOCAL_SHADOWED`] lights cast shadows, chosen by [`importance`].

use engine_math::DVec3;
use glam::{Mat4, Vec3, Vec4};

use crate::error::RenderError;
use crate::light::{ExtractedLight, LightKind};

/// Most local lights that cast shadows in one frame.
pub const MAX_LOCAL_SHADOWED: usize = 4;
/// Most atlas tiles (four point lights of six faces).
pub const MAX_LOCAL_TILES: usize = 24;
/// Near plane of every local shadow tile (metres).
pub const LOCAL_SHADOW_NEAR: f32 = 0.05;
/// Half-angle tangent of a point light's cube face (a little over 45 degrees so the filter taps
/// at a face edge stay inside the tile).
pub const CUBE_FACE_TAN: f32 = 1.0355;

/// Shadowed local lights (a generic scene setting, off by default).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalShadowSettings {
    /// Render shadows for the most important local lights.
    pub enabled: bool,
    /// Most shadowed lights, 1 to [`MAX_LOCAL_SHADOWED`].
    pub max_lights: u32,
    /// Tile resolution in texels, a power of two from 128 to 2048.
    pub resolution: u32,
    /// Depth bias in texels (scaled by the slope of the surface).
    pub depth_bias: f32,
    /// Normal-offset bias in texels.
    pub normal_bias: f32,
    /// How much of a shadowed light is removed in shadow, 0 to 1.
    pub strength: f32,
    /// Frames a tile's map is kept at most (v1.37, ADR-0150): a tile whose light has not moved is
    /// drawn again only when this many frames old (its first redraws are spread over the next
    /// frames, so the tiles do not all refresh together); casters that move show up in the
    /// shadow up to this many frames late. 0 (the default) draws every tile every frame.
    pub cache_max_age: u32,
}

impl Default for LocalShadowSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            max_lights: 4,
            resolution: 512,
            depth_bias: 2.0,
            normal_bias: 1.5,
            strength: 1.0,
            cache_max_age: 0,
        }
    }
}

impl LocalShadowSettings {
    /// Check the ranges.
    ///
    /// # Errors
    /// [`RenderError::InvalidLight`] naming the problem.
    pub fn validate(&self) -> Result<(), RenderError> {
        if self.max_lights == 0 || self.max_lights as usize > MAX_LOCAL_SHADOWED {
            return Err(RenderError::InvalidLight(
                "local shadow max_lights is 1..=4",
            ));
        }
        if !(128..=2048).contains(&self.resolution) || !self.resolution.is_power_of_two() {
            return Err(RenderError::InvalidLight(
                "local shadow resolution is a power of two from 128 to 2048",
            ));
        }
        let ok = |v: f32, lo: f32, hi: f32| v.is_finite() && (lo..=hi).contains(&v);
        if !ok(self.depth_bias, 0.0, 64.0)
            || !ok(self.normal_bias, 0.0, 64.0)
            || !ok(self.strength, 0.0, 1.0)
        {
            return Err(RenderError::InvalidLight("local shadow value out of range"));
        }
        Ok(())
    }
}

/// How much a light matters to the camera at the origin: its brightness times the solid angle it
/// covers (`range^2` over the squared distance, softened by 1).
#[must_use]
pub fn importance(l: &ExtractedLight) -> f32 {
    let lum = (l.color[0] + l.color[1] + l.color[2]) / 3.0;
    lum * l.range * l.range / (1.0 + l.position.length_squared())
}

/// Indices of the (at most `max`) point and spot lights that cast shadows, most important first
/// (ties go to the lower index).
#[must_use]
pub fn select_shadowed_lights(lights: &[ExtractedLight], max: usize) -> Vec<usize> {
    let mut ranked: Vec<(usize, f32)> = lights
        .iter()
        .enumerate()
        .filter(|(_, l)| l.kind != LightKind::Directional && l.range > 0.0)
        .map(|(i, l)| (i, importance(l)))
        .collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    ranked.truncate(max.min(MAX_LOCAL_SHADOWED));
    ranked.into_iter().map(|(i, _)| i).collect()
}

/// Cube face of the offset `d` from a point light: 0..5 for +x, -x, +y, -y, +z, -z (the axis of
/// the largest component, the first of equals in x, y, z order). The lit shader does the same.
#[must_use]
pub fn point_face(d: Vec3) -> u32 {
    let a = d.abs();
    if a.x >= a.y && a.x >= a.z {
        u32::from(d.x < 0.0)
    } else if a.y >= a.z {
        2 + u32::from(d.y < 0.0)
    } else {
        4 + u32::from(d.z < 0.0)
    }
}

const FACE_DIRS: [(Vec3, Vec3); 6] = [
    (Vec3::X, Vec3::Y),
    (Vec3::NEG_X, Vec3::Y),
    (Vec3::Y, Vec3::Z),
    (Vec3::NEG_Y, Vec3::NEG_Z),
    (Vec3::Z, Vec3::Y),
    (Vec3::NEG_Z, Vec3::Y),
];

/// Camera-relative view-projection of a tile looking along `dir` from `pos` (right-handed view,
/// standard depth 0..1, `far` at 1) with half-angle tangent `tan_half`.
#[must_use]
pub fn tile_matrix(pos: Vec3, dir: Vec3, up_hint: Vec3, tan_half: f32, far: f32) -> Mat4 {
    let d = dir.normalize();
    let hint = if d.dot(up_hint.normalize()).abs() > 0.99 {
        Vec3::X
    } else {
        up_hint
    };
    let right = d.cross(hint).normalize();
    let up = right.cross(d);
    let view = Mat4::from_cols(
        Vec4::new(right.x, up.x, -d.x, 0.0),
        Vec4::new(right.y, up.y, -d.y, 0.0),
        Vec4::new(right.z, up.z, -d.z, 0.0),
        Vec4::new(-right.dot(pos), -up.dot(pos), d.dot(pos), 1.0),
    );
    let (n, f) = (LOCAL_SHADOW_NEAR, far.max(LOCAL_SHADOW_NEAR * 2.0));
    let s = 1.0 / tan_half;
    let proj = Mat4::from_cols(
        Vec4::new(s, 0.0, 0.0, 0.0),
        Vec4::new(0.0, s, 0.0, 0.0),
        Vec4::new(0.0, 0.0, f / (n - f), -1.0),
        Vec4::new(0.0, 0.0, n * f / (n - f), 0.0),
    );
    proj * view
}

/// One shadowed light of the frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalShadowSlot {
    /// Index into the extracted lights the frame was built from.
    pub light: usize,
    /// First atlas tile of the light.
    pub first_tile: u32,
    /// Tiles of the light (1 for a spot, 6 for a point light).
    pub tiles: u32,
    /// Far plane of the tiles (the light's range).
    pub far: f32,
    /// Half-angle tangent of the tiles.
    pub tan_half: f32,
}

/// Everything the backend needs to render and sample the local shadow atlas.
#[derive(Debug, Clone, PartialEq)]
pub struct LocalShadowFrame {
    /// Settings the frame was built from.
    pub settings: LocalShadowSettings,
    /// The shadowed lights, in slot order.
    pub slots: Vec<LocalShadowSlot>,
    /// Camera-relative view-projection of every tile (`slots[i].first_tile ..`).
    pub tiles: Vec<Mat4>,
    /// Whether each tile's map must be drawn this frame (see
    /// [`LocalShadowSettings::cache_max_age`]); a tile that is not keeps its last map.
    pub redraw: Vec<bool>,
}

/// What a tile's map was drawn for: the light's world position and the tile's matrix without its
/// translation (direction, field of view, range).
#[derive(Debug, Clone, Copy, PartialEq)]
struct TileKey {
    position: DVec3,
    linear: [f32; 12],
    due: u64,
}

/// The tiles kept between frames (see [`LocalShadowSettings::cache_max_age`]). Owned by whoever
/// builds the frames.
#[derive(Debug, Clone, Default)]
pub struct LocalShadowCache {
    tiles: Vec<Option<TileKey>>,
    frame: u64,
}

/// Select the shadowed lights and build their tiles. `lights` is the camera-relative extraction.
///
/// # Errors
/// Invalid settings.
pub fn build_local_shadow_frame(
    settings: &LocalShadowSettings,
    lights: &[ExtractedLight],
) -> Result<LocalShadowFrame, RenderError> {
    build_local_shadow_frame_cached(
        &mut LocalShadowCache::default(),
        settings,
        lights,
        DVec3::ZERO,
    )
}

/// [`build_local_shadow_frame`] keeping tiles between calls in `cache` (see
/// [`LocalShadowSettings::cache_max_age`]); `camera_world` is the camera's world position, which
/// the camera-relative lights are added to to tell whether a light has moved.
///
/// # Errors
/// Invalid settings.
pub fn build_local_shadow_frame_cached(
    cache: &mut LocalShadowCache,
    settings: &LocalShadowSettings,
    lights: &[ExtractedLight],
    camera_world: DVec3,
) -> Result<LocalShadowFrame, RenderError> {
    settings.validate()?;
    let mut slots = Vec::new();
    let mut tiles = Vec::new();
    for i in select_shadowed_lights(lights, settings.max_lights as usize) {
        let l = &lights[i];
        let first_tile = tiles.len() as u32;
        let (n, tan_half) = match l.kind {
            LightKind::Point => {
                for (dir, up) in FACE_DIRS {
                    tiles.push(tile_matrix(l.position, dir, up, CUBE_FACE_TAN, l.range));
                }
                (6, CUBE_FACE_TAN)
            }
            _ => {
                // The cone plus a little margin for the filter; never a degenerate sliver.
                let half = l.cos_outer.clamp(-1.0, 1.0).acos() + 0.05;
                let tan = half.min(1.5).tan();
                tiles.push(tile_matrix(l.position, l.direction, Vec3::Y, tan, l.range));
                (1, tan)
            }
        };
        slots.push(LocalShadowSlot {
            light: i,
            first_tile,
            tiles: n,
            far: l.range,
            tan_half,
        });
    }
    let age = u64::from(settings.cache_max_age);
    cache.frame += 1;
    cache.tiles.resize(tiles.len(), None);
    let mut redraw = vec![true; tiles.len()];
    for slot in &slots {
        let position = camera_world + lights[slot.light].position.as_dvec3();
        for t in slot.first_tile as usize..(slot.first_tile + slot.tiles) as usize {
            let m = tiles[t].to_cols_array();
            let mut linear = [0.0; 12];
            linear.copy_from_slice(&m[..12]);
            // The matrices are camera-relative, so only the linear part (rotation, lens, range)
            // is the same from frame to frame; the position is compared in the world.
            let kept = cache.tiles[t].filter(|k| {
                age > 0
                    && k.linear == linear
                    && (k.position - position).length() < 1.0e-3
                    && cache.frame < k.due
            });
            if kept.is_some() {
                redraw[t] = false;
            } else {
                let due = match cache.tiles[t] {
                    Some(k) if k.linear == linear && (k.position - position).length() < 1.0e-3 => {
                        cache.frame + age
                    }
                    _ => cache.frame + 1 + t as u64 % age.max(1),
                };
                cache.tiles[t] = Some(TileKey {
                    position,
                    linear,
                    due,
                });
            }
        }
    }
    Ok(LocalShadowFrame {
        settings: *settings,
        slots,
        tiles,
        redraw,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light(kind: LightKind, pos: Vec3, color: f32, range: f32) -> ExtractedLight {
        ExtractedLight {
            kind,
            position: pos,
            direction: Vec3::NEG_Y,
            color: [color; 3],
            range,
            cos_inner: 0.95,
            cos_outer: 0.8,
        }
    }

    #[test]
    fn selection_takes_the_most_important_and_never_more_than_the_budget() {
        let mut ls = vec![light(LightKind::Directional, Vec3::ZERO, 100.0, 1.0)];
        for i in 0..50 {
            ls.push(light(
                LightKind::Point,
                Vec3::new(i as f32, 0.0, 5.0),
                1.0,
                4.0,
            ));
        }
        ls.push(light(LightKind::Point, Vec3::new(1.0, 0.0, 1.0), 5.0, 8.0));
        let pick = select_shadowed_lights(&ls, 4);
        assert_eq!(pick.len(), 4);
        assert_eq!(pick[0], 51, "bright near light first");
        assert!(!pick.contains(&0), "directional lights never cast here");
        assert_eq!(select_shadowed_lights(&ls, 9).len(), MAX_LOCAL_SHADOWED);
        assert_eq!(select_shadowed_lights(&ls, 4), pick, "deterministic");
    }

    #[test]
    fn a_point_in_each_face_projects_inside_that_tile() {
        let pos = Vec3::new(1.0, 2.0, 3.0);
        let l = light(LightKind::Point, pos, 1.0, 20.0);
        let f = build_local_shadow_frame(&LocalShadowSettings::default(), &[l]).unwrap();
        assert_eq!(f.tiles.len(), 6);
        let mut g = 1u32;
        for _ in 0..500 {
            let mut r = || {
                g = g.wrapping_mul(1664525).wrapping_add(1013904223);
                (g >> 8) as f32 / 16_777_216.0 * 2.0 - 1.0
            };
            let d = Vec3::new(r(), r(), r()) * 10.0;
            if d.length() < 0.5 {
                continue;
            }
            let face = point_face(d) as usize;
            let q = f.tiles[face] * (pos + d).extend(1.0);
            assert!(q.w > 0.0);
            let n = q.truncate() / q.w;
            assert!(
                n.x.abs() <= 1.0 && n.y.abs() <= 1.0,
                "{d:?} face {face} -> {n:?}"
            );
            assert!((0.0..=1.0).contains(&n.z), "depth {n:?}");
        }
    }

    #[test]
    fn a_spot_axis_point_lands_in_the_tile_centre_and_depth_grows_with_distance() {
        let mut l = light(LightKind::Spot, Vec3::new(0.0, 4.0, 0.0), 1.0, 12.0);
        l.direction = Vec3::new(0.3, -1.0, 0.1).normalize();
        let f = build_local_shadow_frame(&LocalShadowSettings::default(), &[l]).unwrap();
        assert_eq!(f.slots[0].tiles, 1);
        let proj = |t: f32| {
            let q = f.tiles[0] * (l.position + l.direction * t).extend(1.0);
            q.truncate() / q.w
        };
        let (a, b) = (proj(2.0), proj(8.0));
        assert!(a.x.abs() < 1e-4 && a.y.abs() < 1e-4);
        assert!(a.z < b.z && b.z < 1.0);
        assert!((proj(12.0).z - 1.0).abs() < 1e-4, "range is the far plane");
    }

    #[test]
    fn settings_validate() {
        let ok = LocalShadowSettings::default();
        assert!(ok.validate().is_ok());
        for bad in [
            LocalShadowSettings {
                max_lights: 0,
                ..ok
            },
            LocalShadowSettings {
                max_lights: 5,
                ..ok
            },
            LocalShadowSettings {
                resolution: 1000,
                ..ok
            },
            LocalShadowSettings {
                strength: 2.0,
                ..ok
            },
            LocalShadowSettings {
                depth_bias: f32::NAN,
                ..ok
            },
        ] {
            assert!(bad.validate().is_err());
        }
    }

    #[test]
    fn a_cached_tile_is_redrawn_when_its_light_moves_or_it_is_old() {
        let settings = LocalShadowSettings {
            enabled: true,
            max_lights: 1,
            cache_max_age: 4,
            ..LocalShadowSettings::default()
        };
        let at = |x: f32| vec![light(LightKind::Point, Vec3::new(x, 2.0, 1.0), 5.0, 8.0)];
        let mut cache = LocalShadowCache::default();
        let cam = DVec3::new(1000.0, 0.0, 0.0);
        // The same world light seen from a camera that moves: camera-relative positions change.
        let f0 = build_local_shadow_frame_cached(&mut cache, &settings, &at(-1000.0), cam).unwrap();
        assert!(f0.redraw.iter().all(|r| *r), "first frame draws all six");
        let mut drawn = vec![0usize; 6];
        for k in 1..=40 {
            let cam = DVec3::new(1000.0 + k as f64 * 0.1, 0.0, 0.0);
            let rel = -1000.0 - k as f32 * 0.1;
            let f = build_local_shadow_frame_cached(&mut cache, &settings, &at(rel), cam).unwrap();
            for (t, r) in f.redraw.iter().enumerate() {
                drawn[t] += usize::from(*r);
            }
        }
        // Each tile is redrawn about every fourth frame, not all in the same frame.
        assert!(drawn.iter().all(|n| (9..=11).contains(n)), "{drawn:?}");
        // A light that moves is redrawn at once.
        let f = build_local_shadow_frame_cached(&mut cache, &settings, &at(-990.0), cam).unwrap();
        assert!(f.redraw.iter().all(|r| *r));
        // Off by default: every frame draws every tile.
        let plain = LocalShadowSettings {
            cache_max_age: 0,
            ..settings
        };
        let mut c2 = LocalShadowCache::default();
        for _ in 0..3 {
            let f =
                build_local_shadow_frame_cached(&mut c2, &plain, &at(0.0), DVec3::ZERO).unwrap();
            assert!(f.redraw.iter().all(|r| *r));
        }
    }
}
