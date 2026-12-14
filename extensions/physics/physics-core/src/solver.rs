//! Sequential-impulse contact solver (ADR-0076).
//!
//! Per substep: warm start, a restitution pass (sequential Newton impacts, so a row of balls
//! passes momentum along), then fixed-count Gauss-Seidel iterations over normal, rolling and spin
//! resistance, and Coulomb friction (a circular cone limited by `mu * normal impulse`). Contacts
//! are visited in `(low id, high id, point)` order; only `+ - * /` and `sqrt` are used.

use crate::material::ResolvedPairs;
use crate::{Body, BodyKind, Manifold, PairProps, Shape};
use engine_math::DVec3;

/// Upper bound on restitution sweeps per substep (a chain of balls needs one sweep per link).
const RESTITUTION_SWEEPS: u32 = 32;
/// A point this close counts as touching (the sphere sweep stops within 1e-9).
const TOUCH_GAP: f64 = 1e-8;
/// A pair whose contact points all slip slower than this after the solve is sticking (m/s). Not
/// the cone state: individual points of a resting box sit at their cone limit while the pair holds.
const STICK_SPEED: f64 = 5e-3;

/// Contact impulses kept for the next substep, stored per second so they survive a changed step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Cached {
    key: (u32, u32, u32),
    jn: f64,
    jt: DVec3,
    jroll: DVec3,
    jspin: DVec3,
    stuck: bool,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Params {
    pub iterations: u32,
    pub restitution_threshold: f64,
    /// Slip speed below which a contact without history counts as sticking: one substep of
    /// gravity, since bodies resting on a slope pick that much speed up before the solve.
    pub new_contact_stick: f64,
    /// Gravity (m/s^2), integrated into the velocities before the solve; the restitution pass
    /// removes its share of the approach speed to find the speed at the touch.
    pub gravity: DVec3,
}

#[derive(Clone, Copy)]
struct InvInertia {
    axes: [DVec3; 3],
    inv: DVec3,
}

impl InvInertia {
    fn of(b: &Body, active: bool) -> Self {
        let q = b.orientation;
        let inv = if active {
            DVec3::new(1.0 / b.inertia.x, 1.0 / b.inertia.y, 1.0 / b.inertia.z)
        } else {
            DVec3::ZERO
        };
        Self {
            axes: [q * DVec3::X, q * DVec3::Y, q * DVec3::Z],
            inv,
        }
    }

    fn mul(&self, v: DVec3) -> DVec3 {
        self.axes[0] * (self.inv.x * self.axes[0].dot(v))
            + self.axes[1] * (self.inv.y * self.axes[1].dot(v))
            + self.axes[2] * (self.inv.z * self.axes[2].dot(v))
    }
}

/// A sphere resting on something that is not a sphere: rolling and spin resistance apply to it.
#[derive(Clone)]
struct Ball {
    is_b: bool,
    radius: f64,
    inv_i: f64,
}

struct Con {
    a: usize,
    b: usize,
    key: (u32, u32, u32),
    n: DVec3,
    t: [DVec3; 2],
    ra: DVec3,
    rb: DVec3,
    /// Distance to touching for a speculative point, zero for a real contact.
    gap: f64,
    /// The normal cannot change before touching (a plane is involved or no sphere is), so a
    /// speculative point may bounce early; against a sphere's curved partner it must wait for
    /// the touch, where the normal is exact.
    early: bool,
    /// Rate (m/s^2) at which gravity closes the pair along `n`; zero when both bodies fall alike
    /// or the normal is horizontal.
    accel: f64,
    kn: f64,
    kt: [f64; 2],
    props: PairProps,
    stuck: bool,
    jn: f64,
    jr: f64,
    jt: [f64; 2],
    ball: Option<Ball>,
    jroll: DVec3,
    jspin: DVec3,
    /// Two balls with torsional resistance: the lever (the smaller radius).
    torsion: Option<f64>,
}

struct State {
    v: Vec<DVec3>,
    w: Vec<DVec3>,
    im: Vec<f64>,
    ii: Vec<InvInertia>,
}

impl State {
    fn rel(&self, c: &Con) -> DVec3 {
        (self.v[c.b] + self.w[c.b].cross(c.rb)) - (self.v[c.a] + self.w[c.a].cross(c.ra))
    }

    /// Impulse `p` on body b at the contact and `-p` on body a.
    fn impulse(&mut self, c: &Con, p: DVec3) {
        self.v[c.a] -= p * self.im[c.a];
        self.w[c.a] -= self.ii[c.a].mul(c.ra.cross(p));
        self.v[c.b] += p * self.im[c.b];
        self.w[c.b] += self.ii[c.b].mul(c.rb.cross(p));
    }

