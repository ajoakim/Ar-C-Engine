use engine_sdk::{DVec3, EntityId, FrameId, Transform, VarValue, Vars, World as Scene};
use physics_core::{BodyDesc, BodyId, DQuat, Pose, Ray, Shape, World};
use physics_materials::{MaterialSystem, SurfaceLibrary, Zone};
use script_core::{Host, HostFn, Value};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// A change a script asked for. The physical ones (`Spawn*`, `SetVelocity`, `Impulse`, `Remove`,
/// `SetGrip`) are recorded in the trace; the scene and variable ones are not (they do not touch
/// the physics world).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Cmd {
    SpawnSphere {
        at: [f64; 3],
        radius: f64,
        /// 0 makes a static body.
        mass: f64,
        material: String,
    },
    SpawnBox {
        at: [f64; 3],
        half: [f64; 3],
        mass: f64,
        material: String,
    },
    SetVelocity {
        body: u32,
        v: [f64; 3],
    },
    Impulse {
        body: u32,
        j: [f64; 3],
    },
    Remove {
        body: u32,
    },
    SetGrip {
        body: u32,
        grip: f64,
    },
    /// Material state of a body (ADR-0091): wetness, wear (0..1) and heat (K above ambient).
    SetWet {
        body: u32,
        value: f64,
    },
    SetWear {
        body: u32,
        value: f64,
    },
    SetHeat {
        body: u32,
        value: f64,
    },
    /// A box of space that wets and heats what is inside it.
    AddZone {
        min: [f64; 3],
        max: [f64; 3],
        water: f64,
        heat: f64,
    },
    SetVar {
        name: String,
        text: String,
    },
    EntitySpawn {
        at: [f64; 3],
    },
    EntitySet {
        handle: u32,
        at: [f64; 3],
    },
    EntityDespawn {
        handle: u32,
    },
}

impl Cmd {
    /// Whether the command changes the physics world (and so belongs in a trace).
    pub fn is_physical(&self) -> bool {
        !matches!(
            self,
            Self::SetVar { .. }
                | Self::EntitySpawn { .. }
                | Self::EntitySet { .. }
                | Self::EntityDespawn { .. }
        )
    }
}

/// The functions a script may call, with their number of arguments.
pub const HOST_FNS: &[HostFn] = &[
    HostFn {
        name: "spawn_sphere",
        arity: 6,
    },
    HostFn {
        name: "spawn_box",
        arity: 8,
    },
    HostFn {
        name: "set_velocity",
        arity: 4,
    },
    HostFn {
        name: "impulse",
        arity: 4,
    },
    HostFn {
        name: "remove_body",
        arity: 1,
    },
    HostFn {
        name: "set_grip",
        arity: 2,
    },
    HostFn {
        name: "density",
        arity: 1,
    },
    HostFn {
        name: "surface_of",
        arity: 1,
    },
    HostFn {
        name: "wetness",
        arity: 1,
    },
    HostFn {
        name: "wear",
        arity: 1,
    },
    HostFn {
        name: "heat",
        arity: 1,
    },
    HostFn {
        name: "burnt",
        arity: 1,
    },
    HostFn {
        name: "look",
        arity: 1,
    },
    HostFn {
        name: "set_wetness",
        arity: 2,
    },
    HostFn {
        name: "set_wear",
        arity: 2,
    },
    HostFn {
        name: "set_heat",
        arity: 2,
    },
    HostFn {
        name: "add_zone",
        arity: 8,
    },
    HostFn {
        name: "fractures",
        arity: 0,
    },
    HostFn {
        name: "body_pos",
        arity: 1,
    },
    HostFn {
        name: "body_vel",
        arity: 1,
    },
    HostFn {
        name: "body_count",
        arity: 0,
    },
    HostFn {
        name: "is_removed",
        arity: 1,
    },
    HostFn {
        name: "ray_cast",
        arity: 7,
    },
    HostFn {
        name: "overlap_sphere",
        arity: 4,
    },
    HostFn {
        name: "contacts",
        arity: 0,
    },
    HostFn {
        name: "step_count",
        arity: 0,
    },
    HostFn {
        name: "sim_time",
        arity: 0,
    },
    HostFn {
        name: "var_get",
        arity: 1,
    },
    HostFn {
        name: "var_set",
        arity: 2,
    },
    HostFn {
        name: "entity_spawn",
        arity: 3,
    },
    HostFn {
        name: "entity_set",
        arity: 4,
    },
    HostFn {
        name: "entity_pos",
        arity: 1,
    },
    HostFn {
        name: "entity_despawn",
        arity: 1,
    },
    HostFn {
        name: "key_held",
        arity: 1,
    },
];

