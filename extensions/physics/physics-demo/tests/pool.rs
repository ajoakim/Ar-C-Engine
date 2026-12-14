//! POL-01..03: the table, the rack, the cue strike, the pockets, the materials and the shipped
//! scenes (ADR-0078).

use physics_core::DVec3;
use physics_demo::pool::{
    BALL_MASS, BALL_RADIUS, BREAK_SCENE, BallSpec, Layout, POCKET_SCENE, PoolGame, SPIN_SCENE,
    SceneDesc, Shot, Surface, Table, rack_order, rack_positions,
};

fn shot(aim: (f64, f64), speed: f64) -> Shot {
    Shot {
        ball: 0,
        aim,
        speed,
        offset: (0.0, 0.0),
        elevation: 0.0,
        settle_steps: 1500,
        place: None,
    }
}

fn balls(list: &[(u8, f64, f64)]) -> PoolGame {
    PoolGame::new(&SceneDesc {
        layout: Layout::Balls(
            list.iter()
                .map(|&(number, x, z)| BallSpec { number, at: (x, z) })
                .collect(),
        ),
        ..SceneDesc::default()
    })
    .unwrap()
}

fn scene(text: &str) -> SceneDesc {
    SceneDesc::from_ron(text).unwrap()
}

#[test]
fn the_default_table_validates_round_trips_and_rejects_bad_input() {
    let t = Table::default();
    t.validate().unwrap();
    assert_eq!(Table::from_ron(&ron::to_string(&t).unwrap()).unwrap(), t);
    assert!(
        Table::from_ron("(nose_height: 0.02)").is_err(),
        "nose below the ball centre"
    );
    assert!(Table::from_ron("(half_width: -1.0)").is_err());
    assert!(Table::from_ron("(corner_mouth: 5.0)").is_err());
    assert!(Table::from_ron("(bogus: 1)").is_err(), "unknown field");
    let p = t.pockets();
    assert_eq!(p.len(), 6);
    for (i, k) in p.iter().enumerate() {
        assert_eq!(t.pocket_at(k.center.0, k.center.1), Some(i));
    }
    assert_eq!(t.pocket_at(0.0, 0.0), None);
    for s in [BREAK_SCENE, SPIN_SCENE, POCKET_SCENE] {
        scene(s);
    }
}

#[test]
fn the_table_has_six_cushions_and_four_materials_in_the_world() {
    let t = Table::default();
    let pieces = t.pieces();
    let count = |s: Surface| pieces.iter().filter(|p| p.surface == s).count();
    // Six cushion segments, plus twelve jaw walls.
    assert_eq!(count(Surface::Rubber), 6 + 12);
    assert!(count(Surface::Cloth) >= 3 && count(Surface::Wood) >= 8 && count(Surface::Slate) >= 3);
    // Every cushion nose (the edge toward the table) is at nose height.
    let nose = t.nose_height;
    let turned: Vec<_> = pieces
        .iter()
        .filter(|p| p.surface == Surface::Rubber && (p.center.y - nose).abs() < 1e-12)
        .collect();
    assert_eq!(turned.len(), 6);
    // Materials differ in the pairs a ball meets.
    let g = balls(&[(0, 0.0, 0.0)]);
    let m = &g.materials;
    let id = |n: &str| m.id(n).unwrap();
    let (ball, cloth, rubber, wood) = (id("phenolic"), id("cloth"), id("rubber"), id("wood"));
    let on_cloth = m.pair(ball, cloth);
    let on_rubber = m.pair(ball, rubber);
    let on_wood = m.pair(ball, wood);
    let ball_ball = m.pair(ball, ball);
    assert!(
        on_rubber.restitution > on_wood.restitution && on_wood.restitution > on_cloth.restitution
    );
    assert!(
        on_rubber.restitution_at(6.0) < on_rubber.restitution_at(0.5),
        "faster is deader"
    );
    assert!(on_cloth.kinetic_friction > 3.0 * ball_ball.kinetic_friction);
    assert!(on_cloth.rolling_resistance > 0.0 && on_cloth.spin_friction > 0.0);
    assert!(ball_ball.restitution > 0.9);
}

