//! The `bake-water` command: surface class (ocean, inland water, land) of every finest node of a
//! pack, written as the sidecar `water.idx` and `water.pack` (plan 14-05b, ADR-0021).
//!
//! The pack's own heights and colour layers are read, never the source rasters, so a bake is a
//! matter of minutes. The whole finest lattice is held in memory (about 7 bytes per node, 12 GB
//! for the 0.6 km Earth pack) as six face grids; the algorithm is exact at the finest level:
//!
//! 1. Nodes at or below sea level are labelled into 4-connected components, face by face, and
//!    the components are joined across the cube edges through the nodes the faces share (an
//!    integer cube coordinate identifies a node on every face that holds it, so the joins need
//!    no trigonometry and work at the corners and the poles alike). The largest component is
//!    the global ocean. A depression that is not connected to it (the Qattara depression, Death
//!    Valley, the Danakil) is land and keeps its real negative heights.
//! 2. Inland water is every other node whose colour reads as water in the pack's own colour
//!    layers (the land layer above sea level, where lakes keep their pixels; the water layer at
//!    or below it, where the depression's pixels are kept). The candidate set is opened (eroded
//!    and dilated by one node) so a river or a stripe of dark rock is not a lake, then labelled.
//! 3. The level of an inland body is the 95th percentile of its own node heights (plus at most
//!    20 m toward the 99th): a lake with bathymetry holds its bed and its shallowest nodes sit at
//!    the surface. A lake whose nodes lie within 4 m of each other in the middle half is a flat
//!    surface (Victoria, the Dead Sea) and its median is the level. A body is kept when it is
//!    large enough and its level does not stand above the median height of the land around it (a
//!    dark plateau is not a lake).
//!
//! Output is a pure function of the pack: workers only partition independent tiles and faces.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI16, AtomicU8, AtomicUsize, Ordering};

use planetary_core::{Face, PatchId, vertex_dir};
use planetary_dataset::build::quantise;
use planetary_dataset::colour::{
    COLOUR_INDEX_FILE, COLOUR_PACK_FILE, COLOUR_WATER_INDEX_FILE, COLOUR_WATER_PACK_FILE,
    ColourLayer,
};
use planetary_dataset::water::{
    NODE_LAND, NODE_OCEAN, WaterRecord, WaterTile, encode_water_tile, write_water_files,
};
use planetary_dataset::{Dataset, HeightProvider};

use crate::error::BakeError;
use crate::reproject::dir_to_lat_lon;

/// Colour of inland water that the base map renders almost black (see `colour_bake`).
const LAKE: [u8; 3] = [22, 50, 70];
/// Smallest inland water body kept (nodes, after the opening).
const MIN_LAKE_NODES: usize = 12;
/// A lake's level may stand this far above the median height of its shore (metres).
const LAKE_OWN_SLACK_M: i16 = 25;

/// Nodes at or below this height (metres) that the sea does not reach are inland water: no dry
/// land on Earth is this low (the lowest dry ground, the Jordan valley and the Dead Sea shore, is
/// at about -430 m; the Dead Sea itself and Lake Baikal have beds below it).
const DEEP_WATER_M: i16 = -450;

const BELOW: u8 = 1;
const WLIKE: u8 = 2;
const OCEAN: u8 = 4;
const CAND: u8 = 8;
const INTERIOR: u8 = 16;
const LAKE0: u8 = 32;

/// Colours of the nodes of one tile in the land layer and in the water layer.
pub type TileColours = (Vec<[u8; 3]>, Vec<[u8; 3]>);

/// Labels of one face grid and their count.
type FaceLabels = (Vec<u32>, u32);

/// Supplies the finest tiles of the heights and of the two colour layers.
pub trait NodeInput: Sync {
    fn tile_intervals(&self) -> u32;
    fn finest_level(&self) -> u8;
    /// Heights of the `(T + 1)^2` nodes of finest tile `id`, row-major.
    fn heights(&self, id: PatchId) -> Vec<i16>;
    /// Colours of the same nodes in the land layer and the water layer; `None` without colour.
    fn colours(&self, id: PatchId) -> Option<TileColours>;
}

