//! The town on the ground (v1.18, ADR-0111): terrain height with a river terrace, the hills, the
//! terraced vineyards and the castle hill; where the rows of houses stand, the streets that run
//! between them, the gate, walls, bridge and church. CPU data only; nothing here knows the
//! renderer.

use conventional_3d::kit::hero::HeroKind;
use conventional_3d::kit::{self, HouseSpec, RoofKind, RoofShape, Surface, TownSpec, hash01};

/// Height of the water plane (the river).
pub const WATER_LEVEL: f32 = 0.0;
/// Height of the flat river terrace the town stands on.
pub const PLATEAU: f32 = 3.0;
/// Half-size of the terrain square.
pub const HALF_EXTENT: f32 = 260.0;
/// The market square: x0, z0, x1, z1.
pub const SQUARE: [f32; 4] = [-13.0, -10.0, 13.0, 10.0];
/// Centre of the castle hill.
pub const CASTLE_HILL: [f32; 2] = [-110.0, -130.0];
/// Half extents (x, z) of the castle's footing in its own frame (the kit castle at 1.3 times) and the
/// yaw the castle is turned by (v1.28, ADR-0141).
pub const CASTLE_HALF: [f32; 2] = [28.1, 21.6];
/// Yaw of the castle about Y in radians.
pub const CASTLE_YAW: f32 = 0.6;
/// Where the ruined abbey stands, on a terrace east of the town; its west front faces the town.
pub const ABBEY_AT: [f32; 2] = [64.0, -40.0];
/// Where the mill stands.
pub const MILL_AT: [f32; 2] = [-30.0, 56.0];
/// Height of the ground under the mill.
pub const MILL_GROUND: f32 = 0.9;
/// The road crosses the river here.
pub const BRIDGE_X: f32 = 0.0;
/// Depth along the lane of the arch over it.
pub const LANE_ARCH_DEPTH: f32 = 2.4;
/// Length of the jetty by the mill in metres.
pub const JETTY_LEN: f32 = 5.5;
/// Where the jetty leaves the bank (x, z): the ground is 0.4 m above the water there.
pub const JETTY_AT: [f32; 2] = [-22.0, 55.9];
/// Where the reeds grow, at the water's edge east of the mill (x, z).
pub const REEDS: [[f32; 2]; 7] = [
    [-19.6, 57.6],
    [-18.4, 58.0],
    [-17.4, 58.4],
    [-16.2, 58.8],
    [-15.0, 59.2],
    [-13.8, 59.5],
    [-12.6, 59.8],
];
/// Spans and span length of the bridge.
pub const BRIDGE_SPANS: (u32, f32) = (4, 7.0);

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Smooth value noise over the ground: bilinear between hashed lattice points `scale` metres apart.
pub fn ground_noise(x: f32, z: f32, scale: f32, seed: u32) -> f32 {
    let (x, z) = (x / scale, z / scale);
    let (xi, zi) = (x.floor(), z.floor());
    let (fx, fz) = (smooth(0.0, 1.0, x - xi), smooth(0.0, 1.0, z - zi));
    let at = |i: f32, j: f32| {
        hash01(
            seed.wrapping_mul(0x2545_F491) ^ (xi as i32 + i as i32) as u32,
            (zi as i32 + j as i32) as u32,
        )
    };
    let a = at(0.0, 0.0) + (at(1.0, 0.0) - at(0.0, 0.0)) * fx;
    let b = at(0.0, 1.0) + (at(1.0, 1.0) - at(0.0, 1.0)) * fx;
    a + (b - a) * fz
}

/// How lush or dry the meadow is at (x, z), 0 (lush, dark) to 1 (dry, yellow): smooth noise at
/// 70, 23, 7.5 and 2.6 m, so patches of every size break up the tiling photograph (v1.25).
#[must_use]
pub fn meadow_tone(x: f32, z: f32) -> f32 {
    let v = 0.3 * ground_noise(x, z, 70.0, 1)
        + 0.32 * ground_noise(x, z, 23.0, 2)
        + 0.26 * ground_noise(x, z, 7.5, 3)
        + 0.12 * ground_noise(x, z, 2.6, 4);
    ((v - 0.5) * 3.0 + 0.5).clamp(0.0, 1.0)
}

/// Where wildflowers of colour `kind` grow: clumps of about 6 m, where this is above about 0.66 (each
/// colour has its own clumps).
#[must_use]
pub fn flower_patch(x: f32, z: f32, kind: u32) -> f32 {
    0.65 * ground_noise(x, z, 9.0, 11 + 10 * kind) + 0.35 * ground_noise(x, z, 3.0, 12 + 10 * kind)
}

/// The tint variant of a grove of trees at (x, z), in `0..n`: groves of one tone, with a little
/// per-tree scatter from the cell the tree stands in.
#[must_use]
pub fn grove_tint(x: f32, z: f32, n: usize) -> usize {
    let v = 0.75 * ground_noise(x, z, 38.0, 21) + 0.25 * ground_noise(x, z, 3.1, 22);
    // The noise sits near the middle; spread it over the tints.
    let v = ((v - 0.5) * 2.2 + 0.5).clamp(0.0, 0.999);
    ((v * n as f32) as usize).min(n - 1)
}

/// Where the river's middle line is at `x`.
#[must_use]
pub fn river_z(x: f32) -> f32 {
    74.0 + 3.5 * (x * 0.028).sin() + 1.2 * (x * 0.07 + 1.0).sin()
}

/// How far (x, z) is inside the town's terrace: under 1 is flat ground.
fn terrace_radius(x: f32, z: f32) -> f32 {
    let (dx, dz) = ((x + 9.0) / 76.0, (z - 5.0) / 64.0);
    (dx * dx + dz * dz).sqrt()
}

/// Share (0 to 1) of the terraced vineyard slope at (x, z).
#[must_use]
pub fn vineyard_mask(x: f32, z: f32) -> f32 {
    smooth(-62.0, -78.0, z)
        * smooth(-135.0, -112.0, z)
        * smooth(-46.0, -38.0, x)
        * smooth(105.0, 85.0, x)
}

/// Ground height at (x, z): the natural ground with a terrace under the abbey, so a building of that
/// size stands level (the castle hill has a level crown of its own).
#[must_use]
pub fn height(x: f32, z: f32) -> f32 {
    let level = |c: [f32; 2], r0: f32, r1: f32| {
        let d = ((x - c[0]).powi(2) + (z - c[1]).powi(2)).sqrt();
        (1.0 - smooth(r0, r1, d), natural_height(c[0], c[1]))
    };
    let (ka, ha) = level(ABBEY_AT, 20.0, 34.0);
    let h = natural_height(x, z);
    let h = h + (ha - h) * ka;
    // The castle's rock: a level floor under the walls and a talus of broken rock round it.
    let d = castle_distance(x, z);
    if d >= CASTLE_TALUS_REACH {
        return h;
    }
    let top = natural_height(CASTLE_HILL[0], CASTLE_HILL[1]);
    let near = smooth(0.0, 3.0, d);
    let ledges =
        3.2 * (ground_noise(x, z, 17.0, 31) - 0.5) + 1.6 * (ground_noise(x, z, 5.5, 32) - 0.5);
    let drop = 8.0 * smooth(0.0, 6.0, d);
    let talus = top - drop + ledges * near;
    let w = 1.0 - smooth(8.0, CASTLE_TALUS_REACH, d);
    h + (talus - h) * w
}

/// Cells across the terrain mesh (`kit::tiled_terrain`).
pub const TERRAIN_CELLS: u32 = 346;

/// The height of the terrain *mesh* at (x, z): `height` at the mesh's nodes, linear inside each of
/// its triangles (the quad's diagonal runs from its +x corner to its +z corner, as
/// `kit::tiled_terrain` splits it). Paving and kerbs lie on this, not on `height`: on a slope
/// that curves, the analytic ground is a few centimetres off the mesh between nodes, and the
/// grass came up through the cobbles.
#[must_use]
pub fn ground_mesh(x: f32, z: f32) -> f32 {
    let step = 2.0 * HALF_EXTENT / TERRAIN_CELLS as f32;
    let (fx, fz) = ((x + HALF_EXTENT) / step, (z + HALF_EXTENT) / step);
    let last = (TERRAIN_CELLS - 1) as f32;
    let (i, j) = (fx.floor().clamp(0.0, last), fz.floor().clamp(0.0, last));
    let (u, v) = (fx - i, fz - j);
    let node = |di: f32, dj: f32| {
        height(
            -HALF_EXTENT + (i + di) * step,
            -HALF_EXTENT + (j + dj) * step,
        )
    };
    let (a, b, c, d) = (
        node(0.0, 0.0),
        node(1.0, 0.0),
        node(0.0, 1.0),
        node(1.0, 1.0),
    );
    if u + v <= 1.0 {
        a + u * (b - a) + v * (c - a)
    } else {
        d + (1.0 - u) * (c - d) + (1.0 - v) * (b - d)
    }
}

/// The shoreline: short segments (x, z) to (x, z) along the terrain mesh's contour at the water
/// level, found cell by cell (marching squares). A bank of wet earth is laid along them.
#[must_use]
pub fn shore_segments() -> Vec<([f32; 2], [f32; 2])> {
    let n = TERRAIN_CELLS as usize;
    let step = 2.0 * HALF_EXTENT / TERRAIN_CELLS as f32;
    let at = |i: usize, j: usize| {
        [
            -HALF_EXTENT + i as f32 * step,
            -HALF_EXTENT + j as f32 * step,
        ]
    };
    let heights: Vec<f32> = (0..=n)
        .flat_map(|j| (0..=n).map(move |i| (i, j)))
        .map(|(i, j)| {
            let p = at(i, j);
            height(p[0], p[1]) - WATER_LEVEL
        })
        .collect();
    let h = |i: usize, j: usize| heights[j * (n + 1) + i];
    let mut out = Vec::new();
    for j in 0..n {
        for i in 0..n {
            // Corners counter-clockwise; a crossing on each edge whose ends lie either side.
            let c = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            let mut hits: Vec<[f32; 2]> = Vec::new();
            for k in 0..4 {
                let ((ai, aj), (bi, bj)) = (c[k], c[(k + 1) % 4]);
                let (ha, hb) = (h(ai, aj), h(bi, bj));
                if (ha < 0.0) != (hb < 0.0) {
                    let t = ha / (ha - hb);
                    let (pa, pb) = (at(ai, aj), at(bi, bj));
                    hits.push([pa[0] + (pb[0] - pa[0]) * t, pa[1] + (pb[1] - pa[1]) * t]);
                }
            }
            for pair in hits.as_chunks::<2>().0 {
                out.push((pair[0], pair[1]));
            }
        }
    }
    out
}

/// The height ribbons of paving, kerbs and paths lie on: the terrain mesh plus 30 percent of the sag of
/// the ground along one cell (its second difference, along x and along z, whichever is more). A
/// ribbon 4 cm over the mesh was not enough on a slope that curves (the fall to the mill): the
/// grass came up through the cobbles in patches. Flat ground adds nothing.
#[must_use]
pub fn paved_ground(x: f32, z: f32) -> f32 {
    let s = 2.0 * HALF_EXTENT / TERRAIN_CELLS as f32;
    let h = ground_mesh(x, z);
    let d2x = (ground_mesh(x + s, z) + ground_mesh(x - s, z) - 2.0 * h).abs();
    let d2z = (ground_mesh(x, z + s) + ground_mesh(x, z - s) - 2.0 * h).abs();
    h + 0.3 * d2x.max(d2z).min(0.5)
}

/// Distance in metres from (x, z) to the paving of the streets and the square (0 on it): the
/// meadow's worn edge along the kerbs is drawn by this.
#[must_use]
pub fn paving_distance(x: f32, z: f32) -> f32 {
    let [x0, z0, x1, z1] = SQUARE;
    let mut best = (x0 - x)
        .max(x - x1)
        .max(0.0)
        .hypot((z0 - z).max(z - z1).max(0.0));
    for st in streets() {
        for w in st.points.windows(2) {
            let (a, d) = (w[0], [w[1][0] - w[0][0], w[1][1] - w[0][1]]);
            let l2 = (d[0] * d[0] + d[1] * d[1]).max(1e-6);
            let t = (((x - a[0]) * d[0] + (z - a[1]) * d[1]) / l2).clamp(0.0, 1.0);
            let dist = (x - a[0] - t * d[0]).hypot(z - a[1] - t * d[1]);
            best = best.min((dist - st.width * 0.5).max(0.0));
        }
    }
    best
}

/// How far from the footing the talus blends into the hill.
const CASTLE_TALUS_REACH: f32 = 22.0;

