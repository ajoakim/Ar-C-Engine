//! BAL-01..04: billiard-ball dynamics against closed forms (ADR-0077). A pool ball has radius
//! 0.028575 m and mass 0.17 kg. Every tolerance below is stated next to the check and comes from
//! the discretisation (step 1/60 s, semi-implicit Euler) or from exact impulse arithmetic.

use physics_core::{
    BodyDesc, BodyId, DQuat, DVec3, MaterialId, MaterialTable, PairEntry, PairProps, Shape, World,
    WorldConfig,
};

const R: f64 = 0.028_575;
const M: f64 = 0.17;
const G: f64 = 9.81;
/// Moment of inertia of a solid ball.
const I: f64 = 0.4 * M * R * R;

fn props(mu: f64, e: f64) -> PairProps {
    PairProps {
        static_friction: mu,
        kinetic_friction: mu,
        restitution: e,
        restitution_fast: e,
        ..PairProps::default()
    }
}

/// Never sleeps (so slow tails are measured, not cut) and has a table plane at y = 0.
fn table_world(p: PairProps) -> World {
    let mut w = World::new(WorldConfig {
        sleep_seconds: 1e9,
        ..WorldConfig::default()
    });
    w.set_materials(MaterialTable {
        default: p,
        ..MaterialTable::default()
    })
    .unwrap();
    w.add(BodyDesc::fixed(Shape::Plane, DVec3::ZERO)).unwrap();
    w
}

/// Free space, no gravity, no sleeping.
fn space_world(p: PairProps) -> World {
    let mut w = World::new(WorldConfig {
        gravity: DVec3::ZERO,
        sleep_seconds: 1e9,
        ..WorldConfig::default()
    });
    w.set_materials(MaterialTable {
        default: p,
        ..MaterialTable::default()
    })
    .unwrap();
    w
}

fn ball(pos: DVec3, v: DVec3, omega: DVec3) -> BodyDesc {
    BodyDesc {
        linear_velocity: v,
        angular_velocity: omega,
        ..BodyDesc::dynamic(Shape::Sphere { radius: R }, M, pos)
    }
}

/// A ball on the cloth, touching it (speculative contacts keep it in contact).
fn on_cloth(x: f64, z: f64, v: DVec3, omega: DVec3) -> BodyDesc {
    ball(DVec3::new(x, R, z), v, omega)
}

fn run_until(w: &mut World, max_steps: u32, mut done: impl FnMut(&World) -> bool) -> u32 {
    for i in 0..max_steps {
        if done(w) {
            return i;
        }
        w.step();
    }
    panic!("condition not reached in {max_steps} steps");
}

/// Rolling means the contact point is at rest: |v - w x r| small. For +x motion on a floor with
/// normal +y, rolling is `omega_z = -v_x / R`.
fn slip_x(w: &World, id: BodyId) -> f64 {
    let b = w.body(id).unwrap();
    b.linear_velocity.x + b.angular_velocity.z * R
}

#[test]
fn a_centre_struck_ball_slides_for_the_closed_form_time_and_ends_at_five_sevenths() {
    let (mu, v0) = (0.2, 2.0);
    let mut w = table_world(props(mu, 0.0));
    let id = w
        .add(on_cloth(0.0, 0.0, DVec3::new(v0, 0.0, 0.0), DVec3::ZERO))
        .unwrap();
    let dt = w.step_seconds();
    // During sliding (until 0.29 s) v = v0 - mu g t and w r = (5/2) mu g t (checked every 3 steps).
    for k in 1..=5 {
        for _ in 0..3 {
            w.step();
        }
        let (t, b) = (w.time(), w.body(id).unwrap());
        assert!(
            (b.linear_velocity.x - (v0 - mu * G * t)).abs() < 1e-9,
            "t {t}"
        );
        assert!(
            (-b.angular_velocity.z * R - 2.5 * mu * G * t).abs() < 1e-9,
            "t {t} k {k}"
        );
    }
    let mut w = table_world(props(mu, 0.0));
    let id = w
        .add(on_cloth(0.0, 0.0, DVec3::new(v0, 0.0, 0.0), DVec3::ZERO))
        .unwrap();
    let steps = run_until(&mut w, 600, |w| slip_x(w, id).abs() < 1e-6);
    let t_slide = f64::from(steps) * dt;
    let expected = 2.0 * v0 / (7.0 * mu * G);
    // The sliding phase ends inside one step: the measured time is that step's end.
    assert!((t_slide - expected).abs() <= dt, "{t_slide} vs {expected}");
    let b = w.body(id).unwrap();
    assert!(
        (b.linear_velocity.x - 5.0 / 7.0 * v0).abs() < 1e-9,
        "{} vs {}",
        b.linear_velocity.x,
        5.0 / 7.0 * v0
    );
    // Without rolling resistance a rolling ball keeps its speed.
    let before = w.body(id).unwrap().linear_velocity.x;
    for _ in 0..120 {
        w.step();
    }
    assert!((w.body(id).unwrap().linear_velocity.x - before).abs() < 1e-6);
}

