//! COL-01: sweep-and-prune agrees with brute force and is sorted by id.

mod common;
use common::Rng;
use physics_core::{
    BodyDesc, BodyId, DVec3, Shape, World, WorldConfig, broadphase_pairs, brute_force_pairs,
};

fn random_world(rng: &mut Rng, n: usize, spread: f64) -> World {
    let mut w = World::new(WorldConfig::default());
    for i in 0..n {
        let shape = if i % 7 == 0 {
            Shape::Plane
        } else {
            rng.shape()
        };
        let pos = rng.vec(-spread, spread);
        let mut d = if rng.u64().is_multiple_of(3) || shape == Shape::Plane {
            BodyDesc::fixed(shape, pos)
        } else {
            BodyDesc::dynamic(shape, 1.0, pos)
        };
        d.orientation = rng.quat();
        w.add(d).unwrap();
    }
    w
}

#[test]
fn matches_brute_force_sorted_and_never_static_static() {
    let mut rng = Rng(3);
    for n in [0, 1, 2, 16, 100, 300] {
        let w = random_world(&mut rng, n, 6.0);
        let sap = broadphase_pairs(w.bodies());
        assert_eq!(sap, brute_force_pairs(w.bodies()), "n = {n}");
        assert!(sap.windows(2).all(|p| p[0] < p[1]));
        for (a, b) in &sap {
            assert!(a < b);
            let (ba, bb) = (w.body(*a).unwrap(), w.body(*b).unwrap());
            assert!(
                ba.kind != physics_core::BodyKind::Static
                    || bb.kind != physics_core::BodyKind::Static
            );
        }
    }
}

#[test]
fn touching_bounds_pair_and_far_bodies_do_not() {
    let mut w = World::new(WorldConfig::default());
    let s = Shape::Sphere { radius: 0.5 };
    for x in [0.0, 1.0, 5.0] {
        w.add(BodyDesc::dynamic(s, 1.0, DVec3::new(x, 0.0, 0.0)))
            .unwrap();
    }
    assert_eq!(broadphase_pairs(w.bodies()), [(BodyId(0), BodyId(1))]);
    w.add(BodyDesc::fixed(Shape::Plane, DVec3::new(0.0, -9.0, 0.0)))
        .unwrap();
    // The infinite plane pairs with every dynamic body.
    assert_eq!(broadphase_pairs(w.bodies()).len(), 1 + 3);
}

#[test]
fn world_contacts_are_sorted_and_consistent_with_the_narrow_phase() {
    let mut rng = Rng(5);
    let w = random_world(&mut rng, 120, 4.0);
    let c = w.contacts();
    assert!(!c.is_empty());
    assert!(c.windows(2).all(|p| (p[0].a, p[0].b) < (p[1].a, p[1].b)));
    for k in &c {
        assert!((k.manifold.normal.length() - 1.0).abs() < 1e-9);
    }
    assert_eq!(w.contacts(), w.contacts());
    assert_eq!(
        w.debug_draw().points.len(),
        c.iter().map(|k| k.manifold.points.len()).sum::<usize>()
    );
}
