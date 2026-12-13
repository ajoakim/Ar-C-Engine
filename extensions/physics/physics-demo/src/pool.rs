//! The pool table demonstration (POL-01, POL-02, POL-03; ADR-0078): a table description, a rack,
//! a cue strike, six pockets and a scripted shot list, all on top of `physics-core`.
//!
//! The table is built from static boxes only: a cloth layer over a slate body with square holes
//! (the pocket shafts, `shaft_depth` deep, closed by a slate floor), cushions as boxes turned 45
//! degrees about their long axis (the nose is the edge at `nose_height`, ADR-0077), vertical
//! rubber jaws at the pocket mouths and wooden rails with the pocket cut-outs. A ball is pocketed
//! when its centre is inside a pocket and below the bed.

use physics_core::{
    BodyDesc, BodyId, DQuat, DVec3, MaterialId, MaterialTable, PhysicsError, Shape, World,
    WorldConfig,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Radius of a pool ball (57.15 mm).
pub const BALL_RADIUS: f64 = 0.028_575;
/// Mass of a pool ball.
pub const BALL_MASS: f64 = 0.17;
/// The shipped materials (ball phenolic, cloth, cushion rubber, wood, slate).
pub const MATERIALS_RON: &str = include_str!("../assets/pool/materials.ron");
/// `sin(pi/8)` and `cos(pi/8)` as literals: the 45 degree quaternion of a cushion needs no libm.
const S8: f64 = 0.382_683_432_365_089_8;
const C8: f64 = 0.923_879_532_511_286_7;
/// Thickness of the cloth layer over the slate.
const CLOTH: f64 = 0.012;
/// Half height of a jaw wall.
const JAW_HALF_HEIGHT: f64 = 0.03;
/// Half thickness of a jaw wall.
const JAW_HALF_THICKNESS: f64 = 0.012;

#[derive(Debug, Clone, PartialEq, Error)]
pub enum PoolError {
    #[error("invalid pool input: {0}")]
    Invalid(String),
    #[error("scene file: {0}")]
    Ron(String),
    #[error(transparent)]
    Physics(#[from] PhysicsError),
}

fn bad<T>(what: impl Into<String>) -> Result<T, PoolError> {
    Err(PoolError::Invalid(what.into()))
}

/// What a table piece is made of (its look and its physics material).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Surface {
    Cloth,
    Rubber,
    Wood,
    Slate,
}

impl Surface {
    /// Name in the material table.
    pub fn material_name(self) -> &'static str {
        match self {
            Surface::Cloth => "cloth",
            Surface::Rubber => "rubber",
            Surface::Wood => "wood",
            Surface::Slate => "slate",
        }
    }

    pub fn color(self) -> [u8; 3] {
        match self {
            Surface::Cloth => [22, 112, 82],
            Surface::Rubber => [18, 92, 68],
            Surface::Wood => [104, 58, 30],
            Surface::Slate => [46, 48, 54],
        }
    }
}

/// One static box of the table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Piece {
    pub center: DVec3,
    pub orientation: DQuat,
    pub half: DVec3,
    pub surface: Surface,
}

/// A pocket: a square hole in the bed, seen from above (x and z extent).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pocket {
    pub center: (f64, f64),
    pub half: f64,
}

/// A table description (RON, every field optional). Lengths in metres; x runs along the long
/// side, z across, y is up and the cloth surface is `y = 0`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(default)]
pub struct Table {
    /// Half the playing length (nose to nose): 1.27 m is a 9 foot table.
    pub half_length: f64,
    pub half_width: f64,
    /// Height of the cushion nose above the cloth.
    pub nose_height: f64,
    /// Half the side of the turned cushion box.
    pub cushion_half: f64,
    pub rail_width: f64,
    pub rail_height: f64,
    /// Depth of the pocket shafts below the cloth.
    pub shaft_depth: f64,
    /// Corner pocket hole: half size and distance of its centre beyond the nose corner.
    pub corner_half: f64,
    pub corner_offset: f64,
    /// A corner cushion ends this far before the nose corner.
    pub corner_mouth: f64,
    /// Side pocket hole: half size, distance of its centre beyond the nose line.
    pub side_half: f64,
    pub side_offset: f64,
    /// A side cushion ends this far from the middle of its rail.
    pub side_mouth: f64,
    pub jaw_length: f64,
}

