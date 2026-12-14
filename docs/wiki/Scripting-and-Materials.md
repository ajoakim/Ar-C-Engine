# Scripting and material simulation (v1.14)

Two extensions that sit beside the physics: a sandboxed script layer, and materials that behave. Both are optional, both keep the core free of them (the core never names them), and both are tested for determinism: a scripted run is an ordinary trace that replays without the script.

## Scripts (ADR-0087 to ADR-0090)

`extensions/scripting/script-core` embeds [Rhai](https://rhai.rs) with a closed host surface: no file, clock, network or process access, no `eval`, no trigonometry or `exp`/`ln` (so a scripted run is the same on every platform: only `+ - * /` and `sqrt`). Each call has an operation budget (200,000, counted by the engine, never by a clock); a runaway loop stops with a typed error naming the file, the function and the line. A script keeps state in a map `this` that survives a hot reload; editing the file while a program runs swaps the new code in, and a broken edit is reported once while the old code keeps running.

The host is `apps/scripted-demos`, the one place where scripting meets the physics (a new dependency rule: apps may use several families, nothing may depend on an app). It binds engine variables, scene entities, input and the physics world (spawn, impulse, ray cast, overlap, contacts). Calls that change something are buffered and applied only if the script call returns normally, and recorded in a trace that replays without the script.

![A scene script drops and throws balls onto a table](images/scripted-scene-sheet.png)

### A pool game whose rules are a script

`pool.rhai` racks the table, owns the rules (a scratch is a foul: ball in hand and the turn passes; a pot of your own group keeps the turn; the first legal pot assigns solids and stripes; the eight ball ends the game) and, if asked, plays: it picks the nearest legal ball, aims, sets the power and shoots. The session it produces is an ordinary pool replay.

![The scripted pool game after four shots](images/scripted-pool.png)

```sh
cargo run --release -p scripted-demos --example scripted_pool -- --shots 4 --record pool.replay.ron
cargo run --release -p scripted-demos --example scripted_pool -- --verify pool.replay.ron
cargo run --release -p scripted-demos --example scripted_pool -- --live   # edit pool.rhai while it runs
```

## Materials that behave (ADR-0091, ADR-0092)

`extensions/physics/physics-materials` reads one RON file of surfaces (felt, rubber, wood, steel, ice, mud, glass, ceramic). One row gives the physics contact table (friction, restitution, rolling resistance), the density (mass is density times volume) and the PBR look (albedo, roughness, metallic). Per-body state (wetness, wear, heat, char) is advanced after every physics step from what the body met (a puddle, a hot plate) and from the energy it lost by friction, rolling resistance and bounces; one pair of functions turns the state into grip (written to the physics world) and into appearance (darker and glossier when wet, rougher when worn, glowing when hot).

![Eight surfaces dry, wet, worn, hot and burnt](images/material-states-sheet.png)

Rows: felt, rubber, wood, steel, ice, mud, glass, ceramic. Columns: dry, wet, worn, hot, burnt (shaded by the engine's CPU PBR reference).

A wet block slides as far as Coulomb's law says and farther than a dry one; felt crossing a puddle gets wet and slides farther; steel starts at 900 K, glows and cools:

![Four blocks slide: dry wood, wet wood, felt through a puddle, hot steel](images/materials-slide.png)

Glass and ceramic break into shards when the impact impulse passes the surface's threshold. The shards conserve the mass and momentum of the body, the split is deterministic, and the script sees it (`fractures()`):

![A ball set down stays whole; two balls and a plate break](images/materials-fracture.png)

```sh
cargo run --release -p scripted-demos --example material_demo -- --scene sheet
cargo run --release -p scripted-demos --example material_demo -- --scene slide --record slide.trace.ron
cargo run --release -p scripted-demos --example material_demo -- --scene fracture
cargo run --release -p scripted-demos --example material_demo -- --verify slide.trace.ron
```

## Gates (ADR-0093)

Five pictures (scripted pool, scene, slide, fracture, sphere sheet) are compared with goldens and 21 negative controls must each fail the same bound; the window test edits a pool script while the window runs on the software adapter; the traces replay bit for bit with and without the surface state. Details: [scripting-visual-gate.md](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/scripting-visual-gate.md). Every flag, environment variable and script function is in [docs/sdk-usage.md](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/sdk-usage.md).

Limits: Rhai is not hardened against hostile code (budgets and a closed surface stop mistakes and runaway loops); the fracture pattern is fixed (octants of a ball, a grid for a box), without stress propagation; heat does not conduct between bodies; the default 60 Hz physics step makes a ball released a few millimetres above the floor hop slightly higher than it fell; the scripted rule set does not call a foul for hitting the wrong ball first; the window test takes about three minutes.
