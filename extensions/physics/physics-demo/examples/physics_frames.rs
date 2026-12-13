//! Writes the falling-ball contact sheet and the collision-queries picture: `physics_frames [--out <dir>]`.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = match args.as_slice() {
        [] => "docs/images/physics",
        [flag, dir] if flag == "--out" => dir,
        _ => {
            eprintln!("usage: physics_frames [--out <dir>]");
            std::process::exit(2);
        }
    };
    let frames = physics_demo::falling_ball_frames(6, 7, 320, 240);
    let images = [
        (
            "falling_ball_sheet.png",
            physics_demo::Image::sheet(&frames, 3),
        ),
        (
            "collision_queries.png",
            physics_demo::collision_scene(960, 600),
        ),
    ];
    for (name, image) in images {
        let path = std::path::Path::new(out).join(name);
        if let Err(e) = image.write_png(&path) {
            eprintln!("physics_frames: {e}");
            std::process::exit(1);
        }
        println!("wrote {}", path.display());
    }
}