impl Default for Table {
    fn default() -> Self {
        Self {
            half_length: 1.27,
            half_width: 0.635,
            nose_height: 0.0363,
            cushion_half: 0.02,
            rail_width: 0.12,
            rail_height: 0.07,
            shaft_depth: 0.5,
            corner_half: 0.075,
            corner_offset: 0.035,
            corner_mouth: 0.115,
            side_half: 0.075,
            side_offset: 0.035,
            side_mouth: 0.095,
            jaw_length: 0.055,
        }
    }
}

#[derive(Clone, Copy)]
struct Rect {
    x0: f64,
    x1: f64,
    z0: f64,
    z1: f64,
}

/// `region` minus `holes`, as rectangles cut along z first (no overlaps, no slivers).
fn subtract(region: Rect, holes: &[Rect]) -> Vec<Rect> {
    let mut zs = vec![region.z0, region.z1];
    for h in holes {
        for z in [h.z0, h.z1] {
            if z > region.z0 && z < region.z1 {
                zs.push(z);
            }
        }
    }
    zs.sort_by(f64::total_cmp);
    zs.dedup();
    let mut out = Vec::new();
    for band in zs.windows(2) {
        let (za, zb) = (band[0], band[1]);
        let mut cuts: Vec<(f64, f64)> = holes
            .iter()
            .filter(|h| h.z0 <= za && h.z1 >= zb)
            .map(|h| (h.x0.max(region.x0), h.x1.min(region.x1)))
            .filter(|c| c.0 < c.1)
            .collect();
        cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut at = region.x0;
        for (a, b) in cuts {
            if a > at {
                out.push(Rect {
                    x0: at,
                    x1: a,
                    z0: za,
                    z1: zb,
                });
            }
            at = at.max(b);
        }
        if at < region.x1 {
            out.push(Rect {
                x0: at,
                x1: region.x1,
                z0: za,
                z1: zb,
            });
        }
    }
    out
}

impl Table {
    pub fn from_ron(text: &str) -> Result<Self, PoolError> {
        let t: Self = ron::from_str(text).map_err(|e| PoolError::Ron(e.to_string()))?;
        t.validate()?;
        Ok(t)
    }

    pub fn validate(&self) -> Result<(), PoolError> {
        let positive = [
            self.half_length,
            self.half_width,
            self.nose_height,
            self.cushion_half,
            self.rail_width,
            self.rail_height,
            self.shaft_depth,
            self.corner_half,
            self.side_half,
            self.jaw_length,
        ];
        if !positive.iter().all(|v| v.is_finite() && *v > 0.0) {
            return bad("table sizes must be finite and positive");
        }
        let offsets = [
            self.corner_offset,
            self.corner_mouth,
            self.side_offset,
            self.side_mouth,
        ];
        if !offsets.iter().all(|v| v.is_finite() && *v > 0.0) {
            return bad("pocket offsets and mouths must be finite and positive");
        }
        // The nose must be above the ball centre (else the contact is not a nose contact) and the
        // turned box must reach the nose without poking under the ball.
        let corner = self.cushion_half * 2.0_f64.sqrt();
        if self.nose_height <= BALL_RADIUS || self.nose_height >= 2.0 * BALL_RADIUS {
            return bad("nose_height must be between one ball radius and one diameter");
        }
        if self.nose_height - corner < 0.0 || self.shaft_depth < 0.2 {
            return bad("cushion box must stay above the cloth and shafts need 0.2 m");
        }
        if self.corner_mouth >= self.half_width || self.side_mouth >= self.half_length {
            return bad("pocket mouths must leave a cushion");
        }
        Ok(())
    }

    /// Half the cushion box diagonal: the distance from its axis to the nose edge.
    fn corner(&self) -> f64 {
        self.cushion_half * 2.0_f64.sqrt()
    }

    /// The six pockets: corners and sides, starting at `(-x, -z)` and going round.
    pub fn pockets(&self) -> [Pocket; 6] {
        let (hx, hz) = (self.half_length, self.half_width);
        let c = |sx: f64, sz: f64| Pocket {
            center: (
                sx * (hx + self.corner_offset),
                sz * (hz + self.corner_offset),
            ),
            half: self.corner_half,
        };
        let s = |sz: f64| Pocket {
            center: (0.0, sz * (hz + self.side_offset)),
            half: self.side_half,
        };
        [
            c(-1.0, -1.0),
            s(-1.0),
            c(1.0, -1.0),
            c(1.0, 1.0),
            s(1.0),
            c(-1.0, 1.0),
        ]
    }