/// Everything a scene script can reach: the physics world, the engine variables, the scene world
/// and the keys held.
pub struct SimHost {
    pub world: World,
    /// Surface states, wetting, heat and fracture (ADR-0091); `None` runs the plain world.
    pub materials: Option<MaterialSystem>,
    pub vars: Vars,
    pub scene: Scene,
    frame: FrameId,
    entities: Vec<Option<EntityId>>,
    pending: Vec<Cmd>,
    new_bodies: u32,
    new_entities: u32,
    /// Physical commands that were applied, with the physics step they were applied before.
    pub committed: Vec<(u64, Cmd)>,
    /// Names of the keys currently held (`"W"`, `"Space"`, `"MouseLeft"`).
    pub held: BTreeSet<String>,
}

fn num(a: &[Value], i: usize) -> Result<f64, String> {
    let v = a
        .get(i)
        .and_then(Value::as_f64)
        .ok_or_else(|| format!("argument {} must be a number", i + 1))?;
    if v.is_finite() {
        Ok(v)
    } else {
        Err(format!("argument {} is not finite", i + 1))
    }
}

fn nums<const N: usize>(a: &[Value], from: usize) -> Result<[f64; N], String> {
    let mut out = [0.0; N];
    for (k, o) in out.iter_mut().enumerate() {
        *o = num(a, from + k)?;
    }
    Ok(out)
}

fn text(a: &[Value], i: usize) -> Result<String, String> {
    a.get(i)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("argument {} must be a string", i + 1))
}

fn vec3(v: DVec3) -> Value {
    Value::Array(vec![
        Value::Float(v.x),
        Value::Float(v.y),
        Value::Float(v.z),
    ])
}

impl SimHost {
    pub fn new(world: World, vars: Vars) -> Self {
        let frame = engine_sdk::FrameRegistry::new().root();
        Self {
            world,
            materials: None,
            vars,
            scene: Scene::new(),
            frame,
            entities: Vec::new(),
            pending: Vec::new(),
            new_bodies: 0,
            new_entities: 0,
            committed: Vec::new(),
            held: BTreeSet::new(),
        }
    }

    /// Install a surface library: its table replaces the world's, and every body spawned with
    /// a material of a surface's name is tracked as that surface.
    ///
    /// # Errors
    /// The world refuses the table.
    pub fn with_surfaces(
        mut self,
        library: SurfaceLibrary,
    ) -> Result<Self, physics_materials::MaterialError> {
        self.materials = Some(MaterialSystem::new(library, &mut self.world)?);
        Ok(self)
    }

    /// Spawn `d` and track it as the surface called like its material, if there is one.
    fn spawn(&mut self, d: BodyDesc, material: &str) -> Result<(), String> {
        let id = self.world.add(d).map_err(|e| e.to_string())?;
        if let Some(m) = &mut self.materials
            && let Some(surface) = m.library().index(material)
        {
            m.track(&self.world, id, surface);
        }
        Ok(())
    }

    /// A tracked body (material state is read and set only on those).
    fn tracked(&self, a: &[Value], i: usize) -> Result<(BodyId, &MaterialSystem), String> {
        let id = self.body(a, i)?;
        let m = self
            .materials
            .as_ref()
            .ok_or("this world has no surface library")?;
        if m.surface_of(id).is_none() {
            return Err(format!(
                "body {} has no surface state (spawn it with a surface material)",
                id.0
            ));
        }
        Ok((id, m))
    }

    /// The body ids a script may name now: the existing ones and those it spawned this call.
    fn body_limit(&self) -> u32 {
        self.world.bodies().len() as u32 + self.new_bodies
    }