    /// Angular impulse `j` on the ball. The surface does not get the reaction: rolling and spin
    /// resistance are meant for static tables, and on a movable box the reaction coupled
    /// with its friction keeps a stack under the ball from ever settling.
    fn spin(&mut self, c: &Con, ball_is_b: bool, j: DVec3) {
        let s = if ball_is_b { c.b } else { c.a };
        self.w[s] += self.ii[s].mul(j);
    }

    fn eff_mass(&self, c: &Con, d: DVec3) -> f64 {
        let ka = self.ii[c.a].mul(c.ra.cross(d)).cross(c.ra).dot(d);
        let kb = self.ii[c.b].mul(c.rb.cross(d)).cross(c.rb).dot(d);
        self.im[c.a] + self.im[c.b] + ka + kb
    }
}

fn clamp_len(v: DVec3, cap: f64) -> DVec3 {
    let l2 = v.length_squared();
    if l2 > cap * cap {
        v * (cap / l2.sqrt())
    } else {
        v
    }
}

/// Whether the cache holds contact points of the pair `(a, b)`.
pub(crate) fn has_pair(cache: &[Cached], a: usize, b: usize) -> bool {
    cache
        .binary_search_by_key(&(a as u32, b as u32, 0), |e| e.key)
        .is_ok()
}