    fn holes(&self) -> Vec<Rect> {
        self.pockets()
            .iter()
            .map(|p| Rect {
                x0: p.center.0 - p.half,
                x1: p.center.0 + p.half,
                z0: p.center.1 - p.half,
                z1: p.center.1 + p.half,
            })
            .collect()
    }

    /// Index of the pocket whose hole contains the point `(x, z)`.
    pub fn pocket_at(&self, x: f64, z: f64) -> Option<usize> {
        self.pockets()
            .iter()
            .position(|p| (x - p.center.0).abs() <= p.half && (z - p.center.1).abs() <= p.half)
    }

    /// Every static box of the table, in the order they are added to a world.
    pub fn pieces(&self) -> Vec<Piece> {
        let (hx, hz, c) = (self.half_length, self.half_width, self.corner());
        let outer_x = hx + 2.0 * c + self.rail_width;
        let outer_z = hz + 2.0 * c + self.rail_width;
        let holes = self.holes();
        let mut out = Vec::new();
        let slab = |r: Rect, y0: f64, y1: f64, surface| Piece {
            center: DVec3::new((r.x0 + r.x1) * 0.5, (y0 + y1) * 0.5, (r.z0 + r.z1) * 0.5),
            orientation: DQuat::IDENTITY,
            half: DVec3::new((r.x1 - r.x0) * 0.5, (y1 - y0) * 0.5, (r.z1 - r.z0) * 0.5),
            surface,
        };
        // Bed: cloth over slate, with the pocket holes cut out, and a floor under the shafts.
        let bed = Rect {
            x0: -outer_x,
            x1: outer_x,
            z0: -outer_z,
            z1: outer_z,
        };
        let cells = subtract(bed, &holes);
        for r in &cells {
            out.push(slab(*r, -CLOTH, 0.0, Surface::Cloth));
        }
        for r in &cells {
            out.push(slab(*r, -self.shaft_depth, -CLOTH, Surface::Slate));
        }
        out.push(slab(
            bed,
            -self.shaft_depth - 0.05,
            -self.shaft_depth,
            Surface::Slate,
        ));
        // Cushions: boxes turned 45 degrees about their long axis, nose edge at `nose_height`.
        let q_x = DQuat::from_xyzw(S8, 0.0, 0.0, C8);
        let q_z = DQuat::from_xyzw(0.0, 0.0, S8, C8);
        let ch = self.cushion_half;
        let mut cushion = |center: DVec3, half: DVec3, orientation| {
            out.push(Piece {
                center,
                orientation,
                half,
                surface: Surface::Rubber,
            });
        };
        let (cm, sm) = (self.corner_mouth, self.side_mouth);
        for sz in [-1.0, 1.0] {
            for (a, b) in [(-(hx - cm), -sm), (sm, hx - cm)] {
                cushion(
                    DVec3::new((a + b) * 0.5, self.nose_height, sz * (hz + c)),
                    DVec3::new((b - a) * 0.5, ch, ch),
                    q_x,
                );
            }
        }
        for sx in [-1.0, 1.0] {
            cushion(
                DVec3::new(sx * (hx + c), self.nose_height, 0.0),
                DVec3::new(ch, ch, hz - cm),
                q_z,
            );
        }
        // Jaws: vertical rubber walls from the end of a cushion into the pocket. The corner jaws
        // lean 3:4 away from the table, the side jaws 1:1 toward the middle of the pocket.
        let mut jaw = |from: (f64, f64), dir: (f64, f64)| {
            let len = (dir.0 * dir.0 + dir.1 * dir.1).sqrt();
            let d = DVec3::new(dir.0 / len, 0.0, dir.1 / len);
            let mid = DVec3::new(from.0, JAW_HALF_HEIGHT, from.1) + d * (self.jaw_length * 0.5);
            out.push(Piece {
                center: mid,
                orientation: DQuat::from_rotation_arc(DVec3::X, d),
                half: DVec3::new(self.jaw_length * 0.5, JAW_HALF_HEIGHT, JAW_HALF_THICKNESS),
                surface: Surface::Rubber,
            });
        };
        for sx in [-1.0, 1.0] {
            for sz in [-1.0, 1.0] {
                jaw((sx * (hx - cm), sz * hz), (sx * 0.8, sz * 0.6));
                jaw((sx * hx, sz * (hz - cm)), (sx * 0.6, sz * 0.8));
            }
        }
        for sz in [-1.0, 1.0] {
            jaw((sm, sz * hz), (-1.0, sz));
            jaw((-sm, sz * hz), (1.0, sz));
        }
        // Rails: wood on the cloth beyond the cushions, with the pocket cut-outs.
        let (rx, rz) = (hx + 2.0 * c, hz + 2.0 * c);
        let rails = [
            Rect {
                x0: -outer_x,
                x1: outer_x,
                z0: rz,
                z1: outer_z,
            },
            Rect {
                x0: -outer_x,
                x1: outer_x,
                z0: -outer_z,
                z1: -rz,
            },
            Rect {
                x0: rx,
                x1: outer_x,
                z0: -rz,
                z1: rz,
            },
            Rect {
                x0: -outer_x,
                x1: -rx,
                z0: -rz,
                z1: rz,
            },
        ];
        for rail in rails {
            for r in subtract(rail, &holes) {
                out.push(slab(r, 0.0, self.rail_height, Surface::Wood));
            }
        }
        out
    }
}

