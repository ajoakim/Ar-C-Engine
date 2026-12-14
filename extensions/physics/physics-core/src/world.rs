use crate::debug::{CONTACT_COLOR, DYNAMIC_COLOR, STATIC_COLOR};
use crate::material::ResolvedPairs;
use crate::narrow::Pose;
use crate::solver::{self, Cached};
use crate::{
    Aabb, Body, BodyDesc, BodyId, BodyKind, DebugBox, DebugDraw, DebugPlane, DebugPoint,
    DebugSphere, Manifold, MaterialTable, PhysicsError, Ray, RayHit, Shape, Toi,
    broadphase_pairs_margin, collide, collide_margin, ray_shape, toi_sphere,
};
use engine_core::{DEFAULT_STEP_NS, FrameTime, NANOS_PER_SEC, TimelineConfig};
use engine_math::DVec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorldConfig {
    /// Metres per second squared.
    pub gravity: DVec3,
    /// Fixed step length in nanoseconds; set the engine `Timeline` to the same value
    /// (`World::timeline_config`).
    pub step_ns: u64,
    /// Gauss-Seidel iterations per substep.
    pub solver_iterations: u32,
    /// Approach speed (m/s) below which a contact does not bounce.
    pub restitution_threshold: f64,
    /// Penetration (m) left uncorrected so resting contacts stay detected.
    pub contact_slop: f64,
    /// Distance (m) within which near contacts are solved speculatively.
    pub contact_margin: f64,
    /// Fraction of the penetration beyond the slop removed per substep.
    pub correction: f64,
    /// A body (island) at rest this long falls asleep.
    pub sleep_seconds: f64,
    /// Sleep speed limits: linear (m/s) and angular (rad/s).
    pub sleep_linear: f64,
    pub sleep_angular: f64,
}

/// A pair this close counts as touching (the sphere sweep stops within 1e-9).
const TOUCH: f64 = 1e-8;

/// Substep cap: a body moves at most its size per substep up to this many.
const MAX_SUBSTEPS: u32 = 64;

impl Default for WorldConfig {
    fn default() -> Self {
        Self {
            gravity: DVec3::new(0.0, -9.81, 0.0),
            step_ns: DEFAULT_STEP_NS,
            solver_iterations: 20,
            restitution_threshold: 0.25,
            contact_slop: 1e-4,
            contact_margin: 5e-3,
            correction: 0.4,
            sleep_seconds: 0.5,
            sleep_linear: 0.02,
            sleep_angular: 0.2,
        }
    }
}

/// Overlap of two bodies from the narrow phase; `a < b`, normal from `a` toward `b`.
#[derive(Debug, Clone, PartialEq)]
pub struct Contact {
    pub a: BodyId,
    pub b: BodyId,
    pub manifold: Manifold,
}

/// A set of rigid bodies advanced in fixed steps. Bodies are processed in insertion order.
#[derive(Debug, Clone, PartialEq)]
pub struct World {
    config: WorldConfig,
    bodies: Vec<Body>,
    steps: u64,
    materials: MaterialTable,
    pairs: ResolvedPairs,
    cache: Vec<Cached>,
    /// Dynamic-dynamic contacts of the last substep (sleep islands).
    links: Vec<(usize, usize)>,
    /// Contacts the solver used, kept when `set_contact_log` is on (observation only).
    trace_on: bool,
    trace: Vec<LoggedContact>,
    /// First dynamic body each body touched since `clear_first_contacts`, kept when
    /// `first_on` is set (observation only, like the contact log).
    first_on: bool,
    first: Vec<Option<BodyId>>,
    last_substeps: u32,
}

/// A contact the solver used in one substep of a step (see `World::set_contact_log`).
#[derive(Debug, Clone, PartialEq)]
pub struct LoggedContact {
    /// Substep of the step, from 0.
    pub substep: u32,
    pub contact: Contact,
}

impl World {
    pub fn new(config: WorldConfig) -> Self {
        Self {
            config,
            bodies: Vec::new(),
            steps: 0,
            materials: MaterialTable::default(),
            pairs: ResolvedPairs::default(),
            cache: Vec::new(),
            links: Vec::new(),
            trace_on: false,
            trace: Vec::new(),
            first_on: false,
            first: Vec::new(),
            last_substeps: 0,
        }
    }