#[test]
fn the_end_speed_follows_five_sevenths_of_the_contact_point_momentum_for_any_spin() {
    // Angular momentum about the contact line is conserved while sliding, so
    // v_f = (5 v0 + 2 R omega0) / 7 with omega0 positive for top spin (forward roll).
    let (mu, v0) = (0.2, 2.0);
    // draw (back spin), stun, follow (top spin), and a back spin strong enough to reverse the ball.
    for k in [-3.5, -2.5, -1.0, 0.0, 1.0, 1.4] {
        let w0 = k * v0 / R;
        let mut w = table_world(props(mu, 0.0));
        let id = w
            .add(on_cloth(
                0.0,
                0.0,
                DVec3::new(v0, 0.0, 0.0),
                DVec3::new(0.0, 0.0, -w0),
            ))
            .unwrap();
        run_until(&mut w, 900, |w| slip_x(w, id).abs() < 1e-9);
        let vf = w.body(id).unwrap().linear_velocity.x;
        let expected = (5.0 * v0 + 2.0 * R * w0) / 7.0;
        assert!((vf - expected).abs() < 1e-9, "k {k}: {vf} vs {expected}");
        if expected.abs() > 1e-6 {
            assert_eq!(
                vf < 0.0,
                expected < 0.0,
                "k {k}: a strong draw reverses the ball"
            );
        }
    }
}

#[test]
fn rolling_resistance_stops_a_rolling_ball_over_the_closed_form_distance() {
    // Torque c N R on a rolling solid ball decelerates it by a = (5/7) c g: distance v0^2 / 2a.
    let (c, v0) = (0.01, 1.0);
    let mut w = table_world(PairProps {
        rolling_resistance: c,
        ..props(0.2, 0.0)
    });
    let id = w
        .add(on_cloth(
            0.0,
            0.0,
            DVec3::new(v0, 0.0, 0.0),
            DVec3::new(0.0, 0.0, -v0 / R),
        ))
        .unwrap();
    let a = 5.0 / 7.0 * c * G;
    let dt = w.step_seconds();
    run_until(&mut w, 3000, |w| {
        w.body(id).unwrap().linear_velocity.x < 1e-9
    });
    let b = w.body(id).unwrap();
    let (t, x) = (w.time(), b.position.x);
    assert!((t - v0 / a).abs() < 2.0 * dt, "stop time {t} vs {}", v0 / a);
    assert!(
        (x - v0 * v0 / (2.0 * a)).abs() < 0.01 * v0 * v0 / (2.0 * a),
        "stops at {x}"
    );
    // The tail leaves a rim slip below 1e-5 m/s (iteration residual of the last steps).
    assert!(
        b.angular_velocity.length() * R < 1e-5,
        "no spin left: {:?}",
        b.angular_velocity
    );
}

#[test]
fn side_spin_decays_on_cloth_at_the_torsional_rate() {
    // Spin about the contact normal: angular impulse <= s R N, so the rate is s R m g / I.
    let (s, w0) = (0.05, 30.0);
    let mut w = table_world(PairProps {
        spin_friction: s,
        ..props(0.2, 0.0)
    });
    let id = w
        .add(on_cloth(0.0, 0.0, DVec3::ZERO, DVec3::new(0.0, w0, 0.0)))
        .unwrap();
    let alpha = s * R * M * G / I;
    let t_half = 0.5 * w0 / alpha;
    let steps = (t_half / w.step_seconds()).round() as u32;
    for _ in 0..steps {
        w.step();
    }
    let t = w.time();
    let measured = w.body(id).unwrap().angular_velocity.y;
    assert!(
        (measured - (w0 - alpha * t)).abs() < 1e-6 * w0,
        "{measured} vs {}",
        w0 - alpha * t
    );
    run_until(&mut w, 2000, |w| {
        w.body(id).unwrap().angular_velocity.y.abs() < 1e-9
    });
    assert!((w.time() - w0 / alpha).abs() < 2.0 * w.step_seconds());
    assert!(
        w.body(id).unwrap().linear_velocity.length() < 1e-9,
        "spin alone does not move it"
    );
}

