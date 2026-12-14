// Glass and ceramic on a steel floor (ADR-0092): a glass ball set down gently, one dropped from
// 0.35 m and one from 1 m, and a ceramic plate dropped from 0.4 m. The script counts what broke
// by reading `fractures()` after every step; shards are ordinary bodies it can read and remove.

fn ball(x, h) {
    let m = density("glass") * 4.0 / 3.0 * 3.14159265 * 0.06 * 0.06 * 0.06;
    spawn_sphere(x, 0.06 + h, 0.0, 0.06, m, "glass")
}

fn on_init() {
    spawn_box(0.0, -0.5, 0.0, 4.0, 0.5, 2.0, 0.0, "steel");
    this.soft = ball(-1.2, 0.0);
    this.medium = ball(-0.4, 0.35);
    this.hard = ball(0.4, 1.0);
    let pm = density("ceramic") * 8.0 * 0.1 * 0.02 * 0.1;
    this.plate = spawn_box(1.3, 0.42, 0.0, 0.1, 0.02, 0.1, pm, "ceramic");
    this.broken = 0;
    this.shards = 0;
}

fn on_tick(step) {
    for f in fractures() {
        this.broken += 1;
        this.shards += f.shards.len();
        print("step " + step + ": body " + f.body + " broke into " + f.shards.len() + " shards (impact " + f.impact + ")");
    }
}