/// Colour that reads as water: blue-dominant and not bright (snow, cloud and sand are not).
#[must_use]
pub fn water_like(c: [u8; 3]) -> bool {
    if c == LAKE {
        return true;
    }
    let (r, g, b) = (i32::from(c[0]), i32::from(c[1]), i32::from(c[2]));
    b >= r + 12 && b >= g - 3 && (r + g + b) / 3 < 150
}

/// Colour of a node at or below sea level (read from the water layer, which keeps the pixels
/// of depressions): dark water of every hue counts, because the base map paints the Dead Sea
/// and the shallow Caspian in murky dark greens; sand and everything bright does not.
#[must_use]
pub fn water_like_below(c: [u8; 3]) -> bool {
    let mx = c[0].max(c[1]).max(c[2]);
    let lum = (u32::from(c[0]) + u32::from(c[1]) + u32::from(c[2])) / 3;
    water_like(c) || (lum < 45 && mx < 90)
}

/// Result of a bake.
#[derive(Clone, Debug, Default)]
pub struct WaterBakeReport {
    pub tiles: usize,
    pub constant_tiles: usize,
    pub ocean_nodes: u64,
    pub lake_nodes: u64,
    pub lakes: usize,
    pub rejected_lakes: usize,
    pub land_min: i16,
    pub pack_bytes: u64,
    pub index_bytes: u64,
    /// The largest accepted lakes: (nodes, level in metres, latitude, longitude in degrees).
    pub top_lakes: Vec<(usize, i16, f64, f64)>,
    /// The largest rejected candidates: (nodes, level, median shore height, lat, lon).
    pub top_rejected: Vec<(usize, i16, i16, f64, f64)>,
    /// Latitude and longitude of the lowest land node.
    pub lowest_land_at: (f64, f64),
}

struct Grid {
    /// Nodes per face edge, `G + 1`.
    n: usize,
    /// Intervals per face edge, `G`.
    g: usize,
}

impl Grid {
    fn face_len(&self) -> usize {
        self.n * self.n
    }
}

fn par_for(count: usize, workers: usize, f: impl Fn(usize) + Sync) {
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..workers.max(1) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= count {
                        break;
                    }
                    f(i);
                }
            });
        }
    });
}

fn find(parent: &mut [u32], mut a: u32) -> u32 {
    while parent[a as usize] != a {
        let p = parent[a as usize];
        parent[a as usize] = parent[p as usize];
        a = parent[a as usize];
    }
    a
}

fn union(parent: &mut [u32], a: u32, b: u32) {
    let (ra, rb) = (find(parent, a), find(parent, b));
    if ra != rb {
        // The smaller id becomes the root, so the result does not depend on the call order.
        if ra < rb {
            parent[rb as usize] = ra;
        } else {
            parent[ra as usize] = rb;
        }
    }
}

/// 4-connected components of the nodes of one `n x n` face grid for which `member` holds:
/// labels `1..=count` in scan order of first appearance, `0` for non-members.
fn label_face(n: usize, member: impl Fn(usize) -> bool) -> (Vec<u32>, u32) {
    let mut lab = vec![0u32; n * n];
    let mut parent: Vec<u32> = vec![0];
    for y in 0..n {
        for x in 0..n {
            let i = y * n + x;
            if !member(i) {
                continue;
            }
            let left = if x > 0 { lab[i - 1] } else { 0 };
            let up = if y > 0 { lab[i - n] } else { 0 };
            lab[i] = match (left, up) {
                (0, 0) => {
                    let l = parent.len() as u32;
                    parent.push(l);
                    l
                }
                (a, 0) | (0, a) => a,
                (a, b) => {
                    if a != b {
                        union(&mut parent, a, b);
                    }
                    a
                }
            };
        }
    }
    let mut remap = vec![0u32; parent.len()];
    let mut count = 0u32;
    let mut fin = vec![0u32; parent.len()];
    for l in 1..parent.len() as u32 {
        let r = find(&mut parent, l);
        if remap[r as usize] == 0 {
            count += 1;
            remap[r as usize] = count;
        }
        fin[l as usize] = remap[r as usize];
    }
    for v in &mut lab {
        *v = fin[*v as usize];
    }
    (lab, count)
}

