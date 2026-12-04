//! Payload hash goldens (plan 14-11): the v6 payload bytes of a fixed cell list of the committed
//! fixture planet, per topology, are pinned in `tests/golden/dataset_payload_hashes.txt` and are
//! identical at 1 and 4 workers. A mismatch is a determinism finding: do not regenerate to pass.
//! `ARC_UPDATE_GOLDENS=1` rewrites the file (only for an intended format change).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use engine_sdk::streaming::StreamSource;
use engine_sdk::{CancelToken, DVec3};
use planetary_app::AppSettings;
use planetary_core::lod::LodModel;
use planetary_core::{
    CubeSphere, DetailConfig, HexSphere, PlanetTerrain, Topology, decode_cell_payload,
};
use planetary_terrain::{CellKey, CellSource};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../planetary-dataset/tests/fixtures")
}

fn golden_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/dataset_payload_hashes.txt")
}

/// FNV-1a 64: stable, no dependency.
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn lines<T: Topology>(name: &str, topo: T, workers: usize) -> Vec<String> {
    payloads(topo, &fixture(), workers)
        .iter()
        .enumerate()
        .map(|(i, p)| format!("{name} {i} {} {:016x}", p.len(), fnv(p)))
        .collect()
}

#[test]
fn fixture_payload_hashes_match_golden_at_1_and_4_workers() {
    let run = |w| {
        let mut v = lines("cube", CubeSphere::new(8), w);
        v.extend(lines("hex", HexSphere::new(8).expect("hex"), w));
        v
    };
    let (a, b) = (run(1), run(4));
    assert_eq!(a, b, "payload bytes depend on the worker count");
    let text = a.join(
        "
",
    ) + "
";
    if std::env::var_os("ARC_UPDATE_GOLDENS").is_some() {
        std::fs::write(golden_path(), &text).expect("write golden");
    }
    let want = std::fs::read_to_string(golden_path())
        .expect("golden file (ARC_UPDATE_GOLDENS=1 creates it)");
    assert_eq!(
        text,
        want.replace(
            "
", "
"
        ),
        "payload hashes changed"
    );
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }

    fn dir(&mut self) -> DVec3 {
        loop {
            let v = DVec3::new(self.unit(), self.unit(), self.unit());
            let l2 = v.x * v.x + v.y * v.y + v.z * v.z;
            if l2 > 0.01 && l2 <= 1.0 {
                let l = l2.sqrt();
                return DVec3::new(v.x / l, v.y / l, v.z / l);
            }
        }
    }
}

/// Payload bytes of a fixed list of cells, produced by `workers` threads on a cold dataset.
fn payloads<T: Topology>(topo: T, dir: &Path, workers: usize) -> Vec<Vec<u8>> {
    let mut s = AppSettings::default();
    s.set_dataset(dir, DetailConfig::default())
        .expect("dataset");
    let n = 8;
    let terrain = Arc::new(
        PlanetTerrain::with_dataset(
            s.terrain.world_seed,
            s.terrain.terrain,
            n,
            s.terrain.dataset.as_ref().expect("dataset"),
        )
        .expect("terrain"),
    );
    let model = LodModel::for_topology(&terrain, s.terrain.kappa, topo.sample_angle0());
    let variants = topo.index_variants();
    let vc = variants
        .iter()
        .flat_map(|v| v.indices.iter().copied())
        .max()
        .expect("indices")
        + 1;
    let mut counts: Vec<Option<u32>> = Vec::new();
    for v in &variants {
        let class = usize::from(v.vertex_class);
        if counts.len() <= class {
            counts.resize(class + 1, None);
        }
        let m = v.indices.iter().copied().max().unwrap_or(0) + 1;
        counts[class] = Some(counts[class].map_or(m, |c| c.max(m)));
    }
    let topo = Arc::new(topo);
    let mut rng = Rng(99);
    let cells: Vec<T::Cell> = (0..24)
        .map(|_| topo.locate(rng.dir(), (rng.next() % 6) as u8))
        .collect();
    let src = CellSource::new(topo.clone(), terrain, model, false, vc);
    let out = std::sync::Mutex::new(vec![Vec::new(); cells.len()]);
    std::thread::scope(|sc| {
        for w in 0..workers {
            let (src, topo, cells, out) = (&src, &topo, &cells, &out);
            sc.spawn(move || {
                for (i, c) in cells.iter().enumerate().skip(w).step_by(workers) {
                    let key = CellKey::new(topo, 1, *c).expect("key");
                    let bytes = src.produce(&key, &CancelToken::new()).expect("payload");
                    out.lock().expect("lock")[i] = bytes;
                }
            });
        }
    });
    let out = out.into_inner().expect("lock");
    // Every payload decodes (valid layout).
    for (i, c) in cells.iter().enumerate() {
        let key = CellKey::new(&topo, 1, *c).expect("key");
        decode_cell_payload(&out[i], key.raw(), &|class| {
            counts.get(usize::from(class)).copied().flatten()
        })
        .expect("valid payload");
    }
    out
}