/// The 16 balls: the cue ball is number 0, then 1 to 15 (9 to 15 are stripes).
pub const BALL_COLORS: [[u8; 3]; 16] = [
    [238, 236, 224],
    [240, 196, 20],
    [20, 62, 164],
    [200, 32, 32],
    [92, 34, 122],
    [236, 120, 22],
    [20, 124, 56],
    [124, 28, 34],
    [18, 18, 20],
    [240, 196, 20],
    [20, 62, 164],
    [200, 32, 32],
    [92, 34, 122],
    [236, 120, 22],
    [20, 124, 56],
    [124, 28, 34],
];

/// Where a ball starts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BallSpec {
    pub number: u8,
    /// Position `(x, z)` on the cloth.
    pub at: (f64, f64),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Layout {
    /// The cue ball on the head spot and the 15 balls racked on the foot spot, the order drawn
    /// from the scene seed (8 in the middle, a stripe and a solid in the back corners).
    Rack,
    /// Exactly these balls, in this order.
    Balls(Vec<BallSpec>),
}

/// A cue strike scripted as data (no scripting language, POL-02).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shot {
    /// Which ball is struck: its index in the scene's ball list (0, the cue ball of a rack,
    /// by default).
    #[serde(default)]
    pub ball: usize,
    /// Direction on the cloth `(x, z)`; need not be unit.
    pub aim: (f64, f64),
    /// Speed of the ball centre right after the strike, m/s (the impulse is `m * speed`).
    pub speed: f64,
    /// Strike point on the ball face as fractions of the radius: `(right, up)` as seen from the
    /// cue, so `(0, 0.4)` is follow, `(0, -0.4)` draw and `(0.3, 0)` right-hand side spin.
    #[serde(default)]
    pub offset: (f64, f64),
    /// Cue descent as a slope (rise over run, not an angle: no trigonometry), 0 for a level cue.
    #[serde(default)]
    pub elevation: f64,
    /// The next shot waits for the balls to rest or this many steps.
    #[serde(default = "default_settle")]
    pub settle_steps: u32,
    /// Put the struck ball here `(x, z)` before the strike (ball in hand after a scratch, or a
    /// practice placement); validated by `PoolGame::place_ball`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<(f64, f64)>,
}

fn default_settle() -> u32 {
    1200
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(default)]
pub struct SceneDesc {
    /// Seeds the rack order.
    pub seed: u64,
    pub table: Table,
    pub layout: Layout,
    pub shots: Vec<Shot>,
    /// Cue-tip squirt: a side strike sends the ball off the aim line, away from the side struck,
    /// by `squirt * side` as a slope (`side` is the strike offset in radii, so 0.03 with half a
    /// radius of side is a deflection of 0.015, about 0.9 degrees). 0 (the default) is the
    /// ADR-0078 strike. A linear stand-in for the end mass of a real cue, not a cue model.
    #[serde(skip_serializing_if = "is_zero")]
    pub squirt: f64,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl Default for SceneDesc {
    fn default() -> Self {
        Self {
            seed: 1,
            table: Table::default(),
            layout: Layout::Rack,
            shots: Vec::new(),
            squirt: 0.0,
        }
    }
}

impl SceneDesc {
    pub fn from_ron(text: &str) -> Result<Self, PoolError> {
        let s: Self = ron::from_str(text).map_err(|e| PoolError::Ron(e.to_string()))?;
        s.table.validate()?;
        Ok(s)
    }
}

/// splitmix64 (the rack shuffle; the same generator the property tests use).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            v.swap(i, self.below(i + 1));
        }
    }
}