#[test]
fn the_rack_is_a_touching_triangle_with_eight_in_the_middle() {
    for seed in 0..20 {
        let o = rack_order(seed);
        let mut sorted = o;
        sorted.sort_unstable();
        assert_eq!(sorted, core::array::from_fn::<u8, 15, _>(|i| i as u8 + 1));
        assert_eq!(o[4], 8);
        assert_ne!(
            o[10] < 8,
            o[14] < 8,
            "one solid and one stripe in the back corners"
        );
    }
    assert_ne!(rack_order(1), rack_order(2));
    assert_eq!(rack_order(5), rack_order(5));
    let p = rack_positions((0.0, 0.0), 0.0);
    let dist = |a: usize, b: usize| ((p[a].0 - p[b].0).powi(2) + (p[a].1 - p[b].1).powi(2)).sqrt();
    // Neighbours in a row and on the next row all touch (2R apart).
    for (a, b) in [
        (1, 2),
        (1, 0),
        (2, 0),
        (3, 4),
        (3, 1),
        (4, 1),
        (4, 2),
        (13, 14),
        (10, 6),
    ] {
        assert!((dist(a, b) - 2.0 * BALL_RADIUS).abs() < 1e-12, "{a}-{b}");
    }
    // The game's rack settles without a ball moving more than a millimetre.
    let mut g = PoolGame::new(&scene(BREAK_SCENE)).unwrap();
    let start: Vec<DVec3> = g.world.bodies().iter().map(|b| b.position).collect();
    for _ in 0..120 {
        g.step();
    }
    for (b, s) in g.world.bodies().iter().zip(&start) {
        assert!((b.position - *s).length() < 1e-3, "body {} moved", b.id.0);
    }
    assert_eq!(g.balls.len(), 16);
}

#[test]
fn a_strike_gives_the_closed_form_velocity_and_spin() {
    let r = BALL_RADIUS;
    // Centre ball: speed along the aim, no spin.
    let mut g = balls(&[(0, 0.0, 0.0)]);
    g.strike(&shot((3.0, 0.0), 2.0)).unwrap();
    let b = g.world.body(g.ball(0).unwrap()).unwrap();
    assert!((b.linear_velocity - DVec3::new(2.0, 0.0, 0.0)).length() < 1e-12);
    assert!(b.angular_velocity.length() < 1e-12);
    // Follow at 0.4 R: top spin that is exactly rolling spin, w = v / R about -z for +x travel.
    let mut g = balls(&[(0, 0.0, 0.0)]);
    g.strike(&Shot {
        offset: (0.0, 0.4),
        ..shot((1.0, 0.0), 2.0)
    })
    .unwrap();
    let b = g.world.body(g.ball(0).unwrap()).unwrap();
    assert!((b.angular_velocity - DVec3::new(0.0, 0.0, -2.0 / r)).length() < 1e-9);
    // Draw is the opposite, right-hand side spin turns about +y, and the spin scales with the offset.
    let mut g = balls(&[(0, 0.0, 0.0)]);
    g.strike(&Shot {
        offset: (0.0, -0.4),
        ..shot((1.0, 0.0), 2.0)
    })
    .unwrap();
    assert!((g.world.body(g.ball(0).unwrap()).unwrap().angular_velocity.z - 2.0 / r).abs() < 1e-9);
    let mut g = balls(&[(0, 0.0, 0.0)]);
    g.strike(&Shot {
        offset: (0.3, 0.0),
        ..shot((1.0, 0.0), 2.0)
    })
    .unwrap();
    let w = g.world.body(g.ball(0).unwrap()).unwrap().angular_velocity;
    assert!((w.y - 0.3 * 2.0 / (0.4 * r)).abs() < 1e-9 && w.x.abs() < 1e-12 && w.z.abs() < 1e-12);
    // The aim rotates everything: along +z the follow spin turns about +x.
    let mut g = balls(&[(0, 0.0, 0.0)]);
    g.strike(&Shot {
        offset: (0.0, 0.4),
        ..shot((0.0, 1.0), 2.0)
    })
    .unwrap();
    assert!((g.world.body(g.ball(0).unwrap()).unwrap().angular_velocity.x - 2.0 / r).abs() < 1e-9);
    // Elevation tilts the impulse down: the horizontal speed shrinks, the ball is pressed into the
    // cloth and the strike stays momentum-consistent (J = m * speed).
    let mut g = balls(&[(0, 0.0, 0.0)]);
    g.strike(&Shot {
        elevation: 0.5,
        ..shot((1.0, 0.0), 2.0)
    })
    .unwrap();
    let v = g.world.body(g.ball(0).unwrap()).unwrap().linear_velocity;
    assert!((v.length() - 2.0).abs() < 1e-12 && v.y < -0.5 && v.x > 1.7);
    let _ = BALL_MASS;
}