    fn body(&self, a: &[Value], i: usize) -> Result<BodyId, String> {
        let id = a
            .get(i)
            .and_then(Value::as_i64)
            .ok_or_else(|| format!("argument {} must be a body id", i + 1))?;
        u32::try_from(id)
            .ok()
            .filter(|n| *n < self.body_limit())
            .map(BodyId)
            .ok_or_else(|| format!("no body {id}"))
    }

    /// An existing body (not one spawned in this same call, which only exists after it).
    fn live_body(&self, a: &[Value], i: usize) -> Result<&physics_core::Body, String> {
        let id = self.body(a, i)?;
        self.world
            .body(id)
            .ok_or_else(|| format!("body {} is created when this call returns", id.0))
    }

    /// A material name the world knows (checked when the script calls, so a commit cannot fail on it).
    fn material_arg(&self, a: &[Value], i: usize) -> Result<String, String> {
        let n = text(a, i)?;
        if self.world.materials().id(&n).is_none() {
            return Err(format!("unknown material `{n}`"));
        }
        Ok(n)
    }

    fn queue(&mut self, c: Cmd) {
        self.pending.push(c);
    }

    /// Apply one command; the trace replay uses this too.
    pub fn apply(&mut self, c: &Cmd) -> Result<(), String> {
        let v3 = |a: [f64; 3]| DVec3::new(a[0], a[1], a[2]);
        let material = |w: &World, name: &str| {
            w.materials()
                .id(name)
                .ok_or_else(|| format!("unknown material `{name}`"))
        };
        match c {
            Cmd::SpawnSphere {
                at,
                radius,
                mass,
                material: m,
            } => {
                let shape = Shape::Sphere { radius: *radius };
                let mut d = if *mass > 0.0 {
                    BodyDesc::dynamic(shape, *mass, v3(*at))
                } else {
                    BodyDesc::fixed(shape, v3(*at))
                };
                d.material = material(&self.world, m)?;
                self.spawn(d, m)?;
            }
            Cmd::SpawnBox {
                at,
                half,
                mass,
                material: m,
            } => {
                let shape = Shape::Box {
                    half_extents: v3(*half),
                };
                let mut d = if *mass > 0.0 {
                    BodyDesc::dynamic(shape, *mass, v3(*at))
                } else {
                    BodyDesc::fixed(shape, v3(*at))
                };
                d.material = material(&self.world, m)?;
                self.spawn(d, m)?;
            }
            Cmd::SetVelocity { body, v } => {
                let id = BodyId(*body);
                let b = *self.world.body(id).ok_or("no such body")?;
                // Through an impulse at the centre so sleeping bodies wake and static ones stay.
                let dv = v3(*v) - b.linear_velocity;
                self.world
                    .apply_impulse(id, dv * b.mass, b.position)
                    .map_err(|e| e.to_string())?;
            }
            Cmd::Impulse { body, j } => {
                let id = BodyId(*body);
                let at = self.world.body(id).ok_or("no such body")?.position;
                self.world
                    .apply_impulse(id, v3(*j), at)
                    .map_err(|e| e.to_string())?;
            }
            Cmd::Remove { body } => self.world.remove(BodyId(*body)),
            Cmd::SetGrip { body, grip } => self
                .world
                .set_grip(BodyId(*body), *grip)
                .map_err(|e| e.to_string())?,
            Cmd::SetWet { body, value }
            | Cmd::SetWear { body, value }
            | Cmd::SetHeat { body, value } => {
                let m = self
                    .materials
                    .as_mut()
                    .ok_or("this world has no surface library")?;
                let id = BodyId(*body);
                let mut st = m.state(id).ok_or("body has no surface state")?;
                match c {
                    Cmd::SetWet { .. } => st.wetness = value.clamp(0.0, 1.0),
                    Cmd::SetWear { .. } => st.wear = value.clamp(0.0, 1.0),
                    _ => st.heat = value.max(0.0),
                }
                m.set_state(id, st);
            }
            Cmd::AddZone {
                min,
                max,
                water,
                heat,
            } => {
                let m = self
                    .materials
                    .as_mut()
                    .ok_or("this world has no surface library")?;
                m.zones.push(Zone {
                    min: *min,
                    max: *max,
                    water: *water,
                    heat: *heat,
                });
            }
            Cmd::SetVar { name, text } => {
                self.vars.set(name, text).map_err(|e| e.to_string())?;
            }
            Cmd::EntitySpawn { at } => {
                let id = self
                    .scene
                    .spawn(self.frame, Transform::from_translation(v3(*at)))
                    .map_err(|e| e.to_string())?;
                self.entities.push(Some(id));
            }
            Cmd::EntitySet { handle, at } => {
                let id = self.entity(*handle)?;
                self.scene
                    .set_local(id, Transform::from_translation(v3(*at)))
                    .map_err(|e| e.to_string())?;
            }
            Cmd::EntityDespawn { handle } => {
                let id = self.entity(*handle)?;
                self.scene.despawn(id).map_err(|e| e.to_string())?;
                self.entities[*handle as usize] = None;
            }
        }
        if c.is_physical() {
            self.committed.push((self.world.step_count(), c.clone()));
        }
        Ok(())
    }

