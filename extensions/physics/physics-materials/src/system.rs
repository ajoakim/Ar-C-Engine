use crate::state::{Environment, SurfaceState};
use crate::surface::SurfaceLibrary;
use crate::{Breakable, MaterialError};
use physics_core::{BodyDesc, BodyId, BodyKind, DVec3, Shape, World};
use serde::{Deserialize, Serialize};

/// A box of space that acts on the surfaces of the bodies whose centre is inside it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Zone {
    pub min: [f64; 3],
    pub max: [f64; 3],
    /// Water exposure (0 to 1).
    pub water: f64,
    /// Heating, K per second.
    pub heat: f64,
}

impl Zone {
    fn contains(&self, p: DVec3) -> bool {
        (0..3).all(|k| p[k] >= self.min[k] && p[k] <= self.max[k])
    }
}

/// Something that happened in an `advance`.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// `body` broke (impact impulse `impact`) into `shards`.
    Fractured {
        body: BodyId,
        impact: f64,
        shards: Vec<BodyId>,
    },
}

struct Entry {
    body: BodyId,
    surface: usize,
    state: SurfaceState,
    /// Mechanical energy after the last advance, to see what a step dissipated.
    energy: f64,
    grip: f64,
}

/// The surfaces of the tracked bodies of a world: their state, advanced after every physics
/// step, writing the grip back to the world, and the breakable ones split.
pub struct MaterialSystem {
    library: SurfaceLibrary,
    pub zones: Vec<Zone>,
    entries: Vec<Entry>,
    /// What happened in the last `advance`.
    pub events: Vec<Event>,
}

fn energy(world: &World, id: BodyId) -> f64 {
    let Some(b) = world.body(id) else { return 0.0 };
    let w = b.orientation.inverse() * b.angular_velocity;
    let rot = 0.5 * (b.inertia.x * w.x * w.x + b.inertia.y * w.y * w.y + b.inertia.z * w.z * w.z);
    let g = world.config().gravity;
    0.5 * b.mass * b.linear_velocity.length_squared() + rot - b.mass * g.dot(b.position)
}

impl MaterialSystem {
    /// A system for `library`; installs its physics table in `world`.
    ///
    /// # Errors
    /// The world refuses the table.
    pub fn new(library: SurfaceLibrary, world: &mut World) -> Result<Self, MaterialError> {
        world.set_materials(library.physics_table())?;
        Ok(Self {
            library,
            zones: Vec::new(),
            entries: Vec::new(),
            events: Vec::new(),
        })
    }

    pub fn library(&self) -> &SurfaceLibrary {
        &self.library
    }