/// Integer cube coordinate of node `(gu, gv)` of `face`: identical for every face that holds
/// the node, which is what joins components across face edges.
fn cube_key(face: Face, gu: usize, gv: usize, g: usize) -> u64 {
    let b = face.basis();
    let (g, a, c) = (g as i64, 2 * gu as i64 - g as i64, 2 * gv as i64 - g as i64);
    let comp = |k: usize| i64::from(b.n[k]) * g + a * i64::from(b.u[k]) + c * i64::from(b.v[k]);
    let m = (2 * g + 1) as u64;
    ((comp(0) + g) as u64 * m + (comp(1) + g) as u64) * m + (comp(2) + g) as u64
}

/// Components of all six faces joined across face edges.
struct Globe {
    labs: Vec<Vec<u32>>,
    offset: Vec<usize>,
    ids: Vec<u32>,
    count: u32,
}

impl Globe {
    /// Global component id (`>= 1`) of node `i` of face `f`, `0` for a non-member.
    fn comp(&self, f: usize, i: usize) -> u32 {
        let l = self.labs[f][i];
        if l == 0 {
            0
        } else {
            self.ids[self.offset[f] + l as usize]
        }
    }
}

/// Labels the members of all six faces and joins the components across the cube edges.
fn label_globe(
    grid: &Grid,
    workers: usize,
    member: &(impl Fn(usize, usize) -> bool + Sync),
) -> Globe {
    let slots: Vec<std::sync::Mutex<Option<FaceLabels>>> =
        (0..6).map(|_| std::sync::Mutex::new(None)).collect();
    par_for(6, workers.min(6), |f| {
        let r = label_face(grid.n, |i| member(f, i));
        *slots[f].lock().unwrap_or_else(|p| p.into_inner()) = Some(r);
    });
    let mut labs = Vec::with_capacity(6);
    let mut counts = Vec::with_capacity(6);
    for s in slots {
        let (l, c) = s
            .into_inner()
            .unwrap_or_else(|p| p.into_inner())
            .unwrap_or_default();
        labs.push(l);
        counts.push(c as usize);
    }
    let mut offset = vec![0usize; 7];
    for f in 0..6 {
        offset[f + 1] = offset[f] + counts[f];
    }
    let total = offset[6];
    let mut parent: Vec<u32> = (0..=total as u32).collect();
    let mut seen: HashMap<u64, u32> = HashMap::new();
    let (n, g) = (grid.n, grid.g);
    for f in 0..6usize {
        let Some(face) = Face::from_index(f as u8) else {
            continue;
        };
        for t in 0..n {
            for (gu, gv) in [(0, t), (g, t), (t, 0), (t, g)] {
                let l = labs[f][gv * n + gu];
                if l == 0 {
                    continue;
                }
                let global = (offset[f] + l as usize) as u32;
                let key = cube_key(face, gu, gv, g);
                match seen.get(&key) {
                    Some(&other) => union(&mut parent, global, other),
                    None => {
                        seen.insert(key, global);
                    }
                }
            }
        }
    }
    // Compact ids in order of first appearance over the global label order.
    let mut ids = vec![0u32; total + 1];
    let mut remap = vec![0u32; total + 1];
    let mut count = 0u32;
    for l in 1..=total as u32 {
        let r = find(&mut parent, l);
        if remap[r as usize] == 0 {
            count += 1;
            remap[r as usize] = count;
        }
        ids[l as usize] = remap[r as usize];
    }
    Globe {
        labs,
        offset,
        ids,
        count,
    }
}

fn percentile(sorted: &[i16], p: f64) -> i16 {
    if sorted.is_empty() {
        return 0;
    }
    let i = ((sorted.len() - 1) as f64 * p).floor() as usize;
    sorted[i]
}