/// Two balls on the x axis, touching, the first moving at `v`.
fn head_on(w: &mut World, v: f64, omega: DVec3, table: bool) -> (BodyId, BodyId) {
    let y = if table { R } else { 0.0 };
    let a = w
        .add(ball(
            DVec3::new(0.0, y, 0.0),
            DVec3::new(v, 0.0, 0.0),
            omega,
        ))
        .unwrap();
    let b = w
        .add(ball(DVec3::new(2.0 * R, y, 0.0), DVec3::ZERO, DVec3::ZERO))
        .unwrap();
    (a, b)
}

#[test]
fn a_draw_shot_reverses_the_cue_ball_after_impact_by_the_closed_form_speed() {
    // Equal masses, e = 1, no friction between the balls: the cue ball stops dead and keeps its back
    // spin, then the cloth drags it back to a roll at v_f = (2/7) R omega (negative).
    let mut p = props(0.2, 1.0);
    p.rolling_resistance = 0.0;
    let mut w = table_world(p);
    // Ball-ball friction is zero: a material for the balls, a pair entry that overrides it.
    let mut t = w.materials().clone();
    t.materials = vec!["cloth".into(), "ball".into()];
    t.pairs = vec![
        PairEntry {
            a: "ball".into(),
            b: "ball".into(),
            props: props(0.0, 1.0),
        },
        PairEntry {
            a: "ball".into(),
            b: "cloth".into(),
            props: props(0.2, 0.0),
        },
    ];
    w.set_materials(t).unwrap();
    let (v, back) = (2.0, 60.0); // rad/s of back spin
    let mut cue = on_cloth(
        0.0,
        0.0,
        DVec3::new(v, 0.0, 0.0),
        DVec3::new(0.0, 0.0, back),
    );
    cue.material = MaterialId(1);
    let mut obj = on_cloth(2.0 * R, 0.0, DVec3::ZERO, DVec3::ZERO);
    obj.material = MaterialId(1);
    let (a, b) = (w.add(cue).unwrap(), w.add(obj).unwrap());
    // One step holds the impact. From that snapshot on only cloth friction acts, which keeps the
    // angular momentum about the contact line: L = m R v + I w_top = (m R + I / R) v_f.
    w.step();
    let ca = *w.body(a).unwrap();
    assert!(
        ca.linear_velocity.x.abs() < 0.04,
        "cue stops: {}",
        ca.linear_velocity.x
    );
    assert!(
        (w.body(b).unwrap().linear_velocity.x - v).abs() < 0.04,
        "object takes the speed"
    );
    run_until(&mut w, 1200, |w| {
        w.body(a).unwrap().position.x < 0.0 && slip_x(w, a).abs() < 1e-9
    });
    let va = w.body(a).unwrap().linear_velocity.x;
    let w_top = -ca.angular_velocity.z; // positive = top spin
    let expected = (ca.linear_velocity.x + 0.4 * R * w_top) / 1.4;
    assert!(
        w_top < 0.0 && expected < 0.0,
        "back spin survives the impact"
    );
    assert!((va - expected).abs() < 1e-9, "{va} vs {expected}");
    // The speed matches the ideal (v_c = 0, spin untouched): 2/7 R omega, within the one step of
    // cloth friction that acted during the impact.
    assert!((va - (-2.0 / 7.0 * R * back)).abs() < 0.03, "{va}");
}

#[test]
fn a_stun_shot_leaves_the_cue_ball_dead_and_the_object_ball_takes_all() {
    let mut w = space_world(props(0.0, 1.0));
    let (a, b) = head_on(&mut w, 1.5, DVec3::ZERO, false);
    for _ in 0..30 {
        w.step();
    }
    assert!(w.body(a).unwrap().linear_velocity.length() < 1e-9);
    assert!((w.body(b).unwrap().linear_velocity.x - 1.5).abs() < 1e-9);
}