    fn entity(&self, handle: u32) -> Result<EntityId, String> {
        self.entities
            .get(handle as usize)
            .copied()
            .flatten()
            .ok_or_else(|| format!("no entity {handle}"))
    }

    /// Position of the entity with this handle (tests and tools).
    pub fn entity_position(&self, handle: u32) -> Option<DVec3> {
        let id = self.entity(handle).ok()?;
        self.scene.local(id).map(|t| t.translation)
    }

    fn entity_arg(&self, a: &[Value]) -> Result<u32, String> {
        let h = a
            .first()
            .and_then(Value::as_i64)
            .ok_or("argument 1 must be an entity handle")?;
        u32::try_from(h)
            .ok()
            .filter(|h| *h < self.entities.len() as u32 + self.new_entities)
            .ok_or_else(|| format!("no entity {h}"))
    }
}

impl Host for SimHost {
    fn call(&mut self, name: &str, a: Vec<Value>) -> Result<Value, String> {
        match name {
            "spawn_sphere" => {
                let [x, y, z, r, m] = nums::<5>(&a, 0)?;
                if r <= 0.0 || m < 0.0 {
                    return Err("radius must be positive and mass not negative".into());
                }
                let id = self.body_limit();
                self.new_bodies += 1;
                self.queue(Cmd::SpawnSphere {
                    at: [x, y, z],
                    radius: r,
                    mass: m,
                    material: self.material_arg(&a, 5)?,
                });
                Ok(Value::Int(i64::from(id)))
            }
            "spawn_box" => {
                let [x, y, z, hx, hy, hz, m] = nums::<7>(&a, 0)?;
                if hx <= 0.0 || hy <= 0.0 || hz <= 0.0 || m < 0.0 {
                    return Err("half sizes must be positive and mass not negative".into());
                }
                let id = self.body_limit();
                self.new_bodies += 1;
                self.queue(Cmd::SpawnBox {
                    at: [x, y, z],
                    half: [hx, hy, hz],
                    mass: m,
                    material: self.material_arg(&a, 7)?,
                });
                Ok(Value::Int(i64::from(id)))
            }
            "set_velocity" => {
                let body = self.body(&a, 0)?.0;
                let v = nums::<3>(&a, 1)?;
                self.queue(Cmd::SetVelocity { body, v });
                Ok(Value::Unit)
            }
            "impulse" => {
                let body = self.body(&a, 0)?.0;
                let j = nums::<3>(&a, 1)?;
                self.queue(Cmd::Impulse { body, j });
                Ok(Value::Unit)
            }
            "remove_body" => {
                let body = self.body(&a, 0)?.0;
                self.queue(Cmd::Remove { body });
                Ok(Value::Unit)
            }
            "density" => {
                let n = text(&a, 0)?;
                let m = self
                    .materials
                    .as_ref()
                    .ok_or("this world has no surface library")?;
                let i = m
                    .library()
                    .index(&n)
                    .ok_or_else(|| format!("unknown surface `{n}`"))?;
                Ok(Value::Float(m.library().surfaces[i].density))
            }
            "surface_of" => {
                let (id, m) = self.tracked(&a, 0)?;
                let s = m.surface_of(id).unwrap_or(0);
                Ok(Value::Str(m.library().surfaces[s].name.clone()))
            }
            "wetness" | "wear" | "heat" | "burnt" => {
                let (id, m) = self.tracked(&a, 0)?;
                let st = m.state(id).unwrap_or_default();
                Ok(Value::Float(match name {
                    "wetness" => st.wetness,
                    "wear" => st.wear,
                    "heat" => st.heat,
                    _ => st.burnt,
                }))
            }
            "look" => {
                let (id, m) = self.tracked(&a, 0)?;
                let st = m.state(id).unwrap_or_default();
                let s = m.surface_of(id).unwrap_or(0);
                let l = m.library().surfaces[s].look(&st);
                let rgb = |c: [f32; 3]| {
                    Value::Array(c.iter().map(|v| Value::Float(f64::from(*v))).collect())
                };
                Ok(Value::map([
                    ("albedo", rgb(l.albedo)),
                    ("roughness", Value::Float(f64::from(l.roughness))),
                    ("metallic", Value::Float(f64::from(l.metallic))),
                    ("emissive", rgb(l.emissive)),
                ]))
            }
            "set_wetness" | "set_wear" | "set_heat" => {
                let (id, _) = self.tracked(&a, 0)?;
                let value = num(&a, 1)?;
                let body = id.0;
                self.queue(match name {
                    "set_wetness" => Cmd::SetWet { body, value },
                    "set_wear" => Cmd::SetWear { body, value },
                    _ => Cmd::SetHeat { body, value },
                });
                Ok(Value::Unit)
            }
            "add_zone" => {
                if self.materials.is_none() {
                    return Err("this world has no surface library".into());
                }
                let [x0, y0, z0, x1, y1, z1, water, heat] = nums::<8>(&a, 0)?;
                if !(0.0..=1.0).contains(&water) {
                    return Err("water must be between 0 and 1".into());
                }
                self.queue(Cmd::AddZone {
                    min: [x0.min(x1), y0.min(y1), z0.min(z1)],
                    max: [x0.max(x1), y0.max(y1), z0.max(z1)],
                    water,
                    heat,
                });
                Ok(Value::Unit)
            }
            "fractures" => {
                let m = self
                    .materials
                    .as_ref()
                    .ok_or("this world has no surface library")?;
                Ok(Value::Array(
                    m.events
                        .iter()
                        .map(
                            |physics_materials::Event::Fractured {
                                 body,
                                 impact,
                                 shards,
                             }| {
                                Value::map([
                                    ("body", Value::Int(i64::from(body.0))),
                                    ("impact", Value::Float(*impact)),
                                    (
                                        "shards",
                                        Value::Array(
                                            shards
                                                .iter()
                                                .map(|s| Value::Int(i64::from(s.0)))
                                                .collect(),
                                        ),
                                    ),
                                ])
                            },
                        )
                        .collect(),
                ))
            }
            "set_grip" => {
                let body = self.body(&a, 0)?.0;
                let grip = num(&a, 1)?;
                if grip < 0.0 {
                    return Err("grip must not be negative".into());
                }
                self.queue(Cmd::SetGrip { body, grip });
                Ok(Value::Unit)
            }
            "body_pos" => Ok(vec3(self.live_body(&a, 0)?.position)),
            "body_vel" => Ok(vec3(self.live_body(&a, 0)?.linear_velocity)),
            "is_removed" => Ok(Value::Bool(self.live_body(&a, 0)?.removed)),
            "body_count" => Ok(Value::Int(self.world.bodies().len() as i64)),
            "ray_cast" => {
                let [ox, oy, oz, dx, dy, dz, max] = nums::<7>(&a, 0)?;
                let d = DVec3::new(dx, dy, dz);
                if d.length_squared() == 0.0 {
                    return Err("the ray direction is zero".into());
                }
                let ray = Ray {
                    origin: DVec3::new(ox, oy, oz),
                    dir: d.normalize(),
                };
                Ok(match self.world.raycast(&ray, max) {
                    Some(h) => Value::map([
                        ("hit", Value::Bool(true)),
                        ("body", Value::Int(i64::from(h.body.0))),
                        ("t", Value::Float(h.t)),
                        ("point", vec3(h.point)),
                        ("normal", vec3(h.normal)),
                    ]),
                    None => Value::map([("hit", Value::Bool(false))]),
                })
            }
            "overlap_sphere" => {
                let [x, y, z, r] = nums::<4>(&a, 0)?;
                let pose = Pose::new(DVec3::new(x, y, z), DQuat::IDENTITY);
                Ok(Value::Array(
                    self.world
                        .overlap(&Shape::Sphere { radius: r }, &pose)
                        .into_iter()
                        .map(|b| Value::Int(i64::from(b.0)))
                        .collect(),
                ))
            }
            "contacts" => Ok(Value::Array(
                self.world
                    .contacts()
                    .into_iter()
                    .filter(|c| {
                        let live = |id: BodyId| !self.world.bodies()[id.0 as usize].asleep;
                        live(c.a) || live(c.b)
                    })
                    .map(|c| {
                        Value::map([
                            ("a", Value::Int(i64::from(c.a.0))),
                            ("b", Value::Int(i64::from(c.b.0))),
                            ("depth", Value::Float(c.manifold.depth())),
                            ("normal", vec3(c.manifold.normal)),
                        ])
                    })
                    .collect(),
            )),
            "step_count" => Ok(Value::Int(self.world.step_count() as i64)),
            "sim_time" => Ok(Value::Float(self.world.time())),
            "var_get" => {
                let n = text(&a, 0)?;
                match self.vars.get(&n) {
                    Some(VarValue::Bool(b)) => Ok(Value::Bool(*b)),
                    Some(VarValue::Int(i)) => Ok(Value::Int(*i)),
                    Some(VarValue::Float(f)) => Ok(Value::Float(*f)),
                    Some(VarValue::Text(t)) => Ok(Value::Str(t.clone())),
                    None => Err(format!("unknown variable `{n}`")),
                }
            }
            "var_set" => {
                let n = text(&a, 0)?;
                let t = match a.get(1) {
                    Some(Value::Bool(b)) => b.to_string(),
                    Some(Value::Int(i)) => i.to_string(),
                    Some(Value::Float(f)) => f.to_string(),
                    Some(Value::Str(s)) => s.clone(),
                    _ => return Err("argument 2 must be a bool, number or string".into()),
                };
                if self.vars.get(&n).is_none() {
                    return Err(format!("unknown variable `{n}`"));
                }
                self.queue(Cmd::SetVar { name: n, text: t });
                Ok(Value::Unit)
            }
            "entity_spawn" => {
                let at = nums::<3>(&a, 0)?;
                let h = self.entities.len() as u32 + self.new_entities;
                self.new_entities += 1;
                self.queue(Cmd::EntitySpawn { at });
                Ok(Value::Int(i64::from(h)))
            }
            "entity_set" => {
                let handle = self.entity_arg(&a)?;
                let at = nums::<3>(&a, 1)?;
                self.queue(Cmd::EntitySet { handle, at });
                Ok(Value::Unit)
            }
            "entity_despawn" => {
                let handle = self.entity_arg(&a)?;
                self.queue(Cmd::EntityDespawn { handle });
                Ok(Value::Unit)
            }
            "entity_pos" => {
                let h = self.entity_arg(&a)?;
                self.entity_position(h)
                    .map(vec3)
                    .ok_or_else(|| format!("entity {h} is created when this call returns"))
            }
            "key_held" => Ok(Value::Bool(self.held.contains(&text(&a, 0)?))),
            _ => Err(format!("no host function `{name}`")),
        }
    }

    fn commit(&mut self) -> Result<(), String> {
        let cmds = std::mem::take(&mut self.pending);
        self.new_bodies = 0;
        self.new_entities = 0;
        for c in &cmds {
            self.apply(c)?;
        }
        Ok(())
    }

    fn rollback(&mut self) {
        self.pending.clear();
        self.new_bodies = 0;
        self.new_entities = 0;
    }
}