/// Classifies the whole lattice of `input` and returns the finished tile records and a report.
pub fn classify(
    input: &dyn NodeInput,
    workers: usize,
) -> Result<(Vec<WaterRecord>, WaterBakeReport), BakeError> {
    let t = input.tile_intervals() as usize;
    let lv = input.finest_level();
    let tiles_per_edge = 1usize << lv;
    let grid = Grid {
        n: t * tiles_per_edge + 1,
        g: t * tiles_per_edge,
    };
    let total = grid.face_len() * 6;
    let heights: Vec<AtomicI16> = (0..total).map(|_| AtomicI16::new(0)).collect();
    let flags: Vec<AtomicU8> = (0..total).map(|_| AtomicU8::new(0)).collect();
    let at = |f: usize, i: usize| f * grid.face_len() + i;

    // Phase 0: node heights and colour reading, per tile.
    let tile_ids: Vec<PatchId> = PatchId::level_iter(lv).collect();
    par_for(tile_ids.len(), workers, |k| {
        let id = tile_ids[k];
        let h = input.heights(id);
        let col = input.colours(id);
        let (tx, ty) = id.xy();
        let f = usize::from(id.face().index());
        for j in 0..=t {
            for i in 0..=t {
                let raw = h[j * (t + 1) + i];
                let mut fl = 0u8;
                if raw <= 0 {
                    fl |= BELOW;
                }
                if let Some((land, water)) = &col {
                    let wl = if raw <= 0 {
                        water_like_below(water[j * (t + 1) + i])
                    } else {
                        water_like(land[j * (t + 1) + i])
                    };
                    if wl {
                        fl |= WLIKE;
                    }
                }
                let (gu, gv) = (tx as usize * t + i, ty as usize * t + j);
                let idx = at(f, gv * grid.n + gu);
                heights[idx].store(raw, Ordering::Relaxed);
                flags[idx].store(fl, Ordering::Relaxed);
            }
        }
    });

    // Phase 1: components of the nodes at or below sea level; the largest is the ocean.
    let globe = label_globe(&grid, workers, &|f, i| {
        flags[at(f, i)].load(Ordering::Relaxed) & BELOW != 0
    });
    let mut sizes = vec![0u64; globe.count as usize + 1];
    for f in 0..6 {
        for i in 0..grid.face_len() {
            let c = globe.comp(f, i);
            if c != 0 {
                sizes[c as usize] += 1;
            }
        }
    }
    let ocean_id = (1..=globe.count as usize)
        .max_by_key(|&c| (sizes[c], std::cmp::Reverse(c)))
        .unwrap_or(0) as u32;
    par_for(6, workers.min(6), |f| {
        for i in 0..grid.face_len() {
            if globe.comp(f, i) == ocean_id {
                flags[at(f, i)].fetch_or(OCEAN, Ordering::Relaxed);
            }
        }
    });
    drop(globe);

    // Phase 2: inland water candidates, opened by one node.
    let n = grid.n;
    par_for(6, workers.min(6), |f| {
        for i in 0..grid.face_len() {
            let v = flags[at(f, i)].load(Ordering::Relaxed);
            // Dry land lies no lower than the Dead Sea shore minus a margin: a node below
            // DEEP_WATER_M that the sea does not reach is lake bed whatever its colour.
            let deep = v & BELOW != 0 && heights[at(f, i)].load(Ordering::Relaxed) <= DEEP_WATER_M;
            if v & OCEAN == 0 && (v & WLIKE != 0 || deep) {
                flags[at(f, i)].fetch_or(CAND, Ordering::Relaxed);
            }
        }
        let cand = |x: i64, y: i64| -> bool {
            if x < 0 || y < 0 || x >= n as i64 || y >= n as i64 {
                return true;
            }
            flags[at(f, y as usize * n + x as usize)].load(Ordering::Relaxed) & CAND != 0
        };
        for y in 0..n as i64 {
            for x in 0..n as i64 {
                if !cand(x, y) {
                    continue;
                }
                let mut all = true;
                'o: for dy in -1..=1 {
                    for dx in -1..=1 {
                        if !cand(x + dx, y + dy) {
                            all = false;
                            break 'o;
                        }
                    }
                }
                if all {
                    flags[at(f, y as usize * n + x as usize)].fetch_or(INTERIOR, Ordering::Relaxed);
                }
            }
        }
        let interior = |x: i64, y: i64| -> bool {
            if x < 0 || y < 0 || x >= n as i64 || y >= n as i64 {
                return false;
            }
            flags[at(f, y as usize * n + x as usize)].load(Ordering::Relaxed) & INTERIOR != 0
        };
        for y in 0..n as i64 {
            for x in 0..n as i64 {
                if !cand(x, y) {
                    continue;
                }
                let mut any = false;
                'p: for dy in -1..=1 {
                    for dx in -1..=1 {
                        if interior(x + dx, y + dy) {
                            any = true;
                            break 'p;
                        }
                    }
                }
                if any {
                    flags[at(f, y as usize * n + x as usize)].fetch_or(LAKE0, Ordering::Relaxed);
                }
            }
        }
    });

    // Phase 3: inland bodies, their levels and which are kept.
    let globe = label_globe(&grid, workers, &|f, i| {
        flags[at(f, i)].load(Ordering::Relaxed) & LAKE0 != 0
    });
    let count = globe.count;
    let lake_of = |f: usize, i: usize| -> u32 { globe.comp(f, i) };
    // Per face: size, own height sample, ring heights (land nodes 4-adjacent to the body).
    type Stats = (Vec<(u32, i16)>, Vec<(u32, i16)>, Vec<u32>);
    let slots: Vec<std::sync::Mutex<Option<Stats>>> =
        (0..6).map(|_| std::sync::Mutex::new(None)).collect();
    par_for(6, workers.min(6), |f| {
        let mut own: Vec<(u32, i16)> = Vec::new();
        let mut ring: Vec<(u32, i16)> = Vec::new();
        let mut size = vec![0u32; count as usize + 1];
        for y in 0..n {
            for x in 0..n {
                let i = y * n + x;
                let l = lake_of(f, i);
                if l != 0 {
                    size[l as usize] += 1;
                    if (x + y) % 3 == 0 {
                        own.push((l, heights[at(f, i)].load(Ordering::Relaxed)));
                    }
                    continue;
                }
                let v = flags[at(f, i)].load(Ordering::Relaxed);
                // The shore is land that does not look like water; a water-coloured node that the
                // opening dropped is lake bed, not shore.
                if v & (OCEAN | CAND) != 0 {
                    continue;
                }
                let mut near = [0u32; 4];
                let mut m = 0;
                if x > 0 {
                    near[m] = lake_of(f, i - 1);
                    m += 1;
                }
                if x + 1 < n {
                    near[m] = lake_of(f, i + 1);
                    m += 1;
                }
                if y > 0 {
                    near[m] = lake_of(f, i - n);
                    m += 1;
                }
                if y + 1 < n {
                    near[m] = lake_of(f, i + n);
                    m += 1;
                }
                let h = heights[at(f, i)].load(Ordering::Relaxed);
                let mut prev = 0u32;
                for &l in &near[..m] {
                    if l != 0 && l != prev {
                        ring.push((l, h));
                        prev = l;
                    }
                }
            }
        }
        *slots[f].lock().unwrap_or_else(|p| p.into_inner()) = Some((own, ring, size));
    });
    let mut own: HashMap<u32, Vec<i16>> = HashMap::new();
    let mut ring: HashMap<u32, Vec<i16>> = HashMap::new();
    let mut lake_size = vec![0usize; count as usize + 1];
    for s in slots {
        let (o, r, sz) = s
            .into_inner()
            .unwrap_or_else(|p| p.into_inner())
            .unwrap_or_default();
        for (l, h) in o {
            own.entry(l).or_default().push(h);
        }
        for (l, h) in r {
            ring.entry(l).or_default().push(h);
        }
        for (l, c) in sz.iter().enumerate() {
            lake_size[l] += *c as usize;
        }
    }
    let mut level = vec![NODE_LAND; count as usize + 1];
    let (mut kept, mut rejected) = (0usize, 0usize);
    let mut top: Vec<(usize, i16, u32)> = Vec::new();
    let mut top_rejected: Vec<(usize, i16, i16, u32)> = Vec::new();
    for l in 1..=count as usize {
        let (Some(rg), Some(ow)) = (ring.get_mut(&(l as u32)), own.get_mut(&(l as u32))) else {
            rejected += 1;
            continue;
        };
        rg.sort_unstable();
        ow.sort_unstable();
        // The surface of a lake whose nodes carry bathymetry is the height of its shallowest
        // nodes (the 95th percentile of its own heights, plus at most 20 m toward the 99th); the
        // shore ring cannot give it, because shore pixels the base map does not paint blue still
        // hold lake-bed heights there.
        let p95 = percentile(ow, 0.95);
        let mut lvl = p95 + (percentile(ow, 0.99) - p95).min(20);
        // A lake whose nodes are (almost) all at one height is a flat surface (Victoria, the
        // Dead Sea): that height is the level, the shore marshes above it do not count.
        if percentile(ow, 0.75) - percentile(ow, 0.25) <= 4 {
            lvl = percentile(ow, 0.5);
        }
        let own75 = percentile(rg, 0.5);
        if lake_size[l] >= MIN_LAKE_NODES && lvl < NODE_OCEAN - 1 && lvl <= own75 + LAKE_OWN_SLACK_M
        {
            level[l] = lvl;
            kept += 1;
            top.push((lake_size[l], lvl, l as u32));
        } else {
            rejected += 1;
            if lake_size[l] >= 2000 {
                top_rejected.push((lake_size[l], lvl, own75, l as u32));
            }
        }
    }
    top_rejected.sort_by(|a, b| b.0.cmp(&a.0).then(a.3.cmp(&b.3)));
    top.sort_by(|a, b| b.0.cmp(&a.0).then(a.2.cmp(&b.2)));
    let mut top_lakes = Vec::new();
    let mut rejected_report: Vec<(usize, i16, i16, f64, f64)> = Vec::new();
    let wanted: Vec<(usize, i16, u32, bool, i16)> = top
        .iter()
        .take(40)
        .map(|&(s, l, id)| (s, l, id, true, 0))
        .chain(
            top_rejected
                .iter()
                .take(40)
                .map(|&(s, l, o, id)| (s, l, id, false, o)),
        )
        .collect();
    for &(size, lvl, id, accepted, own75) in &wanted {
        'find: for f in 0..6usize {
            for i in 0..grid.face_len() {
                if lake_of(f, i) == id {
                    let (gu, gv) = (i % n, i / n);
                    let (tx, ty) = (gu / t, gv / t);
                    let tid = PatchId::new(
                        Face::from_index(f as u8).unwrap_or(Face::PosX),
                        lv,
                        (tx).min(tiles_per_edge - 1) as u32,
                        (ty).min(tiles_per_edge - 1) as u32,
                    );
                    if let Ok(tid) = tid {
                        let d =
                            vertex_dir(tid, t as u32, (gu - tx * t) as u32, (gv - ty * t) as u32);
                        let (la, lo) = dir_to_lat_lon(d.x, d.y, d.z);
                        if accepted {
                            top_lakes.push((size, lvl, la, lo));
                        } else {
                            rejected_report.push((size, lvl, own75, la, lo));
                        }
                    }
                    break 'find;
                }
            }
        }
    }

    // Phase 4: tile records.
    let recs: std::sync::Mutex<Vec<WaterRecord>> = std::sync::Mutex::new(Vec::new());
    let stats = std::sync::Mutex::new((0u64, 0u64, 0usize, 0i16));
    let lowest = std::sync::Mutex::new((0i16, PatchId::root(Face::PosX), 0u32, 0u32));
    par_for(tile_ids.len(), workers, |k| {
        let id = tile_ids[k];
        let (tx, ty) = id.xy();
        let f = usize::from(id.face().index());
        let mut data = Vec::with_capacity((t + 1) * (t + 1));
        let (mut lo, mut hi) = (i16::MAX, i16::MIN);
        let mut lo_at = (id, 0u32, 0u32);
        let (mut oc, mut lk) = (0u64, 0u64);
        for j in 0..=t {
            for i in 0..=t {
                let (gu, gv) = (tx as usize * t + i, ty as usize * t + j);
                let idx = gv * n + gu;
                let v = flags[at(f, idx)].load(Ordering::Relaxed);
                let value = if v & OCEAN != 0 {
                    oc += 1;
                    NODE_OCEAN
                } else {
                    let l = lake_of(f, idx);
                    if l != 0 && level[l as usize] != NODE_LAND {
                        lk += 1;
                        level[l as usize]
                    } else {
                        let h = heights[at(f, idx)].load(Ordering::Relaxed);
                        if h < lo {
                            lo = h;
                            lo_at = (id, i as u32, j as u32);
                        }
                        hi = hi.max(h);
                        NODE_LAND
                    }
                };
                data.push(value);
            }
        }
        let land = (lo <= hi).then_some((lo, hi));
        if let Ok(tile) = WaterTile::new(t as u32, data) {
            let (entry, payload) = encode_water_tile(&tile, land);
            let mut s = stats.lock().unwrap_or_else(|p| p.into_inner());
            s.0 += oc;
            s.1 += lk;
            s.2 += usize::from(entry.flags & planetary_dataset::water::FLAG_CONSTANT != 0);
            if let Some((l, _)) = land {
                s.3 = s.3.min(l);
                let mut m = lowest.lock().unwrap_or_else(|p| p.into_inner());
                if l < m.0 || (l == m.0 && id.raw() < m.1.raw()) {
                    *m = (l, lo_at.0, lo_at.1, lo_at.2);
                }
            }
            drop(s);
            recs.lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(WaterRecord { id, entry, payload });
        }
    });
    let (oc, lk, constant, land_min) = stats.into_inner().unwrap_or_else(|p| p.into_inner());
    let (_, lid, li, lj) = lowest.into_inner().unwrap_or_else(|p| p.into_inner());
    let ld = vertex_dir(lid, t as u32, li, lj);
    let lowest_at = dir_to_lat_lon(ld.x, ld.y, ld.z);
    let records = recs.into_inner().unwrap_or_else(|p| p.into_inner());
    let report = WaterBakeReport {
        tiles: records.len(),
        constant_tiles: constant,
        ocean_nodes: oc,
        lake_nodes: lk,
        lakes: kept,
        rejected_lakes: rejected,
        land_min,
        pack_bytes: 0,
        index_bytes: 0,
        top_lakes,
        top_rejected: rejected_report,
        lowest_land_at: lowest_at,
    };
    Ok((records, report))
}