/// Resolve every contact for a substep of `h` seconds, updating body velocities. `contacts` must
/// be sorted by `(a, b)`; `cache` is what the previous substep returned.
pub(crate) fn solve(
    bodies: &mut [Body],
    contacts: &[(usize, usize, &Manifold)],
    pairs: &ResolvedPairs,
    cache: &[Cached],
    h: f64,
    p: Params,
) -> Vec<Cached> {
    let mut st = State {
        v: bodies.iter().map(|b| b.linear_velocity).collect(),
        w: bodies.iter().map(|b| b.angular_velocity).collect(),
        im: bodies
            .iter()
            .map(|b| if b.asleep { 0.0 } else { b.inv_mass() })
            .collect(),
        ii: bodies
            .iter()
            .map(|b| InvInertia::of(b, b.kind == BodyKind::Dynamic && !b.asleep))
            .collect(),
    };
    let mut cons: Vec<Con> = Vec::new();
    for &(a, b, m) in contacts {
        let (ba, bb) = (&bodies[a], &bodies[b]);
        let mut props = pairs.get(ba.material, bb.material);
        let grip = ba.grip * bb.grip;
        if grip != 1.0 {
            props.static_friction *= grip;
            props.kinetic_friction *= grip;
        }
        let ball = match (ba.shape, bb.shape) {
            (Shape::Sphere { radius }, Shape::Box { .. } | Shape::Plane)
                if ba.kind == BodyKind::Dynamic =>
            {
                Some(Ball {
                    is_b: false,
                    radius,
                    inv_i: 1.0 / ba.inertia.x,
                })
            }
            (Shape::Box { .. } | Shape::Plane, Shape::Sphere { radius })
                if bb.kind == BodyKind::Dynamic =>
            {
                Some(Ball {
                    is_b: true,
                    radius,
                    inv_i: 1.0 / bb.inertia.x,
                })
            }
            _ => None,
        };
        let (t1, t2) = m.normal.any_orthonormal_pair();
        for (i, cp) in m.points.iter().enumerate() {
            let key = (a as u32, b as u32, i as u32);
            let mut c = Con {
                a,
                b,
                key,
                n: m.normal,
                t: [t1, t2],
                // A sphere's contact force passes through its centre along the normal (the
                // manifold point may be off that line when the pair has sunk in).
                ra: match ba.shape {
                    Shape::Sphere { radius } => m.normal * radius,
                    _ => cp.point - ba.position,
                },
                rb: match bb.shape {
                    Shape::Sphere { radius } => -m.normal * radius,
                    _ => cp.point - bb.position,
                },
                gap: if cp.depth > -TOUCH_GAP {
                    0.0
                } else {
                    -cp.depth
                },
                early: matches!(ba.shape, Shape::Plane)
                    || matches!(bb.shape, Shape::Plane)
                    || !(matches!(ba.shape, Shape::Sphere { .. })
                        || matches!(bb.shape, Shape::Sphere { .. })),
                accel: {
                    let g = |i: usize| {
                        if st.im[i] > 0.0 {
                            p.gravity
                        } else {
                            DVec3::ZERO
                        }
                    };
                    -((g(b) - g(a)).dot(m.normal))
                },
                kn: 0.0,
                kt: [0.0; 2],
                props,
                stuck: false,
                jn: 0.0,
                jr: 0.0,
                jt: [0.0; 2],
                ball: ball.clone(),
                jroll: DVec3::ZERO,
                jspin: DVec3::ZERO,
                torsion: match (ba.shape, bb.shape) {
                    (Shape::Sphere { radius: r1 }, Shape::Sphere { radius: r2 })
                        if props.spin_friction > 0.0 =>
                    {
                        Some(r1.min(r2))
                    }
                    _ => None,
                },
            };
            // Friction axes: along the slip when there is some (a box corner resists unequally
            // along two arbitrary axes, which would turn the impulse away from the slip).
            let r = st.rel(&c);
            let slip_v = r - c.n * r.dot(c.n);
            let slip = slip_v.length_squared();
            if slip > 1e-18 {
                c.t[0] = slip_v / slip.sqrt();
                c.t[1] = c.n.cross(c.t[0]);
            }
            let (t1, t2) = (c.t[0], c.t[1]);
            c.kn = st.eff_mass(&c, c.n);
            c.kt = [st.eff_mass(&c, t1), st.eff_mass(&c, t2)];
            c.stuck = slip <= p.new_contact_stick * p.new_contact_stick;
            if let Ok(k) = cache.binary_search_by_key(&key, |e| e.key) {
                let e = cache[k];
                c.stuck = e.stuck;
                c.jn = e.jn * h;
                let jt = e.jt * h;
                c.jt = [jt.dot(t1), jt.dot(t2)];
                c.jroll = e.jroll * h;
                c.jspin = e.jspin * h;
                let pimp = c.n * c.jn + t1 * c.jt[0] + t2 * c.jt[1];
                st.impulse(&c, pimp);
                if let Some(bl) = &c.ball {
                    let ib = bl.is_b;
                    st.spin(&c, ib, c.jroll + c.jspin);
                } else if c.torsion.is_some() {
                    st.w[c.a] -= st.ii[c.a].mul(c.jspin);
                    st.w[c.b] += st.ii[c.b].mul(c.jspin);
                }
            }
            cons.push(c);
        }
    }
    // Restitution: sequential Newton impacts on the approaching contacts.
    let mut shifts: Vec<(usize, DVec3)> = Vec::new();
    for _ in 0..RESTITUTION_SWEEPS {
        let mut any = false;
        for c in &mut cons {
            let vn = st.rel(c).dot(c.n);
            // Gravity along the normal (a floor, a slope) was already added to the closing speed
            // of this substep. The impact came before that: at the start of the substep for a
            // touching pair, after the fall over the gap for a speculative one. It is that speed
            // that is tested against the threshold and reflected, and the rebound loses its own
            // share of the substep's gravity (ADR-0094): half of it, which is what the integrator's
            // end-of-step velocity needs for the flight to peak at `e^2` of the drop. Without
            // gravity along the normal (a cushion, two balls) the closing speed is the impact
            // speed, as before. The gate is the closing speed after gravity, as before.
            if !(-vn > p.restitution_threshold && (c.gap == 0.0 || (c.early && -vn * h > c.gap))) {
                continue;
            }
            let (dj, t_touch, rebound) = if c.accel != 0.0 {
                let s0 = -vn - c.accel * h;
                let (approach, tc) = if c.gap == 0.0 {
                    (s0.max(0.0), 0.0)
                } else if s0 >= 0.0 && s0 * h + 0.5 * c.accel * h * h > c.gap {
                    let s = (s0 * s0 + 2.0 * c.accel * c.gap).max(0.0).sqrt();
                    (s, (s - s0) / c.accel)
                } else {
                    continue;
                };
                let e = c.props.restitution_at(approach);
                // The rebound falls back onto the surface within the substep when it is slower
                // than the substep's gravity, and then rests on it.
                let target = (e * approach - 0.5 * c.accel * (h - tc)).max(0.0);
                (
                    (target - vn) / c.kn,
                    Some(tc),
                    if target > 0.0 { e * approach } else { 0.0 },
                )
            } else {
                // The original expression, to the bit: contacts without gravity along the normal
                // keep their trajectories (and every golden that has only those).
                let e = c.props.restitution_at(-vn);
                (-(1.0 + e) * vn / c.kn, None, 0.0)
            };
            st.impulse(c, c.n * dj);
            c.jr += dj;
            any = true;
            if let Some(tc) = t_touch.filter(|_| c.gap > 0.0) {
                // The body rebounds from where it touched, not from where the substep began: move
                // it from the end of a full substep at the rebound speed to the end of the rest
                // of it. Once per body (a box has several points).
                // A rebound that fell back rests on the surface: it ends where it touched.
                let away = if rebound > 0.0 {
                    -(c.gap + rebound * tc) + 0.5 * c.accel * (h - tc) * tc
                } else {
                    -c.gap
                };
                let (mover, dir) = if st.im[c.b] > 0.0 {
                    (c.b, c.n)
                } else {
                    (c.a, -c.n)
                };
                if !shifts.iter().any(|s| s.0 == mover) {
                    shifts.push((mover, dir * away));
                }
            }
        }
        if !any {
            break;
        }
    }
    // Alternate the visiting direction (symmetric Gauss-Seidel) so that the choice among the
    // statically indeterminate load shares of a box face is not biased toward its first point.
    let count = cons.len();
    for it in 0..p.iterations {
        for k in 0..count {
            let c = &mut cons[if it % 2 == 0 { k } else { count - 1 - k }];
            // Closing speed may use up the gap but not more.
            let dj = (-c.gap / h - st.rel(c).dot(c.n)) / c.kn;
            let new = (c.jn + dj).max(0.0);
            st.impulse(c, c.n * (new - c.jn));
            c.jn = new;
            let normal_impulse = c.jn + c.jr;
            if let Some(bl) = &c.ball {
                let (ib, inv_i, radius) = (bl.is_b, bl.inv_i, bl.radius);
                let sphere = if ib { c.b } else { c.a };
                let w = st.w[sphere];
                let wn = c.n * c.n.dot(w);
                let new = clamp_len(
                    c.jroll - (w - wn) / inv_i,
                    c.props.rolling_resistance * radius * normal_impulse,
                );
                st.spin(c, ib, new - c.jroll);
                c.jroll = new;
                let w = st.w[sphere];
                let new = clamp_len(
                    c.jspin - c.n * (c.n.dot(w) / inv_i),
                    c.props.spin_friction * radius * normal_impulse,
                );
                st.spin(c, ib, new - c.jspin);
                c.jspin = new;
            }
            if let Some(lever) = c.torsion {
                // Two balls: the spin about the normal is shared out so that the contact patch
                // does not turn against itself, up to `spin_friction * lever * N` (ADR-0094).
                let (ia, ib) = (st.ii[c.a].inv.x, st.ii[c.b].inv.x);
                if ia + ib > 0.0 {
                    let wrel = (st.w[c.b] - st.w[c.a]).dot(c.n);
                    let cap = c.props.spin_friction * lever * normal_impulse;
                    let old = c.n.dot(c.jspin);
                    let new = (old - wrel / (ia + ib)).clamp(-cap, cap);
                    st.w[c.b] += c.n * ((new - old) * ib);
                    st.w[c.a] -= c.n * ((new - old) * ia);
                    c.jspin = c.n * new;
                }
            }
            let vr = st.rel(c);
            let (d1, d2) = (-vr.dot(c.t[0]) / c.kt[0], -vr.dot(c.t[1]) / c.kt[1]);
            let mu = if c.stuck {
                c.props.static_friction
            } else {
                c.props.kinetic_friction
            };
            let (o1, o2) = (c.jt[0] + d1, c.jt[1] + d2);
            let cap = mu * normal_impulse;
            let (n1, n2) = if o1 * o1 + o2 * o2 > cap * cap {
                let s = cap / (o1 * o1 + o2 * o2).sqrt();
                (o1 * s, o2 * s)
            } else {
                (o1, o2)
            };
            st.impulse(c, c.t[0] * (n1 - c.jt[0]) + c.t[1] * (n2 - c.jt[1]));
            c.jt = [n1, n2];
        }
    }
    for c in &cons {
        for i in [c.a, c.b] {
            bodies[i].impact = bodies[i].impact.max(c.jr);
        }
    }
    for (i, b) in bodies.iter_mut().enumerate() {
        if b.kind == BodyKind::Dynamic && !b.asleep {
            b.linear_velocity = st.v[i];
            b.angular_velocity = st.w[i];
        }
    }
    for (i, d) in shifts {
        bodies[i].position += d;
    }
    let mut out = Vec::with_capacity(cons.len());
    // Contacts of one pair are adjacent; the pair sticks when every point of it does.
    for pair in cons.chunk_by(|x, y| x.key.0 == y.key.0 && x.key.1 == y.key.1) {
        let stuck = pair.iter().all(|c| {
            let r = st.rel(c);
            (r - c.n * r.dot(c.n)).length_squared() <= STICK_SPEED * STICK_SPEED
        });
        out.extend(pair.iter().map(|c| Cached {
            key: c.key,
            jn: c.jn / h,
            jt: (c.t[0] * c.jt[0] + c.t[1] * c.jt[1]) / h,
            jroll: c.jroll / h,
            jspin: c.jspin / h,
            stuck,
        }));
    }
    out
}