    /// Remember, for every body, the first dynamic body it touched (default off): what a rule
    /// like "the cue ball must hit one of your balls first" needs. A touch is a contact the solver
    /// used with no gap left, so a body that only came near another does not count; scenery
    /// (static bodies) never does. Where one substep brings several touches, the lower body id of
    /// the pair is visited first. Logging does not touch the simulation or its hash.
    pub fn set_first_contact(&mut self, on: bool) {
        self.first_on = on;
        if !on {
            self.first.clear();
        }
    }

    /// The first dynamic body `id` touched since the record was last cleared.
    pub fn first_contact(&self, id: BodyId) -> Option<BodyId> {
        self.first.get(id.0 as usize).copied().flatten()
    }

    pub fn clear_first_contacts(&mut self) {
        self.first.iter_mut().for_each(|f| *f = None);
    }

    /// Keep the contacts the solver uses, per substep, until `clear_contact_log` (default off).
    /// They are what an observer needs to see a collision that is resolved inside one step, which
    /// `contacts()` after the step cannot. Logging does not touch the simulation or its hash.
    pub fn set_contact_log(&mut self, on: bool) {
        self.trace_on = on;
        if !on {
            self.trace.clear();
        }
    }

    /// The contacts used since the log was last cleared, in substep order.
    pub fn contact_log(&self) -> &[LoggedContact] {
        &self.trace
    }

    /// Substeps the last `step` took (the log's `substep` runs below it).
    pub fn last_substeps(&self) -> u32 {
        self.last_substeps
    }

    pub fn clear_contact_log(&mut self) {
        self.trace.clear();
    }

    /// Replace the material table (do it before adding bodies that use its ids).
    pub fn set_materials(&mut self, table: MaterialTable) -> Result<(), PhysicsError> {
        self.pairs = table.resolve()?;
        self.materials = table;
        Ok(())
    }

    pub fn materials(&self) -> &MaterialTable {
        &self.materials
    }

    /// Take a body out of the world (a despawn): it stops colliding, is skipped by every query and
    /// by `debug_draw`, and its id is never reused. Removing twice or an unknown id does nothing.
    pub fn remove(&mut self, id: BodyId) {
        if let Some(b) = self.bodies.get_mut(id.0 as usize) {
            b.removed = true;
            b.asleep = true;
            b.linear_velocity = DVec3::ZERO;
            b.angular_velocity = DVec3::ZERO;
        }
    }

    /// Set the friction multiplier of a body's surface (1 is the material table's value).
    ///
    /// # Errors
    /// A grip that is negative or not finite.
    pub fn set_grip(&mut self, id: BodyId, grip: f64) -> Result<(), PhysicsError> {
        if !(grip.is_finite() && grip >= 0.0) {
            return Err(PhysicsError::NotFinite("grip"));
        }
        if let Some(b) = self.bodies.get_mut(id.0 as usize) {
            b.grip = grip;
        }
        Ok(())
    }

    /// Largest normal impulse (N s) of an impact on the body during the last step (0 for none and
    /// for resting contact): what a breakable material compares against its threshold.
    pub fn impact(&self, id: BodyId) -> f64 {
        self.bodies.get(id.0 as usize).map_or(0.0, |b| b.impact)
    }

    /// Wake a sleeping body.
    pub fn wake(&mut self, id: BodyId) {
        if let Some(b) = self.bodies.get_mut(id.0 as usize).filter(|b| !b.removed) {
            b.asleep = false;
            b.sleep_steps = 0;
        }
    }

    pub fn config(&self) -> &WorldConfig {
        &self.config
    }

    /// Move a dynamic body to `position` with no velocity (a game placing a ball in hand, a
    /// respawn); orientation is kept and the body is woken. Static bodies and unknown ids are
    /// ignored; a non-finite position is an error.
    pub fn teleport(&mut self, id: BodyId, position: DVec3) -> Result<(), PhysicsError> {
        if !position.is_finite() {
            return Err(PhysicsError::NotFinite("position"));
        }
        let Some(b) = self.bodies.get_mut(id.0 as usize) else {
            return Ok(());
        };
        if b.kind != BodyKind::Dynamic || b.removed {
            return Ok(());
        }
        b.position = position;
        b.linear_velocity = DVec3::ZERO;
        b.angular_velocity = DVec3::ZERO;
        b.last_disp = DVec3::ZERO;
        self.wake(id);
        Ok(())
    }

