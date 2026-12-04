//! Ice-surface check (plan 14-09, DATA-08): on the real pack the poles and Greenland are the ice
//! surface, not the bedrock. Skipped with a message when `target/earth/gebco-l6s` is absent.

use std::path::PathBuf;

use engine_sdk::DVec3;
use planetary_core::HeightProvider;
use planetary_dataset::Dataset;

/// Earth axes of plan 14-01: polar +Y, longitude 0 at +X, east towards -Z. Trigonometry is fine
/// here: test code is outside the runtime path.
fn dir(lat_deg: f64, lon_deg: f64) -> DVec3 {
    let (la, lo) = (lat_deg.to_radians(), lon_deg.to_radians());
    DVec3::new(la.cos() * lo.cos(), la.sin(), -la.cos() * lo.sin())
}

#[test]
fn real_pack_poles_are_the_ice_surface() {
    let dir_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../target/earth/gebco-l6s");
    let Ok(ds) = Dataset::open(&dir_path) else {
        eprintln!("SKIP real pack: target/earth/gebco-l6s not available; run planetary-bake");
        return;
    };
    let k = ds.max_sample_level();
    for (name, lat, lon, min_m) in [
        ("Dome A", -80.4, 77.5, 3500.0),
        ("South Pole", -90.0, 0.0, 2500.0),
        ("central Greenland", 72.0, -40.0, 2500.0),
        ("Vostok", -77.5, 106.8, 3000.0),
    ] {
        let h = ds.height_at_dir(dir(lat, lon), k).expect("height");
        eprintln!("{name}: {h:.0} m (needs > {min_m})");
        assert!(h > min_m, "{name}: {h} m is not the ice surface");
    }
    if let Ok(a) = std::fs::read_to_string(dir_path.join("ATTRIBUTION.txt")) {
        // The default GEBCO grid is the ice-surface product (sub-ice is a separate download).
        assert!(a.contains("GEBCO"), "attribution does not name GEBCO");
    }
}