#[test]
fn a_row_of_balls_passes_the_momentum_to_the_last_one() {
    // Newton's cradle: five touching balls, e = 1: the first strikes and only the last leaves.
    let mut w = space_world(props(0.0, 1.0));
    let ids: Vec<BodyId> = (0..5)
        .map(|i| {
            let v = if i == 0 {
                DVec3::new(1.0, 0.0, 0.0)
            } else {
                DVec3::ZERO
            };
            w.add(ball(
                DVec3::new(f64::from(i) * 2.0 * R, 0.0, 0.0),
                v,
                DVec3::ZERO,
            ))
            .unwrap()
        })
        .collect();
    for _ in 0..10 {
        w.step();
    }
    let vx: Vec<f64> = ids
        .iter()
        .map(|&i| w.body(i).unwrap().linear_velocity.x)
        .collect();
    assert!((vx[4] - 1.0).abs() < 1e-9, "{vx:?}");
    assert!(vx[..4].iter().all(|v| v.abs() < 1e-9), "{vx:?}");
    // Inelastic row: momentum is still conserved exactly and the energy only goes down.
    let mut w = space_world(props(0.0, 0.8));
    let ids: Vec<BodyId> = (0..5)
        .map(|i| {
            let v = if i == 0 {
                DVec3::new(1.0, 0.0, 0.0)
            } else {
                DVec3::ZERO
            };
            w.add(ball(
                DVec3::new(f64::from(i) * 2.0 * R, 0.0, 0.0),
                v,
                DVec3::ZERO,
            ))
            .unwrap()
        })
        .collect();
    for _ in 0..30 {
        w.step();
    }
    let p: f64 = ids
        .iter()
        .map(|&i| w.body(i).unwrap().linear_velocity.x)
        .sum();
    let e: f64 = ids
        .iter()
        .map(|&i| w.body(i).unwrap().linear_velocity.length_squared())
        .sum();
    assert!((p - 1.0).abs() < 1e-9, "momentum {p}");
    assert!(e < 1.0, "energy {e}");
}

#[test]
fn a_cut_shot_throws_the_object_ball_by_the_friction_impulse() {
    // No cloth, no gravity: only the ball-ball contact. Normal n = (cos f, sin f) between centres.
    // Jn = m vn (1 + e) / 2; the tangential slip v sin f is removed by Jt = min(mu Jn, m slip / 7).
    let (e, v) = (0.95, 2.0);
    // (mu, cut angle, slides?): sliding when tan f > 7 mu, otherwise the contact sticks.
    for (mu, f, slides) in [
        (0.06, 1.05_f64, true),
        (0.06, 0.08, false),
        (0.2, 0.7, false),
        (0.1, 0.9, true),
    ] {
        let mut w = space_world(props(mu, e));
        let (c, s) = (f.cos(), f.sin());
        let cue = w
            .add(ball(DVec3::ZERO, DVec3::new(v, 0.0, 0.0), DVec3::ZERO))
            .unwrap();
        let obj = w
            .add(ball(
                DVec3::new(2.0 * R * c, 2.0 * R * s, 0.0),
                DVec3::ZERO,
                DVec3::ZERO,
            ))
            .unwrap();
        for _ in 0..10 {
            w.step();
        }
        let n = DVec3::new(c, s, 0.0);
        let t = DVec3::new(-s, c, 0.0);
        let (vn, vt) = (v * c, -v * s); // cue velocity components along n and t
        let jn = M * vn * (1.0 + e) / 2.0;
        let slip = vt.abs();
        let jt_mag = (mu * jn).min(M * slip / 7.0);
        let jt = -vt.signum() * jt_mag; // impulse on the object ball along t opposes the slip of the cue
        let expect_obj = (n * jn + t * (-jt)) / M;
        let _ = jt;
        let got = w.body(obj).unwrap().linear_velocity;
        // Sign: the object ball is dragged along the cue ball's tangential motion.
        let sliding = M * slip / 7.0 > mu * jn;
        let expect = n * (jn / M) + t * (jt_mag / M) * if vt < 0.0 { -1.0 } else { 1.0 };
        let _ = expect_obj;
        assert!(
            (got - expect).length() < 1e-9,
            "f {f} mu {mu} sliding {sliding}: {got:?} vs {expect:?}"
        );
        // The throw angle off the line of centres is atan(Jt / Jn).
        let angle = (got.dot(t) / got.dot(n)).abs();
        assert!((angle - jt_mag / jn).abs() < 1e-9);
        // Momentum is conserved over both balls.
        let p = w.body(cue).unwrap().linear_velocity + got;
        assert!((p - DVec3::new(v, 0.0, 0.0)).length() < 1e-9);
        assert_eq!(sliding, slides, "tan f {} vs 7 mu {}", f.tan(), 7.0 * mu);
    }
}

