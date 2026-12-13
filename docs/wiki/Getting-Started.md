# Getting started

## Toolchain

Install [rustup](https://rustup.rs). The repository pins Rust 1.99.0 in `rust-toolchain.toml`; rustup installs and selects it. Use `--release` for anything you run (debug builds are several times slower) and keep a few GB free for `target/`. Development has been Windows-first; CI runs Linux, macOS and Windows.

```sh
cargo build --workspace
cargo test --workspace --locked
cargo xtask check-deps      # layer and dependency-direction rules
cargo xtask check-canary    # the conventional app must not reach planetary crates
cargo deny check            # licences, bans
```

## Runnable examples

| What | Command |
|------|---------|
| SDK smoke test, a rotating triangle | `cargo run -p engine-sdk --example triangle` |
| Conventional scene | `cargo run --release -p conventional-3d --example basic_scene` |
| Planet, free flight | `cargo run --release -p planetary-app --example planetary_flight` |
| Generated planet | `... planetary_flight -- --planet-seed 7` or `-- --archetype desert --planet-seed 3` |
| Scripted descent with CSV log | `... planetary_flight -- --descent --perf-log flight.csv` |
| Headless smoke run (null backend) | `... planetary_flight -- --headless 30` |
| Material lab, CPU image | `cargo run --release -p conventional-3d --example material_lab -- --sheet extensions/conventional-3d/assets/sheets/reference.sheet.ron --out target/lab.png` |
| Material lab, GPU pass | the same with `--gpu` |
| Material lab, window | `... material_lab -- --live --sheet extensions/conventional-3d/assets/sheets/reference.sheet.ron` |
| Physics sheets | `cargo run --release -p physics-demo --example physics_frames -- --out target/physics` (`--live` for a window) |
| Pool pictures | `cargo run --release -p physics-demo --example pool_demo -- --scene break --out target/pool` |
| Pool window | `... pool_demo -- --scene break --live` |
| Pool with a cue | `... pool_demo -- --scene break --aim --save-session session.replay.ron` |
| Verify a trace | `... pool_demo -- --verify session.replay.ron` |

All flags, the `App` trait, headless runs, the settings menu (F1) and the diagnostics overlay (F3, build with `--features debug-overlay`) are documented in [docs/sdk-usage.md](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/sdk-usage.md). The planetary flag list and CSV columns are in the [planetary-app README](https://github.com/ajoakim/Ar-C-Engine/blob/master/extensions/planetary/planetary-app/README.md).

## Writing an application

An application implements `engine_sdk::App` (`setup`, `input`, `update`, optional per-frame `gpu_frame`) and calls `run_app`. The same app runs in a window or headless on the null backend through `Runtime`. The conventional extension (`extensions/conventional-3d`) is the smallest worked example. See [Architecture](Architecture) for what each crate does.
