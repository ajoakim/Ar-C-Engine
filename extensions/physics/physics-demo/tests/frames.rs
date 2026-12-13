//! PHY-04: the falling-ball frames are deterministic and the ball visibly falls.

use physics_demo::{Image, falling_ball_frames};

/// Mean row of the ball's pixels (red clearly above green and blue; the floor and sky are grey-blue).
fn ball_row(img: &Image) -> f64 {
    let (mut sum, mut n) = (0.0, 0.0);
    for y in 0..img.height {
        for x in 0..img.width {
            let i = ((y * img.width + x) * 3) as usize;
            let [r, g, b] = [img.rgb[i], img.rgb[i + 1], img.rgb[i + 2]].map(i32::from);
            if r > g + 40 && r > b + 40 {
                sum += f64::from(y);
                n += 1.0;
            }
        }
    }
    assert!(n > 100.0, "ball not visible ({n} px)");
    sum / n
}

#[test]
fn ball_moves_down_between_frames_and_rendering_is_deterministic() {
    let a = falling_ball_frames(4, 7, 160, 120);
    assert_eq!(a, falling_ball_frames(4, 7, 160, 120));
    let rows: Vec<f64> = a.iter().map(ball_row).collect();
    assert!(rows.windows(2).all(|w| w[1] > w[0] + 0.5), "{rows:?}");
    // Falling accelerates: successive drops grow.
    assert!(rows[3] - rows[2] > rows[1] - rows[0]);
}

#[test]
fn png_round_trips_through_a_file() {
    let img = Image::sheet(&falling_ball_frames(2, 3, 64, 48), 2);
    let dir = std::env::temp_dir().join("physics_demo_png_test");
    let path = dir.join("s.png");
    img.write_png(&path).unwrap();
    let dec = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap()));
    let mut r = dec.read_info().unwrap();
    let mut buf = vec![0; r.output_buffer_size().unwrap()];
    let info = r.next_frame(&mut buf).unwrap();
    assert_eq!((info.width, info.height), (img.width, img.height));
    assert_eq!(&buf[..img.rgb.len()], &img.rgb[..]);
}

#[test]
fn collision_scene_shows_contacts_ray_and_sweep_and_is_deterministic() {
    let a = physics_demo::collision_scene(240, 150);
    assert_eq!(a, physics_demo::collision_scene(240, 150));
    let count = |want: [u8; 3]| a.rgb.chunks(3).filter(|p| *p == want).count();
    assert!(count([250, 220, 40]) > 20, "contact markers");
    assert!(count([40, 90, 220]) > 20, "ray");
    assert!(count([30, 150, 70]) > 10, "sweep path");
}