#[test]
fn bad_strikes_are_rejected_with_a_message() {
    let mut g = balls(&[(0, 0.0, 0.0), (1, 0.5, 0.0)]);
    let s = shot((1.0, 0.0), 1.0);
    for bad in [
        Shot {
            aim: (0.0, 0.0),
            ..s
        },
        Shot {
            aim: (f64::NAN, 1.0),
            ..s
        },
        Shot { speed: 0.0, ..s },
        Shot { speed: 99.0, ..s },
        Shot {
            offset: (0.5, 0.5),
            ..s
        },
        Shot {
            elevation: -0.1,
            ..s
        },
        Shot { ball: 9, ..s },
    ] {
        assert!(g.strike(&bad).is_err(), "{bad:?}");
    }
    // A rejected strike changes nothing.
    assert_eq!(
        g.world.bodies()[g.balls[0].1.0 as usize].linear_velocity,
        DVec3::ZERO
    );
}

#[test]
fn every_pocket_takes_a_ball_aimed_at_it_and_the_record_is_kept() {
    let t = Table::default();
    for (i, p) in t.pockets().iter().enumerate() {
        // Start 0.5 m from the pocket along the diagonal for corners, straight out for sides.
        let (sx, sz) = (p.center.0.signum(), p.center.1.signum());
        let (x0, z0, aim) = if p.center.0 == 0.0 {
            (0.0, sz * (t.half_width - 0.5), (0.0, sz))
        } else {
            (
                sx * (t.half_length - 0.35),
                sz * (t.half_width - 0.35),
                (sx, sz),
            )
        };
        for speed in [1.0, 3.0] {
            let mut g = balls(&[(0, x0, z0)]);
            g.play_shot(&shot(aim, speed), |_| {}).unwrap();
            let got = g.pocketed[0].unwrap_or_else(|| panic!("pocket {i} at {speed} m/s"));
            assert_eq!(got.pocket, i);
            assert!(g.world.bodies()[g.balls[0].1.0 as usize].position.y < 0.0);
            assert!(g.at_rest(), "a pocketed ball counts as at rest");
        }
    }
    // A shot that misses every pocket leaves the ball on the table.
    let mut g = balls(&[(0, -0.5, 0.0)]);
    g.play_shot(&shot((1.0, 0.0), 1.0), |_| {}).unwrap();
    assert!(g.pocketed[0].is_none());
    // A pocketed ball cannot be struck again.
    let mut g = balls(&[(0, 1.1, 0.5)]);
    g.play_shot(&shot((1.0, 1.0), 2.0), |_| {}).unwrap();
    assert!(g.pocketed[0].is_some() && g.strike(&shot((1.0, 0.0), 1.0)).is_err());
}