    /// Apply an instantaneous impulse `impulse` (N s) at the world-space `point` of a dynamic
    /// body: changes its linear velocity by `J / m` and its angular velocity by `I^-1 (r x J)`
    /// (a cue strike, a hammer blow). Wakes the body. Static bodies and unknown ids are ignored;
    /// a non-finite impulse or point is an error.
    pub fn apply_impulse(
        &mut self,
        id: BodyId,
        impulse: DVec3,
        point: DVec3,
    ) -> Result<(), PhysicsError> {
        if !(impulse.is_finite() && point.is_finite()) {
            return Err(PhysicsError::NotFinite("impulse or point"));
        }
        let Some(b) = self.bodies.get_mut(id.0 as usize) else {
            return Ok(());
        };
        if b.kind != BodyKind::Dynamic || b.removed {
            return Ok(());
        }
        let torque = (point - b.position).cross(impulse);
        let local = b.orientation.inverse() * torque;
        let dw = DVec3::new(
            local.x / b.inertia.x,
            local.y / b.inertia.y,
            local.z / b.inertia.z,
        );
        b.linear_velocity += impulse / b.mass;
        b.angular_velocity += b.orientation * dw;
        self.wake(id);
        Ok(())
    }

    pub fn add(&mut self, desc: BodyDesc) -> Result<BodyId, PhysicsError> {
        desc.validate()?;
        let id = BodyId(self.bodies.len() as u32);
        self.bodies.push(Body::new(id, &desc));
        Ok(id)
    }

    pub fn body(&self, id: BodyId) -> Option<&Body> {
        self.bodies.get(id.0 as usize)
    }

    pub fn bodies(&self) -> &[Body] {
        &self.bodies
    }

    /// Fixed steps taken so far.
    pub fn step_count(&self) -> u64 {
        self.steps
    }

    /// Simulated time in seconds (`step_count * step`).
    pub fn time(&self) -> f64 {
        self.steps as f64 * self.step_seconds()
    }

    pub fn step_seconds(&self) -> f64 {
        self.config.step_ns as f64 / NANOS_PER_SEC as f64
    }

    /// A `TimelineConfig` whose fixed step equals this world's step; the timeline's
    /// `max_fixed_per_frame` is the step cap (excess game time is dropped and counted there).
    pub fn timeline_config(&self) -> TimelineConfig {
        TimelineConfig {
            fixed_step_ns: Some(self.config.step_ns),
            ..TimelineConfig::default()
        }
    }

    /// One fixed step of `step_seconds()`: collision detection, contact solving and integration
    /// in as many substeps as the fastest body needs not to tunnel, then sleep bookkeeping.
    pub fn step(&mut self) {
        let dt = self.step_seconds();
        for b in &mut self.bodies {
            b.impact = 0.0;
        }
        let n = self.substeps(dt);
        let h = dt / f64::from(n);
        self.last_substeps = n;
        for k in 0..n {
            self.substep(h, k);
        }
        self.update_sleep(dt);
        self.steps += 1;
    }

    /// For a contact that just appeared between an awake sphere that moved a noticeable part of
    /// its radius and its partner, replace the normal and point by those at the first touch of
    /// the previous substep's straight path (the pair sank in by up to that displacement, and an
    /// edge or another ball's centre line has turned since the touch).
    fn touch_fix(&self, c: &mut Contact) {
        let (ia, ib) = (c.a.0 as usize, c.b.0 as usize);
        if solver::has_pair(&self.cache, ia, ib) {
            return;
        }
        let ok = |i: usize| {
            let b = &self.bodies[i];
            matches!(b.shape, Shape::Sphere { radius } if b.last_disp.length() > 0.02 * radius)
                && self.awake_dynamic(i)
        };
        let (mover, target, sign) = if ok(ia) {
            (ia, ib, 1.0)
        } else if ok(ib) {
            (ib, ia, -1.0)
        } else {
            return;
        };
        let (m, t) = (&self.bodies[mover], &self.bodies[target]);
        let Shape::Sphere { radius } = m.shape else {
            return;
        };
        let moved = if self.awake_dynamic(target) {
            t.last_disp
        } else {
            DVec3::ZERO
        };
        let start = Pose::new(t.position - moved, t.orientation);
        if let Some(hit) = toi_sphere(
            radius,
            m.position - m.last_disp,
            m.last_disp,
            &t.shape,
            &start,
            moved,
        ) && hit.t > 0.0
        {
            c.manifold.normal = hit.normal * sign;
        }
    }

