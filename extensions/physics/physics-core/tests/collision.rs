//! COL-02: narrow phase properties (unit normals, swap symmetry, zero depth at touching,
//! depth and normal really separate the shapes).

mod common;
use common::Rng;
use physics_core::{DQuat, DVec3, Manifold, Pose, Shape, collide};

fn at(p: DVec3) -> Pose {
    Pose::new(p, DQuat::IDENTITY)
}

#[test]
fn touching_shapes_collide_with_zero_depth() {
    let s = Shape::Sphere { radius: 0.5 };
    let b = Shape::Box {
        half_extents: DVec3::new(1.0, 0.25, 2.0),
    };
    let ground = Pose::new(DVec3::ZERO, DQuat::IDENTITY);
    // sphere-sphere
    let m = collide(&s, &at(DVec3::ZERO), &s, &at(DVec3::new(1.0, 0.0, 0.0))).unwrap();
    assert_eq!((m.normal, m.depth()), (DVec3::X, 0.0));
    // sphere on the plane, sphere on a box top, box on the plane, box on a box
    let m = collide(&s, &at(DVec3::new(3.0, 0.5, 0.0)), &Shape::Plane, &ground).unwrap();
    assert_eq!((m.normal, m.depth()), (-DVec3::Y, 0.0));
    let m = collide(&s, &at(DVec3::new(0.3, 0.75, 0.0)), &b, &at(DVec3::ZERO)).unwrap();
    assert!((m.normal + DVec3::Y).length() < 1e-12 && m.depth().abs() < 1e-12);
    let m = collide(&b, &at(DVec3::new(0.0, 0.25, 0.0)), &Shape::Plane, &ground).unwrap();
    assert_eq!((m.normal, m.depth(), m.points.len()), (-DVec3::Y, 0.0, 4));
    let m = collide(&b, &at(DVec3::ZERO), &b, &at(DVec3::new(0.0, 0.5, 0.0))).unwrap();
    assert!(
        (m.normal - DVec3::Y).length() < 1e-12 && m.depth().abs() < 1e-12 && m.points.len() == 4
    );
    // a gap of one micrometre does not collide
    assert!(
        collide(
            &s,
            &at(DVec3::ZERO),
            &s,
            &at(DVec3::new(1.000_001, 0.0, 0.0))
        )
        .is_none()
    );
    assert!(
        collide(
            &b,
            &at(DVec3::ZERO),
            &b,
            &at(DVec3::new(0.0, 0.500_001, 0.0))
        )
        .is_none()
    );
    assert!(collide(&Shape::Plane, &ground, &Shape::Plane, &ground).is_none());
}

#[test]
fn box_resting_on_a_box_gives_a_four_point_face_manifold() {
    let b = Shape::Box {
        half_extents: DVec3::splat(0.5),
    };
    // Offset and slightly sunk: the overlap patch is a 0.5 x 0.5 square.
    let m = collide(&b, &at(DVec3::ZERO), &b, &at(DVec3::new(0.5, 0.95, 0.5))).unwrap();
    assert!((m.normal - DVec3::Y).length() < 1e-12);
    assert_eq!(m.points.len(), 4);
    for p in &m.points {
        assert!((p.depth - 0.05).abs() < 1e-12);
        assert!(
            p.point.x >= 0.0 - 1e-12
                && p.point.x <= 0.5 + 1e-12
                && p.point.z >= -1e-12
                && p.point.z <= 0.5 + 1e-12
        );
    }
}

fn separated_after_push(a: &Shape, pa: &Pose, b: &Shape, pb: &Pose, m: &Manifold) -> bool {
    let moved = Pose::new(pb.position + m.normal * (m.depth() + 1e-6), pb.orientation);
    collide(a, pa, b, &moved).is_none()
}

#[test]
fn random_pairs_have_unit_normals_symmetry_and_valid_separation() {
    let mut rng = Rng(7);
    let (mut hits, mut per_kind) = (0, [0u32; 3]);
    for _ in 0..20_000 {
        let (a, b) = (rng.shape(), rng.shape());
        let (pa, pb) = (rng.pose(1.5), rng.pose(1.5));
        let ab = collide(&a, &pa, &b, &pb);
        let ba = collide(&b, &pb, &a, &pa);
        assert_eq!(ab.is_some(), ba.is_some(), "{a:?} {b:?}");
        let (Some(m), Some(n)) = (ab, ba) else {
            continue;
        };
        hits += 1;
        per_kind[(a != Shape::Plane) as usize + (b != Shape::Plane) as usize] += 1;
        assert!((m.normal.length() - 1.0).abs() < 1e-9);
        assert!(
            (m.normal + n.normal).length() < 1e-9,
            "swap must negate the normal"
        );
        assert!((m.depth() - n.depth()).abs() < 1e-9);
        assert_eq!(m.points.len(), n.points.len());
        assert!(
            m.points
                .iter()
                .all(|p| p.depth >= 0.0 && p.point.is_finite())
        );
        // Pushing B along the normal by the depth removes the overlap. A plane for B is pushed
        // along `normal` too (it points into the plane, so the plane moves away from A).
        assert!(
            separated_after_push(&a, &pa, &b, &pb, &m),
            "{a:?} {b:?} {m:?}"
        );
    }
    assert!(hits > 3000, "{hits} hits is too few to mean anything");
    assert!(per_kind[1..].iter().all(|&k| k > 500), "{per_kind:?}");
}

#[test]
fn random_contact_points_lie_inside_both_shapes_or_on_the_boundary() {
    // A contact point of a sphere/box pair is within the expanded bounds of both shapes.
    let mut rng = Rng(11);
    for _ in 0..5000 {
        let r = rng.f(0.2, 1.0);
        let h = rng.vec(0.2, 1.0);
        let (ps, pb) = (rng.pose(1.2), rng.pose(1.2));
        let Some(m) = collide(
            &Shape::Sphere { radius: r },
            &ps,
            &Shape::Box { half_extents: h },
            &pb,
        ) else {
            continue;
        };
        let p = m.points[0].point;
        let local = pb.orientation.inverse() * (p - pb.position);
        assert!(local.abs().cmple(h + 1e-9).all(), "point not on the box");
        let center = pb.orientation.inverse() * (ps.position - pb.position);
        if center.abs().cmpgt(h).any() {
            assert!(
                (p - ps.position).length() <= r + 1e-9,
                "point not within the sphere"
            );
        }
    }
}