/// The ball numbers of the 15 rack slots (row by row from the apex): 8 in the middle of the
/// third row, one solid and one stripe in the back corners, the rest drawn from `seed`.
pub fn rack_order(seed: u64) -> [u8; 15] {
    let mut rng = Rng(seed);
    let mut solids: Vec<u8> = (1..=7).collect();
    let mut stripes: Vec<u8> = (9..=15).collect();
    rng.shuffle(&mut solids);
    rng.shuffle(&mut stripes);
    let (left, right) = if rng.next() & 1 == 0 {
        (solids.pop(), stripes.pop())
    } else {
        (stripes.pop(), solids.pop())
    };
    let mut rest: Vec<u8> = solids.into_iter().chain(stripes).collect();
    rng.shuffle(&mut rest);
    let mut rest = rest.into_iter();
    let mut order = [0u8; 15];
    for (slot, n) in order.iter_mut().enumerate() {
        *n = match slot {
            4 => 8,
            10 => left.unwrap_or(0),
            14 => right.unwrap_or(0),
            _ => rest.next().unwrap_or(0),
        };
    }
    order
}

/// Slot positions of the rack triangle with its apex at `apex`, rows extending toward `+x`, balls
/// `gap` apart.
pub fn rack_positions(apex: (f64, f64), gap: f64) -> [(f64, f64); 15] {
    let d = 2.0 * BALL_RADIUS + gap;
    let row = d * 3.0_f64.sqrt() * 0.5;
    let mut out = [(0.0, 0.0); 15];
    let mut i = 0;
    for k in 0..5 {
        for j in 0..=k {
            out[i] = (
                apex.0 + row * k as f64,
                apex.1 + (j as f64 - 0.5 * k as f64) * d,
            );
            i += 1;
        }
    }
    out
}

/// A ball that went into a pocket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pocketed {
    pub pocket: usize,
    pub step: u64,
}

/// A table, 16 (or fewer) balls and the record of what went in: the pool world.
#[derive(Debug, Clone)]
pub struct PoolGame {
    pub world: World,
    pub table: Table,
    pub pieces: Vec<Piece>,
    /// `(ball number, body)` in insertion order.
    pub balls: Vec<(u8, BodyId)>,
    /// Same order as `balls`.
    pub pocketed: Vec<Option<Pocketed>>,
    pub materials: MaterialTable,
    pub seed: u64,
    /// `SceneDesc::squirt`.
    pub squirt: f64,
}

/// Pool world settings: the default step, and sleeping after a short rest so a finished shot is
/// detected quickly. Ball speeds are small, so the default solver settings stand.
fn pool_config() -> WorldConfig {
    WorldConfig::default()
}

impl PoolGame {
    pub fn new(desc: &SceneDesc) -> Result<Self, PoolError> {
        Self::with_materials(desc, MaterialTable::from_ron(MATERIALS_RON)?)
    }

    /// `new` with another material table (it must name `phenolic`, `cloth`, `rubber`, `wood` and
    /// `slate`; a missing name falls back to material 0).
    pub fn with_materials(desc: &SceneDesc, materials: MaterialTable) -> Result<Self, PoolError> {
        desc.table.validate()?;
        let mut world = World::new(pool_config());
        world.set_materials(materials.clone())?;
        let id = |name: &str| materials.id(name).unwrap_or(MaterialId(0));
        let pieces = desc.table.pieces();
        for p in &pieces {
            world.add(BodyDesc {
                orientation: p.orientation,
                material: id(p.surface.material_name()),
                ..BodyDesc::fixed(
                    Shape::Box {
                        half_extents: p.half,
                    },
                    p.center,
                )
            })?;
        }
        let specs: Vec<BallSpec> = match &desc.layout {
            Layout::Rack => {
                let hx = desc.table.half_length;
                let mut v = vec![BallSpec {
                    number: 0,
                    at: (-0.5 * hx, 0.0),
                }];
                let order = rack_order(desc.seed);
                for (n, at) in order.into_iter().zip(rack_positions((0.5 * hx, 0.0), 2e-4)) {
                    v.push(BallSpec { number: n, at });
                }
                v
            }
            Layout::Balls(v) => v.clone(),
        };
        let mut balls = Vec::new();
        for s in &specs {
            // Several cue balls (number 0) are allowed for practice scenes.
            if s.number > 15
                || (s.number > 0 && balls.iter().any(|b: &(u8, BodyId)| b.0 == s.number))
            {
                return bad(format!("ball number {} is repeated or above 15", s.number));
            }
            let mut d = BodyDesc::dynamic(
                Shape::Sphere {
                    radius: BALL_RADIUS,
                },
                BALL_MASS,
                DVec3::new(s.at.0, BALL_RADIUS, s.at.1),
            );
            d.material = id("phenolic");
            balls.push((s.number, world.add(d)?));
        }
        let pocketed = vec![None; balls.len()];
        Ok(Self {
            world,
            table: desc.table.clone(),
            pieces,
            balls,
            pocketed,
            materials,
            seed: desc.seed,
            squirt: desc.squirt,
        })
    }

