use physics_core::{Body, BodyKind, DebugBox, DebugDraw, DebugPlane, DebugSphere, Shape, World};

/// Palette for dynamic bodies (cycled by body id).
const PALETTE: [[u8; 3]; 8] = [
    [222, 96, 74],
    [86, 160, 220],
    [236, 196, 80],
    [120, 190, 110],
    [190, 120, 210],
    [240, 140, 60],
    [90, 200, 200],
    [220, 220, 220],
];

/// The world as `DebugDraw` data with a colour per body from `color` (removed bodies are
/// skipped): the headless pictures of scripted scenes.
pub fn draw_world(world: &World, color: impl Fn(&Body) -> [u8; 3]) -> DebugDraw {
    let mut d = DebugDraw::default();
    for b in world.bodies().iter().filter(|b| !b.removed) {
        let c = color(b);
        match b.shape {
            Shape::Sphere { radius } => d.spheres.push(DebugSphere {
                center: b.position,
                radius,
                color: c,
            }),
            Shape::Box { half_extents } => d.boxes.push(DebugBox {
                center: b.position,
                orientation: b.orientation,
                half_extents,
                color: c,
            }),
            Shape::Plane => d.planes.push(DebugPlane {
                point: b.position,
                normal: b.orientation * physics_core::DVec3::Y,
                color: c,
            }),
        }
    }
    d
}

/// Default colours: grey for static bodies, the palette by id for the rest.
pub fn default_color(b: &Body) -> [u8; 3] {
    if b.kind == BodyKind::Static {
        [150, 150, 156]
    } else {
        PALETTE[b.id.0 as usize % PALETTE.len()]
    }
}
