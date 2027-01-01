//! The town kit (v1.18, ADR-0111): tall plastered and half-timbered town houses with jettied
//! storeys, steep gabled, hipped and pyramid roofs, dormers, oriels, balconies, shutters, flower
//! boxes and arched doors; a gate tower with a clock, round towers, a stone bridge, wall
//! segments, a castle silhouette, street furniture and vine rows.
//!
//! Everything is generated geometry: the half-timbering is real beams standing proud of the
//! plaster, tiles and slates come from the material's relief. Origin of a building is the middle
//! of its footprint at ground level, the front faces +Z. Deterministic for a given spec.

use std::f32::consts::{FRAC_PI_2, PI};

use engine_sdk::{Quat, Vec3};

use super::builder::MeshBuilder;
use super::structures;
use super::{Parts, Surface, hash01};

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// How the plaster between the beams is braced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Pattern {
    /// Studs only.
    Plain,
    /// Saint Andrew's crosses.
    Cross,
    /// Rhombs.
    Diamond,
    /// Studs with K braces.
    KBrace,
    /// Chevrons.
    Herringbone,
}

/// The form of the roof.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoofShape {
    /// Two slopes and two gable walls.
    Gable,
    /// Four slopes (a pyramid on a square footprint).
    Hip,
    /// Two slopes and two short, steep hips.
    HalfHip,
}

/// How far a cross-wing stands in front of the main body, metres.
const WING_OUT: f32 = 0.9;

/// A town house.
#[derive(Debug, Clone, PartialEq)]
pub struct TownSpec {
    /// Footprint along the front, metres.
    pub width: f32,
    /// Footprint depth.
    pub depth: f32,
    /// Storeys (1 to 5).
    pub floors: u32,
    /// Height of the ground storey.
    pub ground: f32,
    /// Height of an upper storey.
    pub storey: f32,
    /// How far the upper storeys overhang the ground storey on the front and the back.
    pub jetty: f32,
    /// Roof rise over run.
    pub pitch: f32,
    /// Form of the roof.
    pub roof: RoofShape,
    /// Roof covering: `Tile`, `Slate` or `Thatch`.
    pub roofing: Surface,
    /// The ridge runs front to back, so the gable faces the street.
    pub gable_front: bool,
    /// Plaster surface (one of `Surface::PALETTE`).
    pub plaster: Surface,
    /// Timber surface (`Timber` or `TimberRed`).
    pub timber: Surface,
    /// Bracing of the timber frame.
    pub pattern: Pattern,
    /// Show the timber frame on the upper storeys (the ground storey is plaster or stone).
    pub framed: bool,
    /// Ground storey in dressed stone.
    pub stone_ground: bool,
    /// Dormers on the front slope.
    pub dormers: u32,
    /// Chimney at this offset along the ridge from the middle.
    pub chimney: Option<f32>,
    /// A projecting oriel on the first upper storey (x from the middle).
    pub oriel: Option<f32>,
    /// A corbelled turret on this front corner: -1 left, 1 right.
    pub turret: Option<i32>,
    /// A wooden balcony on the first upper storey.
    pub balcony: bool,
    /// Painted shutters.
    pub shutters: bool,
    /// Flower boxes under the windows.
    pub flower_boxes: bool,
    /// A wrought-iron sign and a lantern by the door.
    pub sign: bool,
    /// Door slot along the front (0 to 1), `None` for no door.
    pub door: Option<f32>,
    /// A gutter and a drainpipe.
    pub drainpipe: bool,
    /// The door is an open doorway without a leaf (the tavern).
    pub open_door: bool,
    /// How far the roof reaches past the walls on the long sides, metres (v1.24).
    pub eave: f32,
    /// Sideways shift of the ridge from the middle, metres: a roof with one long and one short
    /// slope (v1.24).
    pub skew: f32,
    /// A gabled cross-wing at the front on this side (-1 left, 1 right), an L-shaped footprint
    /// without a larger footprint: the main body steps back behind it (v1.24).
    pub wing: Option<i32>,
    /// A lean-to shed against the back wall (v1.24).
    pub shed: bool,
    /// A canted timber bay (an Erker) of one or two storeys on corbels above the ground storey,
    /// centred at this x from the middle of the front (v1.39). Wider than an oriel; it carries
    /// its own hipped roof, so it breaks the line of the front.
    pub bay: Option<f32>,
    /// How far the walls pillow and sag between their corners, metres (v1.39): a smooth, seeded
    /// displacement of the wall planes, tessellated so it shows in the silhouette and the shading.
    pub bulge: f32,
    /// Height up to which the walls are masonry (0 for none): stone does not pillow, so the bulge
    /// fades in only above it (fixlist 109, 018, 019: stone courses tilted and a crack opened).
    pub masonry_to: f32,
    /// A gabled wall dormer (a Zwerchhaus, v1.40) on the front eave line, centred at this x from
    /// the middle: its front stands flush with the eave and its ridge runs back to meet the main
    /// slope. Only on a gabled roof whose ridge runs along the street.
    pub zwerch: Option<f32>,
    /// Variation seed.
    pub seed: u32,
}

impl TownSpec {
    /// A varied house from a seed: the palette, the roof, the frame and the details follow from
    /// hashes of `seed`; `width`, `depth` and `floors` are chosen by the caller (the row they fill).
    #[must_use]
    pub fn from_seed(seed: u32, width: f32, depth: f32, floors: u32) -> Self {
        let h = |k: u32| hash01(seed, k);
        let pick = |k: u32, n: usize| ((h(k) * n as f32) as usize).min(n - 1);
        let plaster = Surface::PALETTE[pick(1, Surface::PALETTE.len())];
        let roofing = [
            Surface::Tile,
            Surface::Tile,
            Surface::Tile,
            Surface::Slate,
            Surface::Slate,
            Surface::Thatch,
            Surface::Tile,
        ][pick(2, 7)];
        let pattern = [
            Pattern::Cross,
            Pattern::Diamond,
            Pattern::KBrace,
            Pattern::Herringbone,
            Pattern::Plain,
        ][pick(3, 5)];
        let gable_front = h(4) > 0.4;
        let wing = (!gable_front && floors > 1 && width > 6.4 && h(22) > 0.72)
            .then(|| if h(23) > 0.5 { 1 } else { -1 });
        let roof = if h(5) > 0.82 {
            RoofShape::HalfHip
        } else if h(5) < 0.1 && (width - depth).abs() < 1.5 {
            RoofShape::Hip
        } else {
            RoofShape::Gable
        };
        Self {
            width,
            depth,
            floors,
            ground: 2.75 + 0.7 * h(24),
            storey: 2.35 + 0.65 * h(25),
            jetty: if floors > 1 && h(6) > 0.3 { 0.4 } else { 0.0 },
            pitch: if roofing == Surface::Slate {
                1.25
            } else {
                1.1 + 0.4 * h(7)
            },
            roof,
            roofing,
            gable_front,
            plaster,
            timber: if h(8) > 0.55 {
                Surface::TimberRed
            } else {
                Surface::Timber
            },
            pattern,
            framed: h(9) > 0.25,
            stone_ground: h(10) > 0.8,
            dormers: if gable_front { 0 } else { (h(11) * 3.5) as u32 },
            chimney: (h(12) > 0.3).then(|| depth * (h(13) - 0.5) * 0.6),
            oriel: (floors > 1 && width > 6.0 && h(14) > 0.7).then(|| width * (h(15) - 0.5) * 0.5),
            turret: None,
            balcony: floors > 2 && h(16) > 0.85,
            shutters: h(17) > 0.35,
            flower_boxes: h(18) > 0.45,
            sign: h(19) > 0.6,
            door: Some(match wing {
                Some(1) => 0.1 + 0.3 * h(20),
                Some(_) => 0.6 + 0.3 * h(20),
                None => 0.2 + 0.6 * h(20),
            }),
            drainpipe: h(21) > 0.4,
            open_door: false,
            eave: 0.34 + 0.4 * h(26),
            skew: if roof == RoofShape::Gable && h(27) > 0.5 {
                (h(28) - 0.5) * 1.1 * CROOKED
            } else {
                0.0
            },
            wing,
            shed: h(29) > 0.7,
            bay: None,
            bulge: (0.08 + 0.12 * h(30)) * CROOKED,
            masonry_to: 0.0,
            zwerch: None,
            seed,
        }
    }

    /// Height of the wall tops above the ground.
    #[must_use]
    pub fn wall_top(&self) -> f32 {
        self.ground + self.storey * (self.floors.max(1) - 1) as f32
    }

    /// Height of the ridge above the ground.
    #[must_use]
    pub fn ridge_height(&self) -> f32 {
        let span = if self.gable_front {
            self.width
        } else {
            self.depth - if self.wing.is_some() { WING_OUT } else { 0.0 } + 2.0 * self.jetty
        };
        self.wall_top() + span * 0.5 * self.pitch
    }
}

// ---------------------------------------------------------------------------------------------
// Primitives.

/// A closed slab under the polygon `top` (3 or 4 points, counter-clockwise seen from outside),
/// `thick` metres deep.
fn slab(m: &mut MeshBuilder, top: &[Vec3], thick: f32, tile: f32) {
    slab_with(m, top, thick, tile, false);
}

/// Roofing proud of the slab: course pitch (m up the slope) and the height of a course's butt.
const COURSE: f32 = 0.22;
const COURSE_RISE: f32 = 0.045;

/// [`slab`], with the top face drawn as courses of tiles when `courses` (v1.38): each course
/// starts `COURSE_RISE` proud at its butt and tapers flush under the next, so the roof has a
/// stepped relief that catches the light and throws the shade of every butt (the slab's top face
/// is replaced, not covered, so no overdraw is added).
fn slab_with(m: &mut MeshBuilder, top: &[Vec3], thick: f32, tile: f32, courses: bool) {
    let n = (top[1] - top[0])
        .cross(top[top.len() - 1] - top[0])
        .normalize_or_zero();
    let down = -n * thick;
    if courses {
        tile_courses(m, top, n, tile);
    } else if top.len() == 4 {
        m.quad([top[0], top[1], top[2], top[3]], tile);
    } else {
        m.tri([top[0], top[1], top[2]], tile);
    }
    if top.len() == 4 {
        m.quad(
            [top[3] + down, top[2] + down, top[1] + down, top[0] + down],
            tile,
        );
    } else {
        m.tri([top[2] + down, top[1] + down, top[0] + down], tile);
    }
    for i in 0..top.len() {
        let (a, b) = (top[i], top[(i + 1) % top.len()]);
        m.quad([a + down, b + down, b, a], 0.6);
    }
}

/// Width in metres of a run of tiles that is laid with its own pose (v1.45, ADR-0163): about
/// four tiles. A pose per tile would be 8 times the triangles of the roofs again; this keeps
/// them at about 4 times and still breaks the ruled lines of every course.
const TILE_RUN: f32 = 0.55;

/// The courses of a roof slope: `top[0]`-`top[1]` is the eave, the rest is the ridge (a quad) or
/// the apex (a triangle). `n` is the unit normal of the slope. Each course is cut into runs of
/// tiles of uneven width (the cuts are shared by all courses) and every run is laid a little
/// differently: its butt lifted by up to 9 mm, one end of it higher than the other by up to 6 mm
/// (a tile lying a little rolled) and the texture shifted along the course, all from a hash of the
/// slope's corner, so the same roof is the same every time.
fn tile_courses(m: &mut MeshBuilder, top: &[Vec3], n: Vec3, tile: f32) {
    let (l0, r0) = (top[0], top[1]);
    let (l1, r1) = if top.len() == 4 {
        (top[3], top[2])
    } else {
        (top[2], top[2])
    };
    let slope = (l1 - l0 + r1 - r0) * 0.5;
    let (u_axis, v_axis) = ((r0 - l0).normalize_or_zero(), slope.normalize_or_zero());
    if v_axis == Vec3::ZERO || u_axis == Vec3::ZERO {
        return;
    }
    let k = ((slope.length() / COURSE).round() as u32).max(1);
    let uv = |q: Vec3, du: f32| {
        let d = q - l0;
        [d.dot(u_axis) / tile + du, -d.dot(v_axis) / tile]
    };
    let seed = ((l0.x * 31.7 + l0.y * 17.3 + l0.z * 23.9) * 100.0) as i32 as u32;
    let runs = (((r0 - l0).length() / TILE_RUN).round() as u32).max(1);
    // The cuts along the course, as fractions of its width, moved by up to a third of a run.
    let cut = |j: u32| {
        if j == 0 || j == runs {
            j as f32 / runs as f32
        } else {
            (j as f32 + (hash01(seed, 9000 + j) - 0.5) * 0.66) / runs as f32
        }
    };
    // Where the butt of course `i` stands along the cut `t`: the pose lifts it and rolls it.
    let pose = |i: u32, j: u32| {
        let h = |q: u32| hash01(seed, (i * 64 + j) * 8 + q);
        (0.009 * h(0), 0.006 * (h(1) - 0.5), 0.05 * (h(2) - 0.5))
    };
    for i in 0..k {
        let (s0, s1) = (i as f32 / k as f32, (i + 1) as f32 / k as f32);
        let a0 = l0 + (l1 - l0) * s0;
        let a1 = r0 + (r1 - r0) * s0;
        let b0 = l0 + (l1 - l0) * s1;
        let b1 = r0 + (r1 - r0) * s1;
        for j in 0..runs {
            let (t0, t1) = (cut(j), cut(j + 1));
            let (lift, roll, du) = pose(i, j);
            let at = |p: f32, q: f32, rise: f32| {
                let (x, y) = (a0.lerp(a1, p), b0.lerp(b1, p));
                x.lerp(y, q) + n * rise
            };
            let butt = COURSE_RISE + lift;
            let (p0, p1) = (at(t0, 0.0, butt - roll), at(t1, 0.0, butt + roll));
            let (q0, q1) = (at(t0, 1.0, 0.0), at(t1, 1.0, 0.0));
            let ramp = (p1 - p0).cross(q0 - p0).normalize_or_zero();
            let ramp = if ramp == Vec3::ZERO {
                n
            } else if ramp.dot(n) < 0.0 {
                -ramp
            } else {
                ramp
            };
            m.quad_uv(
                [p0, p1, q1, q0],
                ramp,
                [uv(p0, du), uv(p1, du), uv(q1, du), uv(q0, du)],
            );
            if i + 1 < k {
                // The butt of the next course in this run stands on this course's end.
                let (nl, nr, ndu) = pose(i + 1, j);
                let nb = COURSE_RISE + nl;
                let (c0, c1) = (at(t0, 1.0, nb - nr), at(t1, 1.0, nb + nr));
                // The riser is a strip standing on the slope: its texture runs up its height, so
                // the uv follows the rise and the strip is not collapsed to a line in uv space.
                let up = |q: Vec3, c: Vec3| {
                    let [u, vv] = uv(q, ndu);
                    [u, vv - (c - q).dot(n) / tile]
                };
                m.quad_uv(
                    [q0, q1, c1, c0],
                    -v_axis,
                    [uv(q0, ndu), uv(q1, ndu), up(q1, c1), up(q0, c0)],
                );
            }
        }
    }
}

/// A half-disc ring (an arch) in the plane z = 0 with outward +z: centre `(cx, y)`, inner radius
/// `r0`, outer `r1`, standing `depth` proud.
pub(crate) fn arch_ring(m: &mut MeshBuilder, cx: f32, y: f32, r0: f32, r1: f32, depth: f32) {
    let n = 12;
    for i in 0..n {
        let (a0, a1) = (PI * i as f32 / n as f32, PI * (i + 1) as f32 / n as f32);
        let p = |r: f32, a: f32, z: f32| v(cx + r * a.cos(), y + r * a.sin(), z);
        m.quad(
            [
                p(r0, a1, depth),
                p(r0, a0, depth),
                p(r1, a0, depth),
                p(r1, a1, depth),
            ],
            0.9,
        );
        m.quad(
            [
                p(r1, a0, 0.0),
                p(r1, a1, 0.0),
                p(r1, a1, depth),
                p(r1, a0, depth),
            ],
            0.9,
        );
        m.quad(
            [
                p(r0, a1, 0.0),
                p(r0, a0, 0.0),
                p(r0, a0, depth),
                p(r0, a1, depth),
            ],
            0.9,
        );
    }
}

/// The filled half-disc of a door in the plane `z`, facing +z.
fn arch_fill(m: &mut MeshBuilder, cx: f32, y: f32, r: f32, z: f32, tile: f32) {
    let n = 12;
    for i in 0..n {
        let (a0, a1) = (PI * i as f32 / n as f32, PI * (i + 1) as f32 / n as f32);
        m.tri(
            [
                v(cx, y, z),
                v(cx + r * a0.cos(), y + r * a0.sin(), z),
                v(cx + r * a1.cos(), y + r * a1.sin(), z),
            ],
            tile,
        );
    }
}

/// The points of an arch opening from the right spring to the left: a round arch of radius `r`
/// (semicircle) or, with `pointed`, an equilateral Gothic arch of span `2 r` (two arcs of radius
/// `2 r` centred on the opposite springs, apex at `spring + r sqrt(3)`).
fn arch_points(cx: f32, spring: f32, r: f32, pointed: bool, n: u32) -> Vec<(f32, f32)> {
    (0..=n)
        .map(|i| {
            if pointed {
                let half = n / 2;
                let j = if i <= half { i } else { n - i };
                let a = PI / 3.0 * j as f32 / half as f32;
                let (x, y) = (cx - r + 2.0 * r * a.cos(), spring + 2.0 * r * a.sin());
                (if i <= half { x } else { 2.0 * cx - x }, y)
            } else {
                let a = PI * i as f32 / n as f32;
                (cx + r * a.cos(), spring + r * a.sin())
            }
        })
        .collect()
}

/// Height of the crown of an opening of radius `r` springing at `spring`.
fn arch_crown(spring: f32, r: f32, pointed: bool) -> f32 {
    spring + if pointed { r * 3.0f32.sqrt() } else { r }
}

/// A wall of `w` by `h` (x, y) with its front face at z = 0 (facing +z) and `t` metres behind it,
/// with an arched hole of radius `r` centred at `cx` that springs at `spring` and is open from the
/// floor; the soffit of the arch runs the whole thickness. The faces above the opening are
/// projected on the wall plane (one texture across all the slivers, so courses run straight
/// through the spandrel) and the soffit is laid out along the arch (v1.23).
#[allow(clippy::too_many_arguments)]
pub(super) fn arched_wall(
    m: &mut MeshBuilder,
    w: f32,
    h: f32,
    t: f32,
    cx: f32,
    r: f32,
    spring: f32,
    tile: f32,
    pointed: bool,
) {
    let (xl, xr) = (cx - r, cx + r);
    m.cuboid(v(0.0, 0.0, -t), v(xl, h, 0.0), tile);
    m.cuboid(v(xr, 0.0, -t), v(w, h, 0.0), tile);
    let pts = arch_points(cx, spring, r, pointed, 16);
    let mut s = 0.0;
    for k in 0..pts.len() - 1 {
        let ((x0, y0), (x1, y1)) = (pts[k], pts[k + 1]);
        let (dx, dy) = (x1 - x0, y1 - y0);
        let (s0, s1) = (s, s + (dx * dx + dy * dy).sqrt());
        s = s1;
        let wall = |x: f32, y: f32| [x / tile, -y / tile];
        // Spandrel above the arc, front and back.
        m.quad_uv(
            [v(x1, y1, 0.0), v(x0, y0, 0.0), v(x0, h, 0.0), v(x1, h, 0.0)],
            Vec3::Z,
            [wall(x1, y1), wall(x0, y0), wall(x0, h), wall(x1, h)],
        );
        m.quad_uv(
            [v(x0, y0, -t), v(x1, y1, -t), v(x1, h, -t), v(x0, h, -t)],
            -Vec3::Z,
            [wall(x0, y0), wall(x1, y1), wall(x1, h), wall(x0, h)],
        );
        // Soffit, facing into the opening.
        let n = v(y0 - y1, x1 - x0, 0.0).normalize_or_zero();
        let tz = t / tile;
        m.quad_uv(
            [v(x1, y1, 0.0), v(x1, y1, -t), v(x0, y0, -t), v(x0, y0, 0.0)],
            n,
            [
                [s1 / tile, 0.0],
                [s1 / tile, tz],
                [s0 / tile, tz],
                [s0 / tile, 0.0],
            ],
        );
    }
    // The straight part of the jambs below the spring is the faces of the two boxes; the top
    // of the spandrel closes the wall.
    m.quad(
        [v(xl, h, 0.0), v(xr, h, 0.0), v(xr, h, -t), v(xl, h, -t)],
        tile,
    );
}

/// Stone tracery filling the head of a pointed opening of radius `r` springing at `spring`, in
/// the middle of a wall `t` thick: a sill and a transom, a central mullion, and an oculus ring
/// of eight stones above the two lancets (v1.23).
fn tracery(m: &mut MeshBuilder, cx: f32, spring: f32, r: f32, t: f32) {
    let z = -t * 0.5;
    let bar =
        |m: &mut MeshBuilder, a: Vec3, b: Vec3, w: f32| m.beam(a, b, w, t * 0.35, Vec3::Z, 1.0);
    let sill = spring - r * 0.9;
    let ring_c = v(cx, spring + r * 0.85, z);
    let ring_r = r * 0.32;
    // Mullion from the sill to the oculus, and the transom and sill bars across the opening.
    bar(m, v(cx, sill, z), v(cx, ring_c.y - ring_r, z), 0.16);
    bar(
        m,
        v(cx - r, spring - r * 0.1, z),
        v(cx + r, spring - r * 0.1, z),
        0.14,
    );
    bar(m, v(cx - r, sill, z), v(cx + r, sill, z), 0.2);
    // The oculus: eight stones round a circle.
    for k in 0..8u32 {
        let (a0, a1) = (TAU_F * k as f32 / 8.0, TAU_F * (k + 1) as f32 / 8.0);
        let p = |a: f32| ring_c + v(a.cos() * ring_r, a.sin() * ring_r, 0.0);
        bar(m, p(a0), p(a1), 0.13);
    }
    // Two lancet heads: bars from the springing of the central mullion to the sides of the head.
    for sx in [-1.0f32, 1.0] {
        bar(
            m,
            v(cx + sx * r * 0.5, spring - r * 0.1, z),
            v(cx + sx * r * 0.5, spring + r * 0.5, z),
            0.12,
        );
        bar(
            m,
            v(cx + sx * r * 0.5, spring + r * 0.5, z),
            v(cx + sx * r * 0.22, ring_c.y - ring_r * 0.2, z),
            0.12,
        );
    }
}

