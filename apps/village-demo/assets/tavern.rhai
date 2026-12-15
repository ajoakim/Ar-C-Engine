// The tavern game room (ADR-0108), in the tavern's own frame (metres, y up from the floor top at
// 0.03): a table with three tankards, one of which is pushed over the edge and shatters, and a
// skittles lane with nine pins and a ball that is rolled down it. The host draws bodies by their
// spawn order: 0 floor, 1 table, 2..4 tankards, 5..13 pins, 14 ball; later bodies are shards.

fn on_init() {
    spawn_box(0.0, -0.47, 0.0, 6.0, 0.5, 4.5, 0.0, "wood");
    spawn_box(-1.2, 0.75, 1.2, 0.8, 0.03, 0.4, 0.0, "wood");
    let tm = density("ceramic") * 8.0 * 0.045 * 0.06 * 0.045;
    for i in 0..3 {
        spawn_box(-1.6 + 0.4 * to_float(i), 0.78 + 0.062, 1.2, 0.045, 0.06, 0.045, tm, "ceramic");
    }
    let pm = density("wood") * 8.0 * 0.04 * 0.18 * 0.04;
    // Nine pins in a diamond at the end of the lane (z = 3.3).
    let rows = [1, 2, 3, 2, 1];
    let x = -3.9;
    for r in rows {
        let z = 3.3 - 0.15 * to_float(r - 1);
        for k in 0..r {
            spawn_box(x, 0.03 + 0.18, z, 0.04, 0.18, 0.04, pm, "wood");
            z += 0.3;
        }
        x += 0.25;
    }
    let bm = density("wood") * 4.0 / 3.0 * 3.14159265 * 0.08 * 0.08 * 0.08;
    this.ball = spawn_sphere(5.0, 0.03 + 0.08, 3.3, 0.08, bm, "wood");
    this.broken = 0;
    this.shards = 0;
}

fn on_tick(step) {
    // At 25 s (the tour is inside by then) push the first tankard over the table edge; a second
    // later roll the ball down the lane.
    if step == 1500 {
        set_velocity(2, 0.0, 0.0, 2.2);
    }
    if step == 1560 {
        set_velocity(this.ball, -7.5, 0.0, 0.0);
    }
    for f in fractures() {
        this.broken += 1;
        this.shards += f.shards.len();
    }
}
