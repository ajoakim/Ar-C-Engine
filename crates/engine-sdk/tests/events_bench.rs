//! Game-shaped benchmark (EVT-03): many entities moved every frame plus a stream of typed events.
//! Reports queue cost (send, read through a cursor, swap) next to the world update cost. Numbers
//! are informational (no timing gate); run with `--release -- --nocapture` to read them.

use std::time::Instant;

use engine_sdk::{DVec3, EventCursor, Events, FrameRegistry, Transform, World};

#[derive(Clone, Copy)]
struct Hit {
    entity: u32,
    damage: f32,
}

#[test]
fn queue_cost_against_world_update_cost() {
    const ENTITIES: usize = 20_000;
    const FRAMES: usize = 100;
    const EVENTS_PER_FRAME: usize = 2_000;
    let frames = FrameRegistry::new();
    let mut world = World::new();
    let ids: Vec<_> = (0..ENTITIES)
        .map(|i| {
            world
                .spawn(
                    frames.root(),
                    Transform::from_translation(DVec3::new(i as f64, 0.0, 0.0)),
                )
                .unwrap()
        })
        .collect();
    let mut events = Events::new();
    let mut cursor = EventCursor::default();
    let (mut world_ns, mut queue_ns) = (0_u128, 0_u128);
    let (mut sent, mut read, mut damage) = (0_usize, 0_usize, 0.0_f32);
    for f in 0..FRAMES {
        let t = Instant::now();
        for (i, id) in ids.iter().enumerate() {
            let p = DVec3::new(i as f64, f as f64 * 0.01, 0.0);
            world
                .set_local(*id, Transform::from_translation(p))
                .unwrap();
        }
        world.update_transforms();
        world_ns += t.elapsed().as_nanos();

        let t = Instant::now();
        for e in 0..EVENTS_PER_FRAME {
            events.send(Hit {
                entity: e as u32,
                damage: 1.0,
            });
        }
        sent += EVENTS_PER_FRAME;
        for h in events.queue_mut::<Hit>().read(&mut cursor) {
            read += 1;
            damage += h.damage + h.entity as f32 * 0.0;
        }
        events.swap();
        queue_ns += t.elapsed().as_nanos();
    }
    assert_eq!(world.len(), ENTITIES);
    assert_eq!(sent, FRAMES * EVENTS_PER_FRAME);
    assert_eq!(read, sent, "every event delivered once");
    assert!((damage - sent as f32).abs() < 1.0);
    println!(
        "events bench: {ENTITIES} entities, {EVENTS_PER_FRAME} events/frame, {FRAMES} frames: \
         world {:.1} ns/entity ({:.3} ms/frame), queue {:.1} ns/event ({:.3} ms/frame)",
        world_ns as f64 / (FRAMES * ENTITIES) as f64,
        world_ns as f64 / FRAMES as f64 / 1e6,
        queue_ns as f64 / sent as f64,
        queue_ns as f64 / FRAMES as f64 / 1e6,
    );
}