/// Writes records from [`classify`] as `water.idx` and `water.pack` into `dir`.
pub fn write_records(
    dir: &Path,
    input: &dyn NodeInput,
    records: Vec<WaterRecord>,
    mut report: WaterBakeReport,
) -> Result<WaterBakeReport, BakeError> {
    let index = write_water_files(dir, input.tile_intervals(), input.finest_level(), records)?;
    report.pack_bytes = index.header().pack_len;
    report.index_bytes = index.to_bytes().len() as u64;
    Ok(report)
}

/// Options of the `bake-water` command.
#[derive(Clone, Debug)]
pub struct WaterBakeOptions {
    /// The pack directory (heights and colour layers are read from it).
    pub pack: PathBuf,
    /// Where the sidecar is written (default: the pack directory itself).
    pub out: Option<PathBuf>,
    pub workers: usize,
}

/// The finest tiles of a pack on disk (heights and, when present, the two colour layers).
pub struct PackInput {
    ds: Dataset,
    land: Option<ColourLayer>,
    water: Option<ColourLayer>,
}

impl NodeInput for PackInput {
    fn tile_intervals(&self) -> u32 {
        self.ds.index().header().tile_intervals
    }

    fn finest_level(&self) -> u8 {
        self.ds.index().header().finest_level
    }