/// A flat disc standing in the xy plane facing +z at `z`.
fn face_disc(m: &mut MeshBuilder, c: Vec3, r: f32, depth: f32) {
    let mut d = MeshBuilder::new();
    d.revolve(
        Vec3::ZERO,
        &[[0.0, 0.0], [r, 0.0], [r, depth], [0.0, depth]],
        32,
        0.5,
    );
    m.append(&d, Quat::from_rotation_x(FRAC_PI_2), c);
}

// ---------------------------------------------------------------------------------------------
// Walls.

struct Look {
    plaster: Surface,
    timber: Surface,
    pattern: Pattern,
    framed: bool,
    stone_ground: bool,
    shutters: bool,
    flowers: bool,
    open_door: bool,
    win: [f32; 3],
    seed: u32,
}

/// The braced infill of a rectangle `x0..x1`, `y0..y1` on a wall facing `n`.
fn infill(t: &mut MeshBuilder, pattern: Pattern, x0: f32, x1: f32, y0: f32, y1: f32, seed: u32) {
    let (w, h) = (x1 - x0, y1 - y0);
    if w < 0.3 || h < 0.3 {
        return;
    }
    let bar = |t: &mut MeshBuilder, a: Vec3, b: Vec3, th: f32| {
        t.beam(a, b, th, 0.1, Vec3::Z, 0.8);
    };
    let z = 0.0;
    let (xm, ym) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
    let flip = hash01(seed, 3) > 0.5;
    match pattern {
        Pattern::Plain => {
            if w > 1.4 {
                t.cuboid(v(xm - 0.07, y0, z - 0.03), v(xm + 0.07, y1, z + 0.07), 0.8);
            }
        }
        Pattern::Cross => {
            bar(t, v(x0, y0, z), v(x1, y1, z), 0.11);
            bar(t, v(x1, y0, z), v(x0, y1, z), 0.11);
        }
        Pattern::Diamond => {
            let (a, b, c, d) = (v(xm, y0, z), v(x1, ym, z), v(xm, y1, z), v(x0, ym, z));
            bar(t, a, b, 0.1);
            bar(t, b, c, 0.1);
            bar(t, c, d, 0.1);
            bar(t, d, a, 0.1);
            bar(
                t,
                v(x0, y0, z),
                v(xm * 0.5 + x0 * 0.5, ym * 0.5 + y0 * 0.5, z),
                0.09,
            );
            bar(
                t,
                v(x1, y1, z),
                v(xm * 0.5 + x1 * 0.5, ym * 0.5 + y1 * 0.5, z),
                0.09,
            );
        }
        Pattern::KBrace => {
            let sx = if flip { x0 } else { x1 };
            let ox = if flip { x1 } else { x0 };
            t.cuboid(v(sx - 0.05, y0, z - 0.03), v(sx + 0.05, y1, z + 0.07), 0.8);
            bar(t, v(sx, ym, z), v(ox, y1, z), 0.1);
            bar(t, v(sx, ym, z), v(ox, y0, z), 0.1);
        }
        Pattern::Herringbone => {
            t.cuboid(v(xm - 0.05, y0, z - 0.03), v(xm + 0.05, y1, z + 0.07), 0.8);
            let n = ((h / 0.55).round() as u32).max(2);
            for i in 0..n {
                let (ya, yb) = (
                    y0 + h * i as f32 / n as f32,
                    y0 + h * (i + 1) as f32 / n as f32,
                );
                let up = i % 2 == 0;
                let (p, q) = if up { (ya, yb) } else { (yb, ya) };
                bar(t, v(xm, p, z), v(x0, q, z), 0.08);
                bar(t, v(xm, p, z), v(x1, q, z), 0.08);
            }
        }
    }
}

/// A part of a house that must not bend when [`warp`] makes the walls crooked: a window with its
/// frame, surrounds, shutters and box, a door, a bay or an oriel. Every vertex inside the box
/// `lo..hi` (house coordinates, before the warp) moves by the one displacement the wall has at
/// `at`, so a frame stays an exact rectangle with level and plumb edges while the plaster round it
/// bulges. Wall vertices that fall inside the box move with it, so the plaster meets the frame
/// flush instead of tilting against it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rigid {
    pub(crate) at: Vec3,
    pub(crate) lo: Vec3,
    pub(crate) hi: Vec3,
}

impl Rigid {
    fn contains(&self, p: Vec3) -> bool {
        let e = Vec3::splat(1e-4);
        p.cmpge(self.lo - e).all() && p.cmple(self.hi + e).all()
    }

    /// The same part rotated about y by `q` and then moved by `by` (right angles keep the box a box).
    fn placed(&self, q: Quat, by: Vec3) -> Self {
        let (a, b) = (q * self.lo, q * self.hi);
        Self {
            at: q * self.at + by,
            lo: a.min(b) + by,
            hi: a.max(b) + by,
        }
    }
}

/// How many vertices each surface had when a part began, to find what it added.
struct Built(std::collections::BTreeMap<Surface, usize>);

impl Built {
    fn start(out: &Parts) -> Self {
        Self(out.0.iter().map(|(s, m)| (*s, m.vertices.len())).collect())
    }

    /// The box round every vertex added since [`Built::start`], following the wall at `at`.
    fn finish(&self, out: &Parts, at: Vec3) -> Rigid {
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for (s, m) in &out.0 {
            for vert in &m.vertices[self.0.get(s).copied().unwrap_or(0)..] {
                let p = Vec3::from(vert.position);
                (lo, hi) = (lo.min(p), hi.max(p));
            }
        }
        Rigid { at, lo, hi }
    }
}

/// One opening in a wall: a window or the door.
struct Slot {
    cx: f32,
    door: bool,
}

/// One wall of one storey: plaster (or stone), the timber frame, windows, the door.
#[allow(clippy::too_many_arguments)]
fn wall_face(
    out: &mut Parts,
    look: &Look,
    len: f32,
    h: f32,
    ground: bool,
    spacing: f32,
    door: Option<f32>,
    tag: u32,
    rigid: &mut Vec<Rigid>,
) -> Vec<Slot> {
    let body = if ground && look.stone_ground {
        Surface::Ashlar
    } else {
        look.plaster
    };
    let n = (((len - 0.8) / spacing).floor() as u32).max(1);
    let door_slot = door.map(|d| ((d * n as f32) as u32).min(n - 1));
    let mut slots = Vec::new();
    for i in 0..n {
        slots.push(Slot {
            cx: len * (i as f32 + 0.5) / n as f32,
            door: door_slot == Some(i) && ground,
        });
    }
    let [ww, wh, sill0] = look.win;
    let sill = if ground { sill0 + 0.15 } else { sill0 };
    let wh = wh.min(h - sill - 0.5);
    // The wall is cut: every window (and the open doorway of the tavern) is a real opening 0.2 m
    // deep, so the light falls into the reveal and the glass sits back behind it.
    let mut gaps: Vec<(f32, f32, f32, f32)> = Vec::new();
    for s in &slots {
        if s.door && look.open_door {
            gaps.push((s.cx - 0.625, s.cx + 0.625, 0.0, 2.7));
        } else if !s.door {
            gaps.push((s.cx - ww * 0.5, s.cx + ww * 0.5, sill, sill + wh));
        }
    }
    {
        let b = out.on(body);
        let mut piece = |xa: f32, xb: f32, ya: f32, yb: f32| {
            if xb - xa > 1e-3 && yb - ya > 1e-3 {
                b.cuboid(v(xa, ya, -0.3), v(xb, yb, 0.0), 1.6);
            }
        };
        let mut x = 0.0;
        for &(g0, g1, y0, y1) in &gaps {
            piece(x, g0, 0.0, h);
            piece(g0, g1, 0.0, y0);
            piece(g0, g1, y1, h);
            x = g1;
        }
        piece(x, len, 0.0, h);
    }
    let timbered = look.framed && !ground;
    let post = 0.17;
    let rail = 0.17;
    let ts = look.timber;
    // Shutter paint: one colour per house; the leaves are slatted (louvres proud of the backing).
    let shutter_paint = match (hash01(look.seed, 61) * 3.0) as u32 {
        0 => Surface::ShutterGreen,
        1 => Surface::ShutterBlue,
        _ => Surface::TimberRed,
    };
    let shutter = |m: &mut MeshBuilder, xa: f32, xb: f32, ya: f32, yb: f32| {
        m.cuboid(v(xa, ya, 0.0), v(xb, yb, 0.04), 0.5);
        let n = (((yb - ya) / 0.11) as u32).max(3);
        for i in 0..n {
            let y = ya + 0.06 + (yb - ya - 0.14) * i as f32 / n as f32;
            m.cuboid(v(xa + 0.04, y, 0.04), v(xb - 0.04, y + 0.045, 0.058), 0.5);
        }
        m.cuboid(v(xa, ya, 0.04), v(xb, ya + 0.05, 0.062), 0.5);
        m.cuboid(v(xa, yb - 0.05, 0.04), v(xb, yb, 0.062), 0.5);
    };
    // One house in three stands on a dressed stone footing; the damp foot of the others is drawn
    // in the wall texture (`texgen::weathered_wall`, v1.25), not as geometry.
    if ground && !look.stone_ground && hash01(look.seed, 150) > 0.66 {
        let d = out.on(Surface::Ashlar);
        let n = ((len / 0.6) as u32).max(1);
        for i in 0..n {
            let (xa, xb) = (len * i as f32 / n as f32, len * (i + 1) as f32 / n as f32);
            let top = 0.3 + 0.45 * hash01(look.seed + tag, 140 + i);
            d.cuboid(v(xa, 0.0, 0.0), v(xb, top, 0.035), 0.9);
        }
    }
    // Columns: (x0, x1) of the clear part of each slot, for the posts and the infill.
    let mut cols: Vec<(f32, f32)> = Vec::new();
    for s in &slots {
        let half = if s.door { 0.85 } else { ww * 0.5 + 0.12 };
        cols.push((s.cx - half, s.cx + half));
    }
    if timbered {
        let t = out.on(ts);
        t.cuboid(v(0.0, 0.0, -0.03), v(post, h, 0.07), 0.8);
        t.cuboid(v(len - post, 0.0, -0.03), v(len, h, 0.07), 0.8);
        t.cuboid(v(0.0, h - rail, -0.03), v(len, h, 0.08), 0.8);
        t.cuboid(v(0.0, 0.0, -0.03), v(len, rail * 0.8, 0.08), 0.8);
        let mut prev = post;
        for (i, (x0, x1)) in cols.iter().enumerate() {
            infill(
                t,
                look.pattern,
                prev,
                *x0,
                rail * 0.8,
                h - rail,
                look.seed + tag + i as u32 * 7,
            );
            t.cuboid(v(*x0 - 0.0, 0.0, -0.03), v(*x0 + 0.1, h, 0.07), 0.8);
            t.cuboid(v(*x1 - 0.1, 0.0, -0.03), v(*x1, h, 0.07), 0.8);
            // Breast panel under the window.
            infill(
                t,
                Pattern::Cross,
                *x0 + 0.1,
                *x1 - 0.1,
                rail * 0.8,
                sill - 0.04,
                look.seed + 9,
            );
            prev = *x1;
        }
        infill(
            t,
            look.pattern,
            prev,
            len - post,
            rail * 0.8,
            h - rail,
            look.seed + tag + 99,
        );
    } else {
        // Plain plaster: a stepped stone cornice under the top edge and corner quoins (v1.32).
        {
            let c = out.on(Surface::Ashlar);
            c.cuboid(v(-0.04, h - 0.3, -0.03), v(len + 0.04, h - 0.2, 0.09), 1.0);
            c.cuboid(v(-0.07, h - 0.2, -0.03), v(len + 0.07, h - 0.04, 0.16), 1.0);
        }
        // Rain from the eave: streaks hanging from the roof edge at a few rafter ends.
        if hash01(look.seed + tag, 160) > 0.4 {
            let d = out.on(Surface::PlasterDamp);
            let n = (len / 1.4) as u32;
            for i in 0..n {
                if hash01(look.seed + tag, 161 + i) < 0.55 {
                    continue;
                }
                let fx = len * (i as f32 + 0.2 + 0.6 * hash01(look.seed + tag, 190 + i)) / n as f32;
                let drop = 0.5 + 1.1 * hash01(look.seed + tag, 220 + i);
                d.cuboid(v(fx, h - 0.2 - drop, 0.0), v(fx + 0.1, h - 0.2, 0.012), 0.5);
            }
        }
        // Quoins: dressed corner stones in courses of 0.4 m, long and short in turn.
        let q = out.on(Surface::Course);
        let courses = (((h - 0.3) / 0.4) as u32).max(1);
        let step = (h - 0.3) / courses as f32;
        for j in 0..courses {
            let (y0, y1) = (step * j as f32, step * (j + 1) as f32 - 0.02);
            let w = if j % 2 == 0 { 0.5 } else { 0.3 };
            dressed_stone(
                q,
                [0.0, y0, -0.03],
                [w, y1, 0.08],
                0.018,
                look.seed + 5000 + 2 * j,
            );
            dressed_stone(
                q,
                [len - w, y0, -0.03],
                [len, y1, 0.08],
                0.018,
                look.seed + 5001 + 2 * j,
            );
        }
    }
    for (k, s) in slots.iter().enumerate() {
        let built = Built::start(out);
        // The point of the wall surface the opening follows: the middle of a window; a door stands
        // on the ground, where the walls do not move, so it follows the foot of its wall.
        let at = v(s.cx, if s.door { 0.0 } else { sill + wh * 0.5 }, 0.0);
        'slot: {
            if s.door {
                let (dw, dh) = (1.25, if look.open_door { 2.7 } else { 2.1 });
                let (x0, x1) = (s.cx - dw * 0.5, s.cx + dw * 0.5);
                let r = dw * 0.5;
                let st = out.on(Surface::Ashlar);
                st.cuboid(v(x0 - 0.18, 0.0, -0.03), v(x0, dh, 0.1), 0.9);
                st.cuboid(v(x1, 0.0, -0.03), v(x1 + 0.18, dh, 0.1), 0.9);
                if look.open_door {
                    st.cuboid(v(x0 - 0.18, dh, -0.03), v(x1 + 0.18, dh + 0.2, 0.12), 0.9);
                    st.cuboid(v(x0 - 0.25, -0.12, 0.0), v(x1 + 0.25, 0.1, 0.55), 0.9);
                    break 'slot;
                }
                // Three door styles (v1.23): an arched stone frame, a timber-framed door with a
                // transom board, and a plank door under a pent canopy.
                let style = (hash01(look.seed + tag, 90) * 3.0) as u32;
                out.on(Surface::Plank)
                    .cuboid(v(x0, 0.0, -0.04), v(x1, dh, 0.03), 0.5);
                // Battens over the planks, a centre joint and two strap hinges.
                {
                    let b = out.on(Surface::Timber);
                    for j in 1..5 {
                        let x = x0 + dw * j as f32 / 5.0;
                        b.cuboid(v(x - 0.02, 0.05, 0.03), v(x + 0.02, dh - 0.05, 0.045), 0.3);
                    }
                    b.cuboid(v(x0 + 0.03, 0.05, 0.03), v(x1 - 0.03, 0.2, 0.05), 0.5);
                    b.cuboid(
                        v(x0 + 0.03, dh - 0.3, 0.03),
                        v(x1 - 0.03, dh - 0.12, 0.05),
                        0.5,
                    );
                }
                {
                    let i = out.on(Surface::Iron);
                    for y in [0.5, dh - 0.5] {
                        i.cuboid(v(x0, y, 0.045), v(x0 + 0.7, y + 0.07, 0.06), 0.2);
                    }
                    i.cuboid(v(x1 - 0.22, 1.0, 0.03), v(x1 - 0.12, 1.12, 0.1), 0.2);
                    i.cuboid(v(x1 - 0.3, 0.95, 0.05), v(x1 - 0.04, 0.99, 0.07), 0.2);
                }
                match style {
                    0 => {
                        arch_fill(out.on(Surface::Plank), s.cx, dh, r, 0.03, 0.5);
                        arch_ring(out.on(Surface::Ashlar), s.cx, dh, r, r + 0.18, 0.1);
                        out.on(Surface::Ashlar).cuboid(
                            v(x0 - 0.25, -0.12, 0.0),
                            v(x1 + 0.25, 0.1, 0.55),
                            0.9,
                        );
                    }
                    1 => {
                        // Proud of the stone jambs by a centimetre: equal depths z-fight.
                        let f = out.on(look.timber);
                        f.cuboid(v(x0 - 0.14, 0.0, -0.05), v(x0, dh + 0.5, 0.11), 0.6);
                        f.cuboid(v(x1, 0.0, -0.05), v(x1 + 0.14, dh + 0.5, 0.11), 0.6);
                        f.cuboid(v(x0 - 0.14, dh, -0.05), v(x1 + 0.14, dh + 0.14, 0.11), 0.6);
                        f.cuboid(
                            v(x0 - 0.14, dh + 0.4, -0.05),
                            v(x1 + 0.14, dh + 0.56, 0.11),
                            0.6,
                        );
                        // A carved transom board (the wall behind is solid, so no glass here).
                        out.on(Surface::Plank).cuboid(
                            v(x0, dh + 0.14, -0.04),
                            v(x1, dh + 0.4, 0.02),
                            0.5,
                        );
                        out.on(Surface::Stone).cuboid(
                            v(x0 - 0.2, -0.12, 0.0),
                            v(x1 + 0.2, 0.1, 0.45),
                            0.9,
                        );
                    }
                    _ => {
                        let a = v(s.cx, dh + 0.55, 0.0);
                        let b = v(s.cx, dh + 0.3, 0.8);
                        out.on(Surface::Tile)
                            .beam(a, b, dw + 0.7, 0.06, Vec3::Y, 1.0);
                        let t = out.on(look.timber);
                        for x in [x0 - 0.2, x1 + 0.2] {
                            t.beam(
                                v(x, dh - 0.2, 0.02),
                                v(x, dh + 0.5, 0.7),
                                0.07,
                                0.07,
                                Vec3::X,
                                0.5,
                            );
                        }
                        out.on(Surface::Stone).cuboid(
                            v(x0 - 0.2, -0.12, 0.0),
                            v(x1 + 0.2, 0.1, 0.6),
                            0.9,
                        );
                    }
                }
                break 'slot;
            }
            let (x0, x1) = (s.cx - ww * 0.5, s.cx + ww * 0.5);
            let (y0, y1) = (sill, sill + wh);
            let frame = if timbered { ts } else { Surface::PlasterCream };
            {
                let f = out.on(frame);
                f.cuboid(v(x0 - 0.1, y0, -0.03), v(x0, y1, 0.07), 0.8);
                f.cuboid(v(x1, y0, -0.03), v(x1 + 0.1, y1, 0.07), 0.8);
                f.cuboid(v(x0 - 0.1, y1, -0.03), v(x1 + 0.1, y1 + 0.12, 0.09), 0.8);
                f.cuboid(v(x0 - 0.14, y0 - 0.08, -0.03), v(x1 + 0.14, y0, 0.15), 0.8);
            }
            // A second step around the frame and a projecting lintel with its cornice on the plain plaster windows (v1.38): the
            // opening reads as cut into a thick wall.
            if !timbered {
                let st = out.on(Surface::Ashlar);
                st.cuboid(
                    v(x0 - 0.2, y0 - 0.02, -0.03),
                    v(x0 - 0.1, y1 + 0.12, 0.035),
                    0.8,
                );
                st.cuboid(
                    v(x1 + 0.1, y0 - 0.02, -0.03),
                    v(x1 + 0.2, y1 + 0.12, 0.035),
                    0.8,
                );
                st.cuboid(
                    v(x0 - 0.2, y1 + 0.12, -0.03),
                    v(x1 + 0.2, y1 + 0.2, 0.12),
                    0.8,
                );
                st.cuboid(
                    v(x0 - 0.26, y1 + 0.2, -0.03),
                    v(x1 + 0.26, y1 + 0.26, 0.18),
                    0.8,
                );
            }
            let lit = hash01(look.seed + tag, 40 + k as u32) > 0.28;
            let glass = if lit {
                Surface::Window
            } else {
                Surface::Ceramic
            };
            out.on(glass).quad(
                [
                    v(x0, y0, -0.2),
                    v(x1, y0, -0.2),
                    v(x1, y1, -0.2),
                    v(x0, y1, -0.2),
                ],
                1.0,
            );
            {
                let bars = out.on(Surface::Timber);
                let (cx, cy) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
                bars.cuboid(v(cx - 0.025, y0, -0.21), v(cx + 0.025, y1, -0.15), 0.5);
                bars.cuboid(v(x0, cy - 0.025, -0.21), v(x1, cy + 0.025, -0.15), 0.5);
            }
            if look.shutters && ww < 1.25 && !lit {
                // A dark window has its shutters closed.
                let sh = out.on(shutter_paint);
                shutter(sh, x0 - 0.04, s.cx - 0.01, y0, y1);
                shutter(sh, s.cx + 0.01, x1 + 0.04, y0, y1);
            } else if look.shutters && ww < 1.25 && hash01(look.seed + tag, 60 + k as u32) > 0.2 {
                let sw = ww * 0.48;
                let sh = out.on(shutter_paint);
                shutter(sh, x0 - 0.1 - sw, x0 - 0.1, y0, y1);
                shutter(sh, x1 + 0.1, x1 + 0.1 + sw, y0, y1);
            }
            // Rain streaks under the sill of a plastered wall.
            if !timbered && hash01(look.seed + tag, 120 + k as u32) > 0.45 {
                let d = out.on(Surface::PlasterDamp);
                for (i, fx) in [x0 + 0.1, x1 - 0.2].into_iter().enumerate() {
                    let len = 0.5 + 0.8 * hash01(look.seed + tag, 130 + 2 * k as u32 + i as u32);
                    d.cuboid(
                        v(fx, (y0 - 0.1 - len).max(0.2), 0.0),
                        v(fx + 0.09, y0 - 0.1, 0.012),
                        0.5,
                    );
                }
            }
            if look.flowers && hash01(look.seed + tag, 80 + k as u32) > 0.4 {
                out.on(Surface::Timber).cuboid(
                    v(x0 - 0.06, y0 - 0.3, 0.0),
                    v(x1 + 0.06, y0 - 0.04, 0.3),
                    0.5,
                );
                // Foliage and blooms are real shapes (v1.44, ADR-0157): a mound of alpha-cut leaf
                // cards over the box, leaves trailing over its front lip, and petal-card blooms.
                let ww = x1 - x0 + 0.04;
                let (cx, sd) = ((x0 + x1) * 0.5, look.seed + 700 + k as u32);
                let cards = (ww * 160.0) as u32;
                out.on(Surface::Bark).cuboid(
                    v(x0 - 0.02, y0 - 0.07, 0.04),
                    v(x1 + 0.02, y0 + 0.03, 0.28),
                    0.5,
                );
                let foliage = out.on(Surface::LeafCard);
                structures::leaf_clump(
                    foliage,
                    v(cx, y0 + 0.06, 0.16),
                    v(ww * 0.5, 0.17, 0.12),
                    cards,
                    0.11,
                    sd,
                );
                structures::trailing_leaves(
                    foliage,
                    v(x0 - 0.02, y0 - 0.05, 0.31),
                    v(x1 + 0.02, y0 - 0.05, 0.31),
                    Vec3::Z,
                    0.4,
                    (ww * 14.0) as u32,
                    sd + 1,
                );
                let fl = out.on(Surface::Flower);
                let blooms = (ww * 8.0) as u32;
                for j in 0..blooms {
                    let r = |q: u32| hash01(sd + 50, j * 7 + q);
                    let fx = x0 + (x1 - x0) * (j as f32 + 0.5 + 0.4 * (r(0) - 0.5)) / blooms as f32;
                    let f = v(fx, y0 + 0.17 + 0.09 * r(1), 0.1 + 0.15 * r(2));
                    let n = v(r(3) - 0.5, 1.0, r(4) * 0.8 - 0.1).normalize();
                    structures::bloom(fl, f, n, 0.055 + 0.03 * r(5));
                }
            }
        }
        rigid.push(built.finish(out, at));
    }
    slots
}

