//! COL-03: ray casts and overlaps against brute force; COL-04 lives in `toi.rs`.

mod common;
use common::Rng;
use physics_core::{
    BodyDesc, BodyId, DQuat, DVec3, Pose, Ray, Shape, World, WorldConfig, ray_shape,
};

/// Independent inside test in the shape's own frame.
fn inside(shape: &Shape, pose: &Pose, p: DVec3) -> bool {
    let l = pose.orientation.inverse() * (p - pose.position);
    match *shape {
        Shape::Sphere { radius } => l.length_squared() <= radius * radius,
        Shape::Box { half_extents } => l.abs().cmple(half_extents).all(),
        Shape::Plane => l.y <= 0.0,
    }
}

#[test]
fn ray_cast_agrees_with_marching_brute_force() {
    let mut rng = Rng(21);
    let (step, range) = (1e-3, 8.0);
    let (mut hits, mut misses) = (0, 0);
    for _ in 0..600 {
        let shape = rng.shape();
        let pose = rng.pose(1.0);
        let ray = Ray {
            origin: rng.vec(-3.0, 3.0),
            dir: rng.unit(),
        };
        let marched = (0..=(range / step) as u32)
            .map(|i| f64::from(i) * step)
            .find(|&t| inside(&shape, &pose, ray.origin + ray.dir * t));
        match (ray_shape(&shape, &pose, &ray, range), marched) {
            (Some((t, n)), Some(m)) => {
                hits += 1;
                assert!(
                    t <= m + 1e-9 && m - t <= step + 1e-9,
                    "{shape:?}: analytic {t}, marched {m}"
                );
                assert!((n.length() - 1.0).abs() < 1e-9);
                if t > 0.0 {
                    // The hit is on the boundary: just before outside, just after inside; the
                    // outward normal faces the ray.
                    assert!(!inside(&shape, &pose, ray.origin + ray.dir * (t - 1e-7)));
                    assert!(n.dot(ray.dir) < 1e-9);
                } else {
                    assert!(inside(&shape, &pose, ray.origin));
                }
            }
            (None, None) => misses += 1,
            (Some((t, _)), None) => {
                // Only a graze thinner than the march step may be missed by the brute force.
                assert!(
                    inside(&shape, &pose, ray.origin + ray.dir * (t + 1e-4)) || t > range - step,
                    "{shape:?} t = {t}"
                );
            }
            (None, Some(m)) => panic!("{shape:?}: brute force hits at {m}, analytic misses"),
        }
    }
    assert!(hits > 100 && misses > 100, "{hits} hits, {misses} misses");
}

#[test]
fn known_hits_and_misses() {
    let o = DVec3::new(0.0, 0.0, 5.0);
    let ray = Ray {
        origin: o,
        dir: -DVec3::Z,
    };
    let id = Pose::new(DVec3::ZERO, DQuat::IDENTITY);
    let (t, n) = ray_shape(&Shape::Sphere { radius: 1.0 }, &id, &ray, 100.0).unwrap();
    assert_eq!((t, n), (4.0, DVec3::Z));
    let (t, n) = ray_shape(
        &Shape::Box {
            half_extents: DVec3::new(1.0, 1.0, 2.0),
        },
        &id,
        &ray,
        100.0,
    )
    .unwrap();
    assert_eq!((t, n), (3.0, DVec3::Z));
    assert!(
        ray_shape(&Shape::Sphere { radius: 1.0 }, &id, &ray, 3.0).is_none(),
        "max_t"
    );
    assert!(
        ray_shape(
            &Shape::Sphere { radius: 1.0 },
            &Pose::new(DVec3::X * 2.0, DQuat::IDENTITY),
            &ray,
            100.0
        )
        .is_none()
    );
    assert!(
        ray_shape(
            &Shape::Sphere { radius: 1.0 },
            &id,
            &Ray {
                origin: o,
                dir: DVec3::Z
            },
            100.0
        )
        .is_none(),
        "pointing away"
    );
    let down = Ray {
        origin: DVec3::new(1.0, 3.0, 1.0),
        dir: -DVec3::Y,
    };
    assert_eq!(
        ray_shape(&Shape::Plane, &id, &down, 10.0),
        Some((3.0, DVec3::Y))
    );
    assert!(
        ray_shape(
            &Shape::Plane,
            &id,
            &Ray {
                origin: down.origin,
                dir: DVec3::Y
            },
            10.0
        )
        .is_none()
    );
    // Starting inside is a hit at zero.
    let inner = Ray {
        origin: DVec3::ZERO,
        dir: DVec3::X,
    };
    assert_eq!(
        ray_shape(&Shape::Sphere { radius: 1.0 }, &id, &inner, 5.0),
        Some((0.0, -DVec3::X))
    );
}

#[test]
fn world_raycast_picks_the_nearest_body_and_overlap_lists_ids() {
    let mut w = World::new(WorldConfig::default());
    let s = Shape::Sphere { radius: 0.5 };
    let far = w
        .add(BodyDesc::dynamic(s, 1.0, DVec3::new(0.0, 0.0, -6.0)))
        .unwrap();
    let near = w
        .add(BodyDesc::dynamic(s, 1.0, DVec3::new(0.0, 0.0, -2.0)))
        .unwrap();
    let ground = w
        .add(BodyDesc::fixed(Shape::Plane, DVec3::new(0.0, -1.0, 0.0)))
        .unwrap();
    let ray = Ray {
        origin: DVec3::ZERO,
        dir: -DVec3::Z,
    };
    let h = w.raycast(&ray, 100.0).unwrap();
    assert_eq!((h.body, h.t), (near, 1.5));
    assert_eq!(h.point, DVec3::new(0.0, 0.0, -1.5));
    let down = Ray {
        origin: DVec3::ZERO,
        dir: -DVec3::Y,
    };
    assert_eq!(w.raycast(&down, 100.0).unwrap().body, ground);
    assert!(
        w.raycast(
            &Ray {
                origin: DVec3::ZERO,
                dir: DVec3::Y
            },
            100.0
        )
        .is_none()
    );
    // Overlap with a probe sphere at z = -4 touches nothing but, at radius 2.4, both balls.
    let id = |p: DVec3| Pose::new(p, DQuat::IDENTITY);
    assert_eq!(
        w.overlap(
            &Shape::Sphere { radius: 0.4 },
            &id(DVec3::new(0.0, 0.0, -4.0))
        ),
        Vec::<BodyId>::new()
    );
    assert_eq!(
        w.overlap(
            &Shape::Sphere { radius: 2.4 },
            &id(DVec3::new(0.0, 0.0, -4.0))
        ),
        [far, near, ground]
    );
    assert_eq!(
        w.overlap(
            &Shape::Box {
                half_extents: DVec3::splat(0.5)
            },
            &id(DVec3::new(0.0, -1.2, 0.0))
        ),
        [ground]
    );
}