/// Distance in metres from (x, z) to the castle's footing (0 inside it).
#[must_use]
pub fn castle_distance(x: f32, z: f32) -> f32 {
    let (dx, dz) = (x - CASTLE_HILL[0], z - CASTLE_HILL[1]);
    let (s, c) = CASTLE_YAW.sin_cos();
    // Into the castle's frame: the inverse of "turn by yaw".
    let (lx, lz) = (c * dx - s * dz, s * dx + c * dz);
    (lx.abs() - CASTLE_HALF[0])
        .max(0.0)
        .hypot((lz.abs() - CASTLE_HALF[1]).max(0.0))
}

/// Share (0 to 1) of bare rock in the ground at (x, z): all rock at the footing, broken by grass
/// patches further out (the terrain is drawn with rock, dry earth and grass by this).
#[must_use]
pub fn castle_rock(x: f32, z: f32) -> f32 {
    let d = castle_distance(x, z);
    let n = 0.6 * ground_noise(x, z, 4.0, 41) + 0.4 * ground_noise(x, z, 11.0, 42);
    ((1.0 - smooth(3.0, 26.0, d)) * 1.4 + (n - 0.5) * 1.1).clamp(0.0, 1.0)
        * (1.0 - smooth(22.0, 30.0, d))
}

/// Boulders on the castle's rock: (x, z, yaw, radius in metres, seed), larger and denser by the
/// footing, none across the gate's way.
#[must_use]
pub fn castle_rocks() -> Vec<(f32, f32, f32, f32, u32)> {
    let mut out = Vec::new();
    let (s, c) = CASTLE_YAW.sin_cos();
    let mut gz = CASTLE_HILL[1] - 70.0;
    let mut k = 0u32;
    while gz < CASTLE_HILL[1] + 70.0 {
        let mut gx = CASTLE_HILL[0] - 70.0;
        while gx < CASTLE_HILL[0] + 70.0 {
            k += 1;
            let (x, z) = (gx + 4.0 * hash01(k, 1), gz + 4.0 * hash01(k, 2));
            let d = castle_distance(x, z);
            let (dx, dz) = (x - CASTLE_HILL[0], z - CASTLE_HILL[1]);
            let (lx, lz) = (c * dx - s * dz, s * dx + c * dz);
            let gate = lz > 0.0 && lx.abs() < 12.0;
            let p = (1.0 - d / 30.0).max(0.0).powf(0.8) * (0.3 + 0.7 * castle_rock(x, z));
            if d > 0.6 && !(gate && d < 14.0) && hash01(k, 3) < p * 0.95 {
                let r =
                    (0.9 + 2.6 * hash01(k, 4).powf(1.6)) * (1.0 + 0.9 * (1.0 - d / 30.0).max(0.0));
                out.push((x, z, hash01(k, 5) * std::f32::consts::TAU, r, k));
            }
            gx += 4.0;
        }
        gz += 4.0;
    }
    out
}

/// The ground before the building sites are levelled.
fn natural_height(x: f32, z: f32) -> f32 {
    let r_e = terrace_radius(x, z);
    let flat = 1.0 - smooth(0.95, 1.3, r_e);
    let rolling = 0.35 * (x * 0.07).sin() * (z * 0.06).cos() + 0.18 * (x * 0.19 + z * 0.13).sin();
    let r = (x * x + z * z).sqrt();
    // Wooded hills behind the town (north) and either side; the south bank stays lower.
    let ridge = 0.6 + 0.4 * ((x * 0.021 + 0.6).sin() * (z * 0.017 - 0.4).cos());
    let north = 62.0 * smooth(-48.0, -190.0, z) * ridge;
    let sides = 26.0 * smooth(70.0, 190.0, x.abs()) * smooth(95.0, -40.0, z) * ridge;
    let bumps = 5.0 * (x * 0.05 + z * 0.043).sin().abs() * smooth(60.0, 120.0, r);
    let (cx, cz) = (x - CASTLE_HILL[0], z - CASTLE_HILL[1]);
    // A knoll with a level crown 72 m across for the castle, falling to the ridge in 56 m.
    let castle = 40.0 * (1.0 - smooth(36.0, 92.0, (cx * cx + cz * cz).sqrt()));
    let ring = 110.0
        * smooth(170.0, 420.0, r)
        * (0.6 + 0.4 * ((x * 0.011).sin() * (z * 0.013 + 1.0).cos()));
    let hills = north + sides + bumps + castle + ring;
    let mut h = PLATEAU + (rolling + hills) * (1.0 - flat) + 0.15 * rolling * flat;
    // Vineyard terraces: the slope turns into steps of about 2.4 m.
    let m = vineyard_mask(x, z);
    if m > 0.0 {
        let step = 2.4;
        let q = h / step;
        let f = q - q.floor();
        let terr = step * (q.floor() + smooth(0.7, 1.0, f));
        h += (terr - h) * m;
    }
    // The mill's terrace, lower than the town, beside the water.
    let dm = ((x - MILL_AT[0]).powi(2) + (z - MILL_AT[1]).powi(2)).sqrt();
    h += (MILL_GROUND - h) * (1.0 - smooth(7.5, 16.0, dm));
    // The river and its banks; far out it closes into a gorge.
    let d = (z - river_z(x)).abs();
    let carve = (1.0 - smooth(11.0, 17.0, d)) * (1.0 - smooth(230.0, 330.0, r));
    let bed = -2.0;
    h + (bed - h) * carve
}

/// Where the snow mountain of the horizon stands (v1.31, ADR-0144): about nine kilometres off to the
/// south-east, the way the sun's default azimuth points.
pub const PEAK_AT: [f32; 2] = [7000.0, 6000.0];

/// Height of the peak above the plain in metres.
pub const PEAK_HEIGHT: f32 = 2300.0;

/// Ground height of the far country beyond the terrain's square (v1.31, ADR-0144): the terrain's own
/// formula at its edge, then layered ridges that rise with the distance and a snow massif at
/// [`PEAK_AT`]. At the terrain's edge it equals [`height`], so the ring that draws it meets the
/// terrain without a crack. `s` is the Chebyshev distance over the half extent, 1 at the edge.
#[must_use]
pub fn horizon_height(x: f32, z: f32) -> f32 {
    let s = x.abs().max(z.abs()) / HALF_EXTENT;
    let base = natural_height(x, z);
    // Ridges of 700 m and 2.4 km wavelength, growing from the edge outwards.
    let near = 120.0 * ground_noise(x, z, 700.0, 21) * smooth(1.05, 3.0, s);
    let far = 380.0 * ground_noise(x, z, 2400.0, 22) * smooth(2.5, 12.0, s);
    // The massif: a broad cone with a craggy rim, the noise moving the flanks about.
    let d = (x - PEAK_AT[0]).hypot(z - PEAK_AT[1])
        + 700.0 * (ground_noise(x, z, 900.0, 31) - 0.5)
        + 220.0 * (ground_noise(x, z, 260.0, 32) - 0.5);
    // Ridged (v1.32): a steeper cone whose upper part is cut by ridge lines (the creases of a
    // noise), so the summit is a crest and faces, not a soft dome.
    let t = 1.0 - smooth(0.0, 4200.0, d);
    // (v1.34): two scales of crease, the coarse one cutting ridges down the flanks and the fine one
    // gullies in them, both at least a mesh cell of the far ring across (about 400 m).
    let crease = |scale: f32, seed: u32| 1.0 - (2.0 * ground_noise(x, z, scale, seed) - 1.0).abs();
    let ridge = 0.65 * crease(900.0, 33).powi(2) + 0.35 * crease(430.0, 34).powi(2);
    let peak = PEAK_HEIGHT * t.powf(1.9) * (0.5 + 0.5 * ridge * t.sqrt());
    base + near + far + peak
}

/// Palette index along the colour run for the far country at height `h` (v1.31): 0 forest, 1 rock,
/// 2 snow, as a continuous value so a triangle blends them: forest below about 700 m, rock to the
/// snow line near 1500 m (moved about by noise), snow above. `up` is the y of the surface normal
/// over a few hundred metres (v1.35, ADR-0148): snow settles on faces that look up, the snow line
/// drops by 500 m on flat ground and rises as the face tilts, and a face steeper than about 50
/// degrees stays bare rock.
#[must_use]
pub fn horizon_tone(x: f32, z: f32, h: f32, up: f32) -> f32 {
    let line = 1500.0 + 260.0 * (ground_noise(x, z, 380.0, 41) - 0.5) + 900.0 * (0.9 - up);
    // Gullies and wind-scoured faces keep bare rock showing through (about 350 m across), so the
    // snow is streaked, not one pale sheet.
    let streak = smooth(0.3, 0.6, ground_noise(x, z, 350.0, 43));
    let snow = smooth(line - 160.0, line + 160.0, h) * smooth(0.55, 0.8, up) * streak;
    smooth(500.0, 900.0, h) + snow
}

/// The y of the surface normal of [`horizon_height`] at (x, z), from differences over `e` metres.
#[must_use]
pub fn horizon_up(x: f32, z: f32, e: f32) -> f32 {
    let dx = horizon_height(x + e, z) - horizon_height(x - e, z);
    let dz = horizon_height(x, z + e) - horizon_height(x, z - e);
    2.0 * e / (dx * dx + dz * dz + 4.0 * e * e).sqrt()
}

/// Half sizes (x, z) of the church's footprint: nave 9 m wide, 22 m long with the tower at the +z end.
pub const CHURCH_HALF: [f32; 2] = [4.8, 11.2];
/// Half sizes (x, z) of the Rathaus: 14.4 m wide and 11 m deep on the square's north side.
pub const RATHAUS_HALF: [f32; 2] = [7.2, 5.5];

/// A building to place.
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// A town house.
    House(TownSpec),
    /// The tavern: a house of the old kit with a furnished ground floor.
    Tavern(HouseSpec),
    /// The church with its tower.
    Church,
    /// The Rathaus with its arcade, on the north side of the square.
    Rathaus,
    /// The mill with the wheel on its +x side.
    Mill,
    /// A burnt-out barn: charred timber and soot (the char material state).
    Barn(HouseSpec),
    /// The gate tower with a clock: a passage along its local z, `[w, d, h, passage]`.
    Gate([f32; 4]),
    /// A round tower: radius, height, roof height, onion roof.
    Tower([f32; 3], bool),
    /// A stretch of wall along local x: length and height.
    Wall(f32, f32),
    /// A stone arch over a lane, opening along local z, with a balustraded walk on top (v1.33).
    LaneArch,
    /// The exterior staircase up to the walk of the arch: its rise (v1.33).
    Stair(f32),
    /// A pergola of climbing roses along local x: its length (v1.33).
    Pergola(f32),
    /// A jetty from the bank along local +z with a moored boat: its length. Its footprint is the
    /// whole of it, the bank end at the near edge; it stands on the water line (v1.33).
    Jetty(f32),
    /// A clump of reeds at the water's edge: the variation seed (v1.33).
    Reeds(u32),
    /// A street that climbs the slope down to the mill in broad low steps between kerbs: its
    /// length along local z (v1.34).
    SteppedStreet(f32),
    /// A bed of roses along local x: its length (v1.34).
    RoseBed(f32),
}

/// A building at (x, z), turned by `yaw` about Y (front faces +z at yaw 0).
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    /// What it is.
    pub kind: Kind,
    /// Position of the middle of its footprint.
    pub at: [f32; 2],
    /// Rotation about Y in radians.
    pub yaw: f32,
}

impl Placed {
    /// Half sizes (x, z) of the footprint before turning (the walls, not the eaves).
    #[must_use]
    pub fn half(&self) -> [f32; 2] {
        self.half_at(true)
    }

    /// The half extents of the footprint: with the jetties of the upper floors, or (`jetties` false)
    /// the ground storey's walls only, where a stall may stand under the overhang.
    #[must_use]
    pub fn half_at(&self, jetties: bool) -> [f32; 2] {
        let j = |jetty: f32| if jetties { jetty } else { 0.0 };
        match &self.kind {
            Kind::House(s) => [s.width * 0.5, s.depth * 0.5 + j(s.jetty)],
            Kind::Tavern(s) | Kind::Barn(s) => [s.width * 0.5, s.depth * 0.5 + j(s.jetty)],
            Kind::Church => [CHURCH_HALF[0], CHURCH_HALF[1]],
            Kind::Rathaus => RATHAUS_HALF,
            Kind::Mill => [5.8, 4.1],
            // The town gate (the tall one) is the hero tower with a 5 m wing of wall on each side.
            Kind::Gate(g) if g[2] > 12.0 => [g[0] * 0.5 + 5.0, g[1] * 0.5],
            Kind::Gate(g) => [g[0] * 0.5, g[1] * 0.5],
            Kind::Tower(t, _) => [t[0], t[0]],
            Kind::Wall(l, _) => [*l * 0.5, 0.7],
            Kind::LaneArch => [kit::ARCH_HALF, LANE_ARCH_DEPTH * 0.5 + 0.1],
            Kind::Stair(rise) => [kit::stair_length(*rise) * 0.5, 0.8],
            Kind::Pergola(len) => [*len * 0.5 + 0.2, 1.65],
            Kind::Jetty(len) => [1.7, *len * 0.5],
            Kind::Reeds(_) => [0.5, 0.5],
            Kind::RoseBed(len) => [*len * 0.5 + 0.1, 0.8],
            Kind::SteppedStreet(len) => [kit::STEP_STREET_WIDTH * 0.5 + 0.05, *len * 0.5],
        }
    }