/// A dressed stone from `lo` to `hi` whose four edges along z are chamfered by `bevel` (its front
/// face is an octagon with a slanted rim that catches the light), with its own piece of the
/// stone texture chosen by `seed` (v1.44, ADR-0157).
fn dressed_stone(m: &mut MeshBuilder, lo: [f32; 3], hi: [f32; 3], bevel: f32, seed: u32) {
    let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
    let b = bevel.min(w * 0.4).min(h * 0.4);
    let mut tmp = MeshBuilder::new();
    tmp.extrude(
        &[
            [b, 0.0],
            [w - b, 0.0],
            [w, b],
            [w, h - b],
            [w - b, h],
            [b, h],
            [0.0, h - b],
            [0.0, b],
        ],
        lo[2],
        hi[2],
        1.0,
    );
    let (ou, ov) = (hash01(seed, 1), hash01(seed, 2));
    for vx in &mut tmp.vertices {
        vx.uv = [vx.uv[0] + ou, vx.uv[1] + ov];
    }
    m.append_at(&tmp, v(lo[0], lo[1], 0.0));
}

/// The base course of a house of `w` by `d` metres: a core 2.5 cm proud of the wall and below it,
/// and two courses of ashlar stones 0.3 to 0.75 m long, 3.5 to 7.5 cm deep, with chamfered edges
/// and a 2 cm joint, each with its own piece of the stone texture.
fn plinth(out: &mut Parts, w: f32, d: f32, seed: u32) {
    let (hw, hd, inset) = (w * 0.5, d * 0.5, 0.025);
    out.on(Surface::Stone).cuboid(
        v(-hw - inset, -1.2, -hd - inset),
        v(hw + inset, 0.27, hd + inset),
        0.9,
    );
    // (outward direction, rotation about y, start along the run, run length, fixed offset)
    let sides: [(Quat, f32, f32, bool, f32); 4] = [
        (
            Quat::from_rotation_y(-FRAC_PI_2),
            -hw - 2.0 * inset - 0.1,
            w + 2.0 * (inset + 0.1),
            true,
            hd + inset,
        ),
        (
            Quat::from_rotation_y(FRAC_PI_2),
            -hw - 2.0 * inset - 0.1,
            w + 2.0 * (inset + 0.1),
            true,
            -hd - inset,
        ),
        (
            Quat::IDENTITY,
            -hd - inset,
            d + 2.0 * inset,
            false,
            hw + inset,
        ),
        (
            Quat::from_rotation_y(PI),
            -hd - inset,
            d + 2.0 * inset,
            false,
            -hw - inset,
        ),
    ];
    let courses = [(-0.04f32, 0.115f32), (0.125, 0.27)];
    let mut k = 0u32;
    for (side, (rot, start, run, along_x, off)) in sides.into_iter().enumerate() {
        for (c, (y0, y1)) in courses.into_iter().enumerate() {
            // A running bond: every second course starts half a stone in.
            let mut at = start - 0.3 * (c as f32) * hash01(seed + side as u32, 3000 + c as u32);
            while at < start + run {
                let kk = k;
                let r = |j: u32| hash01(seed.wrapping_add(8800), kk * 9 + j);
                k += 1;
                let len = 0.3 + 0.45 * r(0);
                let l = len.min(start + run - at).max(0.12);
                let depth = 0.035 + 0.04 * r(1);
                let (hh, bevel) = (y1 - y0 - 0.02 * r(2), 0.012 + 0.008 * r(3));
                let b = depth;
                let mut tmp = MeshBuilder::new();
                tmp.extrude(
                    &[
                        [0.0, 0.0],
                        [b - bevel, 0.0],
                        [b, bevel],
                        [b, hh - bevel],
                        [b - bevel, hh],
                        [0.0, hh],
                    ],
                    0.0,
                    l - 0.02,
                    0.9,
                );
                let (ou, ov) = (r(4), r(5));
                for vx in &mut tmp.vertices {
                    vx.uv = [vx.uv[0] + ou, vx.uv[1] + ov];
                }
                // Where the stone's local origin goes so that it spans `at..at + l` along the run.
                let pos = match (side, along_x) {
                    (0, true) => v(at + l, y0, off),
                    (1, true) => v(at, y0, off),
                    (2, false) => v(off, y0, at),
                    _ => v(off, y0, at + l),
                };
                out.on(Surface::Course).append(&tmp, rot, pos);
                at += len;
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Roofs.

#[allow(clippy::too_many_arguments)]
pub(crate) struct RoofSpec {
    pub(crate) shape: RoofShape,
    /// Length along the ridge (x) of the walls.
    pub(crate) w: f32,
    /// Span across the ridge (z) of the walls.
    pub(crate) d: f32,
    pub(crate) y: f32,
    pub(crate) pitch: f32,
    pub(crate) surface: Surface,
    pub(crate) plaster: Surface,
    pub(crate) timber: Surface,
    pub(crate) chimney: Option<f32>,
    pub(crate) dormers: u32,
    pub(crate) zwerch: Option<f32>,
    pub(crate) seed: u32,
    pub(crate) gable_window: bool,
    /// Overhang past the eave walls.
    pub(crate) eave: f32,
}

/// A roof with the ridge along x and its eaves at z = +-d/2, walls ending at height `y`.
pub(crate) fn roof(out: &mut Parts, s: &RoofSpec) {
    let th = if s.surface == Surface::Thatch {
        0.36
    } else {
        0.16
    };
    let (oe, og) = (s.eave, s.eave * 0.7);
    let hd = s.d * 0.5 + oe;
    let top_wall = s.y + th;
    let y_eave = top_wall - s.pitch * oe;
    let ridge = top_wall + s.pitch * s.d * 0.5;
    let rl_hip = match s.shape {
        RoofShape::Gable => 0.0,
        RoofShape::Hip => (s.w * 0.5 - s.d * 0.5).max(0.0),
        RoofShape::HalfHip => (s.w * 0.5 - s.d * 0.22).max(0.0),
    };
    let tile = 1.6;
    let courses = s.surface != Surface::Thatch;
    let wall_top_y = |z: f32| top_wall + (s.d * 0.5 - z.abs()) * s.pitch;
    {
        let m = out.on(s.surface);
        if s.shape == RoofShape::Gable {
            let hl = s.w * 0.5 + og;
            {
                let b = &mut *m;
                slab_with(
                    b,
                    &[
                        v(-hl, y_eave, hd),
                        v(hl, y_eave, hd),
                        v(hl, ridge, 0.0),
                        v(-hl, ridge, 0.0),
                    ],
                    th,
                    tile,
                    courses,
                );
                // The far slope ends 4 mm short, so the end faces of the two slabs (which overlap
                // under the ridge) do not share a plane.
                let hf = hl - 0.004;
                slab_with(
                    b,
                    &[
                        v(hf, y_eave, -hd),
                        v(-hf, y_eave, -hd),
                        v(-hf, ridge, 0.0),
                        v(hf, ridge, 0.0),
                    ],
                    th,
                    tile,
                    courses,
                );
                // Ridge cap.
                // The ridge cap runs 3 cm past the end faces of the slopes.
                b.beam(
                    v(-hl - 0.03, ridge + 0.04, 0.0),
                    v(hl + 0.03, ridge + 0.04, 0.0),
                    0.32,
                    0.22,
                    Vec3::Y,
                    0.6,
                );
            }
        } else {
            let xe = s.w * 0.5 + oe;
            let rl = rl_hip;
            let b = &mut *m;
            slab_with(
                b,
                &[
                    v(-xe, y_eave, hd),
                    v(xe, y_eave, hd),
                    v(rl, ridge, 0.0),
                    v(-rl, ridge, 0.0),
                ],
                th,
                tile,
                courses,
            );
            slab_with(
                b,
                &[
                    v(xe, y_eave, -hd),
                    v(-xe, y_eave, -hd),
                    v(-rl, ridge, 0.0),
                    v(rl, ridge, 0.0),
                ],
                th,
                tile,
                courses,
            );
            slab_with(
                b,
                &[v(xe, y_eave, hd), v(xe, y_eave, -hd), v(rl, ridge, 0.0)],
                th,
                tile,
                courses,
            );
            slab_with(
                b,
                &[v(-xe, y_eave, -hd), v(-xe, y_eave, hd), v(-rl, ridge, 0.0)],
                th,
                tile,
                courses,
            );
            if rl > 0.1 {
                b.beam(
                    v(-rl, ridge + 0.04, 0.0),
                    v(rl, ridge + 0.04, 0.0),
                    0.3,
                    0.2,
                    Vec3::Y,
                    0.6,
                );
            }
        }
    }
    // Rafter tails: the ends of the rafters under the eaves, every 0.7 m on both long sides.
    {
        let half = if s.shape == RoofShape::Gable {
            s.w * 0.5 + og
        } else {
            s.w * 0.5 + oe
        };
        let n = ((2.0 * half - 0.4) / 0.7).round().max(2.0) as u32;
        let t = out.on(Surface::Timber);
        for i in 0..=n {
            let x = -half + 0.2 + (2.0 * half - 0.4) * i as f32 / n as f32;
            for sz in [-1.0f32, 1.0] {
                // 6 mm under the roof's own underside, which they would otherwise share.
                t.beam(
                    v(x, y_eave - th - 0.006, sz * hd),
                    v(x, y_eave - th - 0.006 + s.pitch * 0.5, sz * (hd - 0.5)),
                    0.09,
                    0.1,
                    Vec3::X,
                    0.5,
                );
            }
        }
    }
    // Fascia boards along the eaves and, on a gable, bargeboards along both rakes: real timber
    // standing proud of the roofing, so the edge of the roof has a thickness (v1.38).
    if s.surface != Surface::Thatch {
        let t = out.on(Surface::Timber);
        let half = if s.shape == RoofShape::Gable {
            s.w * 0.5 + og
        } else {
            s.w * 0.5 + oe
        };
        let (fy0, fy1) = (y_eave - th - 0.05, y_eave + COURSE_RISE + 0.03);
        for sz in [-1.0f32, 1.0] {
            let (za, zb) = (sz * hd, sz * (hd + 0.04));
            t.cuboid(v(-half, fy0, za.min(zb)), v(half, fy1, za.max(zb)), 0.6);
        }
        for sx in [-1.0f32, 1.0] {
            if s.shape == RoofShape::Gable {
                for (n, sz) in [-1.0f32, 1.0].into_iter().enumerate() {
                    // The two rakes cross at the ridge: the second stands 5 mm further out. 2.1 cm is the
                    // offset whose faces (6 cm board) clear, by 2.5 mm, the fascia and every member of
                    // the gable truss when the roof has no overhang (audit COPLANAR).
                    let x = sx * (half + 0.021 + 0.005 * n as f32);
                    t.beam(
                        v(x, y_eave - 0.04, sz * hd),
                        v(x, ridge - 0.04, 0.0),
                        0.24,
                        0.06,
                        Vec3::X,
                        0.6,
                    );
                }
            } else {
                let (xa, xb) = (sx * half, sx * (half + 0.04));
                t.cuboid(v(xa.min(xb), fy0, -hd), v(xa.max(xb), fy1, hd), 0.6);
            }
        }
    }
    // Gable walls with a timber truss and a window.
    if s.shape == RoofShape::Gable {
        let apex_h = s.d * 0.5 * s.pitch;
        for sx in [-1.0f32, 1.0] {
            let x = sx * s.w * 0.5;
            let (a, b) = (v(x, s.y, s.d * 0.5), v(x, s.y, -s.d * 0.5));
            let apex = v(x, s.y + apex_h, 0.0);
            if sx > 0.0 {
                out.on(s.plaster).tri([a, b, apex], 1.6);
            } else {
                out.on(s.plaster).tri([b, a, apex], 1.6);
            }
            let xf = x + sx * 0.03;
            let t = out.on(s.timber);
            // Every member of the truss stands a little further out than the last (6 mm), so no
            // two of them share a plane where they cross (z-fighting, audit COPLANAR).
            let beam = |t: &mut MeshBuilder, k: u32, p: Vec3, q: Vec3, w: f32| {
                let o = Vec3::new(sx * (0.025 + 0.006 * k as f32), 0.0, 0.0);
                t.beam(p + o, q + o, w, 0.1, Vec3::X, 0.8);
            };
            beam(
                t,
                0,
                v(xf, s.y + 0.08, s.d * 0.5),
                v(xf, s.y + 0.08, -s.d * 0.5),
                0.17,
            );
            beam(t, 1, v(xf, s.y, 0.0), v(xf, s.y + apex_h, 0.0), 0.15);
            for (n, k) in [0.34f32, 0.68].into_iter().enumerate() {
                let hz = s.d * 0.5 * (1.0 - k);
                beam(
                    t,
                    2 + n as u32,
                    v(xf, s.y + apex_h * k, hz),
                    v(xf, s.y + apex_h * k, -hz),
                    0.12,
                );
            }
            for (n, sz) in [-1.0f32, 1.0].into_iter().enumerate() {
                // Raking boards along the slopes and struts to the king post.
                beam(
                    t,
                    4 + n as u32,
                    v(xf, s.y, sz * s.d * 0.5),
                    v(xf, s.y + apex_h, 0.0),
                    0.16,
                );
                beam(
                    t,
                    6 + n as u32,
                    v(xf, s.y + apex_h * 0.34, sz * s.d * 0.5 * 0.66),
                    v(xf, s.y + apex_h * 0.68, sz * 0.0),
                    0.1,
                );
            }
            if s.gable_window {
                let (wy, ww, wh) = (s.y + apex_h * 0.38, 0.55, 0.85);
                let _ = ww;
                let g = if hash01(s.seed, 700 + (sx > 0.0) as u32) > 0.3 {
                    Surface::Window
                } else {
                    Surface::Ceramic
                };
                let xg = x + sx * 0.03;
                out.on(g).quad(
                    if sx > 0.0 {
                        [
                            v(xg, wy, 0.4),
                            v(xg, wy, -0.4),
                            v(xg, wy + wh, -0.4),
                            v(xg, wy + wh, 0.4),
                        ]
                    } else {
                        [
                            v(xg, wy, -0.4),
                            v(xg, wy, 0.4),
                            v(xg, wy + wh, 0.4),
                            v(xg, wy + wh, -0.4),
                        ]
                    },
                    1.0,
                );
                let t = out.on(s.timber);
                for z in [-0.46f32, 0.4] {
                    t.cuboid(
                        v(x - sx * 0.01, wy - 0.04, z),
                        v(x + sx * 0.12, wy + wh + 0.08, z + 0.06),
                        0.4,
                    );
                }
                // The sill and the head are wider than the posts and stand at their own depths, so
                // no two of them share a plane.
                t.cuboid(
                    v(x - sx * 0.02, wy - 0.08, -0.5),
                    v(x + sx * 0.18, wy, 0.5),
                    0.4,
                );
                t.cuboid(
                    v(x - sx * 0.03, wy + wh, -0.49),
                    v(x + sx * 0.13, wy + wh + 0.1, 0.49),
                    0.4,
                );
            }
        }
    }
    // Dormers on the front slope.
    for i in 0..s.dormers {
        let n = s.dormers as f32;
        let xc = (i as f32 + 0.5) / n * (s.w - 3.0) - (s.w - 3.0) * 0.5;
        let zf = s.d * 0.5 * 0.5;
        let ys = wall_top_y(zf);
        out.on(s.plaster).cuboid(
            v(xc - 0.62, ys - 0.1, zf - 1.8),
            v(xc + 0.62, ys + 1.25, zf),
            2.0,
        );
        // Its back end stops inside the main roof, clear of the plane of the ridge tiles.
        out.on(Surface::Timber).cuboid(
            v(xc - 0.7, ys + 1.2, zf - 1.62),
            v(xc + 0.7, ys + 1.32, zf + 0.12),
            0.5,
        );
        let kind = hash01(s.seed, 520 + i);
        if kind > 0.72 {
            // A shed dormer: one slope falling to the front.
            slab(
                out.on(s.surface),
                &[
                    v(xc - 0.8, ys + 1.12, zf + 0.3),
                    v(xc + 0.8, ys + 1.12, zf + 0.3),
                    v(xc + 0.8, ys + 1.5, zf - 1.8),
                    v(xc - 0.8, ys + 1.5, zf - 1.8),
                ],
                0.1,
                0.9,
            );
        } else if kind > 0.4 {
            // A hipped dormer (v1.39): three slopes meeting in a short ridge.
            let y = ys + 1.3;
            let (fl, fr) = (v(xc - 0.8, y, zf + 0.3), v(xc + 0.8, y, zf + 0.3));
            let (bl, br) = (v(xc - 0.8, y, zf - 1.8), v(xc + 0.8, y, zf - 1.8));
            let (rf, rb) = (v(xc, ys + 2.05, zf - 0.2), v(xc, ys + 2.05, zf - 1.4));
            let r = out.on(s.surface);
            r.quad([bl, fl, rf, rb], 0.9);
            r.quad([fr, br, rb, rf], 0.9);
            r.tri([fl, fr, rf], 0.9);
            r.tri([br, bl, rb], 0.9);
        } else {
            out.on(s.surface).extrude(
                &[[xc - 0.8, ys + 1.3], [xc + 0.8, ys + 1.3], [xc, ys + 2.1]],
                zf - 1.8,
                zf + 0.3,
                0.9,
            );
        }
        let g = if hash01(s.seed, 500 + i) > 0.3 {
            Surface::Window
        } else {
            Surface::Ceramic
        };
        out.on(g).quad(
            [
                v(xc - 0.4, ys + 0.2, zf + 0.02),
                v(xc + 0.4, ys + 0.2, zf + 0.02),
                v(xc + 0.4, ys + 1.1, zf + 0.02),
                v(xc - 0.4, ys + 1.1, zf + 0.02),
            ],
            1.0,
        );
        let t = out.on(Surface::Timber);
        for x in [xc - 0.46, xc + 0.4] {
            t.cuboid(v(x, ys + 0.12, zf), v(x + 0.06, ys + 1.18, zf + 0.08), 0.4);
        }
        // The head stands 1.5 cm proud of the posts and rises 2 cm above them: no shared planes.
        t.cuboid(
            v(xc - 0.48, ys + 1.1, zf),
            v(xc + 0.48, ys + 1.2, zf + 0.095),
            0.4,
        );
        t.cuboid(
            v(xc - 0.5, ys + 0.1, zf),
            v(xc + 0.5, ys + 0.2, zf + 0.12),
            0.4,
        );
    }
    if let Some(xc) = s.zwerch.filter(|_| s.shape == RoofShape::Gable) {
        zwerchhaus(out, s, xc, y_eave, top_wall, hd);
    }
    if let Some(cx) = s.chimney {
        let hi = ridge + 1.3;
        let zc = 0.0;
        let _ = zc;
        // Stone or brick, one stack or a pair joined by a cap.
        let mat = if hash01(s.seed, 710) > 0.5 {
            Surface::Brick
        } else {
            Surface::Stone
        };
        let pair = hash01(s.seed, 711) > 0.7;
        let stacks: &[f32] = if pair { &[-0.5, 0.5] } else { &[0.0] };
        let hw = if pair { 0.24 } else { 0.34 };
        let stack_x = |dx: &f32| (cx + dx).clamp(-s.w * 0.5 + 0.6, s.w * 0.5 - 0.6);
        // Courses of masonry (v1.45); the flue end is soot, with a tongue down the front.
        let course = if mat == Surface::Brick { 0.075 } else { 0.2 };
        let (mut shaft, mut black) = (MeshBuilder::new(), MeshBuilder::new());
        // The top of a course must not lie in the plane of the ridge cap's top (ridge + 0.15, audit
        // COPLANAR): move the foot half a course if it would.
        let mut y_foot = s.y - 0.5 - 0.1 * hash01(s.seed, 712);
        let phase = ((ridge + 0.15 - y_foot) / course).rem_euclid(1.0) * course;
        if phase < 0.005 || course - phase < 0.005 {
            y_foot -= 0.5 * course;
        }
        for (k, dx) in stacks.iter().enumerate() {
            let c = stack_x(dx);
            structures::masonry_shaft(
                &mut shaft,
                &mut black,
                v(c, 0.0, 0.0),
                hw,
                (y_foot, hi, hi - 0.45),
                course,
                s.seed.wrapping_add(k as u32 * 77),
            );
            black.cuboid(
                v(c - 0.1, hi - 1.3, hw),
                v(c + 0.1, hi - 0.45, hw + 0.012),
                0.5,
            );
            // A corbel under the cap and the cap itself, then the flue.
            shaft.cuboid(
                v(c - hw - 0.04, hi - 0.06, -hw - 0.04),
                v(c + hw + 0.04, hi, hw + 0.04),
                0.8,
            );
            shaft.cuboid(
                v(c - hw - 0.1, hi, -hw - 0.1),
                v(c + hw + 0.1, hi + 0.14, hw + 0.1),
                0.8,
            );
            shaft.cuboid(
                v(c - 0.17, hi + 0.14, -0.17),
                v(c + 0.17, hi + 0.5, 0.17),
                0.8,
            );
        }
        out.on(mat).append_at(&shaft, Vec3::ZERO);
        out.on(Surface::Soot).append_at(&black, Vec3::ZERO);
    }
}

/// A Zwerchhaus (v1.40): a gabled wall dormer whose front stands on the eave line. A plaster
/// block 1.9 m wide rises 2 m from the eave, under a gable of the main pitch whose ridge runs back
/// until the main slope has risen to it; the front carries a timber-framed window on a corbelled
/// sill. Left out where the main roof is too low or too shallow to meet its ridge.
fn zwerchhaus(out: &mut Parts, s: &RoofSpec, xc: f32, y_eave: f32, top_wall: f32, hd: f32) {
    let hw = 0.95;
    let zf = hd - 0.02;
    let y0 = y_eave - 0.1;
    let ys = y0 + 2.0;
    let ya = ys + s.pitch * hw;
    let zb = s.d * 0.5 - (ya - top_wall) / s.pitch;
    if zb < 0.6 || zb > zf - 1.0 {
        return;
    }
    out.on(s.plaster)
        .cuboid(v(xc - hw, y0, zb), v(xc + hw, ys, zf), 1.0);
    let base = ya - s.pitch * (hw + 0.15);
    out.on(s.surface).extrude(
        &[[xc - hw - 0.15, base], [xc + hw + 0.15, base], [xc, ya]],
        zb,
        zf + 0.1,
        0.9,
    );
    // The sill and the corbels under the front, and a tie across the gable.
    let t = out.on(s.timber);
    t.cuboid(
        v(xc - hw - 0.1, y0 - 0.14, zf - 0.5),
        v(xc + hw + 0.1, y0, zf + 0.12),
        0.6,
    );
    for x in [xc - hw + 0.1, xc + hw - 0.3] {
        t.cuboid(
            v(x, y0 - 0.5, zf - 0.1),
            v(x + 0.2, y0 - 0.14, zf + 0.1),
            0.6,
        );
    }
    t.cuboid(
        v(xc - hw, ys - 0.1, zf),
        v(xc + hw, ys + 0.04, zf + 0.1),
        0.6,
    );
    // The window in its frame.
    let (y1, y2) = (y0 + 0.5, ys - 0.45);
    let g = if hash01(s.seed, 730) > 0.3 {
        Surface::Window
    } else {
        Surface::Ceramic
    };
    out.on(g).quad(
        [
            v(xc - 0.55, y1, zf + 0.02),
            v(xc + 0.55, y1, zf + 0.02),
            v(xc + 0.55, y2, zf + 0.02),
            v(xc - 0.55, y2, zf + 0.02),
        ],
        1.0,
    );
    let t = out.on(s.timber);
    for x in [xc - 0.62, xc + 0.55] {
        t.cuboid(v(x, y1 - 0.06, zf), v(x + 0.07, y2 + 0.08, zf + 0.09), 0.4);
    }
    t.cuboid(v(xc - 0.62, y2, zf), v(xc + 0.62, y2 + 0.1, zf + 0.09), 0.4);
    t.cuboid(v(xc - 0.66, y1 - 0.1, zf), v(xc + 0.66, y1, zf + 0.14), 0.4);
    t.cuboid(v(xc - 0.03, y1, zf), v(xc + 0.03, y2, zf + 0.08), 0.4);
}

// ---------------------------------------------------------------------------------------------
// The house.

/// A town house and the points where its lanterns glow (house coordinates).
///
/// With a cross-wing the main body steps back behind a gabled front volume; a lean-to shed leans
/// against the back; then the whole house is warped as one (v1.24).
#[must_use]
pub fn townhouse(spec: &TownSpec) -> (Parts, Vec<Vec3>) {
    let plain = TownSpec {
        wing: None,
        shed: false,
        ..spec.clone()
    };
    let (mut out, lamps, rigid) = if let Some(side) = spec.wing {
        let (proj, ww) = (WING_OUT, spec.width * 0.4);
        let main = TownSpec {
            depth: spec.depth - proj,
            ..plain.clone()
        };
        let (mut parts, mut lamps, mut rigid) = townhouse_body(&main);
        let shift = v(0.0, 0.0, -proj * 0.5);
        rigid = rigid
            .iter()
            .map(|r| r.placed(Quat::IDENTITY, shift))
            .collect();
        let mut moved = Parts::new();
        moved.place_at(&parts, shift);
        parts = moved;
        for l in &mut lamps {
            *l += shift;
        }
        let wd = proj + 2.8;
        let wing = TownSpec {
            width: ww,
            depth: wd,
            jetty: 0.0,
            gable_front: true,
            roof: RoofShape::Gable,
            door: None,
            sign: false,
            chimney: None,
            dormers: 0,
            oriel: None,
            bay: None,
            turret: None,
            balcony: false,
            drainpipe: false,
            skew: 0.0,
            seed: spec.seed.wrapping_add(77),
            ..plain.clone()
        };
        let (w, _, wing_rigid) = townhouse_body(&wing);
        let at = v(
            side as f32 * (spec.width * 0.5 - ww * 0.5),
            0.0,
            spec.depth * 0.5 - wd * 0.5,
        );
        parts.place_at(&w, at);
        rigid.extend(wing_rigid.iter().map(|r| r.placed(Quat::IDENTITY, at)));
        (parts, lamps, rigid)
    } else {
        townhouse_body(&plain)
    };
    if spec.shed {
        shed(&mut out, spec);
    }
    warp(&mut out, spec, &rigid);
    (out, lamps)
}

/// A lean-to against the back wall: plank walls, a roof falling away from the house.
fn shed(out: &mut Parts, spec: &TownSpec) {
    let h = |k: u32| hash01(spec.seed, 800 + k);
    let (w, d) = (spec.width, spec.depth);
    let sw = (w * (0.4 + 0.3 * h(1))).clamp(2.2, 5.0);
    let cx = (h(2) - 0.5) * (w - sw - 0.8);
    let (x0, x1) = (cx - sw * 0.5, cx + sw * 0.5);
    let z0 = -d * 0.5;
    let z1 = z0 - (1.7 + 0.8 * h(3));
    let (hi, lo) = (
        (spec.ground - 0.55).min(2.7),
        (spec.ground - 0.55).min(2.7) - 0.75,
    );
    let p = out.on(Surface::Plank);
    p.cuboid(v(x0, 0.0, z1), v(x1, lo, z1 + 0.06), 0.6);
    for xs in [x0, x1] {
        // A side wall: a trapezoid, both faces.
        let q = [v(xs, 0.0, z1), v(xs, 0.0, z0), v(xs, hi, z0), v(xs, lo, z1)];
        super::clutter::two_sided(p, q, 0.6);
    }
    let t = out.on(Surface::Timber);
    for (x, z) in [(x0, z1), (x1 - 0.08, z1)] {
        t.cuboid(v(x, 0.0, z), v(x + 0.08, lo + 0.1, z + 0.08), 0.3);
    }
    let roofing = if spec.roofing == Surface::Thatch {
        Surface::Thatch
    } else {
        Surface::Tile
    };
    slab(
        out.on(roofing),
        &[
            v(x0 - 0.2, lo + 0.12, z1 - 0.3),
            v(x1 + 0.2, lo + 0.12, z1 - 0.3),
            v(x1 + 0.2, hi + 0.12, z0 + 0.05),
            v(x0 - 0.2, hi + 0.12, z0 + 0.05),
        ],
        0.12,
        1.2,
    );
}

fn townhouse_body(spec: &TownSpec) -> (Parts, Vec<Vec3>, Vec<Rigid>) {
    let mut out = Parts::new();
    let mut lamps = Vec::new();
    let mut rigid = Vec::new();
    let look = Look {
        plaster: spec.plaster,
        timber: spec.timber,
        pattern: spec.pattern,
        framed: spec.framed,
        stone_ground: spec.stone_ground,
        shutters: spec.shutters,
        flowers: spec.flower_boxes,
        open_door: spec.open_door,
        win: [0.9, 1.3, 0.85],
        seed: spec.seed,
    };
    let (w, d) = (spec.width, spec.depth);
    let mut front_z = d * 0.5;
    let mut door_cx = None;
    let mut y0 = 0.0;
    let mut first_up = None;
    for k in 0..spec.floors {
        let h = if k == 0 { spec.ground } else { spec.storey };
        let over = if k > 0 { spec.jetty } else { 0.0 };
        let dk = d + 2.0 * over;
        let zk = dk * 0.5;
        let mut p = Parts::new();
        let walls: [(f32, f32, Vec3, f32, bool); 4] = [
            (w, 0.0, v(-w * 0.5, y0, zk), 1.9, true),
            (dk, FRAC_PI_2, v(w * 0.5, y0, zk), 3.0, false),
            (w, PI, v(w * 0.5, y0, -zk), 2.6, false),
            (dk, -FRAC_PI_2, v(-w * 0.5, y0, -zk), 3.0, false),
        ];
        for (i, (len, yaw, at, spacing, front)) in walls.into_iter().enumerate() {
            p.0.clear();
            let mut local = Vec::new();
            let door = if front && k == 0 { spec.door } else { None };
            let slots = wall_face(
                &mut p,
                &look,
                len,
                h,
                k == 0,
                spacing,
                door,
                k * 8 + i as u32,
                &mut local,
            );
            if front && k == 0 {
                door_cx = slots.iter().find(|s| s.door).map(|s| s.cx - w * 0.5);
            }
            let q = Quat::from_rotation_y(yaw);
            rigid.extend(local.iter().map(|r| r.placed(q, at)));
            out.place(&p, q, at);
        }
        if k > 0 {
            // Floor slab edge, joist ends and knee braces under the overhang.
            let t = out.on(spec.timber);
            let zprev = front_z;
            for s in [-1.0f32, 1.0] {
                let (za, zb) = (s * zprev, s * zk);
                let (zlo, zhi) = (za.min(zb), za.max(zb));
                t.cuboid(v(-w * 0.5, y0 - 0.3, zlo - 0.0), v(w * 0.5, y0, zhi), 0.8);
                if over > 0.05 {
                    let n = (w / 1.6).round().max(1.0) as u32;
                    for i in 0..=n {
                        let x = -w * 0.5 + 0.25 + (w - 0.5) * i as f32 / n as f32;
                        t.beam(
                            v(x, y0 - 0.9, za),
                            v(x, y0 - 0.3, zb),
                            0.14,
                            0.13,
                            Vec3::X,
                            0.8,
                        );
                    }
                }
            }
            if first_up.is_none() {
                first_up = Some((y0, zk));
            }
        }
        front_z = zk;
        y0 += h;
    }
    // Plinth: a recessed core and two courses of single chamfered stones standing proud of it
    // by different amounts, so the mortar lines are real grooves (v1.44, ADR-0157).
    plinth(&mut out, w, d, spec.seed);
    let top = y0;
    // Roof.
    let dk = d + 2.0 * if spec.floors > 1 { spec.jetty } else { 0.0 };
    let (rw, rd) = if spec.gable_front { (dk, w) } else { (w, dk) };
    let rs = RoofSpec {
        shape: spec.roof,
        w: rw,
        d: rd,
        y: top,
        pitch: spec.pitch,
        surface: spec.roofing,
        plaster: spec.plaster,
        timber: spec.timber,
        chimney: spec.chimney,
        dormers: spec.dormers,
        zwerch: spec
            .zwerch
            .filter(|_| !spec.gable_front && spec.wing.is_none()),
        seed: spec.seed,
        gable_window: spec.gable_front,
        eave: spec.eave,
    };
    let mut r = Parts::new();
    roof(&mut r, &rs);
    if spec.gable_front {
        out.place(&r, Quat::from_rotation_y(FRAC_PI_2), Vec3::ZERO);
    } else {
        out.place(&r, Quat::IDENTITY, Vec3::ZERO);
    }
    // Gutter and drainpipe along the front eave.
    if spec.drainpipe {
        let ez = if spec.gable_front {
            0.0
        } else {
            dk * 0.5 + 0.5
        };
        let ey = top - spec.pitch * 0.5 + 0.1;
        if !spec.gable_front {
            let g = out.on(Surface::Iron);
            g.beam(
                v(-w * 0.5 - 0.3, ey, ez),
                v(w * 0.5 + 0.3, ey, ez),
                0.12,
                0.12,
                Vec3::Y,
                0.4,
            );
        }
        let px = w * 0.5 + 0.04;
        out.on(Surface::Iron).cuboid(
            v(px, 0.2, dk * 0.5 + 0.02),
            v(px + 0.1, ey, dk * 0.5 + 0.12),
            0.3,
        );
    }
    // Oriel.
    if let (Some(ox), Some((yu, zf))) = (spec.oriel, first_up) {
        let built = Built::start(&out);
        oriel(&mut out, ox, yu + 0.5, zf, spec);
        rigid.push(built.finish(&out, v(ox, yu + 1.3, zf)));
    }
    // Bay (v1.39).
    if let (Some(bx), Some((yu, zf))) = (spec.bay, first_up) {
        let built = Built::start(&out);
        bay(&mut out, bx, yu, zf, spec);
        rigid.push(built.finish(&out, v(bx, yu + spec.storey * 0.8, zf)));
    }
    // Turret on a front corner.
    if let (Some(side), Some((yu, zf))) = (spec.turret, first_up) {
        turret(
            &mut out,
            side as f32 * (w * 0.5 + 0.05),
            yu + 0.2,
            zf,
            top,
            spec,
        );
    }
    // Balcony.
    if let (true, Some((yu, zf))) = (spec.balcony, first_up) {
        let bx = if spec.oriel.is_some_and(|o| o < 0.0) {
            1.2
        } else {
            -1.2
        };
        balcony(&mut out, bx, yu, zf);
    }
    // Sign and lantern by the door.
    if let (true, Some(dx)) = (spec.sign, door_cx) {
        let (sign, _) = hanging_sign(spec.seed);
        out.place_at(&sign, v(dx + 1.35, 2.7, d * 0.5));
        let (lamp, flame) = hanging_lantern();
        out.place_at(&lamp, v(dx - 1.25, 2.55, d * 0.5));
        lamps.push(v(dx - 1.25, 2.55, d * 0.5) + flame);
    }
    (out, lamps, rigid)
}

/// An old house is not true: it leans a little, its walls bow and pillow and its ridge sags
/// between the gables. A smooth, seeded displacement of every vertex of the finished house (so the
/// beams and tiles move with the wall they sit on); the eaves stay put, the ridge sags most. The
/// [`Rigid`] parts (windows, doors, bays) do not bend: each moves as one piece by the displacement
/// the wall has at its middle, so a window stays an exact, level rectangle in a crooked wall.
pub(crate) fn warp(out: &mut Parts, spec: &TownSpec, rigid: &[Rigid]) {
    let top = spec.wall_top();
    if spec.bulge > 0.0 {
        for (s, m) in &mut out.0 {
            if !is_roofing(*s) {
                // A face that looks toward the middle of the house is an inside; it is not seen.
                subdivide(m, BULGE_CELL, &|c, n| {
                    n.y.abs() < 0.3 && n.x * c.x + n.z * c.z < 0.0
                });
            }
        }
    }
    let h = |k: u32| hash01(spec.seed, 900 + k);
    let (lean_x, lean_z) = ((h(1) - 0.5) * LEAN, (h(2) - 0.5) * LEAN);
    let bow = (h(3) - 0.4) * BOW;
    let (sag, phase) = (SAG.0 + SAG.1 * h(4), h(5) * 6.0);
    let ridge = spec.ridge_height();
    let (w, d) = (spec.width, spec.depth + 2.0 * spec.jetty);
    let y_eave = top - spec.pitch * 0.5;
    // Lean, bow, skew and ridge sag at `p` (the bulge is already in it).
    let shift = |p: Vec3| {
        let up = (p.y / top.max(1.0)).clamp(0.0, 1.0);
        let mut dp = Vec3::new(lean_x * p.y, 0.0, 0.0);
        // The ridge sits off the middle: eaves stay, everything above them shears sideways.
        let s = ((p.y - y_eave) / (ridge - y_eave).max(0.5)).clamp(0.0, 1.0);
        if spec.gable_front {
            dp.x += s * spec.skew;
        } else {
            dp.z += s * spec.skew;
        }
        dp.z += lean_z * p.y
            + bow * (PI * (p.x / w + 0.5).clamp(0.0, 1.0)).sin() * up * above_masonry(p.y, spec);
        let u = if spec.gable_front {
            p.z / (d * 0.5 + 0.35)
        } else {
            p.x / (w * 0.5 + 0.35)
        };
        dp.y -= s * (sag * (1.0 - (u * u).min(1.0)) + RIPPLE * (u * 5.0 + phase).sin());
        dp
    };
    let bulged = |p: Vec3| {
        if spec.bulge > 0.0 {
            p + bulge_at(p, spec, top)
        } else {
            p
        }
    };
    let offsets: Vec<Vec3> = rigid
        .iter()
        .map(|r| {
            let q = bulged(r.at);
            q + shift(q) - r.at
        })
        .collect();
    for (surface, m) in &mut out.0 {
        let roofing = is_roofing(*surface);
        for vert in &mut m.vertices {
            let p = Vec3::from(vert.position);
            // The nearest of the rigid parts that hold this point (they can overlap by a hair).
            let held = rigid
                .iter()
                .zip(&offsets)
                .filter(|(r, _)| r.contains(p))
                .min_by(|a, b| (a.0.at - p).length().total_cmp(&(b.0.at - p).length()));
            if let Some((_, off)) = held {
                vert.position = (p + *off).to_array();
                continue;
            }
            let mut q = p;
            if spec.bulge > 0.0 && !roofing {
                let d0 = bulge_at(p, spec, top);
                // Jacobian of p + displacement by differences; normals go by its inverse transpose.
                let e = 0.05;
                let col = |dp: Vec3| (bulge_at(p + dp, spec, top) - d0) / e;
                let j = engine_sdk::Mat3::from_cols(
                    Vec3::X + col(Vec3::X * e),
                    Vec3::Y + col(Vec3::Y * e),
                    Vec3::Z + col(Vec3::Z * e),
                );
                if j.determinant().abs() > 0.2 {
                    let n = j.inverse().transpose() * Vec3::from(vert.normal);
                    vert.normal = n.normalize_or_zero().to_array();
                }
                q = p + d0;
            }
            vert.position = (q + shift(q)).to_array();
        }
    }
}

/// The roofing surfaces keep their own sag and take no bulge.
fn is_roofing(s: Surface) -> bool {
    matches!(s, Surface::Tile | Surface::Slate | Surface::Thatch)
}

/// How crooked the houses are, as a share of the first design (ADR-0159: the user liked the
/// look and asked for less, so every amplitude below is that design times this).
pub(super) const CROOKED: f32 = 0.45;
/// Lean per metre of height, bow of the walls, ridge sag (base, spread) and its ripple, metres.
const LEAN: f32 = 0.008 * CROOKED;
const BOW: f32 = 0.09 * CROOKED;
const SAG: (f32, f32) = (0.04 * CROOKED, 0.1 * CROOKED);
const RIPPLE: f32 = 0.025 * CROOKED;

/// Longest edge left in a wall's triangles once they are cut for the bulge, metres.
const BULGE_CELL: f32 = 1.5;

/// Cut every edge over `max_edge` at its middle, again and again, so a displacement has vertices
/// to move. A triangle becomes 2, 3 or 4 by how many of its edges were cut, so a thin strip is
/// cut along its length only. Whether an edge is cut depends on its length alone, so faces that meet
/// along an edge are cut alike and stay joined; the faces `skip` says no to (the insides of the
/// walls) are left alone.
pub(crate) fn subdivide(m: &mut MeshBuilder, max_edge: f32, skip: &dyn Fn(Vec3, Vec3) -> bool) {
    use std::collections::BTreeMap;
    for _ in 0..6 {
        // Midpoints by the ends' indices: the triangles of one face share them.
        let mut mid: BTreeMap<(u32, u32), u32> = BTreeMap::new();
        let mut out = Vec::with_capacity(m.indices.len());
        let mut split = false;
        let tris: Vec<[u32; 3]> = m.indices.as_chunks::<3>().0.to_vec();
        for tri in tris {
            let pos = |k: usize| Vec3::from(m.vertices[tri[k] as usize].position);
            let long = |a: usize, b: usize| (pos(a) - pos(b)).length() > max_edge;
            let marks = [long(0, 1), long(1, 2), long(2, 0)];
            let n = Vec3::from(m.vertices[tri[0] as usize].normal);
            let count = marks.iter().filter(|x| **x).count();
            if count == 0 || skip((pos(0) + pos(1) + pos(2)) / 3.0, n) {
                out.extend_from_slice(&tri);
                continue;
            }
            split = true;
            // Rotate so the cut edges come first: one cut: edge 0; two cuts: edges 0 and 1.
            let rot = match count {
                1 => marks.iter().position(|x| *x).unwrap_or(0),
                2 => marks.iter().position(|x| !*x).map_or(0, |u| (u + 1) % 3),
                _ => 0,
            };
            let r = [tri[rot], tri[(rot + 1) % 3], tri[(rot + 2) % 3]];
            let mut mid_of = |a: u32, b: u32| {
                let (va, vb) = (m.vertices[a as usize], m.vertices[b as usize]);
                *mid.entry((a.min(b), a.max(b))).or_insert_with(|| {
                    let lerp =
                        |x: [f32; 3], y: [f32; 3]| std::array::from_fn(|i| (x[i] + y[i]) * 0.5);
                    let nrm = Vec3::from(lerp(va.normal, vb.normal)).normalize_or_zero();
                    m.vertices.push(engine_sdk::VertexPosNormalUv {
                        position: lerp(va.position, vb.position),
                        normal: nrm.to_array(),
                        uv: [(va.uv[0] + vb.uv[0]) * 0.5, (va.uv[1] + vb.uv[1]) * 0.5],
                    });
                    (m.vertices.len() - 1) as u32
                })
            };
            match count {
                1 => {
                    let ab = mid_of(r[0], r[1]);
                    out.extend_from_slice(&[r[0], ab, r[2], ab, r[1], r[2]]);
                }
                2 => {
                    let (ab, bc) = (mid_of(r[0], r[1]), mid_of(r[1], r[2]));
                    out.extend_from_slice(&[ab, r[1], bc, r[0], ab, bc, r[0], bc, r[2]]);
                }
                _ => {
                    let (ab, bc, ca) = (mid_of(r[0], r[1]), mid_of(r[1], r[2]), mid_of(r[2], r[0]));
                    out.extend_from_slice(&[r[0], ab, ca, ab, r[1], bc, ca, bc, r[2], ab, bc, ca]);
                }
            }
        }
        m.indices = out;
        if !split {
            break;
        }
    }
}

/// Height up to which the walls are stone: `masonry_to`, or the ground storey of a house with a
/// stone ground storey (0 for none).
fn masonry_height(spec: &TownSpec) -> f32 {
    if spec.masonry_to > 0.0 {
        spec.masonry_to
    } else if spec.stone_ground {
        spec.ground
    } else {
        0.0
    }
}

/// 0 in the masonry storey, 1 from 0.8 m above it: stone does not pillow or bow, so the bulge and
/// the bow fade in above it (the courses of a stone storey stay level and straight in 3D).
fn above_masonry(y: f32, spec: &TownSpec) -> f32 {
    let m = masonry_height(spec);
    if m > 0.0 {
        let t = ((y - m) / 0.8).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    } else {
        1.0
    }
}

/// Displacement of the walls at `p` (house coordinates): the front and back walls move along z,
/// the side walls along x, by a smooth field of two sine families (about 6 m, 3.7 m and 3 m long) that
/// is zero at the foot and under the eaves.
fn bulge_at(p: Vec3, spec: &TownSpec, top: f32) -> Vec3 {
    let h = |k: u32| hash01(spec.seed, 950 + k) * std::f32::consts::TAU;
    let (w, d) = (spec.width * 0.5 + 0.1, spec.depth * 0.5 + 0.1);
    let band = |y: f32| {
        let s = |a: f32, b: f32, x: f32| {
            let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        s(0.25, 1.6, y) * (1.0 - s(top - 0.9, top + 0.4, y))
    };
    let field = |u: f32, y: f32, k: u32| {
        0.62 * (u * 1.05 + h(k) + 0.9 * (y * 0.55 + h(k + 1)).sin()).sin()
            + 0.38 * (y * 1.7 + u * 0.35 + h(k + 2)).sin()
            + 0.25 * (u * 2.2 + y * 1.9 + h(k + 3)).sin()
    };
    let k = spec.bulge * band(p.y) * above_masonry(p.y, spec);
    Vec3::new(
        k * field(p.z, p.y, 4) * (p.x / w).clamp(-1.0, 1.0),
        0.0,
        k * field(p.x, p.y, 0) * (p.z / d).clamp(-1.0, 1.0),
    )
}

/// A prism over the convex polygon `pts` (x, z) from `y0` to `y1`: the sides but the last
/// (the back, against the wall) and a bottom.
fn canted_prism(m: &mut MeshBuilder, pts: &[(f32, f32)], y0: f32, y1: f32, tile: f32) {
    for k in 0..pts.len() - 1 {
        let (a, b) = (pts[k], pts[k + 1]);
        m.quad(
            [
                v(a.0, y0, a.1),
                v(b.0, y0, b.1),
                v(b.0, y1, b.1),
                v(a.0, y1, a.1),
            ],
            tile,
        );
    }
    let p = |k: usize| v(pts[k].0, y0, pts[k].1);
    for k in 1..pts.len() - 1 {
        m.tri([p(k + 1), p(k), p(0)], tile);
    }
}

/// A canted timber bay (v1.39): three facets with a window each storey on a stack of corbels, its
/// floor `y`, against a wall at z = `zf`; its own hipped roof. The bay ends below the eaves.
fn bay(out: &mut Parts, bx: f32, y: f32, zf: f32, spec: &TownSpec) {
    let (bw, fw, pd) = (3.0f32, 1.8f32, 0.95f32);
    let top = (y + spec.storey * 2.0 - 0.15).min(spec.wall_top() - 0.5);
    let storeys = (((top - y) / spec.storey).round() as u32).max(1);
    let pts = [
        (bx - bw * 0.5, zf),
        (bx - fw * 0.5, zf + pd),
        (bx + fw * 0.5, zf + pd),
        (bx + bw * 0.5, zf),
    ];
    // Corbels: three stepped layers shrinking toward the wall, and the floor slab.
    {
        let t = out.on(spec.timber);
        for i in 0..3u32 {
            let k = 1.0 - 0.17 * (i + 1) as f32;
            let layer: Vec<(f32, f32)> = pts
                .iter()
                .map(|p| (bx + (p.0 - bx) * k, zf + (p.1 - zf) * k))
                .collect();
            let y1 = y - 0.2 * i as f32;
            canted_prism(t, &layer, y1 - 0.2, y1, 0.6);
        }
        canted_prism(t, &pts.map(|p| (p.0, p.1 + 0.06)), y, y + 0.16, 0.6);
    }
    let h = (top - y) / storeys as f32;
    for f in 0..3 {
        let ((ax, az), (bx2, bz)) = (pts[f], pts[f + 1]);
        let (a, b) = (v(ax, 0.0, az), v(bx2, 0.0, bz));
        let along = b - a;
        let nrm = v(-along.z, 0.0, along.x).normalize_or_zero();
        let at = |p: Vec3, yy: f32| v(p.x, yy, p.z);
        out.on(spec.plaster)
            .quad([at(a, y), at(b, y), at(b, top), at(a, top)], 1.6);
        for s in 0..storeys {
            let t = out.on(spec.timber);
            let ys = y + h * s as f32;
            let (y0, y1) = (ys + 0.78, ys + h - 0.5);
            // Rails over and under the storey, a sill and a header for the window.
            for yy in [ys + 0.05, ys + h] {
                t.beam(at(a, yy), at(b, yy), 0.1, 0.16, Vec3::Y, 0.6);
            }
            let (wa, wb) = (a + along * 0.17, a + along * 0.83);
            for (yy, hh) in [(y0 - 0.04, 0.1f32), (y1 + 0.04, 0.1)] {
                t.beam(at(wa, yy), at(wb, yy), 0.1, hh, Vec3::Y, 0.6);
            }
            let lit = hash01(spec.seed, 940 + 3 * s + f as u32) > 0.3;
            let g = out.on(if lit {
                Surface::Window
            } else {
                Surface::Ceramic
            });
            let o = nrm * 0.03;
            g.quad(
                [
                    at(wa, y0) + o,
                    at(wb, y0) + o,
                    at(wb, y1) + o,
                    at(wa, y1) + o,
                ],
                1.0,
            );
            let t = out.on(spec.timber);
            for p in [wa, wb] {
                t.beam(at(p, y0), at(p, y1), 0.08, 0.09, nrm, 0.5);
            }
        }
        // The post at the left of this facet (the last facet adds its right edge).
        let t = out.on(spec.timber);
        t.beam(at(a, y), at(a, top), 0.14, 0.14, Vec3::Y, 0.6);
        if f == 2 {
            t.beam(at(b, y), at(b, top), 0.14, 0.14, Vec3::Y, 0.6);
        }
    }
    // The roof: three hips to a point over the middle.
    let roofing = if spec.roofing == Surface::Thatch {
        Surface::Tile
    } else {
        spec.roofing
    };
    let e = 0.2;
    let (bl, br) = (v(pts[0].0 - e, top, zf), v(pts[3].0 + e, top, zf));
    let (fl, fr) = (
        v(pts[1].0 - e, top, pts[1].1 + e),
        v(pts[2].0 + e, top, pts[2].1 + e),
    );
    let apex = v(bx, top + 1.0, zf + pd * 0.45);
    let r = out.on(roofing);
    r.tri([bl, fl, apex], 1.0);
    r.tri([fl, fr, apex], 1.0);
    r.tri([fr, br, apex], 1.0);
}

fn oriel(out: &mut Parts, ox: f32, y: f32, zf: f32, spec: &TownSpec) {
    let (hw, depth, h) = (0.95, 0.75, 1.7);
    // The plaster body stops inside the top and bottom plates and the posts between the plates
    // stand 3 cm proud of its sides: faces that share a plane fight for the depth buffer, and the
    // flush posts made the side panel hatch between wood and plaster (ADR-0165).
    out.on(spec.plaster).cuboid(
        v(ox - hw, y + 0.07, zf),
        v(ox + hw, y + h - 0.07, zf + depth),
        1.0,
    );
    let t = out.on(spec.timber);
    for (x0, x1) in [
        (ox - hw - 0.03, ox - hw + 0.1),
        (ox + hw - 0.1, ox + hw + 0.03),
    ] {
        t.cuboid(
            v(x0, y + 0.14, zf),
            v(x1, y + h - 0.14, zf + depth + 0.04),
            0.5,
        );
    }
    t.cuboid(
        v(ox - hw - 0.05, y + h - 0.14, zf),
        v(ox + hw + 0.05, y + h, zf + depth + 0.08),
        0.5,
    );
    t.cuboid(
        v(ox - hw - 0.05, y, zf),
        v(ox + hw + 0.05, y + 0.14, zf + depth + 0.08),
        0.5,
    );
    for i in 0..3u32 {
        let (y0, e, z) = (
            y - 0.22 * (i + 1) as f32,
            0.9 - 0.22 * i as f32,
            0.75 - 0.2 * i as f32,
        );
        t.cuboid(v(ox - e, y0, zf), v(ox + e, y0 + 0.22, zf + z), 0.5);
    }
    let zq = zf + depth + 0.02;
    let g = |c: f32| (c, c);
    let _ = g(0.0);
    for i in 0..3u32 {
        let x0 = ox - 0.8 + 0.55 * i as f32;
        let lit = hash01(spec.seed, 900 + i) > 0.3;
        out.on(if lit {
            Surface::Window
        } else {
            Surface::Ceramic
        })
        .quad(
            [
                v(x0, y + 0.3, zq),
                v(x0 + 0.5, y + 0.3, zq),
                v(x0 + 0.5, y + h - 0.3, zq),
                v(x0, y + h - 0.3, zq),
            ],
            1.0,
        );
    }
    out.on(Surface::Window).quad(
        [
            v(ox + hw + 0.015, y + 0.3, zf + 0.15),
            v(ox + hw + 0.015, y + 0.3, zf + depth - 0.1),
            v(ox + hw + 0.015, y + h - 0.3, zf + depth - 0.1),
            v(ox + hw + 0.015, y + h - 0.3, zf + 0.15),
        ],
        1.0,
    );
    // Pyramid roof.
    let yt = y + h;
    let (a, b, c, d) = (
        v(ox - hw - 0.2, yt, zf),
        v(ox + hw + 0.2, yt, zf),
        v(ox + hw + 0.2, yt, zf + depth + 0.2),
        v(ox - hw - 0.2, yt, zf + depth + 0.2),
    );
    let apex = v(ox, yt + 1.05, zf + depth * 0.5);
    let r = out.on(Surface::Slate);
    r.tri([d, c, apex], 1.0);
    r.tri([c, b, apex], 1.0);
    r.tri([b, a, apex], 1.0);
    r.tri([a, d, apex], 1.0);
}

fn turret(out: &mut Parts, x: f32, y: f32, zf: f32, top: f32, spec: &TownSpec) {
    let r = 0.95;
    let at = v(x + x.signum() * 0.15, 0.0, zf - 0.1);
    let mut m = MeshBuilder::new();
    // Corbel cone then the shaft up to the eaves.
    m.revolve(
        Vec3::ZERO,
        &[[0.0, y - 1.4], [0.25, y - 1.4], [0.7, y - 0.5], [r, y]],
        24,
        0.8,
    );
    let mut shaft = MeshBuilder::new();
    shaft.revolve(Vec3::ZERO, &[[r, y], [r, top + 0.6]], 24, 1.6);
    out.on(spec.timber).append_at(&m, at);
    out.on(spec.plaster).append_at(&shaft, at);
    let mut band = MeshBuilder::new();
    band.revolve(
        Vec3::ZERO,
        &[[r + 0.04, y + 0.9], [r + 0.04, y + 1.05], [0.0, y + 1.05]],
        24,
        0.6,
    );
    out.on(spec.timber).append_at(&band, at);
    for i in 0..5u32 {
        let a = PI * 0.25 * i as f32 - 0.5 * PI + 0.5 * PI * 0.0;
        let (sa, ca) = (a.sin(), a.cos());
        let p = at + v(sa * (r + 0.01), 0.0, ca * (r + 0.01));
        let tang = v(ca, 0.0, -sa) * 0.3;
        for yy in [y + 1.3, y + 3.0] {
            if yy + 1.0 > top + 0.4 {
                continue;
            }
            out.on(Surface::Window).quad(
                [
                    p - tang + v(0.0, yy, 0.0),
                    p + tang + v(0.0, yy, 0.0),
                    p + tang + v(0.0, yy + 0.9, 0.0),
                    p - tang + v(0.0, yy + 0.9, 0.0),
                ],
                1.0,
            );
        }
    }
    let mut roof = MeshBuilder::new();
    let yt = top + 0.6;
    roof.revolve(
        Vec3::ZERO,
        &[
            [r + 0.35, yt],
            [r + 0.3, yt + 0.3],
            [r * 0.75, yt + 1.1],
            [r * 0.4, yt + 2.3],
            [0.1, yt + 3.8],
            [0.0, yt + 4.2],
        ],
        24,
        1.0,
    );
    out.on(Surface::Slate).append_at(&roof, at);
    out.on(Surface::Iron).beam(
        at + v(0.0, yt + 4.1, 0.0),
        at + v(0.0, yt + 5.0, 0.0),
        0.03,
        0.03,
        Vec3::Z,
        0.2,
    );
}

fn balcony(out: &mut Parts, bx: f32, y: f32, zf: f32) {
    let t = out.on(Surface::Timber);
    t.cuboid(v(bx - 1.4, y - 0.14, zf), v(bx + 1.4, y, zf + 0.95), 0.8);
    t.cuboid(
        v(bx - 1.4, y + 0.92, zf + 0.9),
        v(bx + 1.4, y + 1.0, zf + 0.95),
        0.8,
    );
    t.cuboid(
        v(bx - 1.4, y + 0.92, zf),
        v(bx - 1.34, y + 1.0, zf + 0.95),
        0.8,
    );
    t.cuboid(
        v(bx + 1.34, y + 0.92, zf),
        v(bx + 1.4, y + 1.0, zf + 0.95),
        0.8,
    );
    for i in 0..=10u32 {
        let x = bx - 1.36 + 2.72 * i as f32 / 10.0;
        t.cuboid(
            v(x - 0.025, y, zf + 0.88),
            v(x + 0.025, y + 0.92, zf + 0.93),
            0.2,
        );
    }
    for sx in [-1.2f32, 1.2] {
        t.beam(
            v(bx + sx, y - 0.9, zf),
            v(bx + sx, y - 0.14, zf + 0.9),
            0.12,
            0.12,
            Vec3::X,
            0.6,
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Ironwork and street furniture.

/// A wrought-iron bracket with a hanging sign board; the arm reaches along +z from the origin.
/// Returns the parts and the board's hanging point.
#[must_use]
pub fn hanging_sign(seed: u32) -> (Parts, Vec3) {
    let mut p = Parts::new();
    let i = p.on(Surface::Iron);
    i.beam(
        v(0.0, 0.0, 0.0),
        v(0.0, 0.0, 1.15),
        0.04,
        0.04,
        Vec3::X,
        0.2,
    );
    i.beam(
        v(0.0, -0.55, 0.0),
        v(0.0, 0.0, 0.85),
        0.03,
        0.03,
        Vec3::X,
        0.2,
    );
    // A scroll at the wall end.
    let n = 10;
    for k in 0..n {
        let (a0, a1) = (
            1.2 + 4.2 * k as f32 / n as f32,
            1.2 + 4.2 * (k + 1) as f32 / n as f32,
        );
        let r = |a: f32| 0.32 - 0.22 * (a - 1.2) / 4.2;
        let pt = |a: f32| v(0.0, -0.28 + r(a) * a.sin(), 0.35 + r(a) * a.cos());
        i.beam(pt(a0), pt(a1), 0.025, 0.025, Vec3::X, 0.2);
    }
    let sw = 0.5;
    for z in [0.55, 1.0] {
        i.beam(v(0.0, 0.0, z), v(0.0, -0.18, z), 0.015, 0.015, Vec3::X, 0.2);
    }
    let hue = hash01(seed, 31);
    let board = if hue > 0.5 {
        Surface::Plank
    } else {
        Surface::Cloth
    };
    p.on(board).cuboid(
        v(-0.025, -0.78, 0.55 + 0.5 - sw - 0.0),
        v(0.025, -0.18, 1.05),
        0.4,
    );
    p.on(Surface::Brass)
        .cuboid(v(-0.032, -0.62, 0.68), v(0.032, -0.34, 0.92), 0.2);
    p.on(Surface::Brass)
        .cuboid(v(-0.03, 0.04, 1.13), v(0.03, 0.2, 1.2), 0.2);
    (p, v(0.0, -0.18, 0.8))
}

/// A hanging lantern on a curled bracket; the arm reaches along +z. Returns the parts and the
/// flame position relative to the origin.
#[must_use]
pub fn hanging_lantern() -> (Parts, Vec3) {
    let mut p = Parts::new();
    let i = p.on(Surface::Iron);
    i.beam(v(0.0, 0.0, 0.0), v(0.0, 0.0, 0.8), 0.04, 0.04, Vec3::X, 0.2);
    i.beam(
        v(0.0, -0.4, 0.0),
        v(0.0, 0.0, 0.6),
        0.03,
        0.03,
        Vec3::X,
        0.2,
    );
    i.beam(
        v(0.0, 0.0, 0.8),
        v(0.0, -0.12, 0.8),
        0.02,
        0.02,
        Vec3::X,
        0.2,
    );
    let c = v(0.0, -0.3, 0.8);
    i.cuboid(c + v(-0.12, -0.1, -0.12), c + v(0.12, -0.06, 0.12), 0.2);
    i.cuboid(c + v(-0.14, 0.14, -0.14), c + v(0.14, 0.18, 0.14), 0.2);
    for (sx, sz) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        i.cuboid(
            c + v(sx * 0.11 - 0.012, -0.08, sz * 0.11 - 0.012),
            c + v(sx * 0.11 + 0.012, 0.15, sz * 0.11 + 0.012),
            0.2,
        );
    }
    p.on(Surface::Window)
        .cuboid(c + v(-0.1, -0.06, -0.1), c + v(0.1, 0.14, 0.1), 0.2);
    (p, c + v(0.0, 0.04, 0.0))
}

/// A cast-iron street lamp of height `h`; returns the parts and the flame position.
#[must_use]
pub fn street_lamp(h: f32) -> (Parts, Vec3) {
    let mut p = Parts::new();
    let mut m = MeshBuilder::new();
    m.revolve(
        Vec3::ZERO,
        &[
            [0.0, 0.0],
            [0.2, 0.0],
            [0.17, 0.25],
            [0.09, 0.5],
            [0.05, 0.9],
            [0.045, h - 0.7],
            [0.0, h - 0.7],
        ],
        16,
        0.5,
    );
    p.on(Surface::Iron).append_at(&m, Vec3::ZERO);
    let c = v(0.0, h - 0.35, 0.0);
    let i = p.on(Surface::Iron);
    i.cuboid(c + v(-0.17, -0.24, -0.17), c + v(0.17, -0.18, 0.17), 0.2);
    i.cuboid(c + v(-0.2, 0.3, -0.2), c + v(0.2, 0.36, 0.2), 0.2);
    for (sx, sz) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        i.cuboid(
            c + v(sx * 0.16 - 0.015, -0.18, sz * 0.16 - 0.015),
            c + v(sx * 0.16 + 0.015, 0.3, sz * 0.16 + 0.015),
            0.2,
        );
    }
    let mut cap = MeshBuilder::new();
    cap.revolve(
        Vec3::ZERO,
        &[[0.3, 0.0], [0.15, 0.14], [0.03, 0.26], [0.0, 0.3]],
        4,
        0.3,
    );
    i.append_at(&cap, c + v(0.0, 0.36, 0.0));
    p.on(Surface::Window)
        .cuboid(c + v(-0.15, -0.18, -0.15), c + v(0.15, 0.3, 0.15), 0.2);
    (p, c)
}

/// A flower pot with a bush and blooms.
#[must_use]
pub fn flower_pot(seed: u32) -> Parts {
    let mut p = Parts::new();
    let mut pot = MeshBuilder::new();
    pot.revolve(
        Vec3::ZERO,
        &[
            [0.0, 0.0],
            [0.14, 0.0],
            [0.2, 0.3],
            [0.22, 0.36],
            [0.0, 0.36],
        ],
        16,
        0.4,
    );
    p.on(Surface::Tile).append_at(&pot, Vec3::ZERO);
    let mut bush = MeshBuilder::new();
    bush.revolve(
        Vec3::ZERO,
        &[
            [0.0, 0.0],
            [0.25, 0.1],
            [0.3, 0.25],
            [0.2, 0.42],
            [0.0, 0.5],
        ],
        8,
        0.4,
    );
    // The bush is a clump of leaf cards over a small core, the flowers are petal blooms (v1.44).
    p.on(Surface::Leaf).append_at(&bush, v(0.0, 0.34, 0.0));
    structures::leaf_clump(
        p.on(Surface::LeafCard),
        v(0.0, 0.62, 0.0),
        v(0.3, 0.26, 0.3),
        120,
        0.11,
        seed + 3,
    );
    for k in 0..7u32 {
        let (a, r) = (
            hash01(seed, k) * std::f32::consts::TAU,
            0.12 + 0.14 * hash01(seed, k + 9),
        );
        let c = v(a.cos() * r, 0.7 + 0.1 * hash01(seed, k + 3), a.sin() * r);
        let n = v(a.cos() * 0.5, 1.0, a.sin() * 0.5).normalize();
        structures::bloom(p.on(Surface::Flower), c, n, 0.06);
    }
    p
}

/// A round table with an umbrella-less cafe setting: table and three chairs.
#[must_use]
pub fn cafe_set(seed: u32) -> Parts {
    let mut p = Parts::new();
    let mut top = MeshBuilder::new();
    top.revolve(
        Vec3::ZERO,
        &[[0.0, 0.74], [0.42, 0.74], [0.42, 0.78], [0.0, 0.78]],
        24,
        0.5,
    );
    p.on(Surface::Plank).append_at(&top, Vec3::ZERO);
    p.on(Surface::Iron)
        .cuboid(v(-0.03, 0.0, -0.03), v(0.03, 0.74, 0.03), 0.2);
    p.on(Surface::Iron)
        .cuboid(v(-0.22, 0.0, -0.22), v(0.22, 0.03, 0.22), 0.2);
    for k in 0..3u32 {
        let a = hash01(seed, k) * 0.8 + k as f32 * 2.09;
        let mut c = Parts::new();
        let t = c.on(Surface::Timber);
        t.cuboid(v(-0.2, 0.42, -0.2), v(0.2, 0.46, 0.2), 0.4);
        for (x, z) in [(-0.18, -0.18), (0.14, -0.18), (-0.18, 0.14), (0.14, 0.14)] {
            t.cuboid(v(x, 0.0, z), v(x + 0.04, 0.42, z + 0.04), 0.2);
        }
        t.cuboid(v(-0.2, 0.46, 0.16), v(0.2, 0.9, 0.2), 0.4);
        p.place(
            &c,
            Quat::from_rotation_y(a),
            v(a.sin() * 0.72, 0.0, a.cos() * 0.72),
        );
    }
    p
}

/// A market fountain: an octagonal basin, a column and a bowl.
#[must_use]
pub fn fountain(r: f32) -> Parts {
    let mut p = Parts::new();
    let mut b = MeshBuilder::new();
    b.revolve(
        Vec3::ZERO,
        &[
            [0.0, -0.3],
            [r, -0.3],
            [r, 0.9],
            [r - 0.35, 0.9],
            [r - 0.35, 0.5],
            [0.0, 0.5],
        ],
        48,
        1.0,
    );
    p.on(Surface::Ashlar).append_at(&b, Vec3::ZERO);
    let mut c = MeshBuilder::new();
    c.revolve(
        Vec3::ZERO,
        &[
            [0.0, 0.5],
            [0.5, 0.5],
            [0.22, 0.9],
            [0.2, 2.2],
            [0.42, 2.4],
            [0.7, 2.7],
            [0.0, 2.75],
        ],
        32,
        0.8,
    );
    p.on(Surface::Ashlar).append_at(&c, Vec3::ZERO);
    let mut w = MeshBuilder::new();
    w.disc(v(0.0, 0.72, 0.0), r - 0.36, 48, false, 1.0);
    p.on(Surface::Ceramic).append_at(&w, Vec3::ZERO);
    p
}

/// A row of grape vines trained on posts and three wires, `len` long along x: a leafy hedge of
/// leaf cards (the graded tree-leaf texture, so each row picks its own green and the inside is
/// darker than the rim) with a few bunches of dark grapes (v1.27, ADR-0140).
#[must_use]
pub fn vine_row(len: f32, seed: u32) -> Parts {
    let mut p = Parts::new();
    let n = (len / 2.0).ceil() as u32;
    let post_h = 1.7;
    for i in 0..=n {
        let x = len * i as f32 / n as f32;
        p.on(Surface::Timber)
            .cuboid(v(x - 0.045, 0.0, -0.045), v(x + 0.045, post_h, 0.045), 0.3);
    }
    for y in [0.55f32, 1.05, 1.55] {
        p.on(Surface::Iron)
            .beam(v(0.0, y, 0.0), v(len, y, 0.0), 0.035, 0.035, Vec3::Y, 0.3);
    }
    // Each row picks a brightness band of the graded texture: young and old rows differ.
    let row_tone = hash01(seed, 7777);
    let cards = (len * 90.0) as u32;
    let m = p.on(Surface::VineLeaf);
    let mut k = 0u32;
    let r = |k: &mut u32| {
        *k += 1;
        hash01(seed.wrapping_mul(31).wrapping_add(5), *k)
    };
    for _ in 0..cards {
        let x = len * r(&mut k);
        // A hedge 0.55 m thick, fuller above the lower wire, with a ragged top.
        let y = 0.3 + 1.5 * r(&mut k).powf(0.8);
        let z = 0.27 * (r(&mut k) * 2.0 - 1.0);
        let c = v(x, y, z);
        let out = v(0.0, (y - 1.0) * 0.5, z).normalize_or_zero();
        let ang = r(&mut k) * std::f32::consts::TAU;
        let tilt = (r(&mut k) - 0.5) * 1.2;
        let along = v(ang.cos(), tilt, ang.sin() * 0.7).normalize();
        let across = along.cross(out).normalize_or_zero();
        let s = 0.19 + 0.1 * r(&mut k);
        let nrm = (along.cross(across).normalize_or_zero() * out.dot(Vec3::Z).signum() * 0.4
            + out * 0.9
            + Vec3::Y * 0.2)
            .normalize();
        let depth = (z.abs() / 0.27).clamp(0.0, 1.0);
        let top = ((y - 0.3) / 1.5).clamp(0.0, 1.0);
        let v0 = 0.76
            * (0.3
                + 0.4 * (1.0 - depth * 0.5)
                + 0.25 * top
                + 0.5 * row_tone
                + 0.2 * (r(&mut k) - 0.5))
                .clamp(0.0, 1.0);
        let u0 = r(&mut k);
        let uv = |a: f32, b: f32| [u0 + a * 0.24, v0 + b * 0.24];
        let q = [
            c - along * s,
            c + across * s * 0.6,
            c + along * s,
            c - across * s * 0.6,
        ];
        let t = [uv(0.0, 0.5), uv(0.5, 0.0), uv(1.0, 0.5), uv(0.5, 1.0)];
        m.quad_uv(q, nrm, t);
        // The back face, wound the other way.
        m.quad_uv(
            [q[3], q[2], q[1], q[0]],
            (-nrm * 0.6 + Vec3::Y * 0.4).normalize(),
            [t[3], t[2], t[1], t[0]],
        );
    }
    // Bunches hang under the leaves on the south side.
    let g = p.on(Surface::Grape);
    for i in 0..n * 2 {
        let x = len * (i as f32 + 0.3 + 0.4 * hash01(seed, i + 100)) / (n * 2) as f32;
        let mut b = MeshBuilder::new();
        b.revolve(
            Vec3::ZERO,
            &[
                [0.0, 0.0],
                [0.035, 0.03],
                [0.05, 0.12],
                [0.03, 0.2],
                [0.0, 0.26],
            ],
            6,
            0.2,
        );
        g.append_at(
            &b,
            v(
                x,
                0.5 + 0.2 * hash01(seed, i + 200),
                0.2 * (hash01(seed, i + 300) - 0.5),
            ),
        );
    }
    p
}

// ---------------------------------------------------------------------------------------------
// Towers, bridge, walls, castle.

fn pyramid(m: &mut MeshBuilder, half: f32, y: f32, height: f32, over: f32) {
    let e = half + over;
    let apex = v(0.0, y + height, 0.0);
    let c = [
        v(-e, y - over * 0.6, e),
        v(e, y - over * 0.6, e),
        v(e, y - over * 0.6, -e),
        v(-e, y - over * 0.6, -e),
    ];
    slab(m, &[c[0], c[1], apex], 0.15, 1.6);
    slab(m, &[c[1], c[2], apex], 0.15, 1.6);
    slab(m, &[c[2], c[3], apex], 0.15, 1.6);
    slab(m, &[c[3], c[0], apex], 0.15, 1.6);
}

/// A tower of dressed stone with a plastered upper part, a clock, a red pyramid roof and an arched
/// passage through it along z (open at both ends); `w` wide, `d` deep, `h` to the eaves. Faces +z.
#[must_use]
pub fn clock_gate(w: f32, d: f32, h: f32, pass_w: f32) -> Parts {
    let mut out = Parts::new();
    let (r, spring) = (pass_w * 0.5, 3.1);
    let h1 = spring + r + 0.9;
    let mut front = Parts::new();
    arched_wall(
        front.on(Surface::Ashlar),
        w,
        h1,
        d * 0.5,
        w * 0.5,
        r,
        spring,
        1.2,
        false,
    );
    {
        let s = front.on(Surface::Ashlar);
        arch_ring(s, w * 0.5, spring, r, r + 0.3, 0.12);
    }
    out.place(
        &front,
        Quat::from_rotation_y(0.0),
        v(-w * 0.5, 0.0, d * 0.5),
    );
    out.place(&front, Quat::from_rotation_y(PI), v(w * 0.5, 0.0, -d * 0.5));
    // Upper shaft: plaster with stone quoins, windows, a clock on the front.
    let up = Surface::PlasterCream;
    out.on(up)
        .cuboid(v(-w * 0.5, h1, -d * 0.5), v(w * 0.5, h, d * 0.5), 1.6);
    for (sx, sz) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let (cx, cz) = (sx * (w * 0.5), sz * (d * 0.5));
        let q = out.on(Surface::Ashlar);
        q.cuboid(
            v(cx - 0.55 + sx * 0.04, h1, cz - 0.55 + sz * 0.04),
            v(cx + 0.55 + sx * 0.04, h, cz + 0.55 + sz * 0.04),
            1.0,
        );
    }
    // Windows on the four faces.
    for (yaw, len) in [(0.0f32, w), (FRAC_PI_2, d), (PI, w), (-FRAC_PI_2, d)] {
        let mut f = Parts::new();
        for (i, wy) in [h1 + 2.2, h - 2.6].into_iter().enumerate() {
            if yaw == 0.0 && i == 0 {
                continue; // the clock
            }
            let cx = len * 0.5;
            f.on(Surface::Window).quad(
                [
                    v(cx - 0.3, wy, 0.02),
                    v(cx + 0.3, wy, 0.02),
                    v(cx + 0.3, wy + 0.9, 0.02),
                    v(cx - 0.3, wy + 0.9, 0.02),
                ],
                1.0,
            );
            let a = f.on(Surface::Ashlar);
            a.cuboid(
                v(cx - 0.42, wy - 0.1, 0.0),
                v(cx - 0.3, wy + 1.0, 0.08),
                0.5,
            );
            a.cuboid(
                v(cx + 0.3, wy - 0.1, 0.0),
                v(cx + 0.42, wy + 1.0, 0.08),
                0.5,
            );
            a.cuboid(
                v(cx - 0.42, wy + 0.9, 0.0),
                v(cx + 0.42, wy + 1.02, 0.08),
                0.5,
            );
            a.cuboid(v(cx - 0.42, wy - 0.12, 0.0), v(cx + 0.42, wy, 0.12), 0.5);
        }
        let (ww, dd) = if yaw.abs() < 0.1 || (yaw - PI).abs() < 0.1 {
            (w, d)
        } else {
            (d, w)
        };
        let at = match yaw {
            0.0 => v(-w * 0.5, 0.0, d * 0.5),
            y if y == FRAC_PI_2 => v(w * 0.5, 0.0, d * 0.5),
            y if y == PI => v(w * 0.5, 0.0, -d * 0.5),
            _ => v(-w * 0.5, 0.0, -d * 0.5),
        };
        let _ = (ww, dd);
        out.place(&f, Quat::from_rotation_y(yaw), at);
    }
    // The clock: a brass ring, a white face, twelve marks and two hands.
    let cc = v(0.0, h1 + 2.7, d * 0.5 + 0.03);
    face_disc(out.on(Surface::Brass), cc, 1.05, 0.08);
    face_disc(
        out.on(Surface::PlasterCream),
        cc + v(0.0, 0.0, 0.04),
        0.92,
        0.06,
    );
    let ir = out.on(Surface::Iron);
    for k in 0..12u32 {
        let a = TAU_F * k as f32 / 12.0;
        let p = cc + v(a.sin() * 0.8, a.cos() * 0.8, 0.12);
        ir.cuboid(p - v(0.03, 0.03, 0.0), p + v(0.03, 0.03, 0.03), 0.1);
    }
    ir.beam(
        cc + v(0.0, 0.0, 0.12),
        cc + v(0.0, 0.62, 0.12),
        0.05,
        0.03,
        Vec3::Z,
        0.1,
    );
    ir.beam(
        cc + v(0.0, 0.0, 0.14),
        cc + v(-0.42, 0.18, 0.14),
        0.045,
        0.03,
        Vec3::Z,
        0.1,
    );
    // Corbelled gallery and the pyramid roof with a lantern.
    out.on(Surface::Ashlar).cuboid(
        v(-w * 0.5 - 0.35, h, -d * 0.5 - 0.35),
        v(w * 0.5 + 0.35, h + 0.45, d * 0.5 + 0.35),
        1.0,
    );
    let mut roof = MeshBuilder::new();
    let rh = w * 0.5 * 1.7;
    pyramid(&mut roof, w * 0.5 + 0.1, h + 0.45, rh, 0.6);
    out.on(Surface::Tile).append_at(&roof, v(0.0, 0.0, 0.0));
    let mut spire = MeshBuilder::new();
    let y = h + 0.45 + rh;
    spire.revolve(
        Vec3::ZERO,
        &[
            [0.0, y - 0.2],
            [0.32, y - 0.2],
            [0.3, y + 0.5],
            [0.5, y + 0.7],
            [0.3, y + 1.4],
            [0.12, y + 1.9],
            [0.0, y + 2.2],
        ],
        8,
        0.6,
    );
    out.on(Surface::Slate).append_at(&spire, Vec3::ZERO);
    out.on(Surface::Iron).beam(
        v(0.0, y + 2.1, 0.0),
        v(0.0, y + 3.3, 0.0),
        0.03,
        0.03,
        Vec3::Z,
        0.2,
    );
    out
}

const TAU_F: f32 = 2.0 * PI;

/// A round tower of `r` radius to height `h` with a pointed (or onion) roof of `roof_h`.
#[must_use]
pub fn round_tower(r: f32, h: f32, roof_h: f32, onion: bool, wall: Surface) -> Parts {
    round_tower_roofed(r, h, roof_h, onion, wall, Surface::Slate)
}

/// [`round_tower`] with the roof in `roof` (slate, tile or thatch).
fn round_tower_roofed(
    r: f32,
    h: f32,
    roof_h: f32,
    onion: bool,
    wall: Surface,
    roof: Surface,
) -> Parts {
    let mut out = Parts::new();
    let mut m = MeshBuilder::new();
    m.revolve(
        Vec3::ZERO,
        &[[r + 0.15, -1.0], [r + 0.15, 0.6], [r, 0.7], [r, h]],
        32,
        1.6,
    );
    out.on(wall).append_at(&m, Vec3::ZERO);
    let mut band = MeshBuilder::new();
    band.revolve(
        Vec3::ZERO,
        &[[r + 0.1, h - 0.9], [r + 0.1, h - 0.6], [r, h - 0.6]],
        32,
        1.0,
    );
    out.on(Surface::Ashlar).append_at(&band, Vec3::ZERO);
    let mut cr = MeshBuilder::new();
    let prof: Vec<[f32; 2]> = if onion {
        vec![
            [r + 0.3, h],
            [r + 0.45, h + 0.3],
            [r * 1.12, h + roof_h * 0.2],
            [r * 0.95, h + roof_h * 0.4],
            [r * 0.45, h + roof_h * 0.62],
            [r * 0.18, h + roof_h * 0.82],
            [0.0, h + roof_h],
        ]
    } else {
        vec![
            [r + 0.4, h],
            [r * 0.7, h + roof_h * 0.45],
            [r * 0.2, h + roof_h * 0.85],
            [0.0, h + roof_h],
        ]
    };
    cr.revolve(Vec3::ZERO, &prof, 32, 1.0);
    out.on(roof).append_at(&cr, Vec3::ZERO);
    for k in 0..4u32 {
        let a = FRAC_PI_2 * k as f32;
        let p = v(a.cos() * (r + 0.01), h - 2.6, a.sin() * (r + 0.01));
        let t = v(-a.sin(), 0.0, a.cos()) * 0.25;
        out.on(Surface::Window).quad(
            [
                p - t,
                p + t,
                p + t + v(0.0, 0.8, 0.0),
                p - t + v(0.0, 0.8, 0.0),
            ],
            1.0,
        );
    }
    out.on(Surface::Iron).beam(
        v(0.0, h + roof_h - 0.1, 0.0),
        v(0.0, h + roof_h + 1.0, 0.0),
        0.03,
        0.03,
        Vec3::Z,
        0.2,
    );
    out
}

/// A stone bridge along x of `spans` arches `span` wide, `width` across, with its deck at `deck`
/// above the water (y = 0) and arches springing at the water; parapets and cutwaters.
#[must_use]
pub fn stone_bridge(spans: u32, span: f32, width: f32, deck: f32) -> Parts {
    let mut out = Parts::new();
    let total = span * spans as f32;
    let r = span * 0.34;
    let bed = 2.4;
    let mut seg = Parts::new();
    {
        // One span, wall from the river bed to the deck, thick across the whole width.
        let m = seg.on(Surface::Ashlar);
        let mut w = MeshBuilder::new();
        arched_wall(
            &mut w,
            span,
            deck + bed,
            width,
            span * 0.5,
            r,
            bed + 0.2,
            1.6,
            false,
        );
        m.append_at(&w, Vec3::ZERO);
    }
    for i in 0..spans {
        out.place_at(&seg, v(-total * 0.5 + span * i as f32, -bed, width * 0.5));
    }
    let a = out.on(Surface::Ashlar);
    // Parapets with a coping.
    for z in [-width * 0.5, width * 0.5 - 0.5] {
        a.cuboid(
            v(-total * 0.5, deck, z),
            v(total * 0.5, deck + 1.0, z + 0.5),
            1.2,
        );
        a.cuboid(
            v(-total * 0.5 - 0.05, deck + 1.0, z - 0.06),
            v(total * 0.5 + 0.05, deck + 1.14, z + 0.56),
            1.2,
        );
    }
    out.on(Surface::Paving).quad(
        [
            v(-total * 0.5, deck + 0.02, width * 0.5 - 0.5),
            v(total * 0.5, deck + 0.02, width * 0.5 - 0.5),
            v(total * 0.5, deck + 0.02, -width * 0.5 + 0.5),
            v(-total * 0.5, deck + 0.02, -width * 0.5 + 0.5),
        ],
        1.6,
    );
    out
}

/// A stretch of town wall along x: stone with a wall walk and merlons, plus a buttress per 6 m.
#[must_use]
pub fn town_wall(len: f32, h: f32) -> Parts {
    let mut out = Parts::new();
    let a = out.on(Surface::Ashlar);
    a.cuboid(v(0.0, -1.0, -0.6), v(len, h, 0.6), 1.6);
    let n = (len / 1.6).floor() as u32;
    for i in 0..n {
        if i % 2 == 0 {
            a.cuboid(
                v(i as f32 * 1.6, h, -0.6),
                v(i as f32 * 1.6 + 1.0, h + 0.9, 0.6),
                1.0,
            );
        }
    }
    for i in 0..(len / 6.0) as u32 {
        a.cuboid(
            v(3.0 + i as f32 * 6.0 - 0.4, -1.0, 0.6),
            v(3.0 + i as f32 * 6.0 + 0.4, h * 0.8, 1.2),
            1.0,
        );
    }
    out.on(Surface::Tile)
        .cuboid(v(0.0, h - 0.02, -0.7), v(len, h + 0.03, 0.7), 1.0);
    out
}

/// A ridge roof along z over the box `x0..x1`, `z0..z1` with its eaves at `y`, rising `rise` to
/// the ridge, `over` metres of overhang.
fn ridge_roof(
    m: &mut MeshBuilder,
    [x0, x1]: [f32; 2],
    [z0, z1]: [f32; 2],
    y: f32,
    rise: f32,
    over: f32,
) {
    let xm = (x0 + x1) * 0.5;
    let top = y + rise;
    let (a, b) = (x0 - over, x1 + over);
    let (f, r) = (z1 + over, z0 - over);
    slab(
        m,
        &[v(a, y, f), v(xm, top, f), v(xm, top, r), v(a, y, r)],
        0.2,
        1.6,
    );
    slab(
        m,
        &[v(b, y, f), v(b, y, r), v(xm, top, r), v(xm, top, f)],
        0.2,
        1.6,
    );
    m.tri([v(x0, y, z1), v(x1, y, z1), v(xm, top, z1)], 1.2);
    m.tri([v(x1, y, z0), v(x0, y, z0), v(xm, top, z0)], 1.2);
}

/// Merlons along a wall top at height `y`: `along_x` walls run from `a` to `b` in x at z = `c`,
/// the others in z at x = `c`; every other 1.3 m block stands 1.1 m high on the outer edge.
fn merlons(m: &mut MeshBuilder, along_x: bool, a: f32, b: f32, c: f32, y: f32, out: f32) {
    let n = ((b - a) / 2.6).floor().max(1.0) as u32;
    for i in 0..n {
        let t = a + 1.3 + 2.6 * i as f32;
        let (lo, hi) = (c.min(c + out * 0.7), c.max(c + out * 0.7));
        if along_x {
            m.cuboid(v(t, y, lo), v(t + 1.3, y + 1.1, hi), 1.0);
        } else {
            m.cuboid(v(lo, y, t), v(hi, y + 1.1, t + 1.3), 1.0);
        }
    }
}

/// A faceted boulder of rough stone about the origin (v1.28, ADR-0141): `radius` metres across at
/// the widest, its base at y = -0.45 r and its top near +0.8 r. The seed changes the number of
/// sides, the stretch, the lean (the rings slide over each other), the height and the lumpiness, so
/// no two boulders are alike; the lower part is meant to be buried.
#[must_use]
pub fn boulder(seed: u32, radius: f32) -> Parts {
    let h = |k: u32| hash01(seed.wrapping_mul(0x9E37_79B1), k);
    let n = 6 + (h(1) * 5.0) as usize;
    let (mut sx, mut sz) = (0.65 + 0.5 * h(2), 0.65 + 0.5 * h(3));
    let mut tall = 0.8 + 0.9 * h(4);
    // Three shape classes: a squat round stone, a flat slab, a tall blocky outcrop.
    match (h(8) * 3.0) as u32 {
        0 => tall *= 0.6,
        1 => {
            sx *= 1.5;
            sz *= 0.75;
            tall *= 0.45;
        }
        _ => {
            sx *= 0.75;
            sz *= 0.75;
            tall *= 1.3;
        }
    }
    let lean = v(h(5) - 0.5, 0.0, h(6) - 0.5) * 0.9;
    // (height, radius factor, share of the lean) from the base to the shoulder.
    let rings = [
        (-0.45, 0.7, 0.0),
        (-0.1, 1.0, 0.3),
        (0.3 * tall, 0.9, 0.7),
        (0.62 * tall, 0.5, 1.0),
    ];
    let mut m = Parts::new();
    let mb = m.on(Surface::CastleStone);
    let mut ring = |j: usize| -> Vec<Vec3> {
        let (y, k, l) = rings[j];
        (0..n)
            .map(|i| {
                let a = (i as f32 + 0.6 * hash01(seed + j as u32 * 17, i as u32 + 40)) / n as f32
                    * 2.0
                    * PI;
                let jit = 0.7 + 0.6 * hash01(seed + j as u32 * 31, i as u32 + 80);
                v(a.cos() * sx * k * jit, y, a.sin() * sz * k * jit) * radius + lean * (l * radius)
            })
            .collect()
    };
    let rs: Vec<Vec<Vec3>> = (0..rings.len()).map(&mut ring).collect();
    let top = v(0.0, (0.8 * tall + 0.15 * h(7)) * radius, 0.0) + lean * radius;
    let c = v(0.0, 0.1 * radius, 0.0) + lean * (0.4 * radius);
    let mut face = |a: Vec3, b: Vec3, d: Vec3| {
        let nrm = (b - a).cross(d - a);
        if nrm.dot((a + b + d) / 3.0 - c) >= 0.0 {
            mb.tri([a, b, d], 2.2);
        } else {
            mb.tri([a, d, b], 2.2);
        }
    };
    for j in 0..rs.len() - 1 {
        for i in 0..n {
            let i1 = (i + 1) % n;
            face(rs[j][i], rs[j + 1][i], rs[j + 1][i1]);
            face(rs[j][i], rs[j + 1][i1], rs[j][i1]);
        }
    }
    for i in 0..n {
        let i1 = (i + 1) % n;
        face(top, rs[3][i], rs[3][i1]);
        face(v(0.0, -0.45 * radius, 0.0), rs[0][i], rs[0][i1]);
    }
    m
}

/// The foot of the castle (v1.27, ADR-0140): a battered footing of rough stone that runs well
/// into the hill, so the walls stand on rock instead of a pale slab (v1.28: the terrain buries it and
/// `boulder`s lie on the talus). `ex`, `ez` are the half extents at the top.
fn castle_foot(m: &mut MeshBuilder, ex: f32, ez: f32, flare: f32) {
    let (top, bottom) = (0.4f32, -14.0f32);
    let c = |e: f32, f: f32, y: f32| {
        [
            v(-ex - e, y, ez + f),
            v(ex + e, y, ez + f),
            v(ex + e, y, -ez - f),
            v(-ex - e, y, -ez - f),
        ]
    };
    let (b, t) = (c(flare, flare, bottom), c(0.0, 0.0, top));
    for i in 0..4 {
        let j = (i + 1) % 4;
        m.quad([b[i], b[j], t[j], t[i]], 3.0);
    }
    m.quad([t[3], t[2], t[1], t[0]], 3.0);
}

/// A narrow slit on a wall face: `base` is its bottom middle, `normal` the outward direction of the
/// face (horizontal), `w` by `h` metres, drawn as a dark window leaf.
fn slit(m: &mut MeshBuilder, base: Vec3, normal: Vec3, w: f32, h: f32) {
    let right = Vec3::Y.cross(normal) * (w * 0.5);
    let p = base + normal * 0.02;
    m.quad(
        [
            p - right,
            p + right,
            p + right + v(0.0, h, 0.0),
            p - right + v(0.0, h, 0.0),
        ],
        1.0,
    );
}

/// The overhanging parapet of a wall run, carried on corbels (machicolations): a band `out`
/// metres proud of the outer face `c` (`dir` is -1 for a face looking to -x or -z, 1 otherwise)
/// from `a` to `b` along the wall, `y` the wall top; the corbels stand every 1.3 m under it.
fn machicolation(m: &mut MeshBuilder, along_x: bool, a: f32, b: f32, c: f32, dir: f32, y: f32) {
    let out = 0.6;
    let (lo, hi) = (c.min(c + dir * out), c.max(c + dir * out));
    // The band, and then the stub corbels of three courses under it.
    if along_x {
        m.cuboid(v(a, y - 1.1, lo), v(b, y, hi), 1.0);
    } else {
        m.cuboid(v(lo, y - 1.1, a), v(hi, y, b), 1.0);
    }
    let n = ((b - a) / 1.3).floor().max(1.0) as u32;
    for i in 0..n {
        let t = a + 0.35 + 1.3 * i as f32;
        for (inset, drop) in [(0.0, 0.5), (0.2, 1.0)] {
            let (l, h2) = (
                c.min(c + dir * (out - inset)),
                c.max(c + dir * (out - inset)),
            );
            if along_x {
                m.cuboid(v(t, y - 1.1 - drop, l), v(t + 0.5, y - 1.1, h2), 1.0);
            } else {
                m.cuboid(v(l, y - 1.1 - drop, t), v(h2, y - 1.1, t + 0.5), 1.0);
            }
        }
    }
}

/// A castle on a hilltop (v1.21, detailed in v1.23): a curtain wall of rough stone round a
/// courtyard with machicolated parapets and merlons, arrow slits, four round corner towers with
/// conical roofs (two in slate, two in tile), a gatehouse with a pointed arched passage on the +z
/// side, a square keep with a hipped roof, string courses and a corner turret, and a tiled hall
/// along the east wall. About 42 by 32 m; its ground level is y = 0 and a plinth runs 3 m below
/// it to meet a slope.
#[must_use]
pub fn castle() -> Parts {
    let mut out = Parts::new();
    let (hx, hz, t) = (21.0f32, 16.0f32, 1.8f32);
    let wall_h = 9.0;
    castle_foot(out.on(Surface::CastleStone), hx + 0.6, hz + 0.6, 5.0);
    let a = out.on(Surface::Ashlar);
    // Dressings in ashlar: the corbelled parapets with their merlons (outer faces: -z north,
    // +x east, -x west, +z south).
    for (along_x, a0, a1, c, dir) in [
        (true, -hx, hx, -hz, -1.0),
        (false, -hz, hz, hx, 1.0),
        (false, -hz, hz, -hx, -1.0),
        (true, -hx, -4.5, hz, 1.0),
        (true, 4.5, hx, hz, 1.0),
    ] {
        machicolation(a, along_x, a0, a1, c, dir, wall_h);
        merlons(a, along_x, a0, a1, c + dir * 0.6, wall_h, -dir * 0.6);
    }
    // The gatehouse: higher than the wall, a pointed arched passage, a corbelled parapet.
    let mut gate = MeshBuilder::new();
    arched_wall(&mut gate, 9.0, 13.0, 6.0, 4.5, 2.1, 3.6, 1.5, true);
    out.on(Surface::CastleStone)
        .append_at(&gate, v(-4.5, 0.0, hz));
    let a = out.on(Surface::Ashlar);
    machicolation(a, true, -4.5, 4.5, hz, 1.0, 13.0);
    merlons(a, true, -4.5, 4.5, hz + 0.6, 13.0, -0.6);
    // The curtain wall in rough stone: north, east, west and the two halves of the south wall.
    let s = out.on(Surface::CastleStone);
    s.cuboid(v(-hx, 0.0, -hz), v(hx, wall_h, -hz + t), 2.2);
    s.cuboid(v(hx - t, 0.0, -hz), v(hx, wall_h, hz), 2.2);
    s.cuboid(v(-hx, 0.0, -hz), v(-hx + t, wall_h, hz), 2.2);
    s.cuboid(v(-hx, 0.0, hz - t), v(-4.5, wall_h, hz), 2.2);
    s.cuboid(v(4.5, 0.0, hz - t), v(hx, wall_h, hz), 2.2);
    // Arrow slits along the outer faces, two courses.
    let w = out.on(Surface::Window);
    for i in 0..7u32 {
        let x = -hx + 3.5 + 5.3 * i as f32;
        for y in [2.2f32, 5.6] {
            slit(w, v(x, y, -hz), -Vec3::Z, 0.22, 1.3);
        }
        if i < 2 {
            slit(
                w,
                v(-hx + 4.0 + 6.0 * i as f32, 3.0, hz),
                Vec3::Z,
                0.22,
                1.3,
            );
            slit(w, v(hx - 4.0 - 6.0 * i as f32, 3.0, hz), Vec3::Z, 0.22, 1.3);
        }
    }
    for i in 0..5u32 {
        let z = -hz + 4.0 + 6.0 * i as f32;
        slit(w, v(hx, 3.4, z), Vec3::X, 0.22, 1.3);
        slit(w, v(-hx, 3.4, z), -Vec3::X, 0.22, 1.3);
    }
    // Round towers on the corners: slate on the north pair, tile on the south pair.
    for sx in [-1.0f32, 1.0] {
        for sz in [-1.0f32, 1.0] {
            let roof = if sz < 0.0 {
                Surface::Slate
            } else {
                Surface::Tile
            };
            let tw = round_tower_roofed(3.6, 14.0, 9.0, false, Surface::CastleStone, roof);
            out.place_at(&tw, v(sx * hx, -1.0, sz * hz));
        }
    }
    let a = out.on(Surface::CastleStone);
    // The keep, with a hipped roof and a turret on its corner.
    a.cuboid(v(-15.0, 0.0, -13.0), v(-4.0, 27.0, -2.0), 2.2);
    let d = out.on(Surface::Ashlar);
    for y in [8.0f32, 14.0, 20.0] {
        d.cuboid(v(-15.2, y, -13.2), v(-3.8, y + 0.6, -1.8), 1.5);
    }
    d.cuboid(v(-15.3, 26.0, -13.3), v(-3.7, 27.0, -1.7), 1.5);
    // Corner quoins up the keep.
    for (qx, qz) in [(-15.0, -13.0), (-4.4, -13.0), (-15.0, -2.4), (-4.4, -2.4)] {
        d.cuboid(v(qx - 0.1, 0.0, qz - 0.1), v(qx + 0.7, 27.0, qz + 0.7), 1.5);
    }
    let mut roof = MeshBuilder::new();
    pyramid(&mut roof, 5.5, 27.0, 11.0, 0.9);
    out.on(Surface::Slate).append_at(&roof, v(-9.5, 0.0, -7.5));
    let tur = round_tower_roofed(1.5, 31.0, 6.0, false, Surface::CastleStone, Surface::Tile);
    out.place_at(&tur, v(-4.0, -1.0, -2.0));
    // Slit windows on the keep faces.
    let w = out.on(Surface::Window);
    for k in 0..3 {
        let x = -13.0 + 3.6 * k as f32;
        for y in [9.0, 16.0] {
            slit(w, v(x + 0.2, y, -2.0), Vec3::Z, 0.4, 1.6);
        }
    }
    // The hall along the east wall, plastered and roofed in tile.
    let a = out.on(Surface::Plaster);
    a.cuboid(v(8.0, 0.0, -11.0), v(hx - t, 10.0, 9.0), 3.0);
    ridge_roof(
        out.on(Surface::Tile),
        [8.0, hx - t],
        [-11.0, 9.0],
        10.0,
        5.5,
        0.6,
    );
    out.on(Surface::Paving)
        .cuboid(v(-hx + t, -0.2, -hz + t), v(hx - t, 0.06, hz - t), 2.0);
    out
}

/// A ruined abbey church (v1.21, Gothic in v1.23): a nave and choir along z (about 10 by 32 m)
/// whose side walls are arcades of pointed arches with stone tracery, broken off at different
/// heights, a west front with a doorway, a
/// choir wall, a crossing tower reduced to a stump, a flagged floor and fallen stones. The west
/// front faces +z; ground level is y = 0 with a plinth below it.
#[must_use]
pub fn abbey_ruin() -> Parts {
    let mut out = Parts::new();
    let mut walls = MeshBuilder::new();
    // A bay with a pointed arched opening and tracery in the head, or a stump of
    // its two piers when broken.
    let bay =
        |m: &mut MeshBuilder, w: f32, h: f32, t: f32, r: f32, spring: f32, yaw: f32, at: Vec3| {
            let mut p = MeshBuilder::new();
            if h > arch_crown(spring, r, true) + 0.4 {
                arched_wall(&mut p, w, h, t, w * 0.5, r, spring, 2.2, true);
                if r < 2.3 && spring > 4.0 {
                    tracery(&mut p, w * 0.5, spring, r, t);
                }
            } else {
                let pier = (w * 0.5 - r).max(0.3);
                p.cuboid(v(0.0, 0.0, -t), v(pier, h, 0.0), 3.0);
                p.cuboid(v(w - pier, 0.0, -t), v(w, h * 0.6, 0.0), 3.0);
            }
            m.append(&p, Quat::from_rotation_y(yaw), at);
        };
    // West front, broken at the north corner.
    bay(
        &mut walls,
        10.0,
        15.0,
        1.5,
        1.9,
        4.4,
        0.0,
        v(-5.0, 0.0, 16.0),
    );
    walls.cuboid(v(-5.0, 15.0, 14.5), v(-3.2, 17.2, 16.0), 3.0);
    // Choir wall to the east.
    bay(
        &mut walls,
        10.0,
        12.5,
        1.4,
        2.2,
        5.5,
        PI,
        v(5.0, 0.0, -16.0),
    );
    // Arcades, broken off at different heights, either side of the crossing: bay start
    // positions along z (the +x side runs towards -z, the -x side towards +z).
    let east_side = [(16.0, 13.2), (10.5, 9.0), (-5.0, 12.4), (-10.5, 6.4)];
    let west_side = [(5.0, 10.5), (10.5, 13.8), (-16.0, 7.0), (-10.5, 11.6)];
    for (z, h) in east_side {
        bay(&mut walls, 5.5, h, 1.2, 1.3, 4.6, FRAC_PI_2, v(5.0, 0.0, z));
    }
    for (z, h) in west_side {
        bay(
            &mut walls,
            5.5,
            h,
            1.2,
            1.3,
            4.6,
            -FRAC_PI_2,
            v(-5.0, 0.0, z),
        );
    }
    // The crossing tower: four walls of 10 m round z = 0, none higher than 17 m.
    for (yaw, at, h) in [
        (0.0, v(-5.0, 0.0, 5.0), 17.0),
        (PI, v(5.0, 0.0, -5.0), 12.0),
        (FRAC_PI_2, v(5.0, 0.0, 5.0), 15.5),
        (-FRAC_PI_2, v(-5.0, 0.0, -5.0), 9.5),
    ] {
        bay(&mut walls, 10.0, h, 1.3, 2.4, 6.2, yaw, at);
    }
    let a = out.on(Surface::Ashlar);
    a.append_at(&walls, Vec3::ZERO);
    a.cuboid(v(-6.5, -4.0, -17.5), v(6.5, -0.05, 17.5), 3.0);
    // The flagged floor and the stones that have fallen.
    out.on(Surface::Stone)
        .cuboid(v(-5.0, -0.2, -16.0), v(5.0, 0.04, 16.0), 2.0);
    let rubble = out.on(Surface::Ashlar);
    for i in 0..60u32 {
        let x = (hash01(7, i) - 0.5) * 17.0;
        let z = (hash01(8, i) - 0.5) * 38.0;
        let (sx, sy, sz) = (
            0.35 + 0.9 * hash01(9, i),
            0.25 + 0.5 * hash01(10, i),
            0.3 + 0.8 * hash01(11, i),
        );
        let mut b = MeshBuilder::new();
        // Sunk into the ground: beyond the flagged slab the terrace is not exactly level.
        b.cuboid(
            v(-sx * 0.5, -0.6, -sz * 0.5),
            v(sx * 0.5, sy, sz * 0.5),
            1.0,
        );
        rubble.append(&b, Quat::from_rotation_y(hash01(12, i) * PI), v(x, 0.0, z));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn well_formed(p: &Parts) {
        assert!(p.triangles() > 0);
        for m in p.0.values() {
            assert!(m.indices.iter().all(|i| (*i as usize) < m.vertices.len()));
            for vx in &m.vertices {
                assert!(Vec3::from(vx.position).is_finite());
                let n = Vec3::from(vx.normal);
                assert!((n.length() - 1.0).abs() < 1e-3, "{n:?}");
            }
        }
    }

    /// Distinct azimuths (about the y axis) of the outermost ring of a prop's vertices.
    fn outer_ring_segments(p: &Parts) -> usize {
        let pts: Vec<(f32, f32)> =
            p.0.values()
                .flat_map(|m| m.vertices.iter())
                .map(|vx| {
                    (
                        vx.position[0].hypot(vx.position[2]),
                        vx.position[2].atan2(vx.position[0]),
                    )
                })
                .collect();
        let rmax = pts.iter().fold(0.0f32, |a, q| a.max(q.0));
        let mut az: Vec<i32> = pts
            .iter()
            .filter(|q| q.0 > rmax - 1e-3)
            .map(|q| ((q.1.rem_euclid(std::f32::consts::TAU)) * 1000.0).round() as i32 % 6283)
            .collect();
        az.sort_unstable();
        az.dedup();
        az.len()
    }

    /// The segment count (second-to-last argument) of every `revolve(`/`lathe(` call in `src`,
    /// with the name of the function it sits in.
    fn revolve_segments(src: &str) -> Vec<(String, u32)> {
        let mut out = Vec::new();
        for key in [".revolve(", " lathe("] {
            for (at, _) in src.match_indices(key) {
                let rest = &src[at + key.len()..];
                let (mut depth, mut end) = (1i32, 0);
                for (i, c) in rest.char_indices() {
                    depth += i32::from(c == '(' || c == '[') - i32::from(c == ')' || c == ']');
                    if depth == 0 {
                        end = i;
                        break;
                    }
                }
                let (mut d, mut commas) = (0i32, Vec::new());
                for (i, c) in rest[..end].trim_end().trim_end_matches(',').char_indices() {
                    d += i32::from(c == '[' || c == '(') - i32::from(c == ']' || c == ')');
                    if c == ',' && d == 0 {
                        commas.push(i);
                    }
                }
                let args = rest[..end].trim_end().trim_end_matches(',');
                let n = commas.len();
                if n < 2 {
                    continue;
                }
                let Ok(seg) = args[commas[n - 2] + 1..commas[n - 1]].trim().parse::<u32>() else {
                    continue;
                };
                let name = src[..at]
                    .rfind("fn ")
                    .map(|f| {
                        let t = &src[f + 3..];
                        t[..t.find(['(', '<']).unwrap_or(0)].to_string()
                    })
                    .unwrap_or_default();
                out.push((name, seg));
            }
        }
        out
    }

    /// Every prop whose faceting was raised keeps at least that many segments on its widest
    /// revolve (ADR-0167).
    #[test]
    fn raised_revolve_segment_counts_do_not_creep_back() {
        let town = include_str!("town.rs");
        let props = include_str!("props.rs");
        let clutter = include_str!("clutter.rs");
        let buildings = include_str!("buildings.rs");
        let table: [(&str, &str, u32); 9] = [
            ("town", "turret", 24),
            ("town", "street_lamp", 16),
            ("town", "flower_pot", 16),
            ("town", "cafe_set", 24),
            ("town", "round_tower_roofed", 32),
            ("town", "face_disc", 32),
            ("props", "well", 32),
            ("props", "hay_bale", 24),
            ("clutter", "wheel", 24),
        ];
        let all = [("town", town), ("props", props), ("clutter", clutter)];
        for (file, name, min) in table {
            let src = all.iter().find(|a| a.0 == file).unwrap().1;
            let best = revolve_segments(src)
                .into_iter()
                .filter(|c| c.0 == name)
                .map(|c| c.1)
                .max();
            assert!(
                best.is_some_and(|b| b >= min),
                "{name}: {best:?}, need {min}"
            );
        }
        let hub = revolve_segments(buildings)
            .into_iter()
            .find(|c| c.0 == "waterwheel");
        assert!(hub.as_ref().is_some_and(|c| c.1 >= 20), "{hub:?}");
    }

    /// Round props must read round at 2 m (edge deviation under about 1 cm): minimum segments of
    /// the outermost ring, so faceting cannot creep back (ADR-0167).
    #[test]
    fn round_props_keep_their_minimum_segment_counts() {
        let table: [(&str, Parts, usize); 2] = [
            ("fountain", fountain(2.4), 48),
            ("barrel", crate::kit::props::barrel(1.0, 0.4), 16),
        ];
        for (name, p, min) in &table {
            let n = outer_ring_segments(p);
            assert!(n >= *min, "{name}: {n} segments, need {min}");
        }
    }

    #[test]
    fn a_tiled_slope_is_courses_whose_butts_face_down_the_slope_and_the_slab_is_otherwise_the_same()
    {
        // A 4 m x 2.2 m slope rising 1 m: eave along x at z = 2, ridge at z = 0.
        let top = [
            v(0.0, 0.0, 2.0),
            v(4.0, 0.0, 2.0),
            v(4.0, 1.0, 0.0),
            v(0.0, 1.0, 0.0),
        ];
        let (mut plain, mut tiled) = (MeshBuilder::new(), MeshBuilder::new());
        slab_with(&mut plain, &top, 0.16, 1.6, false);
        slab_with(&mut tiled, &top, 0.16, 1.6, true);
        let len = top[3].distance(top[0]);
        let k = (len / COURSE).round() as usize;
        // Per run of tiles in a course a ramp and (but the last course) a step: 2 quads, so 4
        // triangles; the width is cut into `runs` runs of about `TILE_RUN`.
        let runs = (4.0 / TILE_RUN).round() as usize;
        assert_eq!(
            tiled.triangles(),
            plain.triangles() - 2 + (4 * k - 2) * runs
        );
        let down = (top[0] - top[3]).normalize();
        let mut steps = 0;
        for vx in tiled.vertices.chunks(4) {
            let n = Vec3::from(vx[0].normal);
            // A step faces down the slope; a ramp does not
            // (the slab's eave edge faces that way too, but is `thick` high).
            let h = (Vec3::from(vx[3].position) - Vec3::from(vx[0].position)).length();
            // A pose lifts a butt by up to 9 mm and rolls it by up to 6 mm.
            if n.dot(down) > 0.99 && (h - COURSE_RISE).abs() < 0.016 {
                steps += 1;
            }
        }
        assert_eq!(steps, (k - 1) * runs);
        // The poses differ from run to run (not a ruled pattern) and are the same every time.
        let rises: std::collections::BTreeSet<u32> = tiled
            .vertices
            .iter()
            .map(|x| (Vec3::from(x.position).y * 1.0e4).round() as i32 as u32)
            .collect();
        assert!(rises.len() > 3 * k, "{} distinct heights", rises.len());
        let mut again = MeshBuilder::new();
        slab_with(&mut again, &top, 0.16, 1.6, true);
        assert_eq!(again, tiled);
        // Triangular hip ends close their last course at the apex without a NaN.
        let mut hip = MeshBuilder::new();
        slab_with(
            &mut hip,
            &[top[0], top[1], v(2.0, 1.0, 0.0)],
            0.16,
            1.6,
            true,
        );
        assert!(
            hip.vertices
                .iter()
                .all(|x| Vec3::from(x.position).is_finite())
        );
    }

    #[test]
    fn a_tiled_house_roof_has_relief_and_a_thatched_one_does_not() {
        let tris = |roofing| {
            let mut spec = TownSpec::from_seed(7, 7.0, 8.0, 2);
            spec.roofing = roofing;
            let (p, _) = townhouse(&spec);
            p.0.get(&roofing).map_or(0, MeshBuilder::triangles)
        };
        assert!(
            tris(Surface::Tile) > 250,
            "{} tile triangles",
            tris(Surface::Tile)
        );
        assert!(tris(Surface::Thatch) < tris(Surface::Tile) / 2);
    }

    #[test]
    fn many_seeds_make_well_formed_distinct_houses() {
        let mut shapes = std::collections::BTreeSet::new();
        for seed in 0..40u32 {
            let spec = TownSpec::from_seed(seed, 5.0 + (seed % 5) as f32, 8.0, 2 + seed % 3);
            let (p, _) = townhouse(&spec);
            well_formed(&p);
            let (lo, hi) = p.bounds();
            assert!(hi.y > spec.wall_top() && lo.y >= -1.3, "{lo:?} {hi:?}");
            shapes.insert((spec.plaster, spec.roofing, spec.pattern, spec.gable_front));
        }
        assert!(shapes.len() >= 12, "{} different looks", shapes.len());
    }

    #[test]
    fn a_house_is_deterministic_and_has_beams_windows_and_a_roof() {
        let s = TownSpec::from_seed(3, 7.0, 8.0, 3);
        assert_eq!(townhouse(&s), townhouse(&s));
        let (p, _) = townhouse(&s);
        for surface in [s.plaster, s.roofing, Surface::Window, Surface::Plank] {
            assert!(
                p.0.get(&surface).is_some_and(|m| !m.is_empty()),
                "{surface:?}"
            );
        }
        assert!(
            p.0.keys()
                .any(|k| matches!(k, Surface::Timber | Surface::TimberRed))
        );
    }

    #[test]
    fn every_roof_shape_and_pattern_builds() {
        for (i, shape) in [RoofShape::Gable, RoofShape::Hip, RoofShape::HalfHip]
            .into_iter()
            .enumerate()
        {
            for pat in [
                Pattern::Plain,
                Pattern::Cross,
                Pattern::Diamond,
                Pattern::KBrace,
                Pattern::Herringbone,
            ] {
                for gf in [false, true] {
                    let mut s = TownSpec::from_seed(i as u32 + 11, 7.0, 7.0, 3);
                    (s.roof, s.pattern, s.gable_front, s.framed) = (shape, pat, gf, true);
                    s.turret = Some(1);
                    s.oriel = Some(0.5);
                    s.balcony = true;
                    well_formed(&townhouse(&s).0);
                }
            }
        }
    }

    #[test]
    fn towers_bridge_wall_castle_and_furniture_are_well_formed() {
        well_formed(&clock_gate(8.0, 7.0, 16.0, 3.6));
        well_formed(&round_tower(2.4, 12.0, 6.0, true, Surface::PlasterCream));
        well_formed(&stone_bridge(4, 7.0, 5.5, 3.4));
        well_formed(&town_wall(24.0, 6.0));
        well_formed(&castle());
        well_formed(&abbey_ruin());
        well_formed(&hanging_sign(1).0);
        well_formed(&hanging_lantern().0);
        well_formed(&street_lamp(3.6).0);
        well_formed(&flower_pot(1));
        well_formed(&cafe_set(1));
        well_formed(&fountain(2.4));
        well_formed(&vine_row(12.0, 1));
        // v1.27: a vine row is a canopy of leaf cards, wires and grapes, not a box.
        let vines = vine_row(5.0, 3);
        assert!(vines.0.contains_key(&Surface::VineLeaf) && vines.0.contains_key(&Surface::Iron));
        assert!(vines.0[&Surface::VineLeaf].triangles() > 1500);
        // v1.28: boulders differ with the seed (sides, stretch, lean), stay inside their radius and
        // are well formed; the lower part is below the origin.
        let mut sizes = std::collections::BTreeSet::new();
        for seed in 0..12 {
            let b = boulder(seed, 2.0);
            well_formed(&b);
            let (lo, hi) = b.bounds();
            assert!(lo.y < -0.5 && hi.y > 0.8 && hi.y < 3.5, "{lo} {hi}");
            assert!(
                lo.x > -5.0 && hi.x < 5.0 && lo.z > -5.0 && hi.z < 5.0,
                "{lo} {hi}"
            );
            sizes.insert(b.0[&Surface::CastleStone].triangles());
        }
        assert!(sizes.len() >= 3, "{sizes:?}");
        // v1.27: the castle stands on a rough-stone footing deep in the hill.
        let castle = castle();
        well_formed(&castle);
        let (lo, _) = castle.bounds();
        assert!(lo.y < -13.0, "footing reaches {}", lo.y);
    }

    #[test]
    fn houses_differ_in_silhouette() {
        let (mut wings, mut sheds, mut skews, mut grounds) =
            (0, 0, 0, std::collections::BTreeSet::new());
        for seed in 0..120u32 {
            let spec = TownSpec::from_seed(seed, 8.0, 9.0, 3);
            let (p, _) = townhouse(&spec);
            well_formed(&p);
            wings += usize::from(spec.wing.is_some());
            sheds += usize::from(spec.shed);
            skews += usize::from(spec.skew != 0.0);
            grounds.insert((spec.ground * 20.0) as i32);
            // A cross-wing stays inside the footprint at the front and the shed behind it.
            let (lo, hi) = p.bounds();
            assert!(
                hi.z < spec.depth * 0.5 + spec.jetty + spec.eave + 1.2,
                "seed {seed}: {hi:?}"
            );
            assert!(
                lo.z > -spec.depth * 0.5 - spec.jetty - 3.5,
                "seed {seed}: {lo:?}"
            );
        }
        assert!(
            wings >= 6 && sheds >= 15 && skews >= 25,
            "{wings} {sheds} {skews}"
        );
        assert!(grounds.len() >= 8, "ground storeys differ: {grounds:?}");
    }

    #[test]
    fn a_house_with_a_cross_wing_steps_back_behind_it() {
        let mut spec = TownSpec::from_seed(5, 9.0, 9.0, 2);
        spec.gable_front = false;
        spec.wing = Some(1);
        spec.door = Some(0.2);
        let with = townhouse(&spec).0;
        let without = townhouse(&TownSpec {
            wing: None,
            ..spec.clone()
        })
        .0;
        assert!(with.triangles() > without.triangles());
        well_formed(&with);
    }

    fn area(m: &MeshBuilder) -> f32 {
        m.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| {
                let p = |k: usize| Vec3::from(m.vertices[t[k] as usize].position);
                (p(1) - p(0)).cross(p(2) - p(0)).length() * 0.5
            })
            .sum()
    }

    #[test]
    fn subdividing_keeps_the_surface_cuts_thin_strips_along_their_length_and_bounds_the_edges() {
        let mut m = MeshBuilder::new();
        m.cuboid(v(0.0, 0.0, 0.0), v(8.0, 3.0, 0.3), 1.0);
        let (before, tris) = (area(&m), m.triangles());
        subdivide(&mut m, 1.5, &|_, _| false);
        assert!((area(&m) - before).abs() < 1e-3, "{} {before}", area(&m));
        assert!(m.triangles() > tris);
        for t in m.indices.as_chunks::<3>().0 {
            for k in 0..3 {
                let (a, b) = (
                    m.vertices[t[k] as usize],
                    m.vertices[t[(k + 1) % 3] as usize],
                );
                assert!(Vec3::from(a.position).distance(Vec3::from(b.position)) <= 1.5 + 1e-4);
            }
        }
        // An 8 m x 0.3 m strip is cut along its length (54 triangles; a 4-fold split per level would be 128).
        let mut strip = MeshBuilder::new();
        strip.quad(
            [
                v(0.0, 0.0, 0.0),
                v(8.0, 0.0, 0.0),
                v(8.0, 0.0, 0.3),
                v(0.0, 0.0, 0.3),
            ],
            1.0,
        );
        subdivide(&mut strip, 1.5, &|_, _| false);
        assert!(strip.triangles() <= 64, "{}", strip.triangles());
        // Faces `skip` refuses are left alone.
        let mut kept = MeshBuilder::new();
        kept.cuboid(v(0.0, 0.0, 0.0), v(8.0, 3.0, 0.3), 1.0);
        subdivide(&mut kept, 1.5, &|_, _| true);
        assert_eq!(kept.triangles(), 12);
    }

    #[test]
    fn a_masonry_storey_does_not_bulge() {
        let mut spec = TownSpec::from_seed(7, 6.0, 8.0, 3);
        // Seed 7 has a stone ground storey, which never bulges (`masonry_height`); this test
        // compares a plaster wall with one given a masonry height.
        spec.stone_ground = false;
        spec.bulge = 0.2;
        let top = spec.wall_top();
        let probe = |spec: &TownSpec, y: f32| {
            (0..40)
                .map(|i| bulge_at(Vec3::new(-3.0 + i as f32 * 0.15, y, 4.0), spec, top).length())
                .fold(0.0f32, f32::max)
        };
        assert!(probe(&spec, 2.0) > 0.02, "a plaster wall bulges at 2 m");
        spec.masonry_to = 2.9;
        assert!(probe(&spec, 2.0) < 1e-6, "a stone storey does not");
        assert!(probe(&spec, 5.0) > 0.02, "the plaster above it does");
    }

    #[test]
    fn walls_bulge_in_the_silhouette_and_the_shading_but_not_at_the_foot_or_the_eaves() {
        let mut spec = TownSpec::from_seed(9, 7.0, 9.0, 3);
        spec.bay = None;
        spec.wing = None;
        spec.shed = false;
        spec.skew = 0.0;
        spec.bulge = 0.2;
        let flat = townhouse(&TownSpec {
            bulge: 0.0,
            ..spec.clone()
        })
        .0;
        let bent = townhouse(&spec).0;
        well_formed(&bent);
        let (pf, pb) = (&flat.0[&spec.plaster], &bent.0[&spec.plaster]);
        assert!(
            pb.triangles() > pf.triangles(),
            "the plaster is cut for the bulge"
        );
        // Compare along the front wall: the farthest front-facing vertex moves by about the
        // amplitude, and the normals there lean away from +z.
        let front = |m: &MeshBuilder| {
            m.vertices
                .iter()
                .filter(|vx| vx.normal[2] > 0.5 && vx.position[2] > spec.depth * 0.5 - 0.1)
                .map(|vx| vx.position[2])
                .fold(f32::MIN, f32::max)
        };
        assert!(
            front(pb) > front(pf) + 0.04,
            "{} vs {}",
            front(pb),
            front(pf)
        );
        let lean = pb
            .vertices
            .iter()
            .filter(|vx| vx.normal[2] > 0.3)
            .map(|vx| vx.normal[0].abs().max(vx.normal[1].abs()))
            .fold(0.0f32, f32::max);
        assert!(lean > 0.06, "the shading varies across the wall: {lean}");
        // The foot of the wall stays on the ground.
        let low = |m: &MeshBuilder| {
            m.vertices
                .iter()
                .map(|vx| vx.position[1])
                .fold(f32::MAX, f32::min)
        };
        assert!((low(pb) - low(pf)).abs() < 1e-3);
    }

    #[test]
    fn windows_stay_exact_rectangles_in_crooked_walls() {
        let (mut moved, mut quads) = (0, 0);
        for seed in 1..16 {
            let mut spec = TownSpec::from_seed(seed, 7.0, 9.0, 3);
            (spec.bay, spec.oriel, spec.wing, spec.shed) = (None, None, None, false);
            (spec.dormers, spec.zwerch, spec.turret, spec.sign) = (0, None, None, false);
            spec.gable_front = false;
            spec.bulge = 0.2; // far more than the village uses: the walls are very crooked
            let flat = townhouse(&TownSpec {
                bulge: 0.0,
                skew: 0.0,
                ..spec.clone()
            })
            .0;
            let bent = townhouse(&spec).0;
            for s in [Surface::Window, Surface::Ceramic] {
                let (Some(f), Some(b)) = (flat.0.get(&s), bent.0.get(&s)) else {
                    continue;
                };
                // Cutting a pane only appends midpoints: the first vertices are its corners.
                let corners = &b.vertices[..f.vertices.len()];
                for (fq, bq) in f.vertices.chunks(4).zip(corners.chunks(4)) {
                    // Every corner of a pane moves by the same offset (exact up to f32 rounding),
                    // and never up or down: the pane stays level and plumb.
                    let d0 = Vec3::from(bq[0].position) - Vec3::from(fq[0].position);
                    for k in 1..4 {
                        let dk = Vec3::from(bq[k].position) - Vec3::from(fq[k].position);
                        assert!((dk - d0).length() < 1e-4, "seed {seed}: {d0} vs {dk}");
                    }
                    quads += 1;
                    moved += usize::from(d0.length() > 0.02);
                }
            }
        }
        assert!(quads > 100, "{quads} panes");
        assert!(
            moved > quads / 10,
            "the walls do carry the panes: {moved}/{quads}"
        );
    }

    #[test]
    fn a_bay_stands_on_corbels_in_front_of_the_wall_and_carries_its_own_roof() {
        let mut spec = TownSpec::from_seed(14, 8.0, 9.0, 3);
        spec.wing = None;
        spec.shed = false;
        spec.bulge = 0.0;
        spec.oriel = None;
        spec.balcony = false;
        spec.jetty = 0.0;
        spec.bay = None;
        let without = townhouse(&spec).0;
        spec.bay = Some(0.5);
        let with = townhouse(&spec).0;
        well_formed(&with);
        assert!(with.triangles() > without.triangles() + 60);
        let front = |p: &Parts| {
            // The window boxes' foliage hangs from the wall whether or not there is a bay.
            p.0.iter()
                .filter(|(s, _)| {
                    !matches!(s, Surface::VineLeaf | Surface::LeafCard | Surface::Flower)
                })
                .flat_map(|(_, m)| m.vertices.iter().map(|vx| vx.position))
                .filter(|q| q[1] > 3.0 && q[1] < 5.5)
                .map(|q| q[2])
                .fold(f32::MIN, f32::max)
        };
        // The wall is at z = 4.5; the bay reaches about 0.95 m beyond it.
        assert!(
            front(&with) > front(&without) + 0.6,
            "{} {}",
            front(&with),
            front(&without)
        );
        // Windows on each facet: more glass quads than before.
        let glass = |p: &Parts| p.0.get(&Surface::Window).map_or(0, MeshBuilder::triangles);
        assert!(glass(&with) >= glass(&without) + 6);
    }

    #[test]
    fn a_zwerchhaus_stands_on_the_eave_line_and_rises_through_the_roof() {
        let mut spec = TownSpec::from_seed(14, 8.0, 9.0, 3);
        spec.wing = None;
        spec.shed = false;
        spec.bulge = 0.0;
        spec.jetty = 0.0;
        spec.dormers = 0;
        spec.roof = RoofShape::Gable;
        spec.gable_front = false;
        spec.pitch = 1.3;
        spec.eave = 0.5;
        spec.zwerch = None;
        let without = townhouse(&spec).0;
        spec.zwerch = Some(0.5);
        let with = townhouse(&spec).0;
        well_formed(&with);
        assert!(with.triangles() > without.triangles() + 40);
        // Its front is flush with the eave (z = 4.5 + 0.5) and stands above the eave's height.
        let at_front = |p: &Parts| {
            p.0.values()
                .flat_map(|m| m.vertices.iter().map(|vx| vx.position))
                .filter(|q| q[2] > 4.9 && q[0] > -0.6 && q[0] < 1.6)
                .map(|q| q[1])
                .fold(f32::MIN, f32::max)
        };
        assert!(
            at_front(&with) > at_front(&without) + 1.5,
            "{} {}",
            at_front(&with),
            at_front(&without)
        );
        // A hipped or gable-front roof has none to carry.
        spec.gable_front = true;
        let a = townhouse(&spec).0.triangles();
        spec.zwerch = None;
        assert_eq!(a, townhouse(&spec).0.triangles());
    }

    #[test]
    fn hipped_dormers_close_their_roof_with_three_slopes() {
        let mut found = false;
        for seed in 0..40u32 {
            let mut spec = TownSpec::from_seed(seed, 9.0, 9.0, 3);
            spec.gable_front = false;
            spec.roof = RoofShape::Gable;
            spec.dormers = 3;
            spec.roofing = Surface::Slate;
            let (parts, _) = townhouse(&spec);
            well_formed(&parts);
            found |= (0..3).any(|i| hash01(seed, 520 + i) > 0.4 && hash01(seed, 520 + i) <= 0.72);
        }
        assert!(found, "no seed picks a hipped dormer");
    }

    /// Window boxes hold leaf cards and petal blooms, not a block of leaf texture with cuboid
    /// flowers (v1.44, ADR-0157).
    #[test]
    fn window_boxes_are_leaf_cards_and_petal_blooms() {
        let mut spec = TownSpec::from_seed(14, 8.0, 9.0, 2);
        spec.wing = None;
        spec.shed = false;
        spec.flower_boxes = false;
        let bare = townhouse(&spec).0;
        spec.flower_boxes = true;
        let boxed = townhouse(&spec).0;
        let tris = |p: &Parts, s: Surface| p.0.get(&s).map_or(0, MeshBuilder::triangles);
        let leaves = tris(&boxed, Surface::LeafCard) - tris(&bare, Surface::LeafCard);
        assert!(leaves >= 400, "{leaves} triangles of leaf cards");
        // A cuboid flower is 12 triangles; a bloom of five two-sided petals is 20.
        let flowers = tris(&boxed, Surface::Flower) - tris(&bare, Surface::Flower);
        assert!(flowers >= 20 * 6, "{flowers} flower triangles");
        assert_eq!(flowers % 20, 0, "every flower is a five-petal bloom");
    }

    /// The base course is single chamfered stones with grooves between them, not one box
    /// (v1.44, ADR-0157): hundreds of triangles, and each stone has its own texture offset.
    #[test]
    fn the_base_course_is_single_stones() {
        let mut spec = TownSpec::from_seed(14, 8.0, 9.0, 2);
        spec.wing = None;
        spec.shed = false;
        let h = townhouse(&spec).0;
        let ashlar = &h.0[&Surface::Course];
        assert!(ashlar.triangles() > 800, "{} triangles", ashlar.triangles());
        let mut offsets: Vec<[i32; 2]> = ashlar
            .vertices
            .iter()
            .map(|vx| [(vx.uv[0] * 1000.0) as i32, (vx.uv[1] * 1000.0) as i32])
            .collect();
        offsets.sort_unstable();
        offsets.dedup();
        assert!(
            offsets.len() > 300,
            "{} distinct texture coordinates",
            offsets.len()
        );
    }

    /// A row of houses, each with one of the front attachments (an oriel, a bay or a balcony, the
    /// only parts that stand clear of the wall), as (name, x range of the attachment, z of the wall
    /// it stands on, the house).
    fn audit_houses() -> Vec<(String, [f32; 2], f32, Parts)> {
        let mut houses = Vec::new();
        for seed in 0..10u32 {
            let (w, d, floors) = (
                6.0 + (seed % 5) as f32 * 1.5,
                7.0 + (seed % 3) as f32,
                2 + seed % 2,
            );
            let mut base = TownSpec::from_seed(seed, w, d, floors);
            base.wing = None;
            (base.bay, base.oriel, base.balcony) = (None, None, false);
            for name in ["oriel", "bay", "balcony"] {
                let mut spec = base.clone();
                let cx = match name {
                    "oriel" => {
                        spec.oriel = Some(0.5);
                        0.5
                    }
                    "bay" => {
                        spec.bay = Some(0.5);
                        0.5
                    }
                    _ => {
                        spec.balcony = true;
                        -1.2
                    }
                };
                houses.push((
                    format!("seed {seed} {name}"),
                    [cx - 1.8, cx + 1.8],
                    (spec.depth + 2.0 * spec.jetty) * 0.5,
                    townhouse(&spec).0,
                ));
            }
        }
        houses
    }

    /// WP6: the roof (Tile, Slate, Thatch; gable, hip, half hip) passes the generic street audit
    /// (texel density, wood isotropy, no coplanar overlaps), so the heroes can be audited roofed.
    #[test]
    fn every_roof_passes_the_street_audit() {
        use crate::kit::audit::{Subject, generic_checks, run};
        let mut subjects = Vec::new();
        for surface in [Surface::Tile, Surface::Slate, Surface::Thatch] {
            for shape in [RoofShape::Gable, RoofShape::Hip, RoofShape::HalfHip] {
                for (dormers, window) in [(0, true), (2, false)] {
                    let rs = RoofSpec {
                        shape,
                        w: 8.0,
                        d: 7.0,
                        y: 6.0,
                        pitch: 1.3,
                        surface,
                        plaster: Surface::Plaster,
                        timber: Surface::Timber,
                        chimney: None,
                        dormers,
                        zwerch: None,
                        seed: 3,
                        gable_window: window,
                        eave: 0.5,
                    };
                    let mut r = Parts::new();
                    roof(&mut r, &rs);
                    subjects.push(Subject::new(format!("{surface:?} {shape:?} d{dormers}"), r));
                }
            }
        }
        let found = run(&subjects, &generic_checks());
        let text: Vec<String> = found
            .iter()
            .map(|(n, f)| format!("{n}: {} {}", f.rule, f.what))
            .collect();
        assert!(
            text.is_empty(),
            "{}",
            text.join(
                "
"
            )
        );
    }

    /// ADR-0165: the oriel's timber posts stood flush with its plaster sides, so the two materials
    /// fought for every pixel of the side panel (hatching that flipped between wood and plaster as
    /// the camera moved). Nothing that stands in front of the wall may share a plane (within 2 mm)
    /// with another surface's face that a viewer can see.
    #[test]
    fn no_two_faces_of_a_front_attachment_lie_in_one_plane_and_overlap() {
        let mut report = std::collections::BTreeMap::<String, (usize, f32)>::new();
        for (name, xs, zf, parts) in audit_houses() {
            let kind = name.rsplit(' ').next().unwrap();
            for (a, b, same, area, at, n) in
                crate::kit::audit::coincident_faces(&parts, 0.002, 0.025)
            {
                // The wall's own windows, boxes and creepers are not attachments: look in front of
                // the wall, within the attachment's width.
                if same && a != b && at.z > zf + 0.1 && at.x > xs[0] && at.x < xs[1] {
                    let (a, b) = if a < b { (a, b) } else { (b, a) };
                    let e = report
                        .entry(format!("{kind} {a:?}/{b:?} n {n:.1?} at {at:.2?}"))
                        .or_default();
                    e.0 += 1;
                    e.1 += area;
                }
            }
        }
        let lines: Vec<String> = report
            .iter()
            .map(|(k, (n, area))| format!("{n:4} pairs {area:.3} m2 {k}"))
            .collect();
        assert!(
            lines.is_empty(),
            "fighting faces:
{}",
            lines.join(
                "
"
            )
        );
    }
}
