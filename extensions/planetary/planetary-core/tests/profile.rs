//! Seeded planet profile tests: stream independence, goldens, thread-count invariance, distribution.

use engine_sdk::procedural::Fnv1a64;
use planetary_core::profile::stream::{ProfileParam, stream_seed};
use planetary_core::{Archetype, PlanetProfile};

/// Seeds 6..9 are the first seed >= 100 the free pick maps to each archetype (hard-coded).
const SEEDS: [u64; 9] = [0, 1, 2, 42, 0x0007_5EED_2026_0001, u64::MAX, 101, 107, 100];

fn bits(p: &PlanetProfile) -> Vec<u64> {
    let mut v = vec![
        p.radius_earth,
        p.mass_earth,
        p.surface_gravity_ms2,
        p.rotation_period_h,
        p.axial_tilt_deg,
        p.star_temperature_k,
        p.star_distance_au,
        p.atmosphere_thickness,
    ];
    v.extend(p.star_colour);
    v.extend(p.atmosphere_colour);
    v.into_iter().map(f64::to_bits).collect()
}

// Indices into `bits`.
const RADIUS: usize = 0;
const MASS: usize = 1;
const GRAVITY: usize = 2;
const ROTATION: usize = 3;
const TILT: usize = 4;
const STAR_K: usize = 5;
const STAR_AU: usize = 6;
const THICKNESS: usize = 7;
const STAR_RGB: [usize; 3] = [8, 9, 10];
const ATMO_RGB: [usize; 3] = [11, 12, 13];

fn owned(p: ProfileParam) -> Vec<usize> {
    match p {
        ProfileParam::Archetype => vec![],
        ProfileParam::Radius => vec![RADIUS, MASS, GRAVITY],
        ProfileParam::Density => vec![MASS, GRAVITY],
        ProfileParam::RotationPeriod => vec![ROTATION],
        ProfileParam::AxialTilt => vec![TILT],
        ProfileParam::StarTemperature => [vec![STAR_K], STAR_RGB.to_vec()].concat(),
        ProfileParam::StarDistance => vec![STAR_AU],
        ProfileParam::AtmosphereThickness => vec![THICKNESS],
        ProfileParam::AtmosphereHue => ATMO_RGB.to_vec(),
    }
}

#[test]
fn independence() {
    for seed in [3u64, 0x0007_5EED_2026_0001, 987_654_321] {
        for a in Archetype::ALL {
            let base = PlanetProfile::from_seed(seed, Some(a));
            let bb = bits(&base);
            for p in ProfileParam::ALL
                .into_iter()
                .filter(|&p| p != ProfileParam::Archetype)
            {
                let alt = PlanetProfile::from_seed_with_stream(
                    seed,
                    Some(a),
                    p,
                    stream_seed(seed, p) ^ 0xDEAD_BEEF,
                );
                let ab = bits(&alt);
                let own = owned(p);
                for i in (0..bb.len()).filter(|i| !own.contains(i)) {
                    assert_eq!(
                        bb[i], ab[i],
                        "seed {seed} {a:?} {p:?} leaked into field {i}"
                    );
                }
                assert_eq!(
                    (base.clouds, base.water, base.atmosphere),
                    (alt.clouds, alt.water, alt.atmosphere)
                );
                // Airless archetypes have constant thickness and hue by table.
                let constant = a != Archetype::Desert
                    && matches!(
                        p,
                        ProfileParam::AtmosphereThickness | ProfileParam::AtmosphereHue
                    );
                if !constant {
                    assert!(
                        own.iter().any(|&i| bb[i] != ab[i]),
                        "seed {seed} {a:?} {p:?} changed nothing"
                    );
                }
            }
        }
    }
}

// Free-pick counts over seeds 0..20000, Windows x86_64 first (ADR-0008).
const DIST_COUNTS: [u32; 3] = [7837, 7770, 4393];

#[test]
fn distribution() {
    let mut n = [0u32; 3];
    for seed in 0..20000u64 {
        let a = PlanetProfile::from_seed(seed, None).archetype;
        n[Archetype::ALL.iter().position(|&x| x == a).unwrap()] += 1;
    }
    println!("DIST {n:?}");
    assert_eq!(n, DIST_COUNTS);
    for (c, w) in n.iter().zip([14.0, 14.0, 8.0]) {
        let pct = f64::from(*c) / 200.0;
        assert!((pct - w / 36.0 * 100.0).abs() <= 3.0, "{pct} vs weight {w}");
    }
}

fn all_profiles() -> Vec<PlanetProfile> {
    SEEDS
        .iter()
        .flat_map(|&s| {
            [
                None,
                Some(Archetype::RockyAirless),
                Some(Archetype::Desert),
                Some(Archetype::Ice),
            ]
            .map(|a| PlanetProfile::from_seed(s, a))
        })
        .collect()
}

fn fnv(p: &PlanetProfile) -> u64 {
    let mut h = Fnv1a64::new();
    for b in p.to_bytes() {
        h.write_u64(u64::from(b));
    }
    h.finish()
}