    /// Whether the point (x, z) is inside the footprint grown by `margin`.
    #[must_use]
    pub fn contains(&self, x: f32, z: f32, margin: f32) -> bool {
        self.contains_at(x, z, margin, true)
    }

    /// [`Self::contains`] by the footprint [`Self::half_at`] gives.
    #[must_use]
    pub fn contains_at(&self, x: f32, z: f32, margin: f32, jetties: bool) -> bool {
        let (dx, dz) = (x - self.at[0], z - self.at[1]);
        let (s, c) = self.yaw.sin_cos();
        // Into the building's frame: the inverse of "turn by yaw".
        let (lx, lz) = (c * dx - s * dz, s * dx + c * dz);
        let h = self.half_at(jetties);
        lx.abs() < h[0] + margin && lz.abs() < h[1] + margin
    }
}

/// Sideways shift (metres, along z) of the west street at `x`: a gentle S-bend between the square
/// and the gate (zero at both ends, so the gate and the square keep their place).
#[must_use]
pub fn bend(x: f32) -> f32 {
    if (-66.0..-20.0).contains(&x) {
        3.2 * (std::f32::consts::PI * (x + 20.0) / 46.0).sin()
    } else {
        0.0
    }
}

/// The angle (radians) the street's direction turns from +x at `x`.
fn bend_angle(x: f32) -> f32 {
    if (-66.0..-20.0).contains(&x) {
        let k = std::f32::consts::PI / 46.0;
        (3.2 * k * (k * (x + 20.0)).cos()).atan()
    } else {
        0.0
    }
}

/// Sideways shift (metres, along x) of the north street and of the south road at `z` (v1.23): the
/// north street swings east then west between the square's mouth and the church front, the south
/// road the other way between the square and the bridge gate; both are zero at their ends.
#[must_use]
pub fn bend_x(z: f32) -> f32 {
    let pi = std::f32::consts::PI;
    if (-37.0..-12.0).contains(&z) {
        2.0 * (pi * (z + 37.0) / 25.0).sin()
    } else if (12.0..56.0).contains(&z) {
        -2.2 * (pi * (z - 12.0) / 44.0).sin()
    } else {
        0.0
    }
}

/// The angle (radians) the north street and the south road turn from +z at `z`.
fn bend_x_angle(z: f32) -> f32 {
    let pi = std::f32::consts::PI;
    if (-37.0..-12.0).contains(&z) {
        let k = pi / 25.0;
        (2.0 * k * (k * (z + 37.0)).cos()).atan()
    } else if (12.0..56.0).contains(&z) {
        let k = pi / 44.0;
        (-2.2 * k * (k * (z - 12.0)).cos()).atan()
    } else {
        0.0
    }
}

/// Where a point laid out on the straight grid stands once the streets bend: the west street
/// moves it along z, the north street and the south road along x.
#[must_use]
pub fn street_point(x: f32, z: f32) -> [f32; 2] {
    [x + bend_x(z), z + bend(x)]
}

/// The tavern's specification (also needed by its interior).
#[must_use]
pub fn tavern_spec() -> HouseSpec {
    HouseSpec {
        width: 12.0,
        depth: 9.0,
        floors: 2,
        storey: 3.0,
        jetty: 0.5,
        pitch: 0.8,
        roof: RoofKind::Tile,
        overhang: 0.55,
        chimney: Some(-5.1),
        chimney_from: 3.0,
        door_x: 0.0,
        open_door: true,
        window: [1.0, 1.15, 0.95],
        wall: Surface::PlasterOchre,
        seed: 31,
        ..HouseSpec::default()
    }
}

/// The tavern's outside in the town kit: the same walls, door and storeys as `tavern_spec`.
#[must_use]
pub fn tavern_town_spec() -> TownSpec {
    use conventional_3d::kit::Pattern;
    let mut s = TownSpec::from_seed(31, 12.0, 9.0, 2);
    s.ground = 3.0;
    s.storey = 3.0;
    s.jetty = 0.5;
    s.pitch = 1.0;
    s.roof = RoofShape::Gable;
    s.roofing = Surface::Tile;
    s.gable_front = false;
    s.plaster = Surface::PlasterOchre;
    s.timber = Surface::Timber;
    s.pattern = Pattern::Cross;
    s.framed = true;
    s.stone_ground = false;
    s.dormers = 2;
    s.chimney = Some(-5.1);
    s.oriel = None;
    s.turret = None;
    s.balcony = false;
    s.shutters = true;
    s.flower_boxes = true;
    s.sign = false;
    s.door = Some(0.5);
    s.open_door = true;
    s.drainpipe = false;
    // The tavern's inside is built for a plain gabled box.
    s.wing = None;
    s.shed = false;
    s.skew = 0.0;
    s.eave = 0.5;
    s.bay = None;
    s.bulge = 0.0;
    s
}

/// The hero type of a house of width `w` (01-design-brief section 4): a narrow cottage under 6.2 m,
/// a merchant house from 7.6 m, the burgher house between. The width is already inside the type's
/// own range (`kit::hero` clamps to it), so lot and building are the same size.
#[must_use]
pub fn hero_kind(w: f32) -> HeroKind {
    if w >= 7.6 {
        HeroKind::Merchant
    } else if w < 6.2 {
        HeroKind::Narrow
    } else {
        HeroKind::Burgher
    }
}

/// The widest and narrowest lot of a hero type (the clamps of `kit::hero`).
const fn width_range(kind: HeroKind) -> (f32, f32) {
    match kind {
        HeroKind::Merchant => (7.5, 9.5),
        HeroKind::Narrow => (5.5, 6.5),
        _ => (5.5, 7.5),
    }
}

/// How deep a house of `kind` is (inside the hero's own clamp), from a hash of its seed.
fn hero_depth(kind: HeroKind, seed: u32) -> f32 {
    let h = hash01(seed, 3);
    match kind {
        HeroKind::Merchant => 9.0 + 0.6 * h,
        HeroKind::Narrow => 6.6 + 0.6 * h,
        _ => 7.2 + 1.2 * h,
    }
}

/// The hero lot of a house: its kind and the width, depth and storeys the hero is built for.
#[must_use]
pub fn hero_lot(spec: &TownSpec) -> (HeroKind, kit::hero::Lot) {
    let kind = hero_kind(spec.width);
    (
        kind,
        kit::hero::Lot {
            width: spec.width,
            depth: spec.depth,
            floors: spec.floors,
        },
    )
}

/// The hero a placed building is built as, with its lot and seed: houses by their width, the
/// church, the Rathaus, the town gate (the tall one) and the mill. `None` for everything built by
/// the older or the plain street kit. The build and the street audit both read this, so what is
/// audited is what stands.
#[must_use]
pub fn hero_of(p: &Placed) -> Option<(HeroKind, kit::hero::Lot, u32)> {
    let lot = |width: f32, depth: f32, floors: u32| kit::hero::Lot {
        width,
        depth,
        floors,
    };
    match &p.kind {
        Kind::House(s) => {
            let (k, l) = hero_lot(s);
            Some((k, l, s.seed))
        }
        Kind::Church => Some((
            HeroKind::Church,
            lot(CHURCH_HALF[0] * 2.0, CHURCH_HALF[1] * 2.0, 1),
            9,
        )),
        Kind::Rathaus => Some((
            HeroKind::Rathaus,
            lot(RATHAUS_HALF[0] * 2.0, RATHAUS_HALF[1] * 2.0, 2),
            5,
        )),
        Kind::Gate(g) if g[2] > 12.0 => Some((HeroKind::GateTower, lot(g[0], g[1], 3), 3)),
        Kind::Mill => Some((HeroKind::Mill, lot(8.0, 8.0, 2), 8)),
        _ => None,
    }
}

/// A row of houses along a street edge: `p0` is the left end of the line seen from the street,
/// `yaw` the way the fronts face, `len` the length to fill. Every lot is one of the hero house
/// types and as wide as the type is built (`hero_kind`): the lots are laid with widths about
/// `target` metres that differ by a fifth, scaled to fill `len`; a run too short for the narrowest
/// house stays an alley. Storeys and depths follow hashes of `seed`.
fn row(
    out: &mut Vec<Placed>,
    p0: [f32; 2],
    yaw: f32,
    len: f32,
    seed: u32,
    floors: [u32; 2],
    (target, stagger): (f32, f32),
) {
    let (s, c) = yaw.sin_cos();
    let (u, f) = ([c, -s], [s, c]);
    let n = ((len / target).floor() as usize).max(1);
    if len < 5.4 {
        return;
    }
    let weights: Vec<f32> = (0..n)
        .map(|i| 0.85 + 0.35 * hash01(seed, 100 + i as u32))
        .collect();
    let total: f32 = weights.iter().sum();
    let mut x = 0.0;
    for (i, wt) in weights.iter().enumerate() {
        let hs = seed.wrapping_mul(31).wrapping_add(i as u32 * 7 + 1);
        let kind = hero_kind(len * wt / total);
        let (lo, hi) = width_range(kind);
        let w = (len * wt / total).clamp(lo, hi);
        let depth = hero_depth(kind, hs);
        let nf = (floors[0] + (hash01(hs, 4) * (floors[1] - floors[0] + 1) as f32) as u32)
            .min(floors[1])
            .min(3);
        let mut spec = TownSpec::from_seed(hs, w, depth, nf);
        // Facts the kit's old tests and the bounce boxes read.
        spec.jetty = if nf > 1 && kind != HeroKind::Narrow {
            0.4
        } else {
            0.0
        };
        let back = stagger * (0.4 + 1.8 * hash01(hs, 5));
        let mid = x + w * 0.5;
        let p = [p0[0] + u[0] * mid, p0[1] + u[1] * mid];
        let d = depth * 0.5 + back;
        out.push(Placed {
            kind: Kind::House(spec),
            at: [p[0] - f[0] * d, p[1] - f[1] * d],
            yaw,
        });
        x += w;
    }
}

/// Every building of the town.
#[must_use]
pub fn buildings() -> &'static [Placed] {
    static CELL: std::sync::OnceLock<Vec<Placed>> = std::sync::OnceLock::new();
    CELL.get_or_init(compute_buildings)
}