/// A static vertical cushion face at x = `x` (a thin box tall enough to be a wall).
fn wall_x(w: &mut World, x: f64) {
    w.add(BodyDesc::fixed(
        Shape::Box {
            half_extents: DVec3::new(0.05, 1.0, 5.0),
        },
        DVec3::new(x + 0.05, 0.0, 0.0),
    ))
    .unwrap();
}

#[test]
fn cushion_hits_reflect_by_the_speed_dependent_restitution() {
    let curve = PairProps {
        restitution: 0.95,
        restitution_fast: 0.6,
        restitution_speed: 2.0,
        ..props(0.0, 0.0)
    };
    let mut last = 1.0;
    for v in [0.3, 1.0, 3.0, 8.0] {
        let mut w = space_world(curve);
        wall_x(&mut w, 0.5);
        let id = w
            .add(ball(
                DVec3::new(0.5 - R - 0.01, 0.0, 0.0),
                DVec3::new(v, 0.0, 0.2),
                DVec3::ZERO,
            ))
            .unwrap();
        for _ in 0..30 {
            w.step();
        }
        let b = w.body(id).unwrap();
        let e = 0.6 + (0.95 - 0.6) * 2.0 / (2.0 + v);
        assert!(
            (b.linear_velocity.x + e * v).abs() < 1e-9,
            "v {v}: {}",
            b.linear_velocity.x
        );
        assert!(
            (b.linear_velocity.z - 0.2).abs() < 1e-12,
            "frictionless: tangent kept"
        );
        assert!(e < last, "faster impacts are less bouncy");
        last = e;
    }
}

#[test]
fn cushion_friction_changes_the_side_spin_and_the_direction_by_the_impulse_formula() {
    // Vertical wall at x = 0.5, ball moving +x with sliding speed vz and side spin wy (about y).
    // Contact point slip is vz - wy R; Jt = -sign(slip) min(mu Jn, m |slip| / 3.5), Jn = m vx (1 + e).
    // Then vz' = vz + Jt / m and wy' = wy - R Jt / I.
    let (e, vx, vz) = (0.8, 2.0, 0.5);
    for (mu, wy) in [(0.1, 0.0), (0.1, 40.0), (0.3, -30.0), (0.5, 15.0)] {
        let mut w = space_world(props(mu, e));
        wall_x(&mut w, 0.5);
        let id = w
            .add(ball(
                DVec3::new(0.5 - R - 0.005, 0.0, 0.0),
                DVec3::new(vx, 0.0, vz),
                DVec3::new(0.0, wy, 0.0),
            ))
            .unwrap();
        for _ in 0..20 {
            w.step();
        }
        let slip = vz - wy * R;
        let jn = M * vx * (1.0 + e);
        let jt = -slip.signum() * (mu * jn).min(M * slip.abs() / 3.5);
        let b = w.body(id).unwrap();
        assert!((b.linear_velocity.x + e * vx).abs() < 1e-9);
        assert!(
            (b.linear_velocity.z - (vz + jt / M)).abs() < 1e-9,
            "mu {mu} wy {wy}"
        );
        assert!(
            (b.angular_velocity.y - (wy - R * jt / I)).abs() < 1e-6,
            "mu {mu} wy {wy}"
        );
    }
}

