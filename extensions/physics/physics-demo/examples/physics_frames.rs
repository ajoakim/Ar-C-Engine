//! Writes the physics pictures: `physics_frames [--out <dir>] [--frames <n>]`. The falling-ball
//! sheet, the collision-queries picture and the bouncing-balls sequence (`bouncing/frame_NNN.png`
//! plus `bouncing_sheet.png`). With `--live` the bouncing-balls scene opens in a window instead.

fn main() {
    let mut out = "docs/images/physics".to_owned();
    let mut frames = 12_u32;
    let mut live = false;
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        if flag == "--live" {
            live = true;
            continue;
        }
        match (flag.as_str(), args.next()) {
            ("--out", Some(dir)) => out = dir,
            ("--frames", Some(n)) if n.parse::<u32>().is_ok_and(|n| (1..=60).contains(&n)) => {
                frames = n.parse().unwrap_or(frames);
            }
            _ => {
                eprintln!("usage: physics_frames [--out <dir>] [--frames <1..60>] [--live]");
                std::process::exit(2);
            }
        }
    }
    if live {
        let (world, colors) = physics_demo::bouncing_balls_world();
        let cam = physics_demo::live::LiveCamera {
            eye: physics_core::DVec3::new(0.0, 1.7, 5.0),
            target: physics_core::DVec3::new(0.0, 0.8, 0.0),
            tan_half_fov: 0.38,
        };
        if let Err(e) = physics_demo::live::run_window(
            physics_demo::live::LiveContent::Bodies(Box::new(world), colors),
            cam,
        ) {
            eprintln!("physics_frames: {e}");
            std::process::exit(1);
        }
        return;
    }
    let dir = std::path::Path::new(&out);
    let ball_frames = physics_demo::falling_ball_frames(6, 7, 320, 240);
    let bouncing = physics_demo::bouncing_balls_frames(frames, 8, 480, 300);
    let mut images = vec![
        (
            "falling_ball_sheet.png".to_owned(),
            physics_demo::Image::sheet(&ball_frames, 3),
        ),
        (
            "collision_queries.png".to_owned(),
            physics_demo::collision_scene(960, 600),
        ),
        (
            "bouncing_sheet.png".to_owned(),
            physics_demo::Image::sheet(&bouncing, 4.min(frames)),
        ),
    ];
    for (i, f) in bouncing.into_iter().enumerate() {
        images.push((format!("bouncing/frame_{i:03}.png"), f));
    }
    for (name, image) in images {
        let path = dir.join(name);
        if let Err(e) = image.write_png(&path) {
            eprintln!("physics_frames: {e}");
            std::process::exit(1);
        }
        println!("wrote {}", path.display());
    }
}