fn compute_buildings() -> Vec<Placed> {
    use std::f32::consts::{FRAC_PI_2, PI};
    let mut b: Vec<Placed> = Vec::new();
    // The market square: rows on its four sides with the streets' mouths between them.
    // The Rathaus with its arcade fills the north side of the square west of the north street.
    b.push(Placed {
        kind: Kind::Rathaus,
        at: [-13.0 + RATHAUS_HALF[0], -10.0 - RATHAUS_HALF[1]],
        yaw: 0.0,
    });
    row(&mut b, [6.25, -10.0], 0.0, 6.75, 12, [3, 4], (7.2, 0.0));
    row(
        &mut b,
        [13.0, -10.0],
        -FRAC_PI_2,
        3.9,
        13,
        [3, 4],
        (7.2, 0.0),
    );
    row(&mut b, [13.0, 6.1], -FRAC_PI_2, 3.9, 14, [3, 4], (7.2, 0.0));
    row(&mut b, [13.0, 10.0], PI, 10.25, 15, [3, 4], (7.2, 0.0));
    row(&mut b, [-2.75, 10.0], PI, 10.25, 16, [3, 4], (7.2, 0.0));
    row(
        &mut b,
        [-13.0, 10.0],
        FRAC_PI_2,
        7.5,
        17,
        [3, 4],
        (7.2, 0.0),
    );
    row(
        &mut b,
        [-13.0, -2.5],
        FRAC_PI_2,
        7.5,
        18,
        [3, 4],
        (7.2, 0.0),
    );
    b.push(Placed {
        kind: Kind::Tavern(tavern_spec()),
        at: [17.5, 0.0],
        yaw: -FRAC_PI_2,
    });
    // The west street to the gate: two long rows.
    let first = b.len();
    row(&mut b, [-61.8, -2.7], 0.0, 37.3, 21, [2, 4], (7.2, 0.7));
    row(&mut b, [-24.5, 2.7], PI, 37.3, 22, [2, 4], (7.2, 0.7));
    // Both rows follow the bend of the street (v1.21): shifted sideways and turned with it.
    for p in &mut b[first..] {
        p.at[1] += bend(p.at[0]);
        // Half the street's turn: whole turns would make neighbours' corners collide.
        p.yaw -= 0.5 * bend_angle(p.at[0]);
    }
    // The north street to the church.
    row(
        &mut b,
        [1.75, -22.0],
        FRAC_PI_2,
        14.0,
        23,
        [2, 4],
        (7.2, 0.4),
    );
    row(
        &mut b,
        [6.25, -36.0],
        -FRAC_PI_2,
        14.0,
        24,
        [2, 4],
        (7.2, 0.4),
    );
    // The south road to the bridge; the north street and the south road follow their bends (v1.23),
    // turned by half of it.
    let bend_from = b.len() - 2;
    row(
        &mut b,
        [-2.7, 50.0],
        FRAC_PI_2,
        21.5,
        25,
        [2, 3],
        (7.2, 0.5),
    );
    row(
        &mut b,
        [2.7, 22.0],
        -FRAC_PI_2,
        28.0,
        26,
        [2, 3],
        (7.2, 0.5),
    );
    for p in &mut b[bend_from..] {
        p.at[0] += bend_x(p.at[1]);
        p.yaw += 0.5 * bend_x_angle(p.at[1]);
    }
    b.push(Placed {
        kind: Kind::Church,
        at: [4.0, -48.2],
        yaw: 0.0,
    });
    // Lanes behind the main streets: south-west, east and north-east.
    row(&mut b, [-62.0, 33.3], 0.0, 36.0, 27, [2, 3], (6.0, 0.6));
    row(&mut b, [-26.0, 38.7], PI, 36.0, 28, [2, 3], (6.0, 0.6));
    row(&mut b, [14.0, 33.3], 0.0, 36.0, 29, [2, 3], (6.0, 0.6));
    row(&mut b, [50.0, 38.7], PI, 36.0, 30, [2, 3], (6.0, 0.6));
    row(&mut b, [20.5, -29.7], 0.0, 29.5, 31, [2, 3], (6.0, 0.6));
    row(&mut b, [50.0, -24.3], PI, 29.5, 32, [2, 3], (6.0, 0.6));
    // The gate tower with its clock, the walls and the corner towers.
    b.push(Placed {
        kind: Kind::Gate([8.0, 7.0, 15.5, 3.8]),
        at: [-66.0, 0.0],
        yaw: FRAC_PI_2,
    });
    for (z, s) in [(44.0f32, 1.0f32), (-44.0, -1.0)] {
        b.push(Placed {
            kind: Kind::Wall(32.0, 6.5),
            at: [-66.0, s * 25.0],
            yaw: FRAC_PI_2,
        });
        b.push(Placed {
            kind: Kind::Tower([2.8, 9.0, 6.0], false),
            at: [-66.0, z],
            yaw: 0.0,
        });
    }
    // The bridge gate: a gatehouse between twin round towers at the town end of the bridge.
    b.push(Placed {
        kind: Kind::Gate([7.0, 4.0, 8.5, 4.0]),
        at: [BRIDGE_X, 57.0],
        yaw: 0.0,
    });
    for s in [-1.0f32, 1.0] {
        b.push(Placed {
            kind: Kind::Tower([2.5, 11.0, 6.5], true),
            at: [BRIDGE_X + s * 6.3, 57.0],
            yaw: 0.0,
        });
    }
    // Mill by the water: its +x side (with the wheel) faces the river, to the south.
    b.push(Placed {
        kind: Kind::Mill,
        at: MILL_AT,
        yaw: -FRAC_PI_2,
    });
    // The burnt barn at the edge of the town.
    b.push(Placed {
        kind: Kind::Barn(HouseSpec {
            width: 10.0,
            depth: 7.0,
            floors: 1,
            storey: 3.4,
            jetty: 0.0,
            pitch: 0.8,
            chimney: None,
            seed: 21,
            wall: Surface::Plaster,
            ..HouseSpec::default()
        }),
        at: [72.0, 38.0],
        yaw: 0.5,
    });
    lane_features(&mut b);
    b
}

/// The whole lane to the mill: it runs straight down the slope to the mill's gable, clear of the
/// corner of the last house of the south-west lane.
const MILL_LANE_FULL: [[f32; 2]; 5] = [
    [-12.0, 12.0],
    [-18.0, 25.0],
    [-23.0, 36.0],
    [-24.0, 44.0],
    [-25.0, 52.5],
];

/// Where the lane is `t` of the way along its segment `i`, and the unit direction of the segment.
fn lane_at(i: usize, t: f32) -> ([f32; 2], [f32; 2]) {
    let (a, b) = (MILL_LANE_FULL[i], MILL_LANE_FULL[i + 1]);
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = d[0].hypot(d[1]);
    ([a[0] + d[0] * t, a[1] + d[1] * t], [d[0] / l, d[1] / l])
}

/// The stretch of the lane to the mill where the ground falls from the town's terrace to the mill's
/// (v1.34), found by walking the lane over the height field: the stepped street covers it. Computed
/// once, since `buildings()` is called per query.
fn step_street() -> &'static Placed {
    static CELL: std::sync::OnceLock<Placed> = std::sync::OnceLock::new();
    CELL.get_or_init(|| {
        let lane = MILL_LANE_FULL;
        let (mut top, mut foot) = (None, None);
        for w in lane.windows(2) {
            let l = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
            for k in 0..(l * 4.0) as usize {
                let t = k as f32 / (l * 4.0);
                let p = [
                    w[0][0] + (w[1][0] - w[0][0]) * t,
                    w[0][1] + (w[1][1] - w[0][1]) * t,
                ];
                let h = height(p[0], p[1]);
                // The last point still on the terrace is the head, the first on the mill's ground
                // after it the foot.
                if foot.is_none() && h > PLATEAU - 0.1 {
                    top = Some(p);
                } else if top.is_some() && foot.is_none() && h < MILL_GROUND + 0.1 {
                    foot = Some(p);
                }
            }
        }
        let (a, b) = (
            top.expect("the lane leaves the terrace"),
            foot.expect("and reaches the mill"),
        );
        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
        Placed {
            kind: Kind::SteppedStreet(dx.hypot(dz)),
            at: [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5],
            yaw: dx.atan2(dz),
        }
    })
}

/// What stands on and over the lane to the mill and at the water (v1.33): the stone arch with its
/// walk and the staircase up to it, a pergola of roses, the jetty with its boat, and reeds.
fn lane_features(b: &mut Vec<Placed>) {
    use std::f32::consts::FRAC_PI_2;
    // The arch opens along the lane (its local z), so it is turned by the lane's heading.
    let (at, d) = lane_at(1, 0.1);
    let yaw = d[0].atan2(d[1]);
    b.push(Placed {
        kind: Kind::LaneArch,
        at,
        yaw,
    });
    // The staircase begins where the arch's wing ends (along its local -x) and climbs toward it.
    let rise = kit::ARCH_DECK;
    let off = kit::ARCH_HALF + kit::stair_length(rise) * 0.5;
    let (s, c) = yaw.sin_cos();
    b.push(Placed {
        kind: Kind::Stair(rise),
        // On the west side, in the meadow: the houses of the south road stand on the east side.
        at: [at[0] - off * c, at[1] + off * s],
        yaw: yaw + std::f32::consts::PI,
    });
    // The pergola runs along the lane (its local x) further up.
    let (at, d) = lane_at(0, 0.78);
    b.push(Placed {
        kind: Kind::Pergola(3.5),
        at,
        yaw: (-d[1]).atan2(d[0]),
    });
    b.push(Placed {
        kind: Kind::Jetty(JETTY_LEN),
        at: [JETTY_AT[0], JETTY_AT[1] + JETTY_LEN * 0.5],
        yaw: 0.0,
    });
    b.push(step_street().clone());
    // Two beds of roses in the meadow beside the lane, 2.6 m east of its axis.
    for t in [0.05, 0.65] {
        let (p, d) = lane_at(2, t);
        b.push(Placed {
            kind: Kind::RoseBed(3.6),
            at: [p[0] + d[1] * 2.6, p[1] - d[0] * 2.6],
            yaw: (-d[1]).atan2(d[0]),
        });
    }
    for (i, p) in REEDS.iter().enumerate() {
        b.push(Placed {
            kind: Kind::Reeds(i as u32),
            at: *p,
            yaw: i as f32 * FRAC_PI_2,
        });
    }
}

/// The footpaths worn through the meadows (v1.34): dirt with a dry verge, from the foot of the
/// stepped street to the jetty, and from the end of the north-east lane toward the abbey.
#[must_use]
pub fn footpaths() -> &'static [Street] {
    static CELL: std::sync::OnceLock<Vec<Street>> = std::sync::OnceLock::new();
    CELL.get_or_init(compute_footpaths)
}

fn compute_footpaths() -> Vec<Street> {
    let j = [JETTY_AT[0], JETTY_AT[1] - 0.3];
    let f = step_street();
    let Kind::SteppedStreet(len) = f.kind else {
        unreachable!("step_street is a stepped street")
    };
    let (s, c) = f.yaw.sin_cos();
    let foot = [f.at[0] + s * len * 0.5, f.at[1] + c * len * 0.5];
    vec![
        Street {
            // Straight: a bend this short folds the verge over itself into jagged shards.
            points: vec![foot, j],
            width: 1.3,
        },
        Street {
            // The first leg runs on straight out of the lane, so the path leaves its end square.
            points: vec![[56.0, -27.0], [58.0, -27.0], [60.0, -32.0], [59.0, -38.0]],
            width: 1.5,
        },
        // The east lane ends in a worn path, not in a square edge of setts.
        Street {
            points: vec![[56.0, 36.0], [58.0, 36.0], [62.0, 37.0]],
            width: 1.5,
        },
    ]
}

/// Street lamps (x, z): the square, then the streets.
pub const LAMPS: [[f32; 2]; 11] = [
    [-9.5, -7.5],
    [9.5, -7.5],
    [-9.5, 7.5],
    [9.5, 7.5],
    [0.0, -9.0],
    [0.0, 9.0],
    [-30.0, 0.0],
    [-45.0, 0.0],
    [4.0, -26.0],
    [0.0, 30.0],
    [0.0, 44.0],
];
/// Cafe tables with their chairs (x, z).
pub const CAFE: [[f32; 2]; 9] = [
    [-8.5, -8.4],
    [-5.0, -8.4],
    [-1.5, -8.2],
    [7.0, -8.6],
    [-8.0, 8.5],
    [-4.5, 8.7],
    [5.0, 8.6],
    [8.5, 8.4],
    [11.4, -2.5],
];
/// Barrels (even index) and crates (odd) (x, z).
pub const CRATES: [[f32; 2]; 8] = [
    [-12.3, 5.0],
    [-12.4, 6.0],
    [12.4, -8.6],
    [-1.8, 9.7],
    [3.4, 9.8],
    [-8.0, -9.7],
    [-20.0, 2.0],
    [-35.5, -2.0],
];

/// Flower pots along the facades of the west street (x, z).
#[must_use]
pub fn pots() -> Vec<[f32; 2]> {
    (0..38u32)
        .map(|i| {
            let x = -61.0 + i as f32 + 0.9 * hash01(7, i);
            [x, bend(x) + if i % 2 == 0 { -2.55 } else { 2.55 }]
        })
        .collect()
}

/// Cables across the streets: both ends (x, height above the ground, z), hung from the facades.
#[must_use]
pub fn cables() -> Vec<([f32; 3], [f32; 3])> {
    let mut out = Vec::new();
    let mut x = -58.0;
    while x < -28.0 {
        let z = bend(x);
        out.push(([x, 5.0, z - 2.9], [x, 5.1, z + 2.9]));
        x += 7.3;
    }
    for z in [-17.0, -26.0, -33.0] {
        let s = bend_x(z);
        out.push(([1.8 + s, 5.0, z], [6.2 + s, 5.1, z]));
    }
    for z in [18.0, 28.0, 38.0] {
        let s = bend_x(z);
        out.push(([-2.8 + s, 5.0, z], [2.8 + s, 5.1, z]));
    }
    out
}

/// The bunting of the town (R31): one string across each of the three main streets, both ends
/// (x, height above the ground, z) hung from the facades, never at the height of the lamps.
#[must_use]
pub fn bunting() -> Vec<([f32; 3], [f32; 3])> {
    let (x, z1, z2) = (-44.0f32, -27.0f32, 31.25f32);
    let (s1, s2) = (bend_x(z1), bend_x(z2));
    let b = buildings();
    // Each end is where a ray from the street's middle first meets a facade (R37), a hand's
    // breadth in front of it; a string whose street has no facade at either side is left out.
    let spans = [
        ([x, bend(x)], [0.0, 1.0], 5.3, 5.1),
        ([4.0 + s1, z1], [1.0, 0.0], 5.4, 5.2),
        ([s2, z2], [1.0, 0.0], 5.2, 5.0),
    ];
    spans
        .into_iter()
        .filter_map(|(c, d, ya, yb)| {
            let hit = |sign: f32| {
                let p = facade(b, c[0], c[1], d[0] * sign, d[1] * sign, 0.5)?;
                Some([p[0] - d[0] * sign * 0.06, p[1] - d[1] * sign * 0.06])
            };
            let (lo, hi) = (hit(-1.0)?, hit(1.0)?);
            Some(([lo[0], ya, lo[1]], [hi[0], yb, hi[1]]))
        })
        .collect()
}