#[test]
fn a_cushion_nose_above_the_ball_centre_tilts_the_contact_normal() {
    // The nose is the edge of a box turned 45 degrees about z; its height h is above the ball
    // centre (R), so the normal from the ball to the nose is tilted down by asin((h - R) / R).
    // (up to 45 degrees of tilt: beyond that the ball would meet a face of the turned box, not the nose)
    for h in [0.032, 0.040, 0.046] {
        let mut w = space_world(props(0.0, 1.0));
        let half = 0.05;
        let nose_x = 0.5;
        let corner = half * 2.0_f64.sqrt();
        w.add(BodyDesc {
            orientation: DQuat::from_rotation_z(std::f64::consts::FRAC_PI_4),
            ..BodyDesc::fixed(
                Shape::Box {
                    half_extents: DVec3::new(half, half, 3.0),
                },
                DVec3::new(nose_x + corner, h, 0.0),
            )
        })
        .unwrap();
        let dy = h - R;
        let dx = (R * R - dy * dy).sqrt();
        let v = 2.0;
        let id = w
            .add(ball(
                DVec3::new(nose_x - dx - 0.004, R, 0.0),
                DVec3::new(v, 0.0, 0.0),
                DVec3::ZERO,
            ))
            .unwrap();
        for _ in 0..30 {
            w.step();
        }
        let n = DVec3::new(dx, dy, 0.0) / R;
        let expected = DVec3::new(v, 0.0, 0.0) - n * (2.0 * v * n.x);
        let got = w.body(id).unwrap().linear_velocity;
        assert!(
            (got - expected).length() < 1e-9,
            "h {h}: {got:?} vs {expected:?}"
        );
        assert!((n.y - dy / R).abs() < 1e-12);
    }
}

#[test]
fn a_ball_driven_into_a_corner_comes_back_along_its_path() {
    // Two cushions at x = 0.5 and z = 0.5, ball arriving on the diagonal: both components flip.
    for (e, v) in [(1.0, 1.5), (0.8, 3.0)] {
        let mut w = space_world(props(0.0, e));
        wall_x(&mut w, 0.5);
        w.add(BodyDesc::fixed(
            Shape::Box {
                half_extents: DVec3::new(5.0, 1.0, 0.05),
            },
            DVec3::new(0.0, 0.0, 0.55),
        ))
        .unwrap();
        let start = 0.5 - R - 0.02;
        let id = w
            .add(ball(
                DVec3::new(start, 0.0, start),
                DVec3::new(v, 0.0, v),
                DVec3::ZERO,
            ))
            .unwrap();
        for _ in 0..60 {
            w.step();
        }
        let b = w.body(id).unwrap();
        assert!(
            (b.linear_velocity.x + e * v).abs() < 1e-9
                && (b.linear_velocity.z + e * v).abs() < 1e-9
        );
        assert!(
            b.position.x < 0.5 - R && b.position.z < 0.5 - R,
            "stayed inside the corner"
        );
    }
}

#[test]
fn a_rail_first_shot_hits_the_object_ball_along_the_line_of_centres() {
    // The cue ball bounces off the rail (e = 1) and then strikes a resting ball: the object ball
    // leaves along the line of centres with speed (v . n) (1 + e) / 2 / and the momentum is conserved.
    let mut w = space_world(props(0.0, 1.0));
    wall_x(&mut w, 0.5);
    let v_in = DVec3::new(1.0, 0.0, 0.8);
    let cue = w
        .add(ball(DVec3::new(0.3, 0.0, 0.0), v_in, DVec3::ZERO))
        .unwrap();
    // Where the rebounded cue ball will be after 0.25 s, plus a cut of 30 degrees at the object ball.
    let t_wall = (0.5 - R - 0.3) / 1.0;
    let at = DVec3::new(0.5 - R - 0.25, 0.0, 0.8 * t_wall + 0.8 * 0.25);
    let v1 = DVec3::new(-1.0, 0.0, 0.8);
    let d = v1.normalize();
    let (sn, cs) = (0.5_f64, 0.75_f64.sqrt());
    let n0 = DVec3::new(d.x * cs - d.z * sn, 0.0, d.x * sn + d.z * cs);
    let obj = w
        .add(ball(at + n0 * (2.0 * R), DVec3::ZERO, DVec3::ZERO))
        .unwrap();
    // Step until the cue ball first overlaps the object ball; keep the state one step earlier.
    let mut before = *w.body(cue).unwrap();
    for _ in 0..90 {
        w.step();
        if w.contacts().iter().any(|c| c.a == cue && c.b == obj) {
            break;
        }
        before = *w.body(cue).unwrap();
    }
    // The rail bounce moved the ball a little (position projection), so take the touch from the
    // straight path after the bounce: first s with |p + v1 s - q| = 2R, then n = (q - p') / 2R.
    let q = w.body(obj).unwrap().position;
    let (rel, vv) = (before.position - q, before.linear_velocity);
    assert!(
        (vv - v1).length() < 1e-9,
        "cue velocity after the rail: {vv:?}"
    );
    let (b2, c2) = (rel.dot(vv), rel.length_squared() - 4.0 * R * R);
    let s_touch = (-b2 - (b2 * b2 - vv.length_squared() * c2).sqrt()) / vv.length_squared();
    let n = (q - (before.position + vv * s_touch)) / (2.0 * R);
    assert!((n.length() - 1.0).abs() < 1e-9);
    for _ in 0..60 {
        w.step();
    }
    let (c, o) = (w.body(cue).unwrap(), w.body(obj).unwrap());
    let vn = v1.dot(n);
    assert!(vn > 0.1);
    assert!(
        (o.linear_velocity - n * vn).length() < 1e-6,
        "{:?} vs {:?}",
        o.linear_velocity,
        n * vn
    );
    assert!((c.linear_velocity - (v1 - n * vn)).length() < 1e-6);
    let p = c.linear_velocity + o.linear_velocity;
    assert!((p - v1).length() < 1e-9, "momentum {p:?}");
}

