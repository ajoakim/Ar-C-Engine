// A scene script (ADR-0089): drops a ball every `scene.spawn_every` ticks onto a table, throws a
// bigger one from the side every 4th spawn, removes what falls off, and mirrors the first ball
// into a scene entity. Everything is integer arithmetic, `+ - * /` and `sqrt`: the run is
// reproducible bit for bit on every platform.

fn on_init() {
    // A static floor and a table top (mass 0 makes a body static).
    spawn_box(0.0, -0.5, 0.0, 6.0, 0.5, 6.0, 0.0, "default");
    spawn_box(0.0, 0.4, 0.0, 1.0, 0.05, 1.0, 0.0, "default");
    this.n = 0;
    this.removed = 0;
    this.balls = [];
    this.follow = entity_spawn(0.0, 0.0, 0.0);
}

fn spawn_next() {
    let k = this.n;
    let col = k % 5 - 2;
    let row = (k / 5) % 3 - 1;
    let id = spawn_sphere(col * 0.35, 1.2 + (k % 4) * 0.1, row * 0.35, 0.08, 0.4, "default");
    this.balls.push(id);
    if k % 4 == 3 {
        // A heavier ball thrown across the table.
        let big = spawn_sphere(-2.5, 0.7, row * 0.3, 0.14, 1.5, "default");
        set_velocity(big, 4.0, 0.5, 0.0);
        this.balls.push(big);
    }
    this.n = k + 1;
}

fn on_tick(step) {
    // Remove balls that left the floor. (A body spawned during this very tick exists only after
    // the tick, so reads come before spawns.)
    let keep = [];
    for id in this.balls {
        let p = body_pos(id);
        if p[1] < -2.0 {
            remove_body(id);
            this.removed += 1;
        } else {
            keep.push(id);
        }
    }
    this.balls = keep;
    // The first ball's entity follows it.
    if this.balls.len() > 0 {
        let p = body_pos(this.balls[0]);
        entity_set(this.follow, p[0], p[1], p[2]);
    }
    let every = var_get("scene.spawn_every");
    if step % every == 0 && this.n < 20 {
        this.spawn_next();
    }
}

fn on_input(kind, name) {
    // Space kicks the highest ball upwards.
    if kind == "key_down" && name == "Space" && this.balls.len() > 0 {
        let top = this.balls[0];
        let hit = ray_cast(0.0, 5.0, 0.0, 0.0, -1.0, 0.0, 10.0);
        if hit.hit {
            top = hit.body;
        }
        impulse(top, 0.0, 2.0, 0.0);
    }
}