    /// Track `body` as made of surface `surface` (an index into the library, also its
    /// `MaterialId`). A body already tracked changes surface.
    pub fn track(&mut self, world: &World, body: BodyId, surface: usize) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.body == body) {
            e.surface = surface;
            return;
        }
        self.entries.push(Entry {
            body,
            surface,
            state: SurfaceState::default(),
            energy: energy(world, body),
            grip: 1.0,
        });
    }

    pub fn surface_of(&self, body: BodyId) -> Option<usize> {
        self.entries
            .iter()
            .find(|e| e.body == body)
            .map(|e| e.surface)
    }

    pub fn state(&self, body: BodyId) -> Option<SurfaceState> {
        self.entries
            .iter()
            .find(|e| e.body == body)
            .map(|e| e.state)
    }

    /// Replace the state of a tracked body (a script wetting a ball); the grip follows at the
    /// next `advance`.
    pub fn set_state(&mut self, body: BodyId, state: SurfaceState) -> bool {
        self.entries
            .iter_mut()
            .find(|e| e.body == body)
            .map(|e| e.state = state)
            .is_some()
    }

    /// Tracked bodies in the order they were added.
    pub fn bodies(&self) -> impl Iterator<Item = BodyId> + '_ {
        self.entries.iter().map(|e| e.body)
    }

    /// Call after every `World::step`: break what was hit too hard, then advance every tracked
    /// body's state (zones, dissipated energy) and write each body's grip into the world.
    ///
    /// # Errors
    /// The world refuses a shard or a grip (never for valid input).
    pub fn advance(&mut self, world: &mut World) -> Result<(), MaterialError> {
        self.events.clear();
        let n = self.entries.len();
        for i in 0..n {
            let (body, surf) = (self.entries[i].body, self.entries[i].surface);
            let Some(br) = self.library.surfaces[surf].breakable else {
                continue;
            };
            let impact = world.impact(body);
            let alive = world.body(body).is_some_and(|b| !b.removed);
            if alive && impact > br.threshold {
                let state = self.entries[i].state;
                if let Some(shards) = self.fracture(world, body, surf, &br, impact, state)? {
                    self.events.push(Event::Fractured {
                        body,
                        impact,
                        shards,
                    });
                }
            }
        }
        let dt = world.step_seconds();
        for e in &mut self.entries {
            let Some(b) = world.body(e.body).copied() else {
                continue;
            };
            if b.removed {
                continue;
            }
            let now = energy(world, e.body);
            let lost = (e.energy - now).max(0.0);
            e.energy = now;
            let (mut water, mut heat_rate) = (0.0_f64, 0.0_f64);
            for z in self.zones.iter().filter(|z| z.contains(b.position)) {
                water = water.max(z.water);
                heat_rate += z.heat;
            }
            let surface = &self.library.surfaces[e.surface];
            e.state.step(
                surface,
                &Environment {
                    water,
                    heat_rate,
                    dissipated: lost,
                    mass: b.mass,
                    dt,
                },
            );
            let grip = surface.grip(&e.state);
            if grip != e.grip {
                world.set_grip(e.body, grip)?;
                e.grip = grip;
            }
        }
        Ok(())
    }

    /// Split `body` into shards; `None` when it is too small or not a shape that splits.
    fn fracture(
        &mut self,
        world: &mut World,
        body: BodyId,
        surf: usize,
        br: &Breakable,
        impact: f64,
        state: SurfaceState,
    ) -> Result<Option<Vec<BodyId>>, MaterialError> {
        let Some(b) = world.body(body).copied() else {
            return Ok(None);
        };
        if b.kind != BodyKind::Dynamic {
            return Ok(None);
        }
        // Offsets (body frame) and shapes of the pieces: a grid of boxes or the octants of a ball.
        let (cells, piece): (Vec<DVec3>, Shape) = match b.shape {
            Shape::Sphere { radius } => {
                if radius * 0.5 < br.min_size {
                    return Ok(None);
                }
                let h = 0.5 * radius;
                let mut v = Vec::new();
                for x in [-h, h] {
                    for y in [-h, h] {
                        for z in [-h, h] {
                            v.push(DVec3::new(x, y, z));
                        }
                    }
                }
                (v, Shape::Sphere { radius: h })
            }
            Shape::Box { half_extents: he } => {
                let g = br.grid;
                let piece = DVec3::new(
                    he.x / f64::from(g[0]),
                    he.y / f64::from(g[1]),
                    he.z / f64::from(g[2]),
                );
                if piece.min_element() < br.min_size {
                    return Ok(None);
                }
                let mut v = Vec::new();
                for ix in 0..g[0] {
                    for iy in 0..g[1] {
                        for iz in 0..g[2] {
                            // Cell centres: -he + piece * (2 i + 1).
                            v.push(DVec3::new(
                                -he.x + piece.x * f64::from(2 * ix + 1),
                                -he.y + piece.y * f64::from(2 * iy + 1),
                                -he.z + piece.z * f64::from(2 * iz + 1),
                            ));
                        }
                    }
                }
                (
                    v,
                    Shape::Box {
                        half_extents: piece,
                    },
                )
            }
            Shape::Plane => return Ok(None),
        };
        let count = cells.len() as f64;
        let mass = b.mass / count;
        // Outward speed from the impact, the same size for every shard, directions that cancel
        // in the sum (the offsets are symmetric), so linear momentum is the body's.
        let kick = (br.kick * impact / b.mass).min(br.kick_max);
        let mut ids = Vec::with_capacity(cells.len());
        let mut pending = Vec::with_capacity(cells.len());
        for c in &cells {
            let r = b.orientation * *c;
            let dir = if c.length_squared() > 0.0 {
                r.normalize()
            } else {
                DVec3::ZERO
            };
            let mut d = BodyDesc::dynamic(piece, mass, b.position + r);
            d.orientation = b.orientation;
            d.linear_velocity = b.linear_velocity + b.angular_velocity.cross(r) + dir * kick;
            d.angular_velocity = b.angular_velocity;
            d.linear_damping = b.linear_damping;
            d.angular_damping = b.angular_damping;
            d.material = b.material;
            pending.push(d);
        }
        world.remove(body);
        for d in pending {
            ids.push(world.add(d)?);
        }
        for id in &ids {
            self.entries.push(Entry {
                body: *id,
                surface: surf,
                state,
                energy: energy(world, *id),
                grip: 1.0,
            });
            world.set_grip(*id, self.library.surfaces[surf].grip(&state))?;
            if let Some(e) = self.entries.last_mut() {
                e.grip = self.library.surfaces[surf].grip(&state);
            }
        }
        Ok(Some(ids))
    }
}