/// How far from the first camera position (x, z) no clutter stands in the way of the view.
pub const EYE_CLEAR: f32 = 8.0;

/// Whether (x, z) blocks the view of a camera at `eye` looking along `dir` (unit; zero when the
/// direction is not known, then everything within [`EYE_CLEAR`] counts): within 1.5 m of the
/// lens, or ahead of it within [`EYE_CLEAR`] metres inside a cone of 26 degrees to each side.
#[must_use]
pub fn blocks_view(p: [f32; 2], eye: [f32; 2], dir: [f32; 2]) -> bool {
    let (dx, dz) = (p[0] - eye[0], p[1] - eye[1]);
    let dist = dx.hypot(dz);
    if dist < 1.5 {
        return true;
    }
    if dist >= EYE_CLEAR {
        return false;
    }
    dir == [0.0, 0.0] || (dx * dir[0] + dz * dir[1]) / dist > 0.9
}

/// Post lamps (x, z), only at the square's edge (R34, R15): the streets carry wall lanterns on the
/// facades, so nothing stands on a walking line.
pub const POST_LAMPS: [[f32; 2]; 4] = [[-12.3, -9.3], [12.3, -9.3], [-12.3, 9.3], [12.3, 9.3]];

/// What a fixture of the plan is: a prop of the street dressing, a market stall or a lamp post.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fixture {
    /// A prop built by `kit::street::prop`.
    Prop(kit::street::PropKind),
    /// A market stall with a sagging canvas.
    Stall,
}

/// A fixture on the ground: what, where (x, z), turned how (about Y) and its builder's seed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fix {
    /// What it is.
    pub what: Fixture,
    /// Position on the ground.
    pub at: [f32; 2],
    /// Rotation about Y.
    pub yaw: f32,
    /// Variation seed.
    pub seed: u32,
}

/// The streets that have houses on both sides and so are dressed: the part of each inside the town
/// (the gate, the bridge and the country beyond have none), with the width between the facades.
fn dressed_streets() -> Vec<kit::street::StreetSpec> {
    let keep = |p: &&[f32; 2]| p[0] > -61.0 && p[1] < 55.0;
    streets()
        .iter()
        .enumerate()
        // The lane to the mill runs through meadow, not between houses.
        .filter(|(i, _)| *i != 4)
        .map(|(_, s)| kit::street::StreetSpec {
            centreline: s.points.iter().filter(keep).copied().collect(),
            width: s.width + 0.1,
        })
        .filter(|s| s.centreline.len() >= 2)
        .collect()
}

/// Every fixture of the town: clustered street dressing along the dressed streets (never in a row,
/// never on the walking line, R34), market stalls on the west side of the square and benches
/// against the square's south houses. Computed once.
#[must_use]
pub fn fixtures() -> &'static [Fix] {
    static CELL: std::sync::OnceLock<Vec<Fix>> = std::sync::OnceLock::new();
    CELL.get_or_init(|| {
        let mut out = Vec::new();
        for (i, s) in dressed_streets().iter().enumerate() {
            for p in kit::street::dressing(s, 4000 + i as u32) {
                out.push(Fix {
                    what: Fixture::Prop(p.kind),
                    at: p.at,
                    yaw: p.yaw,
                    seed: p.seed,
                });
            }
        }
        // Clear of the `square` shot, whose eye stands at x -11, z 2.
        for (k, z) in [-8.0f32, -4.9, 6.0].into_iter().enumerate() {
            out.push(Fix {
                what: Fixture::Stall,
                at: [-9.6, z],
                yaw: std::f32::consts::FRAC_PI_2,
                seed: 70 + k as u32,
            });
        }
        for (k, x) in [-6.5f32, 5.5].into_iter().enumerate() {
            out.push(Fix {
                what: Fixture::Prop(kit::street::PropKind::Bench),
                at: [x, 9.2],
                yaw: std::f32::consts::PI,
                seed: 90 + k as u32,
            });
        }
        out
    })
}

/// Every prop that stands on the ground and could be in front of a lens (x, z): the fixtures
/// and the lamps and the fountain, without the fixtures that would stand in the way of a camera
/// that starts at `eye` looking along `dir` (the build leaves those out, as the old clutter did).
#[must_use]
pub fn props(eye: [f32; 2], dir: [f32; 2]) -> Vec<[f32; 2]> {
    let mut p: Vec<[f32; 2]> = POST_LAMPS.to_vec();
    p.extend(
        fixtures()
            .iter()
            .map(|f| f.at)
            .filter(|a| !blocks_view(*a, eye, dir)),
    );
    p.push([0.0, 0.0]); // the fountain
    p
}

/// What a piece of street clutter is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Thing {
    /// A hand cart with a load.
    Cart,
    /// A stack of crates.
    Crates,
    /// Barrels, one lying on two standing.
    Barrels,
    /// A heap of sacks.
    Sacks,
    /// A stack of firewood.
    Firewood,
    /// Hay bales.
    Hay,
    /// A market stall with a striped awning.
    Stall,
    /// A tradesman's sign post.
    SignPost,
    /// A bench.
    Bench,
    /// A well.
    Well,
}

/// One piece of clutter on the ground: what, where, turned how (its `+x` side along the street).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clutter {
    /// What it is.
    pub thing: Thing,
    /// Position (x, z).
    pub at: [f32; 2],
    /// Rotation about Y.
    pub yaw: f32,
    /// Variation seed.
    pub seed: u32,
}

/// Where a street runs next to its houses: the first point along `(x, z)` in direction `(dx, dz)`
/// (unit) inside a building, at most 6 m away, with `reach` metres of the ray skipped.
fn facade(b: &[Placed], x: f32, z: f32, dx: f32, dz: f32, reach: f32) -> Option<[f32; 2]> {
    let mut t = reach;
    while t < 6.0 {
        let p = [x + dx * t, z + dz * t];
        if b.iter().any(|q| q.contains(p[0], p[1], 0.0)) {
            return Some(p);
        }
        t += 0.05;
    }
    None
}

/// The streets of the town that carry clutter, as polylines with their width (the country roads
/// and the parts outside the walls have none).
fn clutter_streets() -> Vec<Street> {
    let s = streets();
    [0usize, 1, 2, 4, 5, 6, 7]
        .into_iter()
        .map(|i| {
            let mut st = s[i].clone();
            // The west street ends at the gate.
            st.points.retain(|p| p[0] > -64.0);
            st
        })
        .collect()
}

/// Street clutter by density `props` (0 none, 1 full): carts, crates, barrels, sacks, firewood,
/// hay, benches and sign posts along the street edges, stalls and a well on the square. Placement
/// is seeded and deterministic; each candidate slot keeps its place and kind whatever the density,
/// so a lower density is a subset of a higher one. Nothing stands inside a building, on a
/// lamp, pot, table or crate, in the water, in the middle of a street, or in the way of the first
/// view of a camera at `eye` looking along `dir` ([`blocks_view`]).
#[must_use]
pub fn clutter(props: f32, eye: [f32; 2], dir: [f32; 2]) -> Vec<Clutter> {
    let density = props.clamp(0.0, 1.0);
    let mut out = Vec::new();
    if density <= 0.0 {
        return out;
    }
    let b = buildings();
    let bent = |p: &[f32; 2]| street_point(p[0], p[1]);
    let mut fixed: Vec<[f32; 2]> = LAMPS.iter().chain(&CRATES).map(bent).collect();
    fixed.extend(CAFE);
    fixed.extend(pots());
    fixed.push([0.0, 0.0]);
    let ok = |p: [f32; 2], margin: f32, clear: f32| {
        !b.iter().any(|q| q.contains(p[0], p[1], margin))
            && !in_water(p[0], p[1], 1.0)
            && fixed
                .iter()
                .all(|f| (f[0] - p[0]).hypot(f[1] - p[1]) > clear)
            && !blocks_view(p, eye, dir)
    };
    for (si, st) in clutter_streets().iter().enumerate() {
        let si = si as u32;
        let (mut run, mut k) = (0.0f32, 0u32);
        let mut next = 1.0;
        for w in st.points.windows(2) {
            let (a, c) = (w[0], w[1]);
            let len = (c[0] - a[0]).hypot(c[1] - a[1]);
            if len < 1e-3 {
                continue;
            }
            let (tx, tz) = ((c[0] - a[0]) / len, (c[1] - a[1]) / len);
            let yaw = (-tz).atan2(tx);
            while next < run + len {
                let f = (next - run) / len;
                let (px, pz) = (a[0] + (c[0] - a[0]) * f, a[1] + (c[1] - a[1]) * f);
                for side in [-1.0f32, 1.0] {
                    let key = si * 1000 + k * 2 + u32::from(side > 0.0);
                    let (u, kind) = (hash01(77, key), hash01(78, key));
                    // Against the wall: the house front (where it can be found) less the item.
                    let (nx, nz) = (-tz * side, tx * side);
                    let wall = facade(b, px, pz, nx, nz, 1.2)
                        .map_or(st.width * 0.5, |q| (q[0] - px).hypot(q[1] - pz));
                    let off = (wall - 0.5 - 0.25 * hash01(79, key)).max(0.9);
                    // Against the wall, or one step inside where pots and lamps line it.
                    let at = [0.0, 0.9, 1.6]
                        .into_iter()
                        .map(|back| (off - back).max(0.9))
                        .map(|o| [px + nx * o, pz + nz * o])
                        .find(|p| ok(*p, 0.25, 1.0))
                        .unwrap_or([f32::MAX; 2]);
                    let thing = match (kind * 100.0) as u32 {
                        0..=14 => Thing::Crates,
                        15..=29 => Thing::Barrels,
                        30..=41 => Thing::Sacks,
                        42..=54 => Thing::Firewood,
                        55..=64 => Thing::Cart,
                        65..=73 => Thing::Hay,
                        74..=86 => Thing::Bench,
                        _ => Thing::SignPost,
                    };
                    if u < density * 0.42
                        && ok(at, 0.25, 1.0)
                        && (at[0] - px).hypot(at[1] - pz) > 0.8
                    {
                        // Along the wall, the long side to the street's direction; benches and
                        // signs face the street.
                        out.push(Clutter {
                            thing,
                            at,
                            yaw,
                            seed: key.wrapping_mul(2654435761),
                        });
                    }
                }
                next += 1.7 + 1.5 * hash01(80, si * 1000 + k);
                k += 1;
            }
            run += len;
        }
    }
    // The square: stalls along the sides, a well in a corner.
    let stalls = [
        ([-10.6, 6.2], 0.0f32),
        ([10.4, 5.6], std::f32::consts::PI),
        ([-3.0, -9.0], 0.0),
        ([6.0, 9.2], std::f32::consts::PI),
    ];
    for (i, (p, yaw)) in stalls.into_iter().enumerate() {
        if hash01(81, i as u32) < 0.25 + 0.75 * density && !blocks_view(p, eye, dir) {
            out.push(Clutter {
                thing: Thing::Stall,
                at: p,
                yaw,
                seed: 40 + i as u32,
            });
        }
    }
    if density > 0.3 && !blocks_view([-11.6, -7.4], eye, dir) {
        out.push(Clutter {
            thing: Thing::Well,
            at: [-11.6, -7.4],
            yaw: 0.0,
            seed: 1,
        });
    }
    out
}

/// A climbing plant on a wall (v1.31, ADR-0144): ivy, or a rose in one of three colours.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Climber {
    /// Where the patch stands: the foot of the wall (x, z), already pushed out of the wall.
    pub at: [f32; 2],
    /// Rotation about Y that turns the patch's +Z (its face) away from the wall.
    pub yaw: f32,
    /// 0 ivy, 1 to 3 a rose in red, pink and cream.
    pub kind: u32,
    /// Which of the variant meshes of its kind it is.
    pub variant: u32,
    /// Scale of the patch, 0.8 to 1.35.
    pub scale: f32,
    /// Height in metres above the ground where the foot starts (a rose starts on the step).
    pub lift: f32,
}

