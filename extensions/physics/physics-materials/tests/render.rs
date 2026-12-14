//! MAT-02: the picture follows the state. Spheres shaded with the engine's CPU PBR reference.

use physics_materials::{SurfaceLibrary, SurfaceState, Swatch, render_spheres};

fn swatch(name: &str, st: SurfaceState) -> Swatch {
    let lib = SurfaceLibrary::starter();
    Swatch {
        look: lib.surfaces[lib.index(name).unwrap()].look(&st),
    }
}

/// Mean of `channel` over the sphere in cell `i` of a one-row sheet of `n` cells.
fn mean(rgb: &[u8], w: u32, cell: u32, i: u32, channel: usize) -> f64 {
    let (mut sum, mut count) = (0.0, 0.0);
    for y in cell / 4..3 * cell / 4 {
        for x in i * cell + cell / 4..i * cell + 3 * cell / 4 {
            sum += f64::from(rgb[((y * w + x) * 3) as usize + channel]);
            count += 1.0;
        }
    }
    sum / count
}

#[test]
fn wet_felt_is_darker_and_hot_steel_is_red() {
    let dry = SurfaceState::default();
    let sheet = [
        swatch("felt", dry),
        swatch(
            "felt",
            SurfaceState {
                wetness: 1.0,
                ..dry
            },
        ),
        swatch("steel", dry),
        swatch("steel", SurfaceState { heat: 900.0, ..dry }),
    ];
    let (w, h, rgb) = render_spheres(&sheet, 4, 64);
    assert_eq!((w, h, rgb.len()), (256, 64, 256 * 64 * 3));
    let lum = |i| mean(&rgb, w, 64, i, 1);
    assert!(lum(1) < 0.9 * lum(0), "wet {} dry {}", lum(1), lum(0));
    let (cold_r, hot_r, hot_g) = (
        mean(&rgb, w, 64, 2, 0),
        mean(&rgb, w, 64, 3, 0),
        mean(&rgb, w, 64, 3, 1),
    );
    assert!(
        hot_r > cold_r + 30.0 && hot_r > hot_g + 20.0,
        "cold {cold_r} hot {hot_r}/{hot_g}"
    );
    // The same input gives the same picture.
    assert_eq!(render_spheres(&sheet, 4, 64).2, rgb);
}