    fn heights(&self, id: PatchId) -> Vec<i16> {
        let t = self.tile_intervals();
        if let Some(tile) = self.ds.tile(id) {
            return tile.data().to_vec();
        }
        // An absent tile (sparse pack) is read through its present ancestor, exactly as the
        // runtime reads it.
        let k = self.ds.max_sample_level();
        let mut out = Vec::with_capacity((t as usize + 1) * (t as usize + 1));
        for j in 0..=t {
            for i in 0..=t {
                let d = vertex_dir(id, t, i, j);
                out.push(quantise(self.ds.height_at_dir(d, k).unwrap_or(0.0)));
            }
        }
        out
    }

    fn colours(&self, id: PatchId) -> Option<TileColours> {
        let (l, w) = (
            self.land.as_ref()?,
            self.water.as_ref().or(self.land.as_ref())?,
        );
        let t = self.tile_intervals();
        let tile_of = |layer: &ColourLayer| -> Vec<[u8; 3]> {
            if let Some(tile) = layer.tile(id) {
                return tile.data().to_vec();
            }
            let k = self.ds.max_sample_level();
            let mut out = Vec::with_capacity((t as usize + 1) * (t as usize + 1));
            for j in 0..=t {
                for i in 0..=t {
                    let d = vertex_dir(id, t, i, j);
                    out.push(layer.colour_at_dir(d, k).unwrap_or([0, 0, 0]));
                }
            }
            out
        };
        Some((tile_of(l), tile_of(w)))
    }
}