/// The climbers of the village: ivy and roses on the open faces of the houses and the walls, found
/// where a point a metre in front of the face is free (not in a building, not in water). Seeded,
/// so the layout never changes; a house takes at most one patch a face, and none beside the door.
#[must_use]
pub fn climbers() -> Vec<Climber> {
    use std::f32::consts::{FRAC_PI_2, PI};
    let b = buildings();
    let mut out = Vec::new();
    for (i, q) in b.iter().enumerate() {
        let i = i as u32;
        // The faces: local outward direction, the half length along it and the half length of
        // the face, the yaw offset that turns a card's +Z to the outward normal.
        let (hw, hd, door) = match &q.kind {
            Kind::House(s) => (
                s.width * 0.5,
                s.depth * 0.5,
                s.door.map_or(f32::MAX, |d| (d - 0.5) * s.width),
            ),
            Kind::Wall(l, _) => (*l * 0.5, 0.7, f32::MAX),
            _ => continue,
        };
        let faces = [
            ([0.0, 1.0], hd, hw, 0.0),
            ([0.0, -1.0], hd, hw, PI),
            ([1.0, 0.0], hw, hd, FRAC_PI_2),
            ([-1.0, 0.0], hw, hd, -FRAC_PI_2),
        ];
        let (s, c) = q.yaw.sin_cos();
        // Local (lx, lz) to world: the inverse of `contains`.
        let world = |lx: f32, lz: f32| [q.at[0] + c * lx + s * lz, q.at[1] - s * lx + c * lz];
        for (f, (n, depth, length, turn)) in faces.into_iter().enumerate() {
            let key = i * 8 + f as u32;
            // Roses and ivy on about three faces in five.
            if hash01(0xC11B, key) > 0.6 {
                continue;
            }
            let usable = length - 0.9;
            if usable < 0.4 {
                continue;
            }
            let along = (hash01(0xC11C, key) * 2.0 - 1.0) * usable;
            // Not in front of the door (the front face of a house).
            if f == 0 && (along - door).abs() < 1.0 {
                continue;
            }
            // The face is local x or z: `along` runs on the other axis.
            let (lx, lz) = if n[0] == 0.0 {
                (along, n[1] * depth)
            } else {
                (n[0] * depth, along)
            };
            let probe = world(lx + n[0] * 1.2, lz + n[1] * 1.2);
            let at = world(lx + n[0] * 0.03, lz + n[1] * 0.03);
            if b.iter()
                .any(|o| o.contains(probe[0], probe[1], 0.1) || o.contains(at[0], at[1], 0.0))
                || in_water(probe[0], probe[1], 0.5)
            {
                continue;
            }
            let kind = match (hash01(0xC11D, key) * 100.0) as u32 {
                0..=44 => 0,
                45..=70 => 1,
                71..=88 => 2,
                _ => 3,
            };
            out.push(Climber {
                at,
                yaw: q.yaw + turn,
                kind,
                variant: (hash01(0xC11E, key) * 4.0) as u32 % 4,
                scale: 0.8 + 0.55 * hash01(0xC11F, key),
                lift: 0.05,
            });
        }
    }
    out
}

/// A line hung across a street from facade to facade, in world coordinates (x, height above the
/// ground, z); `pennants` lines carry bunting, the others washing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line {
    /// One end.
    pub a: [f32; 3],
    /// The other.
    pub b: [f32; 3],
    /// Bunting instead of washing.
    pub pennants: bool,
    /// Variation seed.
    pub seed: u32,
}

/// A banner hung from a facade on a pole.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Banner {
    /// Where the pole leaves the wall (x, height above the ground, z).
    pub at: [f32; 3],
    /// The way it faces (yaw about Y), out of the wall into the street.
    pub yaw: f32,
    /// Variation seed.
    pub seed: u32,
}

/// A puddle on the paving.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Puddle {
    /// Middle (x, z).
    pub at: [f32; 2],
    /// Radii along and across `yaw`.
    pub radii: [f32; 2],
    /// Direction of the long side.
    pub yaw: f32,
    /// Variation seed.
    pub seed: u32,
}

/// Washing and bunting lines across the streets, anchored where the facades really are, and the
/// banners that hang from them (none where [`blocks_view`] says they stand in the first view): the line list and the banner list (position (x, height, z), the
/// way the banner faces as a yaw).
#[must_use]
pub fn lines(props: f32, eye: [f32; 2], dir: [f32; 2]) -> (Vec<Line>, Vec<Banner>) {
    let density = props.clamp(0.0, 1.0);
    let (mut ls, mut bs) = (Vec::new(), Vec::new());
    if density <= 0.0 {
        return (ls, bs);
    }
    let b = buildings();
    for (si, st) in clutter_streets().iter().enumerate() {
        let si = si as u32;
        let mut run = 0.0f32;
        let mut next = 3.0;
        let mut k = 0u32;
        for w in st.points.windows(2) {
            let (a, c) = (w[0], w[1]);
            let len = (c[0] - a[0]).hypot(c[1] - a[1]);
            if len < 1e-3 {
                continue;
            }
            let (tx, tz) = ((c[0] - a[0]) / len, (c[1] - a[1]) / len);
            while next < run + len {
                let f = (next - run) / len;
                let (px, pz) = (a[0] + (c[0] - a[0]) * f, a[1] + (c[1] - a[1]) * f);
                let key = si * 1000 + k;
                let (nx, nz) = (-tz, tx);
                // The first point inside a footprint, a hand's breadth back into the street.
                let l =
                    facade(b, px, pz, -nx, -nz, 1.0).map(|q| [q[0] + nx * 0.06, q[1] + nz * 0.06]);
                let r =
                    facade(b, px, pz, nx, nz, 1.0).map(|q| [q[0] - nx * 0.06, q[1] - nz * 0.06]);
                // Not from inside a building (the street's own middle can pass through a gate).
                let near =
                    blocks_view([px, pz], eye, dir) || b.iter().any(|q| q.contains(px, pz, 0.0));
                if let (Some(l), Some(r), false) = (l, r, near) {
                    let u = hash01(90, key);
                    if u < density * 0.45 {
                        let pennants = hash01(91, key) > 0.6;
                        let y = if pennants { 5.4 } else { 3.7 } + 0.5 * hash01(92, key);
                        ls.push(Line {
                            a: [l[0], y, l[1]],
                            b: [r[0], y + 0.1 * (hash01(93, key) - 0.5), r[1]],
                            pennants,
                            seed: key,
                        });
                    } else if u < density * 0.45 + density * 0.2 {
                        // A banner on the left or the right facade, facing the street.
                        let side = if hash01(94, key) > 0.5 { 1.0 } else { -1.0 };
                        let q = if side > 0.0 { r } else { l };
                        let (ox, oz) = (-nx * side, -nz * side);
                        bs.push(Banner {
                            at: [
                                q[0] + ox * 0.05,
                                4.6 + 0.5 * hash01(95, key),
                                q[1] + oz * 0.05,
                            ],
                            yaw: ox.atan2(oz),
                            seed: key,
                        });
                    }
                }
                next += 4.5 + 4.0 * hash01(96, si * 1000 + k);
                k += 1;
            }
            run += len;
        }
    }
    (ls, bs)
}

/// Puddles on the paving after rain.
/// Seeded along the streets and across the square, where the cobbles are worn into dips.
#[must_use]
pub fn puddles() -> Vec<Puddle> {
    let mut out = Vec::new();
    for (si, st) in clutter_streets().iter().enumerate() {
        let si = si as u32;
        let (mut run, mut k) = (0.0f32, 0u32);
        let mut next = 1.5;
        for w in st.points.windows(2) {
            let (a, c) = (w[0], w[1]);
            let len = (c[0] - a[0]).hypot(c[1] - a[1]);
            if len < 1e-3 {
                continue;
            }
            let (tx, tz) = ((c[0] - a[0]) / len, (c[1] - a[1]) / len);
            while next < run + len {
                let f = (next - run) / len;
                let (px, pz) = (a[0] + (c[0] - a[0]) * f, a[1] + (c[1] - a[1]) * f);
                let key = si * 1000 + k;
                let across = (hash01(100, key) - 0.5) * (st.width - 2.4);
                out.push(Puddle {
                    at: [px - tz * across, pz + tx * across],
                    radii: [0.6 + 1.2 * hash01(101, key), 0.35 + 0.5 * hash01(102, key)],
                    yaw: (-tz).atan2(tx),
                    seed: key,
                });
                next += 3.0 + 4.0 * hash01(103, key);
                k += 1;
            }
            run += len;
        }
    }
    for i in 0..12u32 {
        let at = [
            SQUARE[0] + 2.5 + (SQUARE[2] - SQUARE[0] - 5.0) * hash01(104, i),
            SQUARE[1] + 2.0 + (SQUARE[3] - SQUARE[1] - 4.0) * hash01(105, i),
        ];
        if at[0].hypot(at[1]) < 3.6 {
            continue; // the fountain's basin
        }
        out.push(Puddle {
            at,
            radii: [1.2 + 2.0 * hash01(106, i), 0.8 + 1.0 * hash01(107, i)],
            yaw: std::f32::consts::TAU * hash01(108, i),
            seed: 500 + i,
        });
    }
    out
}

/// A street as a polyline (x, z) and its width.
#[derive(Debug, Clone, PartialEq)]
pub struct Street {
    /// Centre line.
    pub points: Vec<[f32; 2]>,
    /// Width in metres.
    pub width: f32,
}

/// The streets (the square is separate).
#[must_use]
pub fn streets() -> &'static [Street] {
    static CELL: std::sync::OnceLock<Vec<Street>> = std::sync::OnceLock::new();
    CELL.get_or_init(compute_streets)
}

fn compute_streets() -> Vec<Street> {
    let s = |p: &[[f32; 2]], width| Street {
        points: p.to_vec(),
        width,
    };
    vec![
        // The west street, through the gate and on to the country.
        s(
            &(0..=53)
                .map(|i| [-13.0 - i as f32, bend(-13.0 - i as f32)])
                .chain([[-100.0, -3.0], [-140.0, -8.0]])
                .collect::<Vec<_>>(),
            5.6,
        ),
        // The north street to the church.
        s(
            &(0..=27)
                .map(|i| {
                    let z = -10.0 - i as f32;
                    [4.0 + bend_x(z), z]
                })
                .collect::<Vec<_>>(),
            4.7,
        ),
        // The south road, over the bridge.
        s(
            // On through the gate's passage (z 55 to 59) to the bridge deck.
            &(0..=50)
                .map(|i| {
                    let z = 10.0 + i as f32;
                    [bend_x(z), z]
                })
                .collect::<Vec<_>>(),
            5.6,
        ),
        s(&[[0.0, 88.0], [1.0, 105.0], [8.0, 140.0]], 5.2),
        // The lane to the mill and the lanes behind the main streets.
        s(&MILL_LANE_FULL, 3.4),
        s(&[[-64.0, 36.0], [-23.0, 36.0]], 5.0),
        s(&[[14.0, 36.0], [56.0, 36.0]], 5.0),
        s(&[[18.0, -27.0], [56.0, -27.0]], 5.0),
    ]
}

/// Whether (x, z) is on the stepped street, whose own kerbs line it: the lane's kerbs and gutters
/// stop at its head and foot instead of poking out between the steps.
#[must_use]
pub fn on_stepped_street(x: f32, z: f32) -> bool {
    let p = step_street();
    let Kind::SteppedStreet(len) = p.kind else {
        return false;
    };
    let (s, c) = p.yaw.sin_cos();
    let (dx, dz) = (x - p.at[0], z - p.at[1]);
    (dx * s + dz * c).abs() < len * 0.5
        && (dx * c - dz * s).abs() < kit::STEP_STREET_WIDTH * 0.5 + 0.1
}

/// Whether (x, z) lies on the carriageway or kerb of a street other than `own`: the kerbs of a
/// junction belong to the street that runs through it.
#[must_use]
pub fn on_other_street(own: usize, x: f32, z: f32) -> bool {
    streets().iter().enumerate().any(|(j, s)| {
        j != own
            && s.points.windows(2).any(|w| {
                let (d, q) = (
                    [w[1][0] - w[0][0], w[1][1] - w[0][1]],
                    [x - w[0][0], z - w[0][1]],
                );
                let t = ((q[0] * d[0] + q[1] * d[1]) / (d[0] * d[0] + d[1] * d[1])).clamp(0.0, 1.0);
                (q[0] - d[0] * t).hypot(q[1] - d[1] * t) < s.width * 0.5 - 0.32 + 0.2
            })
    })
}

/// Whether (x, z) is built over or paved (nothing grows there), with `margin` metres around.
#[must_use]
pub fn occupied(x: f32, z: f32, margin: f32) -> bool {
    (terrace_radius(x, z) < 1.02 && z < 60.0) || built(x, z, margin)
}

