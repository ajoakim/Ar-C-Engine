//! WP5's checks for the audit registry: stairs proportions and a bridge with no holes in it.

use engine_sdk::Vec3;

use super::super::Surface;
use super::super::audit::{Check, Finding, Subject};

fn finding(rule: &'static str, what: String) -> Finding {
    Finding { rule, what }
}

/// Triangles of `s` on `surface` as corner triples.
fn tris(s: &Subject, surface: Surface) -> Vec<[Vec3; 3]> {
    s.parts.0.get(&surface).map_or_else(Vec::new, |m| {
        m.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| t.map(|i| Vec3::from(m.vertices[i as usize].position)))
            .collect()
    })
}

/// Moeller-Trumbore: the distance along `d` (unit) from `o` to the triangle, if it is hit.
fn hit(o: Vec3, d: Vec3, t: &[Vec3; 3]) -> Option<f32> {
    let (e1, e2) = (t[1] - t[0], t[2] - t[0]);
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-9 {
        return None;
    }
    let tv = o - t[0];
    let u = tv.dot(p) / det;
    let q = tv.cross(e1);
    let w = d.dot(q) / det;
    let dist = e2.dot(q) / det;
    (u >= -1e-4 && w >= -1e-4 && u + w <= 1.0001 && dist > 0.0).then_some(dist)
}

fn nearest(all: &[[Vec3; 3]], o: Vec3, d: Vec3) -> Option<f32> {
    all.iter()
        .filter_map(|t| hit(o, d, t))
        .min_by(f32::total_cmp)
}

/// Stairs: the rise of every step is 0.14 to 0.18 and every tread is 0.28 to 0.34 deep, read from
/// the up-facing tread triangles of the stone (rises are the gaps between levels).
fn stairs(s: &Subject) -> Vec<Finding> {
    if !s.name.starts_with("stairs") {
        return vec![];
    }
    // Up-facing triangles of the stone, grouped into treads by their top height (a worn dish is
    // 2 cm deep, a riser 14 cm): (top y, min x, max x).
    let mut flat: Vec<(f32, f32, f32)> = tris(s, Surface::Quoin)
        .into_iter()
        .filter(|t| (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero().y > 0.5)
        .map(|t| {
            (
                t.iter().map(|p| p.y).fold(f32::MIN, f32::max),
                t.iter().map(|p| p.x).fold(f32::MAX, f32::min),
                t.iter().map(|p| p.x).fold(f32::MIN, f32::max),
            )
        })
        .collect();
    flat.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut steps: Vec<(f32, f32, f32)> = Vec::new();
    for (y, x0, x1) in flat {
        match steps.last_mut() {
            Some(st) if y - st.0 < 0.06 => {
                st.0 = st.0.max(y);
                st.1 = st.1.min(x0);
                st.2 = st.2.max(x1);
            }
            _ => steps.push((y, x0, x1)),
        }
    }
    let mut out = Vec::new();
    steps.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut prev = 0.0;
    for (y, a, b) in &steps {
        let rise = y - prev;
        if !(0.139..=0.181).contains(&rise) {
            out.push(finding("STAIRS", format!("riser {rise:.3} m")));
        }
        let depth = b - a;
        if !(0.279..=0.341).contains(&depth) {
            out.push(finding("STAIRS", format!("tread {depth:.3} m deep")));
        }
        prev = *y;
    }
    if steps.is_empty() {
        out.push(finding("STAIRS", "no treads".into()));
    }
    out
}

/// Bridge: no rays pass through the deck from above, and none through the wall between the string
/// course and the crowns of the arches (no gap between voussoirs, spandrel and parapet).
fn bridge_closed(s: &Subject) -> Vec<Finding> {
    if !s.name.starts_with("bridge") {
        return vec![];
    }
    let mut all = Vec::new();
    for m in s.parts.0.keys() {
        all.extend(tris(s, *m));
    }
    let (lo, hi) = s.parts.bounds();
    let (Some(paving), Some(kerb)) = (
        s.parts.0.get(&Surface::Paving),
        s.parts.0.get(&Surface::Kerb),
    ) else {
        return vec![finding("BRIDGE", "no deck".into())];
    };
    let deck = paving.bounds().0.y - 0.01;
    // The carriageway and its kerbs: the footprint between the parapets.
    let (kl, kh) = kerb.bounds();
    let mut out = Vec::new();
    // From above, over the carriageway and kerbs (inside the end piers).
    let mut holes = 0;
    let mut x = kl.x + 0.2;
    while x < kh.x - 0.2 {
        let mut z = kl.z + 0.05;
        while z < kh.z - 0.05 {
            match nearest(&all, Vec3::new(x, hi.y + 1.0, z), -Vec3::Y) {
                Some(d) if hi.y + 1.0 - d >= deck - 0.02 => {}
                other => {
                    if holes < 3 {
                        out.push(finding(
                            "BRIDGE",
                            format!("e.g. ({x:.2}, {z:.2}) -> {other:?}, deck {deck}"),
                        ));
                    }
                    holes += 1;
                }
            }
            z += 0.4;
        }
        x += 0.4;
    }
    if holes > 0 {
        out.push(finding(
            "BRIDGE",
            format!("{holes} gaps in the deck seen from above"),
        ));
    }
    // From the side, in the band under the string course and above the voussoirs.
    let mut gaps = 0;
    let mut x = kl.x + 0.2;
    while x < kh.x - 0.2 {
        let mut y = deck - 0.38;
        while y < deck - 0.05 {
            if nearest(&all, Vec3::new(x, y, lo.z - 3.0), Vec3::Z).is_none() {
                if gaps < 3 {
                    out.push(finding("BRIDGE", format!("e.g. spandrel ({x:.2}, {y:.2})")));
                }
                gaps += 1;
            }
            y += 0.1;
        }
        x += 0.4;
    }
    if gaps > 0 {
        out.push(finding(
            "BRIDGE",
            format!("{gaps} gaps in the spandrel wall"),
        ));
    }
    out
}

/// The checks of the structures package.
pub(super) fn checks() -> Vec<Check> {
    let c = |rule, name, run| Check { rule, name, run };
    vec![
        c("STAIRS", "rise 0.14 to 0.18, tread 0.28 to 0.34", stairs),
        c("BRIDGE", "the bridge has no holes", bridge_closed),
    ]
}