    /// Body of ball `number`.
    pub fn ball(&self, number: u8) -> Option<BodyId> {
        self.balls.iter().find(|b| b.0 == number).map(|b| b.1)
    }

    /// One fixed step, then the pocket check.
    pub fn step(&mut self) {
        self.world.step();
        let steps = self.world.step_count();
        for (i, &(_, id)) in self.balls.iter().enumerate() {
            if self.pocketed[i].is_some() {
                continue;
            }
            let p = self.world.bodies()[id.0 as usize].position;
            if p.y < 0.0
                && let Some(pocket) = self.table.pocket_at(p.x, p.z)
            {
                self.pocketed[i] = Some(Pocketed {
                    pocket,
                    step: steps,
                });
            }
        }
    }

    /// Whether every ball that is still on the table is asleep (or none is).
    pub fn at_rest(&self) -> bool {
        self.balls
            .iter()
            .zip(&self.pocketed)
            .all(|(&(_, id), pk)| pk.is_some() || self.world.bodies()[id.0 as usize].asleep)
    }

    /// Whether a ball centre may rest at `(x, z)`: inside the nose lines, outside every pocket
    /// hole and clear of every other ball on the table (`except` is the ball being placed).
    pub fn placeable(&self, x: f64, z: f64, except: usize) -> bool {
        let t = &self.table;
        let m = BALL_RADIUS + 1e-3;
        if !(x.is_finite() && z.is_finite())
            || x.abs() > t.half_length - m
            || z.abs() > t.half_width - m
        {
            return false;
        }
        // The pocket mouths cut into the cushions, so a ball just inside a pocket's square would
        // overhang the hole.
        let r = BALL_RADIUS;
        if self
            .table
            .pockets()
            .iter()
            .any(|p| (x - p.center.0).abs() <= p.half + r && (z - p.center.1).abs() <= p.half + r)
        {
            return false;
        }
        self.balls.iter().enumerate().all(|(j, &(_, id))| {
            if j == except || self.pocketed[j].is_some() {
                return true;
            }
            let p = self.world.bodies()[id.0 as usize].position;
            let (dx, dz) = (p.x - x, p.z - z);
            dx * dx + dz * dz >= (2.0 * BALL_RADIUS + 1e-4).powi(2)
        })
    }

    /// Put ball `i` on the cloth at `(x, z)` with no motion (ball in hand), clearing its pocketed
    /// state.
    pub fn place_ball(&mut self, i: usize, x: f64, z: f64) -> Result<(), PoolError> {
        if i >= self.balls.len() {
            return bad(format!("ball index {i} is not in the scene"));
        }
        if !self.placeable(x, z, i) {
            return bad(format!("ball cannot be placed at ({x:.3}, {z:.3})"));
        }
        let id = self.balls[i].1;
        self.world
            .teleport(id, DVec3::new(x, BALL_RADIUS, z))
            .map_err(|e| PoolError::Invalid(e.to_string()))?;
        self.pocketed[i] = None;
        Ok(())
    }