/// Whether (x, z) is the square, a street or inside a building, with `margin` around: the ground
/// that is not a lawn. Unlike [`occupied`] it leaves the lawns inside the town's terrace free
/// (v1.31), so grass and flowers grow between the houses.
#[must_use]
pub fn built(x: f32, z: f32, margin: f32) -> bool {
    if x > SQUARE[0] - margin
        && x < SQUARE[2] + margin
        && z > SQUARE[1] - margin
        && z < SQUARE[3] + margin
    {
        return true;
    }
    if buildings().iter().any(|b| b.contains(x, z, margin)) {
        return true;
    }
    streets().iter().chain(footpaths()).any(|s| {
        s.points.windows(2).any(|w| {
            let (a, b) = (w[0], w[1]);
            let (ab, ap) = ([b[0] - a[0], b[1] - a[1]], [x - a[0], z - a[1]]);
            let t =
                ((ap[0] * ab[0] + ap[1] * ab[1]) / (ab[0] * ab[0] + ab[1] * ab[1])).clamp(0.0, 1.0);
            let (dx, dz) = (x - (a[0] + ab[0] * t), z - (a[1] + ab[1] * t));
            (dx * dx + dz * dz).sqrt() < s.width * 0.5 + margin
        })
    })
}

/// Whether (x, z) lies on the verge: the strip of meadow between a street's kerb and the house
/// fronts, 0.3 to 3 m from the paving and clear of every building and footpath. `built` counts it
/// as street (its margin is the street's width and more), so the tufts that follow `built` left
/// the verge a bare carpet with a straight edge along the kerb (fixlist4 item 8).
#[must_use]
pub fn verge(x: f32, z: f32) -> bool {
    let d = paving_distance(x, z);
    if !(0.3..3.0).contains(&d) || buildings().iter().any(|b| b.contains(x, z, 0.5)) {
        return false;
    }
    !footpaths().iter().any(|s| {
        s.points.windows(2).any(|w| {
            let (a, ab) = (w[0], [w[1][0] - w[0][0], w[1][1] - w[0][1]]);
            let t = (((x - a[0]) * ab[0] + (z - a[1]) * ab[1])
                / (ab[0] * ab[0] + ab[1] * ab[1]).max(1e-6))
            .clamp(0.0, 1.0);
            (x - a[0] - ab[0] * t).hypot(z - a[1] - ab[1] * t) < s.width * 0.5 + 0.5
        })
    })
}

/// Whether (x, z) is within `margin` of a stone wall's footprint: the strip along its foot that the
/// meadow leaves bare, so the moss at the foot shows (v1.35).
#[must_use]
pub fn at_wall_foot(x: f32, z: f32, margin: f32) -> bool {
    buildings()
        .iter()
        .any(|b| matches!(b.kind, Kind::Wall(..)) && b.contains(x, z, margin))
}

/// Whether (x, z) is in the river (water) with `margin` around.
#[must_use]
pub fn in_water(x: f32, z: f32, margin: f32) -> bool {
    height(x, z) < WATER_LEVEL + margin
}

/// Length in metres of one vine row piece (v1.29): a row is a chain of these, each turned to the
/// contour where it stands.
pub const VINE_LEN: f32 = 2.5;

/// Whether a piece of vine row of `VINE_LEN` metres starting at (x, z) in the direction (tx, tz) lies
/// level on one tread: its start, middle and end within 10 cm of the start's height, and the ground
/// 0.4 m uphill and downhill of each of them as well (no riser under the posts).
fn vine_piece_level(x: f32, z: f32, tx: f32, tz: f32) -> bool {
    let h0 = height(x, z);
    let (nx, nz) = (-tz, tx);
    [0.0f32, 0.5, 1.0].iter().all(|k| {
        let (cx, cz) = (x + tx * VINE_LEN * k, z + tz * VINE_LEN * k);
        [0.0f32, 0.4, -0.4]
            .iter()
            .all(|o| (height(cx + nx * o, cz + nz * o) - h0).abs() < 0.1)
    })
}

/// The unit direction along the contour at (x, z), pointing to +x, from the gradient averaged over
/// 3 m, or over wider spans (up to 24 m) on a tread too flat to have one there; `None` where the
/// ground is flat all round or the contour runs across x.
fn contour_at(x: f32, z: f32) -> Option<(f32, f32)> {
    for e in [3.0f32, 6.0, 12.0, 24.0] {
        let (gx, gz) = (
            height(x + e, z) - height(x - e, z),
            height(x, z + e) - height(x, z - e),
        );
        let g = gx.hypot(gz);
        if g < 0.05 {
            continue;
        }
        let (tx, tz) = (-gz / g, gx / g);
        return (tx.abs() > 0.3).then_some(if tx > 0.0 { (tx, tz) } else { (-tx, -tz) });
    }
    None
}