    fn awake_dynamic(&self, i: usize) -> bool {
        self.bodies[i].kind == BodyKind::Dynamic && !self.bodies[i].asleep
    }

    /// Substeps so that no awake body that could touch something moves more than its
    /// size (sphere radius, smallest box half extent) per substep; a sphere that moves less than
    /// its radius per substep cannot cross a static shape unseen. Capped at `MAX_SUBSTEPS`.
    fn substeps(&self, dt: f64) -> u32 {
        let mut need = 1.0_f64;
        for (i, b) in self
            .bodies
            .iter()
            .enumerate()
            .filter(|x| self.awake_dynamic(x.0))
        {
            let size = match b.shape {
                Shape::Sphere { radius } => radius,
                Shape::Box { half_extents } => half_extents.min_element(),
                Shape::Plane => continue,
            };
            let disp = b.linear_velocity.length() * dt;
            let k = (disp / (0.5 * size)).ceil();
            if k > need && self.may_touch(i, disp, dt) {
                need = k;
            }
        }
        need.min(f64::from(MAX_SUBSTEPS)) as u32
    }

    /// Whether body `i`, moving `disp` this step, could reach any other body.
    fn may_touch(&self, i: usize, disp: f64, dt: f64) -> bool {
        let bi = &self.bodies[i];
        let ai = Aabb::of(&bi.shape, &bi.pose());
        let reach = (ai.max - ai.min).length() * 0.5 + disp;
        self.bodies.iter().enumerate().any(|(j, o)| {
            if j == i || o.removed {
                return false;
            }
            let slack = o.linear_velocity.length() * dt;
            if o.shape == Shape::Plane {
                let n = o.orientation * DVec3::Y;
                return n.dot(bi.position - o.position) <= reach + slack;
            }
            let ao = Aabb::of(&o.shape, &o.pose());
            let m = DVec3::splat(disp + slack);
            Aabb {
                min: ai.min - m,
                max: ai.max + m,
            }
            .overlaps(&ao)
        })
    }