#[test]
fn the_pocket_scene_sinks_the_object_ball_in_the_far_corner() {
    let d = scene(POCKET_SCENE);
    let mut g = PoolGame::new(&d).unwrap();
    g.play(&d.shots, |_| {}).unwrap();
    let p = g.pocketed[1].expect("ball 3 pocketed");
    assert_eq!((g.balls[1].0, p.pocket), (3, 3));
    assert!(g.pocketed[0].is_none() && g.pocketed[2].is_none() && g.pocketed[3].is_none());
}

#[test]
fn follow_stun_and_draw_send_the_cue_ball_forward_nowhere_and_back() {
    let d = scene(SPIN_SCENE);
    let mut g = PoolGame::new(&d).unwrap();
    g.play(&d.shots, |_| {}).unwrap();
    let x = |i: usize| g.world.bodies()[g.balls[i].1.0 as usize].position.x;
    let contact = -0.2 - 2.0 * BALL_RADIUS;
    // Follow runs on past the contact point, draw comes back, the centre strike creeps.
    assert!(x(0) > contact + 0.15, "follow ended at {}", x(0));
    // The stun ball is shoved once more by the object ball that comes back off the far cushion, so
    // its final place is a chaotic function of that rebound; what holds is the order and that it
    // stays near the contact (ADR-0094 moved the rebound by a few per cent).
    assert!(
        (x(1) - contact).abs() < 0.2 && x(2) < x(1) && x(1) < x(0),
        "centre strike ended at {}",
        x(1)
    );
    assert!(x(2) < contact - 0.12, "draw ended at {}", x(2));
    // Every object ball was driven away from its spot (it rolled off, struck the far cushion and came back).
    for i in 3..6 {
        let p = g.world.bodies()[g.balls[i].1.0 as usize].position;
        assert!((p.x + 0.2).abs() > 0.05, "object ball {i} ended at {p:?}");
    }
}

#[test]
fn a_ball_bounces_off_a_long_cushion_with_the_rubber_restitution() {
    let mut g = balls(&[(0, 0.5, 0.4)]);
    g.strike(&shot((0.0, 1.0), 1.5)).unwrap();
    let id = g.ball(0).unwrap();
    let mut vz_in = 0.0_f64;
    let mut out = None;
    for _ in 0..200 {
        let v = g.world.body(id).unwrap().linear_velocity.z;
        if v < 0.0 {
            out = Some(v);
            break;
        }
        vz_in = vz_in.max(v);
        g.step();
    }
    let ratio = -out.expect("bounced") / vz_in;
    let e = g.materials.pair(
        g.materials.id("phenolic").unwrap(),
        g.materials.id("rubber").unwrap(),
    );
    // The nose tilts the normal by about 15 degrees, which costs a little of the normal speed.
    assert!(
        ratio > 0.6 * e.restitution_at(1.5) && ratio < e.restitution_at(1.5) + 0.02,
        "ratio {ratio}"
    );
    assert!(g.pocketed[0].is_none());
}

#[test]
fn the_break_keeps_every_ball_and_ends_at_rest_and_replays_identically() {
    let d = scene(BREAK_SCENE);
    let run = || {
        let mut g = PoolGame::new(&d).unwrap();
        g.play(&d.shots, |_| {}).unwrap();
        g
    };
    let a = run();
    assert!(a.at_rest());
    let t = &a.table;
    for (&(n, id), pk) in a.balls.iter().zip(&a.pocketed) {
        let p = a.world.bodies()[id.0 as usize].position;
        if pk.is_none() {
            // On the cloth: inside the nose lines, at rest on the surface.
            assert!(
                p.x.abs() < t.half_length && p.z.abs() < t.half_width,
                "ball {n} at {p:?}"
            );
            assert!((p.y - BALL_RADIUS).abs() < 2e-3, "ball {n} height {}", p.y);
        } else {
            assert!(p.y < 0.0);
        }
    }
    assert_eq!(a.world.state_hash(), run().world.state_hash());
    // A different seed racks a different order; the physics does not know ball numbers, so the
    // state hash is the same and the order is a separate part of a replay (Phase 63).
    let other = PoolGame::new(&SceneDesc {
        seed: 8,
        ..d.clone()
    })
    .unwrap();
    assert_ne!(other.balls, a.balls);
}