/// Opens the heights and the colour layers of the pack in `pack` (the water layer, if any, is
/// not read).
pub fn open_pack_input(pack: &Path) -> Result<PackInput, BakeError> {
    let ds = Dataset::open_heights(pack)?;
    let land = if pack.join(COLOUR_INDEX_FILE).exists() {
        Some(ColourLayer::open_files(
            pack,
            COLOUR_INDEX_FILE,
            COLOUR_PACK_FILE,
        )?)
    } else {
        None
    };
    let water = if pack.join(COLOUR_WATER_INDEX_FILE).exists() {
        Some(ColourLayer::open_files(
            pack,
            COLOUR_WATER_INDEX_FILE,
            COLOUR_WATER_PACK_FILE,
        )?)
    } else {
        None
    };
    Ok(PackInput { ds, land, water })
}

/// Bakes the water class sidecar of the pack in `o.pack`.
pub fn run_bake_water(o: &WaterBakeOptions) -> Result<WaterBakeReport, BakeError> {
    let input = open_pack_input(&o.pack)?;
    if input.land.is_none() {
        println!("note: the pack has no colour layer, so no inland water is detected");
    }
    let (records, report) = classify(&input, o.workers)?;
    let dir = o.out.clone().unwrap_or_else(|| o.pack.clone());
    write_records(&dir, &input, records, report)
}