#[test]
fn teleport_moves_a_dynamic_body_at_rest_and_ignores_static_and_unknown_ones() {
    let mut w = space_world(PairProps::default());
    let id = w
        .add(ball(
            DVec3::ZERO,
            DVec3::new(1.0, 0.0, 0.0),
            DVec3::new(0.0, 5.0, 0.0),
        ))
        .unwrap();
    let fixed = w.add(BodyDesc::fixed(Shape::Plane, DVec3::ZERO)).unwrap();
    w.teleport(id, DVec3::new(2.0, 3.0, 4.0)).unwrap();
    let b = &w.bodies()[id.0 as usize];
    assert_eq!(b.position, DVec3::new(2.0, 3.0, 4.0));
    assert_eq!(
        (b.linear_velocity, b.angular_velocity),
        (DVec3::ZERO, DVec3::ZERO)
    );
    w.step();
    assert_eq!(
        w.bodies()[id.0 as usize].position,
        DVec3::new(2.0, 3.0, 4.0)
    );
    assert!(w.teleport(id, DVec3::new(f64::NAN, 0.0, 0.0)).is_err());
    w.teleport(fixed, DVec3::new(9.0, 9.0, 9.0)).unwrap();
    assert_eq!(w.bodies()[fixed.0 as usize].position, DVec3::ZERO);
    w.teleport(BodyId(99), DVec3::ZERO).unwrap();
}

/// Torsion between two balls (ADR-0094): the spin about the line of centres is shared out while
/// they press on each other, up to `spin_friction * R * N`, and the total spin about it is kept.
#[test]
fn spin_about_the_line_of_centres_is_shared_between_two_pressing_balls() {
    let run = |spin_friction: f64| {
        let mut w = space_world(PairProps {
            spin_friction,
            ..props(0.2, 0.0)
        });
        let a = w
            .add(ball(
                DVec3::ZERO,
                DVec3::new(0.5, 0.0, 0.0),
                DVec3::new(30.0, 0.0, 0.0),
            ))
            .unwrap();
        let b = w
            .add(ball(
                DVec3::new(2.0 * R, 0.0, 0.0),
                DVec3::ZERO,
                DVec3::ZERO,
            ))
            .unwrap();
        for _ in 0..4 {
            w.step();
        }
        (
            w.body(a).unwrap().angular_velocity.x,
            w.body(b).unwrap().angular_velocity.x,
        )
    };
    let (a0, b0) = run(0.0);
    assert!(
        (a0 - 30.0).abs() < 1e-9 && b0 == 0.0,
        "control: no torsion, no transfer"
    );
    let (a, b) = run(0.5);
    assert!((a + b - 30.0).abs() < 1e-9, "total spin kept: {a} + {b}");
    assert!(b > 1.0 && a < 29.0, "shared: {a} {b}");
    assert!(a >= b, "never past equal: {a} {b}");
}
