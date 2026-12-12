//! Versioned scene file: entities, names, transforms, parent links, plain
//! properties and asset references (ADR-0058). The format is unstable.

use std::collections::{BTreeMap, HashMap};

use engine_math::{DVec3, FrameRegistry};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use slotmap::SecondaryMap;
use uuid::Uuid;

use crate::{EntityId, Transform, World, WorldError};

/// Current scene format version.
pub const SCENE_VERSION: u32 = 1;
/// Largest scene text accepted or produced.
pub const MAX_SCENE_BYTES: usize = 16 * 1024 * 1024;

/// A plain property value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Prop {
    /// Boolean.
    Bool(bool),
    /// Signed integer.
    Int(i64),
    /// Finite float.
    Float(f64),
    /// Text.
    Str(String),
}

/// Per-entity data kept next to the [`World`] (which stores only hierarchy and transforms).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct EntityMeta {
    /// Display name.
    pub name: Option<String>,
    /// Plain properties, ordered by key.
    pub props: BTreeMap<String, Prop>,
    /// Referenced assets (`AssetId::as_uuid()`); engine-world sits in the same tier as engine-assets.
    pub assets: Vec<Uuid>,
}

/// Errors from [`save_scene`] and [`load_scene`].
#[derive(Debug, thiserror::Error)]
pub enum SceneError {
    /// Text larger than [`MAX_SCENE_BYTES`].
    #[error("scene is {len} bytes, limit {max}")]
    TooLarge {
        /// Size seen.
        len: usize,
        /// Limit.
        max: usize,
    },
    /// Syntax error or unknown/missing field.
    #[error("scene parse error: {0}")]
    Parse(#[from] ron::error::SpannedError),
    /// Serialisation failed.
    #[error("scene write error: {0}")]
    Write(#[from] ron::Error),
    /// File version is not [`SCENE_VERSION`].
    #[error("unsupported scene version {found} (supported {SCENE_VERSION})")]
    UnknownVersion {
        /// Version in the file.
        found: u32,
    },
    /// Two entities share an id.
    #[error("duplicate entity id {0}")]
    DuplicateId(u32),
    /// Parent is not defined earlier in the file.
    #[error("entity {id} has parent {parent} that is not defined before it")]
    DanglingParent {
        /// Child id.
        id: u32,
        /// Missing parent id.
        parent: u32,
    },
    /// A root names a frame the registry does not have.
    #[error("entity {id} uses unknown frame {frame}")]
    UnknownFrame {
        /// Entity id.
        id: u32,
        /// Frame index.
        frame: u32,
    },
    /// A root has no frame, or a child has one.
    #[error("entity {0}: roots need a frame, children must not have one")]
    BadFrame(u32),
    /// A float property is NaN or infinite.
    #[error("entity {0}: non-finite float property")]
    NonFiniteProp(u32),
    /// Referenced assets the resolver does not know (all of them, sorted, deduplicated).
    #[error("scene references {} unknown asset(s): {}", .0.len(), join_ids(.0))]
    MissingAssets(Vec<Uuid>),
    /// A transform is invalid.
    #[error("entity {id}: {source}")]
    World {
        /// Entity id.
        id: u32,
        /// Cause.
        source: WorldError,
    },
}

fn join_ids(ids: &[Uuid]) -> String {
    ids.iter()
        .map(Uuid::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

#[derive(Serialize, Deserialize)]
struct Header {
    version: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SceneFile {
    version: u32,
    entities: Vec<SceneEntity>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SceneEntity {
    id: u32,
    parent: Option<u32>,
    /// Frame registration index; roots only.
    frame: Option<u32>,
    translation: [f64; 3],
    rotation: [f32; 4],
    scale: [f32; 3],
    #[serde(default)]
    meta: EntityMeta,
}

fn check_props(id: u32, m: &EntityMeta) -> Result<(), SceneError> {
    let bad = m
        .props
        .values()
        .any(|p| matches!(p, Prop::Float(f) if !f.is_finite()));
    if bad {
        Err(SceneError::NonFiniteProp(id))
    } else {
        Ok(())
    }
}

/// Write `world` (parents before children, in hierarchy order) with `meta` as RON text.
///
/// # Errors
/// `TooLarge`, `NonFiniteProp` or `Write`.
pub fn save_scene(
    world: &World,
    meta: &SecondaryMap<EntityId, EntityMeta>,
) -> Result<String, SceneError> {
    let mut entities = Vec::with_capacity(world.len());
    let mut ids: HashMap<EntityId, u32> = HashMap::new();
    for root in world.roots() {
        let mut stack = vec![root];
        while let Some(e) = stack.pop() {
            let id = u32::try_from(entities.len()).map_err(|_| SceneError::TooLarge {
                len: entities.len(),
                max: MAX_SCENE_BYTES,
            })?;
            ids.insert(e, id);
            let t = world.local(e).unwrap_or_default();
            let m = meta.get(e).cloned().unwrap_or_default();
            check_props(id, &m)?;
            entities.push(SceneEntity {
                id,
                parent: world.parent(e).and_then(|p| ids.get(&p).copied()),
                frame: if world.parent(e).is_none() {
                    world.root_frame(e).map(engine_math::FrameId::index)
                } else {
                    None
                },
                translation: t.translation.to_array(),
                rotation: t.rotation.to_array(),
                scale: t.scale.to_array(),
                meta: m,
            });
            // Reverse so children pop in insertion order.
            stack.extend(world.children(e).unwrap_or(&[]).iter().rev());
        }
    }
    let text = ron::ser::to_string_pretty(
        &SceneFile {
            version: SCENE_VERSION,
            entities,
        },
        ron::ser::PrettyConfig::default(),
    )?;
    if text.len() > MAX_SCENE_BYTES {
        return Err(SceneError::TooLarge {
            len: text.len(),
            max: MAX_SCENE_BYTES,
        });
    }
    Ok(text)
}

/// Build a new world (and its metadata) from scene text. Entity ids are fresh;
/// hierarchy order, transforms and metadata match what was saved.
///
/// # Errors
/// See [`SceneError`]; nothing is returned on error.
pub fn load_scene(
    text: &str,
    frames: &FrameRegistry,
) -> Result<(World, SecondaryMap<EntityId, EntityMeta>), SceneError> {
    if text.len() > MAX_SCENE_BYTES {
        return Err(SceneError::TooLarge {
            len: text.len(),
            max: MAX_SCENE_BYTES,
        });
    }
    // Header first so a newer file reports its version, not an unknown field.
    let header: Header = ron::from_str(text)?;
    if header.version != SCENE_VERSION {
        return Err(SceneError::UnknownVersion {
            found: header.version,
        });
    }
    let file: SceneFile = ron::from_str(text)?;
    let mut world = World::new();
    let mut meta = SecondaryMap::new();
    let mut ids: HashMap<u32, EntityId> = HashMap::new();
    for e in file.entities {
        if ids.contains_key(&e.id) {
            return Err(SceneError::DuplicateId(e.id));
        }
        check_props(e.id, &e.meta)?;
        let t = Transform::new(
            DVec3::from_array(e.translation),
            Quat::from_array(e.rotation),
            Vec3::from_array(e.scale),
        );
        let werr = |source| SceneError::World { id: e.id, source };
        let ent = match (e.parent, e.frame) {
            (None, Some(f)) => {
                let frame = frames
                    .frame_at(f)
                    .ok_or(SceneError::UnknownFrame { id: e.id, frame: f })?;
                world.spawn(frame, t).map_err(werr)?
            }
            (Some(p), None) => {
                let parent = *ids.get(&p).ok_or(SceneError::DanglingParent {
                    id: e.id,
                    parent: p,
                })?;
                world.spawn_child(parent, t).map_err(werr)?
            }
            _ => return Err(SceneError::BadFrame(e.id)),
        };
        ids.insert(e.id, ent);
        meta.insert(ent, e.meta);
    }
    Ok((world, meta))
}

/// [`load_scene`], then checks every asset reference with `exists` (ADR-0058
/// amendment, ADR-0064). Nothing is returned when any is unknown.
///
/// # Errors
/// Everything [`load_scene`] reports, plus [`SceneError::MissingAssets`].
pub fn load_scene_checked(
    text: &str,
    frames: &FrameRegistry,
    exists: impl Fn(Uuid) -> bool,
) -> Result<(World, SecondaryMap<EntityId, EntityMeta>), SceneError> {
    let (world, meta) = load_scene(text, frames)?;
    let mut missing: Vec<Uuid> = meta
        .values()
        .flat_map(|m| m.assets.iter().copied())
        .filter(|u| !exists(*u))
        .collect();
    missing.sort_unstable();
    missing.dedup();
    if missing.is_empty() {
        Ok((world, meta))
    } else {
        Err(SceneError::MissingAssets(missing))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> (World, SecondaryMap<EntityId, EntityMeta>, FrameRegistry) {
        let mut frames = FrameRegistry::new();
        let f1 = frames
            .add_frame("local", frames.root(), engine_math::DAffine3::IDENTITY)
            .unwrap();
        let mut w = World::new();
        let mut m = SecondaryMap::new();
        let a = w
            .spawn(
                f1,
                Transform::new(
                    DVec3::new(1.0e12 + 0.1, -2.5, 3.0),
                    Quat::from_rotation_y(0.7),
                    Vec3::new(1.0, 2.0, 0.5),
                ),
            )
            .unwrap();
        let b = w
            .spawn_child(a, Transform::from_translation(DVec3::X))
            .unwrap();
        let c = w.spawn_child(a, Transform::IDENTITY).unwrap();
        let d = w.spawn_child(b, Transform::IDENTITY).unwrap();
        let r2 = w.spawn(frames.root(), Transform::IDENTITY).unwrap();
        let mut props = BTreeMap::new();
        props.insert("hp".to_owned(), Prop::Int(7));
        props.insert("mass".to_owned(), Prop::Float(0.1));
        props.insert("tag".to_owned(), Prop::Str("x\"y".to_owned()));
        m.insert(
            d,
            EntityMeta {
                name: Some("leaf".to_owned()),
                props,
                assets: vec![Uuid::from_u128(42)],
            },
        );
        let _ = (c, r2);
        (w, m, frames)
    }

    /// (depth, local, frame, meta) in hierarchy order.
    type Flat = Vec<(usize, Transform, Option<u32>, EntityMeta)>;

    fn flatten(w: &World, m: &SecondaryMap<EntityId, EntityMeta>) -> Flat {
        let mut out = Vec::new();
        for r in w.roots() {
            let mut st = vec![(r, 0)];
            while let Some((e, d)) = st.pop() {
                out.push((
                    d,
                    w.local(e).unwrap(),
                    w.root_frame(e).map(engine_math::FrameId::index),
                    m.get(e).cloned().unwrap_or_default(),
                ));
                st.extend(w.children(e).unwrap().iter().rev().map(|c| (*c, d + 1)));
            }
        }
        out
    }

    #[test]
    fn round_trip_is_exact_and_stable() {
        let (w, m, frames) = sample();
        let text = save_scene(&w, &m).unwrap();
        let (w2, m2) = load_scene(&text, &frames).unwrap();
        assert_eq!(w2.len(), w.len());
        let (f1, f2) = (flatten(&w, &m), flatten(&w2, &m2));
        // Frame index of children is inherited, so compare it too.
        assert_eq!(f1, f2);
        assert_eq!(save_scene(&w2, &m2).unwrap(), text);
    }

    fn bad(text: &str) -> SceneError {
        load_scene(text, &FrameRegistry::new()).err().unwrap()
    }

    const ROOT: &str = "(id:0,parent:None,frame:Some(0),translation:(0.0,0.0,0.0),rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0))";

    #[test]
    fn zero_rotation_is_a_typed_error_not_a_nan_transform() {
        let e = bad(&format!(
            "(version:1,entities:[{}])",
            ROOT.replace("rotation:(0.0,0.0,0.0,1.0)", "rotation:(0.0,0.0,0.0,0.0)")
        ));
        assert!(matches!(
            e,
            SceneError::World {
                id: 0,
                source: WorldError::DegenerateRotation
            }
        ));
    }

    #[test]
    fn typed_errors() {
        assert!(matches!(
            bad("(version:2,entities:[])"),
            SceneError::UnknownVersion { found: 2 }
        ));
        // A future file with extra fields still reports its version.
        assert!(matches!(
            bad("(version:9,entities:[],extra:1)"),
            SceneError::UnknownVersion { found: 9 }
        ));
        assert!(matches!(
            bad("(version:1,entities:[],extra:1)"),
            SceneError::Parse(_)
        ));
        assert!(matches!(bad("(version:1"), SceneError::Parse(_)));
        let child = |id: u32, parent: u32| {
            ROOT.replace("id:0", &format!("id:{id}")).replace(
                "parent:None,frame:Some(0)",
                &format!("parent:Some({parent}),frame:None"),
            )
        };
        assert!(matches!(
            bad(&format!("(version:1,entities:[{ROOT},{ROOT}])")),
            SceneError::DuplicateId(0)
        ));
        assert!(matches!(
            bad(&format!("(version:1,entities:[{ROOT},{}])", child(1, 5))),
            SceneError::DanglingParent { id: 1, parent: 5 }
        ));
        assert!(matches!(
            bad(&format!(
                "(version:1,entities:[{}])",
                ROOT.replace("Some(0)", "Some(9)")
            )),
            SceneError::UnknownFrame { id: 0, frame: 9 }
        ));
        assert!(matches!(
            bad(&format!(
                "(version:1,entities:[{}])",
                ROOT.replace("Some(0)", "None")
            )),
            SceneError::BadFrame(0)
        ));
        assert!(matches!(
            bad(&format!(
                "(version:1,entities:[{}])",
                ROOT.replace("(0.0,0.0,0.0),rot", "(1e999,0.0,0.0),rot")
            )),
            SceneError::World {
                id: 0,
                source: WorldError::NonFinite
            }
        ));
    }

    #[test]
    fn checked_load_reports_every_missing_asset_once() {
        let (w, mut m, frames) = sample();
        let extra = w.roots()[0];
        m.insert(
            extra,
            EntityMeta {
                assets: vec![Uuid::from_u128(7), Uuid::from_u128(42), Uuid::from_u128(7)],
                ..EntityMeta::default()
            },
        );
        let text = save_scene(&w, &m).unwrap();
        let known = |u: Uuid| u == Uuid::from_u128(42);
        match load_scene_checked(&text, &frames, known) {
            Err(SceneError::MissingAssets(v)) => assert_eq!(v, vec![Uuid::from_u128(7)]),
            other => panic!("{:?}", other.err()),
        }
        assert!(load_scene_checked(&text, &frames, |_| true).is_ok());
        assert!(matches!(
            load_scene_checked(&text, &frames, |_| false),
            Err(SceneError::MissingAssets(v)) if v.len() == 2
        ));
    }

    #[test]
    fn size_cap_and_non_finite_prop() {
        let big = " ".repeat(MAX_SCENE_BYTES + 1);
        assert!(matches!(bad(&big), SceneError::TooLarge { .. }));
        let (mut w, mut m) = (World::new(), SecondaryMap::new());
        let e = w
            .spawn(FrameRegistry::new().root(), Transform::IDENTITY)
            .unwrap();
        m.insert(
            e,
            EntityMeta {
                props: BTreeMap::from([("x".to_owned(), Prop::Float(f64::NAN))]),
                ..EntityMeta::default()
            },
        );
        assert!(matches!(
            save_scene(&w, &m),
            Err(SceneError::NonFiniteProp(0))
        ));
    }
}