    fn substep(&mut self, h: f64, index: u32) {
        let mut contacts = self.contacts_within(self.config.contact_margin);
        for c in &mut contacts {
            self.touch_fix(c);
        }
        loop {
            let mut changed = false;
            for c in &contacts {
                let (a, b) = (c.a.0 as usize, c.b.0 as usize);
                if self.bodies[a].asleep && self.awake_dynamic(b) {
                    self.wake(c.a);
                    changed = true;
                } else if self.bodies[b].asleep && self.awake_dynamic(a) {
                    self.wake(c.b);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        let live: Vec<&Contact> = contacts
            .iter()
            .filter(|c| self.awake_dynamic(c.a.0 as usize) || self.awake_dynamic(c.b.0 as usize))
            .collect();
        if self.trace_on {
            self.trace.extend(live.iter().map(|c| LoggedContact {
                substep: index,
                contact: (*c).clone(),
            }));
        }
        if self.first_on {
            self.first.resize(self.bodies.len(), None);
            for c in live.iter().filter(|c| {
                c.manifold.points.iter().any(|p| p.depth > -TOUCH)
                    && self.bodies[c.a.0 as usize].kind == BodyKind::Dynamic
                    && self.bodies[c.b.0 as usize].kind == BodyKind::Dynamic
            }) {
                self.first[c.a.0 as usize].get_or_insert(c.b);
                self.first[c.b.0 as usize].get_or_insert(c.a);
            }
        }
        // Remove penetration beyond the slop by moving bodies (no velocity change, no energy).
        for c in &live {
            let depth = c.manifold.depth() - self.config.contact_slop;
            if depth <= 0.0 {
                continue;
            }
            let (a, b) = (c.a.0 as usize, c.b.0 as usize);
            let wa = if self.awake_dynamic(a) {
                self.bodies[a].inv_mass()
            } else {
                0.0
            };
            let wb = if self.awake_dynamic(b) {
                self.bodies[b].inv_mass()
            } else {
                0.0
            };
            let push = c.manifold.normal * (self.config.correction * depth / (wa + wb));
            self.bodies[a].position -= push * wa;
            self.bodies[b].position += push * wb;
        }
        let g = self.config.gravity;
        for b in &mut self.bodies {
            b.integrate_velocity(g, h);
        }
        let refs: Vec<(usize, usize, &Manifold)> = live
            .iter()
            .map(|c| (c.a.0 as usize, c.b.0 as usize, &c.manifold))
            .collect();
        let params = solver::Params {
            iterations: self.config.solver_iterations,
            restitution_threshold: self.config.restitution_threshold,
            new_contact_stick: 1.5 * self.config.gravity.length() * h,
            gravity: self.config.gravity,
        };
        self.cache = solver::solve(&mut self.bodies, &refs, &self.pairs, &self.cache, h, params);
        self.links = refs
            .iter()
            .filter(|r| self.awake_dynamic(r.0) && self.awake_dynamic(r.1))
            .map(|r| (r.0, r.1))
            .collect();
        for b in &mut self.bodies {
            b.integrate_pose(h);
        }
    }

    /// Bodies at rest for `sleep_seconds` fall asleep together with everything they touch.
    fn update_sleep(&mut self, dt: f64) {
        let c = self.config;
        let need = (c.sleep_seconds / dt).ceil() as u32;
        for b in self
            .bodies
            .iter_mut()
            .filter(|b| b.kind == BodyKind::Dynamic && !b.asleep)
        {
            let still = b.linear_velocity.length_squared() <= c.sleep_linear * c.sleep_linear
                && b.angular_velocity.length_squared() <= c.sleep_angular * c.sleep_angular;
            b.sleep_steps = if still {
                b.sleep_steps.saturating_add(1)
            } else {
                0
            };
        }
        let mut parent: Vec<usize> = (0..self.bodies.len()).collect();
        fn find(p: &mut [usize], mut i: usize) -> usize {
            while p[i] != i {
                p[i] = p[p[i]];
                i = p[i];
            }
            i
        }
        for &(a, b) in &self.links {
            let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
            parent[ra.max(rb)] = ra.min(rb);
        }
        let mut least = vec![u32::MAX; self.bodies.len()];
        for i in (0..self.bodies.len()).filter(|&i| self.awake_dynamic(i)) {
            let r = find(&mut parent, i);
            least[r] = least[r].min(self.bodies[i].sleep_steps);
        }
        for i in 0..self.bodies.len() {
            if self.awake_dynamic(i) && least[find(&mut parent, i)] >= need {
                let b = &mut self.bodies[i];
                b.asleep = true;
                b.linear_velocity = DVec3::ZERO;
                b.angular_velocity = DVec3::ZERO;
            }
        }
    }

    /// Take the fixed steps the engine `Timeline` says are due this frame; returns how many.
    pub fn advance(&mut self, frame: &FrameTime) -> u32 {
        for _ in 0..frame.fixed_ticks {
            self.step();
        }
        frame.fixed_ticks
    }

    /// FNV-1a over the bit patterns of the step count and every body's state, in body order.
    /// Identical across platforms as long as the step only uses IEEE `+ - * /` and `sqrt`.
    pub fn state_hash(&self) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325_u64;
        let mut put = |x: u64| {
            for byte in x.to_le_bytes() {
                h ^= u64::from(byte);
                h = h.wrapping_mul(0x0000_0100_0000_01b3);
            }
        };
        put(self.steps);
        for b in &self.bodies {
            put(u64::from(b.id.0));
            put(u64::from(b.asleep));
            // Only when in use, so worlds that never remove a body or change a grip keep their
            // hashes (and every golden trace) bit for bit.
            if b.removed {
                put(0x7265_6d6f_7665_6421);
            }
            if b.grip != 1.0 {
                put(b.grip.to_bits());
            }
            for v in [b.position, b.linear_velocity, b.angular_velocity] {
                put(v.x.to_bits());
                put(v.y.to_bits());
                put(v.z.to_bits());
            }
            let q = b.orientation;
            for c in [q.x, q.y, q.z, q.w] {
                put(c.to_bits());
            }
        }
        h
    }

    /// All touching or overlapping pairs: broadphase, then narrow phase, in sorted id order.
    pub fn contacts(&self) -> Vec<Contact> {
        self.contacts_within(0.0)
    }

    /// Contacts including speculative ones closer than `margin` (negative point depth).
    fn contacts_within(&self, margin: f64) -> Vec<Contact> {
        broadphase_pairs_margin(&self.bodies, margin)
            .into_iter()
            .filter_map(|(a, b)| {
                let (ba, bb) = (&self.bodies[a.0 as usize], &self.bodies[b.0 as usize]);
                collide_margin(&ba.shape, &ba.pose(), &bb.shape, &bb.pose(), margin)
                    .map(|manifold| Contact { a, b, manifold })
            })
            .collect()
    }

    /// Nearest body hit by `ray` within `max_t` (ties go to the lowest id).
    pub fn raycast(&self, ray: &Ray, max_t: f64) -> Option<RayHit> {
        let mut best: Option<RayHit> = None;
        for b in self.bodies.iter().filter(|b| !b.removed) {
            if let Some((t, normal)) = ray_shape(&b.shape, &b.pose(), ray, max_t)
                && best.is_none_or(|h| t < h.t)
            {
                best = Some(RayHit {
                    body: b.id,
                    t,
                    point: ray.origin + ray.dir * t,
                    normal,
                });
            }
        }
        best
    }

    /// Ids of every body that touches or overlaps a probe shape, ascending.
    pub fn overlap(&self, shape: &Shape, pose: &Pose) -> Vec<BodyId> {
        self.bodies
            .iter()
            .filter(|b| !b.removed && collide(shape, pose, &b.shape, &b.pose()).is_some())
            .map(|b| b.id)
            .collect()
    }

    /// Earliest touch of a sphere sliding from `from` by `disp` with any body except `ignore`
    /// (bodies are treated as stationary for the sweep).
    pub fn sweep_sphere(
        &self,
        radius: f64,
        from: DVec3,
        disp: DVec3,
        ignore: Option<BodyId>,
    ) -> Option<(BodyId, Toi)> {
        let mut best: Option<(BodyId, Toi)> = None;
        for b in self
            .bodies
            .iter()
            .filter(|b| Some(b.id) != ignore && !b.removed)
        {
            if let Some(h) = toi_sphere(radius, from, disp, &b.shape, &b.pose(), DVec3::ZERO)
                && best.is_none_or(|(_, o)| h.t < o.t)
            {
                best = Some((b.id, h));
            }
        }
        best
    }

    pub fn debug_draw(&self) -> DebugDraw {
        let mut d = DebugDraw::default();
        for b in self.bodies.iter().filter(|b| !b.removed) {
            let color = match b.kind {
                BodyKind::Dynamic => DYNAMIC_COLOR,
                BodyKind::Static => STATIC_COLOR,
            };
            match b.shape {
                Shape::Sphere { radius } => d.spheres.push(DebugSphere {
                    center: b.position,
                    radius,
                    color,
                }),
                Shape::Box { half_extents } => d.boxes.push(DebugBox {
                    center: b.position,
                    orientation: b.orientation,
                    half_extents,
                    color,
                }),
                Shape::Plane => d.planes.push(DebugPlane {
                    point: b.position,
                    normal: b.orientation * DVec3::Y,
                    color,
                }),
            }
        }
        for c in self.contacts() {
            for p in &c.manifold.points {
                d.points.push(DebugPoint {
                    position: p.point,
                    normal: c.manifold.normal,
                    color: CONTACT_COLOR,
                });
            }
        }
        d
    }
}
