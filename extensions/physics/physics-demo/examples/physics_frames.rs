//! Writes the physics pictures: `physics_frames [--out <dir>] [--frames <n>]`. The falling-ball
//! sheet, the collision-queries picture and the bouncing-balls sequence (`bouncing/frame_NNN.png`
//! plus `bouncing_sheet.png`).

fn main() {
    let mut out = "docs/images/physics".to_owned();
    let mut frames = 12_u32;
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        match (flag.as_str(), args.next()) {
            ("--out", Some(dir)) => out = dir,
            ("--frames", Some(n)) if n.parse::<u32>().is_ok_and(|n| (1..=60).contains(&n)) => {
                frames = n.parse().unwrap_or(frames);
            }
            _ => {
                eprintln!("usage: physics_frames [--out <dir>] [--frames <1..60>]");
                std::process::exit(2);
            }
        }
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