/// One line per `LAT,LON` point: the height the pack reads and the class the water layer gives.
pub fn probe(pack: &Path, points: &[String]) -> Result<Vec<String>, BakeError> {
    let ds = Dataset::open(pack)?;
    let k = ds.max_sample_level();
    let mut out = Vec::new();
    for p in points {
        let (la, lo) = p
            .split_once(',')
            .and_then(|(a, b)| Some((a.trim().parse::<f64>().ok()?, b.trim().parse::<f64>().ok()?)))
            .ok_or_else(|| BakeError::Config(format!("bad point `{p}`, expected LAT,LON")))?;
        let (x, y, z) = crate::reproject::lat_lon_to_dir(la, lo);
        let d = engine_sdk::DVec3::new(x, y, z);
        let raw = ds.height_at_dir(d, k).unwrap_or(0.0);
        let class = ds.surface_at_dir(d, raw);
        let (lc, wc) = (ds.colour_at_dir(d, k), ds.water_colour_at_dir(d, k));
        let (x, y) = planetary_core::locate(d, k).xy();
        let shift = ds.min_sample_level();
        let absent = planetary_core::PatchId::new(
            planetary_core::face_of_dir(d),
            k - shift,
            x >> shift,
            y >> shift,
        )
        .ok()
        .and_then(|id| ds.index().find(id).copied())
        .is_some_and(|e| e.flags & planetary_dataset::codec::FLAG_ABSENT != 0);
        out.push(format!(
            "{la:.2},{lo:.2}: height {raw:.0} m, finest tile absent {absent}, land colour {lc:?} water colour {wc:?} water-like {}, {class:?}",
            u8::from(lc.is_some_and(water_like)) + 2 * u8::from(wc.is_some_and(water_like))
        ));
    }
    Ok(out)
}
