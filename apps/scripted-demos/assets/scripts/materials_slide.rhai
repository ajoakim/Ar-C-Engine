// Four blocks slide along a wooden floor (ADR-0091): a dry wooden one, a wet wooden one (the
// script wets it), a felt one that crosses a puddle (a zone wets it as it goes) and a steel one
// that starts red hot. Wetness changes grip and look from the same surface state; the mass of
// every block is its surface's density times its volume. Only `+ - * /` are used.

fn block(z, surface) {
    let m = density(surface) * 8.0 * 0.1 * 0.05 * 0.1;
    let id = spawn_box(-1.6, 0.05, z, 0.1, 0.05, 0.1, m, surface);
    set_velocity(id, 3.0, 0.0, 0.0);
    id
}

fn on_init() {
    spawn_box(0.0, -0.5, 0.0, 6.0, 0.5, 3.0, 0.0, "wood");
    // The puddle: a box of space over the third lane that wets what is in it.
    add_zone(-0.4, 0.0, 0.1, 3.0, 0.5, 0.5, 1.0, 0.0);
    this.dry = block(-0.9, "wood");
    this.wet = block(-0.3, "wood");
    this.felt = block(0.3, "felt");
    this.hot = block(0.9, "steel");
    this.reported = false;
}

fn on_tick(step) {
    if step == 1 {
        set_wetness(this.wet, 1.0);
        set_heat(this.hot, 900.0);
    }
    if step == 110 && !this.reported {
        this.reported = true;
        for name in ["dry", "wet", "felt", "hot"] {
            let id = if name == "dry" { this.dry } else if name == "wet" { this.wet } else if name == "felt" { this.felt } else { this.hot };
            let p = body_pos(id);
            print(name + ": stopped at x = " + p[0] + ", wetness " + wetness(id) + ", heat " + heat(id));
        }
    }
}