    /// Strike a ball: an impulse of `m * speed` along the cue at the offset point (POL-02). The
    /// ball must be on the table (or be placed by `shot.place` first).
    pub fn strike(&mut self, shot: &Shot) -> Result<(), PoolError> {
        let i = shot.ball;
        if i >= self.balls.len() {
            return bad(format!("ball index {i} is not in the scene"));
        }
        if let Some((px, pz)) = shot.place {
            self.place_ball(i, px, pz)?;
        }
        if self.pocketed[i].is_some() {
            return bad(format!("ball {} is pocketed", shot.ball));
        }
        let id = self.balls[i].1;
        let (ax, az) = shot.aim;
        let len = (ax * ax + az * az).sqrt();
        if !(ax.is_finite() && az.is_finite() && len > 1e-9) {
            return bad("aim must be a finite, non-zero direction");
        }
        let (side, up) = shot.offset;
        let off2 = side * side + up * up;
        if !(off2.is_finite() && off2 <= 0.25) {
            return bad("strike offset must be within half a radius of the centre");
        }
        if !(shot.speed.is_finite() && shot.speed > 0.0 && shot.speed <= 30.0) {
            return bad("speed must be in (0, 30] m/s");
        }
        if !(shot.elevation.is_finite() && (0.0..=2.0).contains(&shot.elevation)) {
            return bad("elevation slope must be in [0, 2]");
        }
        let mut flat = DVec3::new(ax / len, 0.0, az / len);
        if self.squirt != 0.0 {
            // Away from the side struck: a hit to the right of centre (+side) goes left of the aim.
            let right = DVec3::new(-flat.z, 0.0, flat.x);
            let bent = flat - right * (self.squirt * side);
            flat = bent / bent.length();
        }
        let dir_raw = DVec3::new(flat.x, -shot.elevation, flat.z);
        let dir = dir_raw / dir_raw.length();
        // Seen from behind the ball: right is flat x up-axis (cross of aim and +y), up is right x dir.
        let right = DVec3::new(-flat.z, 0.0, flat.x);
        let cue_up = right.cross(dir);
        let depth = (1.0 - off2).sqrt();
        let point = self.world.bodies()[id.0 as usize].position
            + (right * side + cue_up * up - dir * depth) * BALL_RADIUS;
        self.world
            .apply_impulse(id, dir * (BALL_MASS * shot.speed), point)?;
        Ok(())
    }

    /// Strike, then step until the balls rest or `settle_steps` pass; `on_step` sees the game
    /// after every step. Returns the steps taken.
    pub fn play_shot(
        &mut self,
        shot: &Shot,
        mut on_step: impl FnMut(&PoolGame),
    ) -> Result<u32, PoolError> {
        self.strike(shot)?;
        let mut n = 0;
        while n < shot.settle_steps {
            self.step();
            n += 1;
            on_step(self);
            if self.at_rest() {
                break;
            }
        }
        Ok(n)
    }

    /// Like `play` but stops after `steps` steps in total (a frame at a given moment).
    pub fn play_for(&mut self, shots: &[Shot], steps: u32) -> Result<(), PoolError> {
        let mut left = steps;
        for shot in shots {
            if left == 0 {
                break;
            }
            self.strike(shot)?;
            let mut n = 0;
            while n < shot.settle_steps && left > 0 {
                self.step();
                n += 1;
                left -= 1;
                if self.at_rest() {
                    break;
                }
            }
        }
        Ok(())
    }

    /// Play every shot of `shots` in order.
    pub fn play(
        &mut self,
        shots: &[Shot],
        mut on_step: impl FnMut(&PoolGame),
    ) -> Result<u32, PoolError> {
        let mut n = 0;
        for s in shots {
            n += self.play_shot(s, &mut on_step)?;
        }
        Ok(n)
    }
}

/// The shipped scenes (RON): the break, three spin shots and a pocketed ball.
pub const BREAK_SCENE: &str = include_str!("../assets/pool/break.scene.ron");
pub const SPIN_SCENE: &str = include_str!("../assets/pool/spin.scene.ron");
pub const POCKET_SCENE: &str = include_str!("../assets/pool/pocket.scene.ron");

/// The camera that frames a shipped scene (`break`, `spin`, `pocket`); the whole table otherwise.
pub fn scene_camera(name: &str) -> crate::Camera {
    use crate::pool_render::table_camera;
    match name {
        "spin" => crate::Camera {
            eye: DVec3::new(-0.15, 1.5, 1.1),
            target: DVec3::new(-0.15, 0.0, 0.0),
            tan_half_fov: 0.5,
        },
        "pocket" => crate::Camera {
            eye: DVec3::new(0.5, 1.5, 1.15),
            target: DVec3::new(0.45, 0.0, 0.1),
            tan_half_fov: 0.45,
        },
        _ => table_camera(),
    }
}
