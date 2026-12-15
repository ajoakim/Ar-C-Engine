//! The tavern game room: a physics world driven by a Rhai script on the `scripted-demos` host
//! (ADR-0108). The script spawns a table with tankards and a skittles lane; this module runs it,
//! places its bodies in the world through the tavern's frame and draws them as lit meshes.

use std::path::{Path, PathBuf};

use conventional_3d::kit;
use engine_sdk::prelude::*;
use engine_sdk::{FrameId, MeshHandle};
use physics_core::{Shape, World, WorldConfig};
use scripted_demos::{ScriptedSim, SimHost};

use crate::build::Tavern;
use crate::look::village_library;

/// Spawn order the script promises (the header of `tavern.rhai`).
pub const TANKARDS: std::ops::Range<usize> = 2..5;
/// The nine pins.
pub const PINS: std::ops::Range<usize> = 5..14;
/// The ball.
pub const BALL: usize = 14;

/// The script that ships with the village.
#[must_use]
pub fn default_script() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/tavern.rhai")
}

/// What a body is drawn as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Floor and table: part of the building, not drawn again.
    Hidden,
    /// A tankard.
    Tankard,
    /// A pin.
    Pin,
    /// The ball.
    Ball,
    /// A fragment of something that broke.
    Shard,
}

/// What body `i` is drawn as.
#[must_use]
pub fn kind_of(i: usize) -> Kind {
    match i {
        0 | 1 => Kind::Hidden,
        _ if TANKARDS.contains(&i) => Kind::Tankard,
        _ if PINS.contains(&i) => Kind::Pin,
        BALL => Kind::Ball,
        _ => Kind::Shard,
    }
}

/// The running game room.
pub struct Game {
    sim: ScriptedSim,
}

/// A body to draw: kind, position and orientation in the tavern's frame, size.
#[derive(Debug, Clone, Copy)]
pub struct Piece {
    /// What it is.
    pub kind: Kind,
    /// Position in the tavern's frame.
    pub at: Vec3,
    /// Orientation in the tavern's frame.
    pub rot: Quat,
    /// Full extents of a shard, or the radius in `x` of the ball.
    pub size: Vec3,
}

impl Game {
    /// Load `script` into a world with the village's surfaces.
    ///
    /// # Errors
    /// The script does not load or its `on_init` fails.
    pub fn open(script: &Path) -> Result<Self, String> {
        let host = SimHost::new(World::new(WorldConfig::default()), engine_sdk::Vars::new())
            .with_surfaces(village_library())
            .map_err(|e| e.to_string())?;
        let sim = ScriptedSim::open(script, host, 30).map_err(|e| e.to_string())?;
        Ok(Self { sim })
    }

    /// Advance by `dt` seconds of scene time.
    pub fn advance(&mut self, dt: f64) {
        self.sim.frame(dt);
    }

    /// Physics steps so far.
    #[must_use]
    pub fn steps(&self) -> u64 {
        self.sim.host.borrow().world.step_count()
    }

    /// State hashes after every step.
    #[must_use]
    pub fn hashes(&self) -> Vec<u64> {
        self.sim.hashes().to_vec()
    }

    /// The last script error, if a call failed.
    #[must_use]
    pub fn error(&self) -> Option<String> {
        self.sim.last_error.as_ref().map(ToString::to_string)
    }

    /// Bodies that broke so far and the shards they made (the script's counters).
    #[must_use]
    pub fn broken(&mut self) -> (i64, i64) {
        let get = |m: &script_core::Value, k: &str| {
            if let script_core::Value::Map(v) = m {
                v.iter().find(|(n, _)| n == k).and_then(|(_, v)| v.as_i64())
            } else {
                None
            }
        };
        let s = self.sim.script_state();
        (
            get(&s, "broken").unwrap_or(0),
            get(&s, "shards").unwrap_or(0),
        )
    }

    /// Every live body to draw, in the tavern's frame.
    #[must_use]
    pub fn pieces(&self) -> Vec<Piece> {
        let h = self.sim.host.borrow();
        h.world
            .bodies()
            .iter()
            .enumerate()
            .filter(|(_, b)| !b.removed)
            .filter_map(|(i, b)| {
                let kind = kind_of(i);
                if kind == Kind::Hidden {
                    return None;
                }
                let size = match b.shape {
                    Shape::Box { half_extents } => (half_extents * 2.0).as_vec3(),
                    Shape::Sphere { radius } => Vec3::splat(radius as f32),
                    Shape::Plane => return None,
                };
                Some(Piece {
                    kind,
                    at: b.position.as_vec3(),
                    rot: b.orientation.as_quat(),
                    size,
                })
            })
            .collect()
    }
}

/// The meshes the pieces are drawn with, uploaded once.
pub struct Meshes {
    tankard: Vec<(kit::Surface, MeshHandle)>,
    pin: Vec<(kit::Surface, MeshHandle)>,
    ball: MeshHandle,
    cube: MeshHandle,
}

fn upload(
    res: &mut Resources<'_>,
    p: &kit::Parts,
) -> Result<Vec<(kit::Surface, MeshHandle)>, SdkError> {
    let mut out = Vec::new();
    for (s, m) in &p.0 {
        if !m.is_empty() {
            out.push((*s, res.create_lit_mesh("game", &m.vertices, &m.indices)?));
        }
    }
    Ok(out)
}