fn balls_with_squirt(squirt: f64, list: &[(u8, f64, f64)]) -> PoolGame {
    let desc = SceneDesc {
        layout: Layout::Balls(
            list.iter()
                .map(|&(number, x, z)| BallSpec { number, at: (x, z) })
                .collect(),
        ),
        squirt,
        ..SceneDesc::default()
    };
    PoolGame::new(&desc).unwrap()
}

#[test]
fn squirt_turns_a_side_strike_away_from_the_side_struck_and_is_off_by_default() {
    let velocity = |squirt: f64, side: f64| {
        let mut g = balls_with_squirt(squirt, &[(0, 0.0, 0.0)]);
        g.strike(&Shot {
            offset: (side, 0.0),
            ..shot((1.0, 0.0), 2.0)
        })
        .unwrap();
        g.world.body(g.ball(0).unwrap()).unwrap().linear_velocity
    };
    // Off (the default): the ball leaves along the aim whatever the side.
    let v = velocity(0.0, 0.4);
    assert!((v - DVec3::new(2.0, 0.0, 0.0)).length() < 1e-12);
    // On: aim +x, right of the cue (looking along +x) is +z. A hit on the right sends the ball
    // to the left (-z) with slope squirt * side, and the speed is unchanged.
    let v = velocity(0.05, 0.4);
    assert!((v.length() - 2.0).abs() < 1e-12);
    assert!((v.z / v.x + 0.05 * 0.4).abs() < 1e-12, "{v:?}");
    let v = velocity(0.05, -0.4);
    assert!((v.z / v.x - 0.05 * 0.4).abs() < 1e-12);
    // A centre hit and a follow hit do not squirt.
    assert!(velocity(0.05, 0.0).z.abs() < 1e-15);
}

#[test]
fn a_ball_can_be_placed_in_hand_and_the_placement_is_part_of_the_shot() {
    let mut g = balls_with_squirt(0.0, &[(0, -0.5, 0.0), (1, 0.3, 0.0)]);
    // Refused: on another ball, over a pocket, outside the cushions, not finite.
    assert!(g.place_ball(0, 0.3, 0.01).is_err());
    let hx = g.table.half_length;
    let hz = g.table.half_width;
    assert!(g.place_ball(0, hx, hz).is_err());
    assert!(g.place_ball(0, hx + 0.5, 0.0).is_err());
    assert!(g.place_ball(0, f64::NAN, 0.0).is_err());
    assert!(g.place_ball(7, 0.0, 0.0).is_err());
    g.place_ball(0, -0.2, 0.1).unwrap();
    let b = g.world.body(g.ball(0).unwrap()).unwrap();
    assert_eq!(
        (b.position.x, b.position.y, b.position.z),
        (-0.2, physics_demo::pool::BALL_RADIUS, 0.1)
    );
    // A scratched ball comes back, and `Shot::place` does it before the strike.
    let id = g.ball(0).unwrap();
    g.world.teleport(id, DVec3::new(0.0, -0.3, 0.0)).unwrap();
    g.pocketed[0] = Some(physics_demo::pool::Pocketed { pocket: 0, step: 1 });
    let mut s = shot((1.0, 0.0), 1.0);
    s.place = Some((-0.6, 0.0));
    g.strike(&s).unwrap();
    assert!(g.pocketed[0].is_none());
    let b = g.world.body(id).unwrap();
    assert!((b.position - DVec3::new(-0.6, physics_demo::pool::BALL_RADIUS, 0.0)).length() < 1e-12);
    assert!(b.linear_velocity.x > 0.9);
    // The placement is data: it survives the scene file.
    let text = ron::to_string(&s).unwrap();
    assert!(text.contains("place"));
    assert_eq!(ron::from_str::<Shot>(&text).unwrap(), s);
    let plain = ron::to_string(&shot((1.0, 0.0), 1.0)).unwrap();
    assert!(!plain.contains("place"), "{plain}");
}