// Windows x86_64; Linux/macOS pending hosted CI (ADR-0008). Never loosen; fix the drifting op.
const GOLDEN_HASHES: [u64; 36] = [
    0x15ea2dda6b4309f5,
    0xb6379ea1c89e2d79,
    0x15ea2dda6b4309f5,
    0x1d210b7a17a19afc,
    0x1cbecc7a829cd3a4,
    0x1cb847373463c323,
    0x1cbecc7a829cd3a4,
    0x32ea2de224a914d1,
    0x7780392a98d7f3b9,
    0x7780392a98d7f3b9,
    0x388abcb9c7d9d6f3,
    0x36a075dae142187b,
    0x9162bd3f28be7fce,
    0x7399def03d7879c7,
    0x8fcfcc892ce5df13,
    0x9162bd3f28be7fce,
    0x89b3f32d89697cc9,
    0xe679426023fae114,
    0x0d2f89f50474df31,
    0x89b3f32d89697cc9,
    0x7a9233c3cb55e848,
    0xd5ad380d0cca1576,
    0x0b9b966ab3e60f33,
    0x7a9233c3cb55e848,
    0x7e6c89c122856c38,
    0x7e6c89c122856c38,
    0x78823230a2703d99,
    0x917e0adb39cd59ec,
    0x6ca2c54b3ef71ab1,
    0xb898dfbf65889f7c,
    0x6ca2c54b3ef71ab1,
    0x43470d4003be252d,
    0x2feb27d194b565b9,
    0xa75f97a4ab361b68,
    0x8cd5e17bbc1e0151,
    0x2feb27d194b565b9,
];

/// (radius, gravity, rotation, tilt, star K, thickness) for seed 42 forced per archetype.
const GOLDEN_VALUES: [[f64; 6]; 3] = [
    [
        0.5416570830263417,
        5.159891839526403,
        524.6684132325016,
        6.942409861222956,
        6573.201001347187,
        0.0,
    ],
    [
        0.7624856245395126,
        7.263531623800976,
        32.26478293672801,
        27.769639444891823,
        6227.667501122656,
        0.20716183986290854,
    ],
    [
        0.5416570830263417,
        4.097523552874348,
        158.74550899588274,
        10.413614791834434,
        6227.667501122656,
        0.0,
    ],
];

fn readable(a: Archetype) -> [f64; 6] {
    let p = PlanetProfile::from_seed(42, Some(a));
    [
        p.radius_earth,
        p.surface_gravity_ms2,
        p.rotation_period_h,
        p.axial_tilt_deg,
        p.star_temperature_k,
        p.atmosphere_thickness,
    ]
}

/// Run once: `cargo test --release -p planetary-core --test profile dump -- --ignored --nocapture`.
#[test]
#[ignore]
fn dump() {
    let mut found = [None; 3];
    for s in 100u64.. {
        let i = Archetype::ALL
            .iter()
            .position(|&x| x == PlanetProfile::from_seed(s, None).archetype)
            .unwrap();
        found[i].get_or_insert(s);
        if found.iter().all(Option::is_some) {
            break;
        }
    }
    println!("FIRST_SEEDS {found:?}");
    for a in Archetype::ALL {
        println!("R {:?},", readable(a));
    }
    for p in all_profiles() {
        println!("H {:#018x},", fnv(&p));
    }
}

#[test]
fn golden_hashes() {
    let ps = all_profiles();
    assert_eq!(ps.len(), GOLDEN_HASHES.len());
    for (i, p) in ps.iter().enumerate() {
        assert_eq!(
            fnv(p),
            GOLDEN_HASHES[i],
            "profile {i} seed {} {:?}",
            p.seed,
            p.archetype
        );
    }
}

#[test]
fn golden_values_bit_exact() {
    for (a, want) in Archetype::ALL.into_iter().zip(GOLDEN_VALUES) {
        let got = readable(a);
        for (g, w) in got.iter().zip(want) {
            assert_eq!(g.to_bits(), w.to_bits(), "{a:?}: {got:?}");
        }
    }
}

#[test]
fn thread_counts_and_order_invariant() {
    let want: Vec<Vec<u8>> = all_profiles().iter().map(PlanetProfile::to_bytes).collect();
    let jobs: Vec<(u64, Option<Archetype>)> = SEEDS
        .iter()
        .flat_map(|&s| {
            [
                None,
                Some(Archetype::RockyAirless),
                Some(Archetype::Desert),
                Some(Archetype::Ice),
            ]
            .map(|a| (s, a))
        })
        .collect();
    let n = jobs.len();
    let run = |threads: usize, order: &[usize]| -> Vec<Vec<u8>> {
        let mut out = vec![Vec::new(); n];
        std::thread::scope(|sc| {
            let hs: Vec<_> = (0..threads)
                .map(|t| {
                    let jobs = &jobs;
                    sc.spawn(move || {
                        order
                            .iter()
                            .skip(t)
                            .step_by(threads)
                            .map(|&i| {
                                (i, PlanetProfile::from_seed(jobs[i].0, jobs[i].1).to_bytes())
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            for h in hs {
                for (i, b) in h.join().unwrap() {
                    out[i] = b;
                }
            }
        });
        out
    };
    let fwd: Vec<usize> = (0..n).collect();
    let rev: Vec<usize> = (0..n).rev().collect();
    for threads in [1, 2, 8] {
        assert_eq!(run(threads, &fwd), want, "{threads} threads forward");
        assert_eq!(run(threads, &rev), want, "{threads} threads reversed");
    }
    // Interleaved: odd indices first, then even.
    let inter: Vec<usize> = (1..n).step_by(2).chain((0..n).step_by(2)).collect();
    assert_eq!(run(2, &inter), want);
    // Pin to the goldens too, not only to the main-thread run.
    for (b, h) in want.iter().zip(GOLDEN_HASHES) {
        let mut f = Fnv1a64::new();
        b.iter().for_each(|&x| f.write_u64(u64::from(x)));
        assert_eq!(f.finish(), h);
    }
}