impl Meshes {
    /// Upload the tankard, the pin, a unit sphere and a unit cube.
    ///
    /// # Errors
    /// The backend refuses an upload.
    pub fn new(res: &mut Resources<'_>) -> Result<Self, SdkError> {
        let sphere = conventional_3d::procedural::sphere_mesh(1.0, 12, 16);
        let cube = conventional_3d::procedural::cube_mesh(1.0);
        Ok(Self {
            tankard: upload(res, &kit::tankard())?,
            pin: upload(res, &kit::skittle())?,
            ball: res.create_lit_mesh("ball", &sphere.vertices, &sphere.indices)?,
            cube: res.create_lit_mesh("shard", &cube.vertices, &cube.indices)?,
        })
    }
}

impl Tavern {
    /// A position and rotation of the tavern's frame in the world.
    #[must_use]
    pub fn place(&self, at: Vec3, rot: Quat) -> (Vec3, Quat) {
        (self.to_world(at), Quat::from_rotation_y(self.yaw) * rot)
    }
}

impl Game {
    /// The render items for the pieces now: tankards and pins as lathe meshes standing on their
    /// bodies' bases, the ball, and shards as scaled cubes. `ceramic`, `wood` and `ball` are the
    /// materials.
    ///
    /// # Errors
    /// A position that does not fit the frame.
    pub fn items(
        &self,
        tavern: &Tavern,
        meshes: &Meshes,
        mat: &impl Fn(kit::Surface) -> MaterialId,
        root: FrameId,
    ) -> Result<Vec<RenderItem>, SdkError> {
        let mut out = Vec::new();
        for p in self.pieces() {
            let (at, rot) = tavern.place(p.at, p.rot);
            let mut one = |mesh: MeshHandle,
                           at: Vec3,
                           rot: Quat,
                           scale: Vec3,
                           m: MaterialId|
             -> Result<(), SdkError> {
                let mut it = RenderItem::new(
                    mesh,
                    WorldPos::new(
                        root,
                        DVec3::new(f64::from(at.x), f64::from(at.y), f64::from(at.z)),
                    )?,
                )
                .with_material(m);
                it.rotation = rot;
                it.scale = scale;
                out.push(it);
                Ok(())
            };
            match p.kind {
                Kind::Hidden => {}
                Kind::Tankard | Kind::Pin => {
                    let set = if p.kind == Kind::Tankard {
                        &meshes.tankard
                    } else {
                        &meshes.pin
                    };
                    let base = at - rot * Vec3::new(0.0, p.size.y * 0.5, 0.0);
                    for (s, mesh) in set {
                        one(*mesh, base, rot, Vec3::ONE, mat(*s))?;
                    }
                }
                Kind::Ball => one(
                    meshes.ball,
                    at,
                    rot,
                    Vec3::splat(p.size.x),
                    mat(kit::Surface::Timber),
                )?,
                Kind::Shard => one(meshes.cube, at, rot, p.size, mat(kit::Surface::Ceramic))?,
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(seconds: f64) -> Game {
        let mut g = Game::open(&default_script()).expect("script");
        for _ in 0..(seconds * 60.0) as u32 {
            g.advance(1.0 / 60.0);
        }
        assert_eq!(g.error(), None);
        g
    }

    #[test]
    fn the_script_matches_the_kit_hearth() {
        let h = kit::tavern_interior(12.0, 9.0, 3.0).1;
        // The table top and the lane start the script hard-codes.
        assert_eq!((h.table.x, h.table.y, h.table.z), (-1.2, 0.78, 1.2));
        assert!(
            (h.lane.z - 3.3).abs() < 0.4 && h.lane.x > 4.0,
            "{:?}",
            h.lane
        );
    }

    #[test]
    fn a_pushed_tankard_shatters_and_the_ball_scatters_the_pins() {
        let mut g = run(29.0);
        let (broken, shards) = g.broken();
        assert!(
            broken >= 1 && shards >= 3,
            "broke {broken}, shards {shards}"
        );
        let p = g.pieces();
        assert!(p.iter().any(|p| p.kind == Kind::Shard), "shards are drawn");
        assert_eq!(
            p.iter().filter(|p| p.kind == Kind::Tankard).count(),
            2,
            "one tankard is gone"
        );
        // A pin was hit: compared with the start, some pin moved or fell over.
        let start: Vec<Piece> = run(0.0)
            .pieces()
            .into_iter()
            .filter(|p| p.kind == Kind::Pin)
            .collect();
        let moved = p
            .iter()
            .filter(|p| p.kind == Kind::Pin)
            .zip(&start)
            .filter(|(now, was)| now.at.distance(was.at) > 0.2 || (now.rot * Vec3::Y).y < 0.9)
            .count();
        assert!(moved >= 1, "the ball hit no pin");
    }

    #[test]
    fn the_run_repeats_bit_for_bit() {
        let (a, b) = (run(27.5), run(27.5));
        assert!(a.steps() >= 1600);
        assert_eq!(a.hashes(), b.hashes());
    }

    #[test]
    fn bodies_are_classified_by_spawn_order() {
        assert_eq!(kind_of(0), Kind::Hidden);
        assert_eq!(kind_of(3), Kind::Tankard);
        assert_eq!(kind_of(5), Kind::Pin);
        assert_eq!(kind_of(14), Kind::Ball);
        assert_eq!(kind_of(15), Kind::Shard);
    }
}