/// Vine rows on the terraces (v1.29): (x, z, yaw, row) of the start of each `VINE_LEN` piece. A row
/// is a chain of pieces that follows the contour of one tread (each step is moved back onto the
/// tread's height), so rows curve with the hill and meet end to end; a tread holds as many rows
/// 1.7 m apart as fit with 0.4 m clear of the risers. Pieces are kept only where they lie level on a
/// tread; a chain walks on through a gap and ends after four pieces in a row that do not fit.
#[must_use]
pub fn vine_rows() -> Vec<(f32, f32, f32, u32)> {
    const SPACING: f32 = 1.7;
    let mut out: Vec<(f32, f32, f32, u32)> = Vec::new();
    // Positions of every piece start taken so far with the tread's height, to keep rows apart.
    let mut taken: Vec<(f32, f32, f32)> = Vec::new();
    let mut row = 0u32;
    for seed_x in [30.0f32, -12.0, 70.0] {
        let mut z = -134.0f32;
        while z < -58.0 {
            z += 0.25;
            if vineyard_mask(seed_x, z) < 0.5 || height(seed_x, z) < 5.0 {
                continue;
            }
            let Some((tx, tz)) = contour_at(seed_x, z) else {
                continue;
            };
            let h0 = height(seed_x, z);
            if !vine_piece_level(seed_x, z, tx, tz)
                || taken
                    .iter()
                    .any(|t| (t.2 - h0).abs() < 0.15 && (t.0 - seed_x).hypot(t.1 - z) < SPACING)
            {
                continue;
            }
            row += 1;
            for dir in [1.0f32, -1.0] {
                let (mut px, mut pz) = (seed_x, z);
                let mut misses = 0;
                for _ in 0..90 {
                    let Some((tx, tz)) = contour_at(px, pz) else {
                        break;
                    };
                    // The piece starts at the near end for the +x walk and ends there for -x.
                    let (sx, sz) = if dir > 0.0 {
                        (px, pz)
                    } else {
                        (px - tx * VINE_LEN, pz - tz * VINE_LEN)
                    };
                    if !(-70.0..112.0).contains(&sx) {
                        break;
                    }
                    let keep = vineyard_mask(sx, sz) >= 0.3 && vine_piece_level(sx, sz, tx, tz);
                    if keep {
                        misses = 0;
                        out.push((sx, sz, (-tz).atan2(tx), row));
                        taken.push((sx, sz, h0));
                    } else {
                        misses += 1;
                        if misses > 3 {
                            break;
                        }
                    }
                    // Walk one piece on and move back onto the tread's height.
                    let (mut qx, mut qz) = (px + dir * tx * VINE_LEN, pz + dir * tz * VINE_LEN);
                    for _ in 0..3 {
                        let (nx, nz) = (-tz, tx);
                        let dh = height(qx, qz) - h0;
                        let gn = (height(qx + nx, qz + nz) - height(qx - nx, qz - nz)) * 0.5;
                        if gn.abs() > 0.02 {
                            let k = (dh / gn).clamp(-0.6, 0.6);
                            qx -= nx * k;
                            qz -= nz * k;
                        }
                    }
                    (px, pz) = (qx, qz);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_verge_is_a_strip_of_meadow_beside_the_kerbs() {
        let on: usize = (0..200)
            .flat_map(|i| (0..30).map(move |j| (-60.0 + 0.2 * i as f32, 38.0 + 0.1 * j as f32)))
            .filter(|&(x, z)| verge(x, z))
            .count();
        assert!(on > 100, "{on} of 6000 samples beside the lane are verge");
        assert!(!verge(0.0, 0.0), "the square is paving");
    }

    #[test]
    fn the_town_stands_on_the_dry_terrace_and_the_river_is_deep_and_wide() {
        for b in buildings() {
            let (x, z) = (b.at[0], b.at[1]);
            if matches!(
                b.kind,
                Kind::Mill
                    | Kind::Barn(_)
                    | Kind::Jetty(_)
                    | Kind::Reeds(_)
                    | Kind::SteppedStreet(_)
            ) {
                continue;
            }
            assert!(
                (height(x, z) - PLATEAU).abs() < 1.2,
                "{b:?} at {}",
                height(x, z)
            );
        }
        assert!(height(0.0, river_z(0.0)) < WATER_LEVEL - 1.0, "river bed");
        assert!(height(0.0, 0.0) > WATER_LEVEL + 1.0);
        for i in -30..20 {
            for j in -20..28 {
                let (x, z) = (i as f32 * 3.0, j as f32 * 2.0);
                assert!(height(x, z) > WATER_LEVEL + 0.3, "dry land at {x} {z}");
            }
        }
        // A wide river: the water is at least twenty metres across at the bridge.
        let wet = (0..60)
            .filter(|k| in_water(BRIDGE_X, 55.0 + *k as f32, 0.0))
            .count();
        assert!(wet >= 20, "{wet} m of water");
    }

    #[test]
    fn no_two_buildings_overlap_and_none_stands_in_the_street_or_square() {
        let b = buildings();
        let mut bad = std::collections::BTreeSet::new();
        for (i, a) in b.iter().enumerate() {
            let h = a.half();
            let (s, c) = a.yaw.sin_cos();
            // A grid of points inside `a`, shrunk a little, against every other footprint.
            for gx in -2..=2 {
                for gz in -2..=2 {
                    let (lx, lz) = (h[0] * 0.9 * gx as f32 / 2.0, h[1] * 0.9 * gz as f32 / 2.0);
                    let (x, z) = (a.at[0] + c * lx + s * lz, a.at[1] - s * lx + c * lz);
                    for (j, o) in b.iter().enumerate() {
                        if i != j && o.contains(x, z, 0.0) {
                            bad.insert(format!(
                                "{i} {} and {j} {} overlap at {x:.1} {z:.1}",
                                kind_name(&a.kind),
                                kind_name(&o.kind)
                            ));
                        }
                    }
                    if x > SQUARE[0] + 0.3
                        && x < SQUARE[2] - 0.3
                        && z > SQUARE[1] + 0.3
                        && z < SQUARE[3] - 0.3
                    {
                        bad.insert(format!("{i} {} is in the square", kind_name(&a.kind)));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    fn kind_name(k: &Kind) -> String {
        format!("{k:?}").chars().take(14).collect()
    }

    /// Every house is one of the hero types at the width the type is built for, and the three
    /// types all occur (01-design-brief section 3).
    #[test]
    fn every_house_is_a_hero_lot_of_its_own_width_and_the_types_mix() {
        let mut count = std::collections::BTreeMap::<String, usize>::new();
        for p in buildings() {
            if let Kind::House(s) = &p.kind {
                let (kind, _) = hero_lot(s);
                let (lo, hi) = width_range(kind);
                assert!((lo..=hi).contains(&s.width), "{kind:?} {}", s.width);
                *count.entry(format!("{kind:?}")).or_default() += 1;
            }
        }
        assert!(count.len() >= 3, "{count:?}");
    }

    #[test]
    fn the_stepped_street_covers_the_fall_from_the_terrace_to_the_mill() {
        let p = step_street();
        let Kind::SteppedStreet(len) = p.kind else {
            panic!("a stepped street")
        };
        let (s, c) = p.yaw.sin_cos();
        let end = |sign: f32| {
            (
                p.at[0] + sign * s * len * 0.5,
                p.at[1] + sign * c * len * 0.5,
            )
        };
        let (top, foot) = (end(-1.0), end(1.0));
        assert!(height(top.0, top.1) > PLATEAU - 0.15, "head on the terrace");
        assert!(
            height(foot.0, foot.1) < MILL_GROUND + 0.15,
            "foot on the mill's ground"
        );
        assert!((4.0..14.0).contains(&len), "{len} m");
        // The footpaths are clear of every building (the first one starts at the stepped street).
        for f in footpaths() {
            for q in &f.points {
                assert!(
                    !buildings()
                        .iter()
                        .any(|b| !matches!(b.kind, Kind::SteppedStreet(_))
                            && b.contains(q[0], q[1], 0.0)),
                    "{q:?}"
                );
            }
        }
    }

    #[test]
    fn the_shore_lies_on_the_water_line() {
        let segs = shore_segments();
        assert!(segs.len() > 100, "{}", segs.len());
        for (a, b) in &segs {
            for p in [a, b] {
                assert!(
                    ground_mesh(p[0], p[1]).abs() < 0.01,
                    "{p:?} {}",
                    ground_mesh(p[0], p[1])
                );
            }
        }
    }

    #[test]
    fn the_streets_are_enclosed_by_houses_on_both_sides() {
        // Walking down the west street, every few metres there is a house within 8 m on each side.
        let b = buildings();
        for k in 0..12 {
            let x = -26.0 - k as f32 * 2.8;
            for side in [-1.0f32, 1.0] {
                let near = b.iter().any(|p| p.contains(x, bend(x) + side * 6.0, 0.3));
                assert!(near, "no house at x {x} on side {side}");
            }
        }
        assert!(
            buildings()
                .iter()
                .filter(|p| matches!(p.kind, Kind::House(_)))
                .count()
                >= 40
        );
    }

    #[test]
    fn vineyards_have_rows_on_every_tread_in_chains_that_follow_the_contour() {
        let rows = vine_rows();
        assert!(rows.len() > 400, "{} pieces", rows.len());
        assert!(rows.iter().all(|r| r.0.is_finite() && r.2.is_finite()));
        // Every piece stands level along its length.
        for (x, z, yaw, _) in &rows {
            let (dx, dz) = (yaw.cos(), -yaw.sin());
            let h = height(*x, *z);
            for k in [0.5f32, 1.0] {
                assert!(
                    (height(x + dx * VINE_LEN * k, z + dz * VINE_LEN * k) - h).abs() < 0.2,
                    "piece at {x} {z}"
                );
            }
        }
        // Rows reach the upper terraces as well as the lower ones.
        let hs: Vec<f32> = rows.iter().map(|r| height(r.0, r.1)).collect();
        let (lo, hi) = hs
            .iter()
            .fold((f32::MAX, f32::MIN), |a, h| (a.0.min(*h), a.1.max(*h)));
        assert!(hi - lo > 9.0, "{lo} to {hi}");
        // More than one row stands on a tread, the west is planted, and a row is long: pieces of one
        // row meet end to end and do not all point the same way (it curves with the hill).
        let mut per_tread =
            std::collections::BTreeMap::<i32, std::collections::BTreeSet<u32>>::new();
        for r in &rows {
            per_tread
                .entry((height(r.0, r.1) / 0.4).round() as i32)
                .or_default()
                .insert(r.3);
        }
        let multi = per_tread.values().filter(|s| s.len() >= 2).count();
        assert!(
            multi * 2 > per_tread.len(),
            "{multi} of {} treads",
            per_tread.len()
        );
        assert!(
            rows.iter().filter(|r| r.0 < -30.0).count() > 20,
            "the west is planted"
        );
        let mut longest = 0;
        for id in 1..=rows.iter().map(|r| r.3).max().unwrap_or(0) {
            let n = rows.iter().filter(|r| r.3 == id).count();
            longest = longest.max(n);
        }
        assert!(longest >= 20, "a row is {longest} pieces long at most");
        let yaws: Vec<f32> = rows.iter().map(|r| r.2).collect();
        let (ymin, ymax) = yaws
            .iter()
            .fold((f32::MAX, f32::MIN), |a, y| (a.0.min(*y), a.1.max(*y)));
        assert!(ymax - ymin > 0.1, "rows do not turn: {ymin} to {ymax}");
    }

    #[test]
    fn clutter_is_deterministic_dense_enough_and_stays_out_of_the_way() {
        let none = [1.0e9; 2];
        let full = clutter(1.0, none, [0.0; 2]);
        assert_eq!(full, clutter(1.0, none, [0.0; 2]));
        assert!(full.len() >= 40, "{} pieces", full.len());
        assert!(clutter(0.0, none, [0.0; 2]).is_empty());
        // A lower density keeps a subset of the pieces of a higher one.
        let half = clutter(0.5, none, [0.0; 2]);
        assert!(half.len() < full.len() && half.len() > full.len() / 5);
        assert!(half.iter().all(|c| full.contains(c)));
        let kinds: std::collections::BTreeSet<String> =
            full.iter().map(|c| format!("{:?}", c.thing)).collect();
        assert!(kinds.len() >= 8, "{kinds:?}");
        let b = buildings();
        for c in &full {
            assert!(
                !b.iter().any(|q| q.contains(c.at[0], c.at[1], 0.0)),
                "{c:?} in a wall"
            );
            assert!(!in_water(c.at[0], c.at[1], 0.0), "{c:?} in the water");
        }
        // The first view of a camera stays clear.
        let (eye, dir) = ([-19.0, -0.8], [-1.0, 0.0]);
        for c in clutter(1.0, eye, dir) {
            assert!(!blocks_view(c.at, eye, dir), "{c:?}");
        }
        let (ls, bs) = lines(1.0, none, [0.0; 2]);
        assert!(!ls.is_empty() && !bs.is_empty());
        assert!(ls.iter().any(|l| l.pennants) && ls.iter().any(|l| !l.pennants));
        // A banner's pole leaves the facade in the air, never inside a wall (the footprint with
        // its jetties: the banners hang at the height of the upper floors), and the line ends
        // too.
        for banner in &bs {
            assert!(
                !b.iter()
                    .any(|q| q.contains(banner.at[0], banner.at[2], 0.0)),
                "{banner:?} in a wall"
            );
        }
        for l in &ls {
            for e in [l.a, l.b] {
                assert!(
                    !b.iter().any(|q| q.contains(e[0], e[2], 0.0)),
                    "{l:?} in a wall"
                );
            }
        }
        assert!(puddles().len() >= 30);
    }

    #[test]
    fn paving_distance_is_zero_on_the_street_and_grows_away_from_it() {
        assert_eq!(paving_distance(0.0, 0.0), 0.0);
        let s = &streets()[0];
        let p = s.points[3];
        assert_eq!(paving_distance(p[0], p[1]), 0.0);
        let d = paving_distance(p[0], p[1] + s.width * 0.5 + 2.0);
        assert!((0.0..=2.1).contains(&d) && d > 0.0, "{d}");
    }

    #[test]
    fn the_meadow_field_is_smooth_deterministic_and_spans_the_range() {
        let (mut lo, mut hi, mut max_step) = (1.0f32, 0.0f32, 0.0f32);
        for i in 0..400 {
            let x = -200.0 + i as f32;
            let (a, b) = (meadow_tone(x, 31.0), meadow_tone(x + 1.0, 31.0));
            lo = lo.min(a);
            hi = hi.max(a);
            max_step = max_step.max((a - b).abs());
        }
        assert!(lo < 0.25 && hi > 0.75, "{lo}..{hi}");
        assert!(max_step < 0.3, "a metre changes the tone by {max_step}");
        assert_eq!(meadow_tone(12.5, -40.0), meadow_tone(12.5, -40.0));
        let flowers = (0..2000)
            .filter(|i| flower_patch((i % 50) as f32 * 3.7, (i / 50) as f32 * 3.3, 0) > 0.66)
            .count();
        assert!((60..800).contains(&flowers), "{flowers} of 2000 samples");
        assert!((0..50).all(|i| grove_tint(i as f32 * 9.0, 5.0, 4) < 4));
    }
}

#[cfg(test)]
mod horizon_tests {
    use super::*;

    #[test]
    fn the_far_country_meets_the_terrain_and_rises_to_a_snow_peak() {
        // At the edge of the terrain's square it is the terrain.
        for (x, z) in [
            (260.0, 0.0),
            (-260.0, 100.0),
            (30.0, 260.0),
            (-120.0, -260.0),
        ] {
            assert!((horizon_height(x, z) - height(x, z)).abs() < 3.0, "{x} {z}");
        }
        // Far out it rises: ridges of hundreds of metres, a peak of more than two kilometres.
        let top = horizon_height(PEAK_AT[0], PEAK_AT[1]);
        assert!(top > 2000.0 && top < 3500.0, "{top}");
        let ridge = (0..64)
            .map(|i| horizon_height(-6000.0 + i as f32 * 40.0, -7000.0))
            .fold(0.0f32, f32::max);
        assert!(ridge > 100.0, "{ridge}");
        assert!(
            horizon_tone(0.0, 0.0, 30.0, 1.0) < 0.01,
            "forest on the plain"
        );
        assert!(
            horizon_tone(PEAK_AT[0], PEAK_AT[1], top, 1.0) > 1.95,
            "snow on the peak"
        );
        let mid = horizon_tone(PEAK_AT[0], PEAK_AT[1], 1100.0, 0.9);
        assert!((0.9..1.3).contains(&mid), "rock between: {mid}");
        // Snow by face (v1.35): at one height an up-facing slope is snow and a steep face is rock.
        let (flat, steep) = (
            horizon_tone(PEAK_AT[0], PEAK_AT[1], 1900.0, 0.95),
            horizon_tone(PEAK_AT[0], PEAK_AT[1], 1900.0, 0.45),
        );
        assert!(flat > 1.9 && steep < 1.1, "{flat} {steep}");
        // The peak has both: its steepest tenth is not snow-white, its flattest upper part is.
        let ups: Vec<f32> = (0..200)
            .map(|i| {
                let a = i as f32 * 0.7;
                let r = 300.0 + 20.0 * i as f32;
                horizon_up(PEAK_AT[0] + r * a.cos(), PEAK_AT[1] + r * a.sin(), 150.0)
            })
            .collect();
        let (lo, hi) = ups
            .iter()
            .fold((1.0f32, 0.0f32), |(l, h), u| (l.min(*u), h.max(*u)));
        assert!(lo < 0.8 && hi > 0.95, "faces range {lo} {hi}");
        // The summit is ridged (v1.32): round the peak at 1.5 km the height swings with the ridge
        // lines by more than a tenth of the peak, where a plain cone would hold it.
        let ring: Vec<f32> = (0..72)
            .map(|i| {
                let a = i as f32 * std::f32::consts::TAU / 72.0;
                horizon_height(PEAK_AT[0] + 1500.0 * a.cos(), PEAK_AT[1] + 1500.0 * a.sin())
            })
            .collect();
        let (lo, hi) = ring
            .iter()
            .fold((f32::MAX, 0.0f32), |(l, h), y| (l.min(*y), h.max(*y)));
        assert!(hi - lo > 0.1 * PEAK_HEIGHT, "ridge relief {}", hi - lo);
    }
}

#[cfg(test)]
mod climber_tests {
    use super::*;

    #[test]
    fn the_lane_arch_carries_a_walk_the_stair_reaches_and_the_jetty_meets_the_bank() {
        let b = buildings();
        let arch = b.iter().find(|p| p.kind == Kind::LaneArch).expect("arch");
        let stair = b
            .iter()
            .find(|p| matches!(p.kind, Kind::Stair(_)))
            .expect("stair");
        let Kind::Stair(rise) = stair.kind else {
            unreachable!()
        };
        assert!(
            (rise - kit::ARCH_DECK).abs() < 1e-6,
            "the stair rises to the walk"
        );
        // The stair's top end touches the arch's end (along the arch's local x).
        let half = kit::stair_length(rise) * 0.5;
        let (s, c) = arch.yaw.sin_cos();
        let (dx, dz) = (stair.at[0] - arch.at[0], stair.at[1] - arch.at[1]);
        let local_x = c * dx - s * dz;
        assert!(
            (local_x.abs() - (kit::ARCH_HALF + half)).abs() < 0.05,
            "{local_x}"
        );
        // The lane passes under the arch: its centre line is inside the opening (3.8 m).
        assert!(arch.contains(arch.at[0], arch.at[1], 0.0));
        // The jetty starts on the bank, a little above the water, and ends over deep water.
        let [x, z] = JETTY_AT;
        assert!((0.2..0.9).contains(&height(x, z)), "bank {}", height(x, z));
        assert!(height(x, z + JETTY_LEN) < WATER_LEVEL - 1.0, "deep end");
        // Reeds stand at the water's edge: wet or just dry, never up the bank.
        for [x, z] in REEDS {
            assert!(
                (-0.8..0.6).contains(&height(x, z)),
                "reeds at {x} {z}: {}",
                height(x, z)
            );
        }
    }

    #[test]
    fn climbers_stand_outside_every_building_on_a_free_face() {
        let (c, b) = (climbers(), buildings());
        assert!(c.len() > 30, "{}", c.len());
        assert_eq!(c, climbers(), "seeded");
        for k in &c {
            assert!(
                b.iter().all(|o| !o.contains(k.at[0], k.at[1], -0.005)),
                "inside a building at {:?}",
                k.at
            );
            assert!(k.kind <= 3 && k.variant < 4 && (0.8..=1.35).contains(&k.scale));
        }
        assert!(c.iter().any(|k| k.kind == 0) && c.iter().any(|k| k.kind == 1));
    }
}
