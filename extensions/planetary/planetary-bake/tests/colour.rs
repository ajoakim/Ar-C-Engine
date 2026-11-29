//! `bake-colour` tests on synthetic rasters (nothing is downloaded): reprojection accuracy of a
//! smooth colour raster, land/water separation at a coast, determinism, verify and corruption.

use std::path::{Path, PathBuf};

use engine_sdk::DVec3;
use planetary_bake::bake::{BakeOptions, run_bake, tiff_spec};
use planetary_bake::colour_bake::{
    ColourBakeOptions, RgbImage, RgbTileSource, land_water_images, run_bake_colour, water_mask,
};
use planetary_bake::raster::GridExtent;
use planetary_bake::reproject::{dir_to_lat_lon, lat_lon_to_dir};
use planetary_bake::verify::verify_dir;
use planetary_core::{PatchId, vertex_dir};
use planetary_dataset::colour::ColourTileSource;
use planetary_dataset::{COLOUR_INDEX_FILE, COLOUR_PACK_FILE, Dataset, HeightProvider};
use tiff::encoder::{TiffEncoder, colortype::GrayI16, colortype::RGB8};
use tiff::tags::Tag;

struct TempDir(PathBuf);
impl TempDir {
    fn new(name: &str) -> TempDir {
        let p = std::env::temp_dir().join(format!(
            "planetary-bake-colour-test-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).expect("temp dir");
        TempDir(p)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const GLOBE: GridExtent = GridExtent {
    west: -180.0,
    south: -90.0,
    east: 180.0,
    north: 90.0,
};

/// Smooth colour field of latitude and longitude (bytes).
fn smooth(lat: f64, lon: f64) -> [f64; 3] {
    let (la, lo) = (lat.to_radians(), lon.to_radians());
    [
        128.0 + 90.0 * la.cos() * lo.cos(),
        128.0 + 80.0 * la.sin(),
        128.0 - 70.0 * la.cos() * lo.sin(),
    ]
}

fn raster(w: usize, h: usize, f: impl Fn(f64, f64) -> [u8; 3]) -> Vec<u8> {
    let (dx, dy) = (360.0 / w as f64, 180.0 / h as f64);
    let mut out = Vec::with_capacity(w * h * 3);
    for r in 0..h {
        for c in 0..w {
            let lat = 90.0 - (r as f64 + 0.5) * dy;
            let lon = -180.0 + (c as f64 + 0.5) * dx;
            out.extend_from_slice(&f(lat, lon));
        }
    }
    out
}

fn write_rgb_tiff(path: &Path, w: usize, h: usize, data: &[u8]) {
    let file = std::io::BufWriter::new(std::fs::File::create(path).expect("create"));
    let mut enc = TiffEncoder::new(file).expect("encoder");
    let mut img = enc.new_image::<RGB8>(w as u32, h as u32).expect("image");
    img.rows_per_strip(7).expect("rps");
    let (dx, dy) = (360.0 / w as f64, 180.0 / h as f64);
    img.encoder()
        .write_tag(Tag::ModelPixelScaleTag, &[dx, dy, 0.0][..])
        .expect("scale");
    img.encoder()
        .write_tag(
            Tag::ModelTiepointTag,
            &[0.0, 0.0, 0.0, -180.0, 90.0, 0.0][..],
        )
        .expect("tiepoint");
    img.write_data(data).expect("data");
}

/// Height pack: land (+100 m) for longitude >= 0, water (-100 m) west of it.
fn height_pack(dir: &Path, workers: usize) {
    let (w, h) = (180usize, 90usize);
    let (dx, dy) = (360.0 / w as f64, 180.0 / h as f64);
    let mut data = Vec::new();
    for _ in 0..h {
        for c in 0..w {
            let lon = -180.0 + (c as f64 + 0.5) * dx;
            data.push(if lon >= 0.0 { 100i16 } else { -100 });
        }
    }
    let _ = dy;
    let tif = dir.join("heights.tif");
    let file = std::io::BufWriter::new(std::fs::File::create(&tif).expect("create"));
    let mut enc = TiffEncoder::new(file).expect("encoder");
    let mut img = enc.new_image::<GrayI16>(w as u32, h as u32).expect("image");
    img.encoder()
        .write_tag(Tag::ModelPixelScaleTag, &[dx, 180.0 / h as f64, 0.0][..])
        .expect("scale");
    img.encoder()
        .write_tag(
            Tag::ModelTiepointTag,
            &[0.0, 0.0, 0.0, -180.0, 90.0, 0.0][..],
        )
        .expect("tiepoint");
    img.write_data(&data).expect("data");
    drop(enc);
    run_bake(&BakeOptions {
        out: dir.join("pack"),
        sources: vec![tiff_spec(&tif)],
        finest_level: 2,
        tile_intervals: 16,
        workers,
        fill_missing: None,
        hash_sources: false,
        attribution: "synthetic".into(),
        dataset_id: "synthetic".into(),
    })
    .expect("height bake");
}

fn colour_opts(pack: &Path, src: &Path, workers: usize) -> ColourBakeOptions {
    ColourBakeOptions {
        pack: pack.to_path_buf(),
        sources: vec![src.to_path_buf()],
        extent: None,
        finest_level: 2,
        workers,
        hash_source: true,
        dataset_id: "synthetic-colour".into(),
        attribution: "synthetic colour test image".into(),
    }
}

/// Reprojection accuracy: the baked nodes of a smooth global colour raster match the analytic
/// field to within the source cell size, over the whole sphere (poles and the antimeridian
/// included).
#[test]
fn reprojected_nodes_match_a_smooth_analytic_raster() {
    let (w, h) = (720usize, 360usize);
    let data = raster(w, h, |lat, lon| smooth(lat, lon).map(|v| v.round() as u8));
    let image = RgbImage::from_rgb(w, h, GLOBE, data).expect("image");
    let src = RgbTileSource::new(image, 16).expect("source");
    let mut worst = 0.0f64;
    let mut count = 0usize;
    for id in PatchId::level_iter(1) {
        let tile = src.finest_tile(id).expect("tile");
        for j in 0..=16u32 {
            for i in 0..=16u32 {
                let d = vertex_dir(id, 16, i, j);
                let (lat, lon) = dir_to_lat_lon(d.x, d.y, d.z);
                let want = smooth(lat, lon);
                let got = tile.get(i, j);
                for ch in 0..3 {
                    worst = worst.max((f64::from(got[ch]) - want[ch]).abs());
                }
                count += 1;
            }
        }
    }
    assert!(count > 1000);
    // A 0.5 degree raster of a field with 90 levels per radian: bilinear and gamma-2 averaging
    // errors stay within a few levels.
    assert!(worst < 4.0, "worst channel error {worst}");
}

#[test]
fn a_partial_image_is_refused() {
    let data = vec![0u8; 10 * 10 * 3];
    let part = GridExtent {
        west: 0.0,
        south: 0.0,
        east: 10.0,
        north: 10.0,
    };
    let image = RgbImage::from_rgb(10, 10, part, data).expect("image");
    assert!(RgbTileSource::new(image, 16).is_err());
}

/// A coast between a red land half and a blue water half, with the two coast pixels mixed
/// (purple): the land layer must contain no blue and the water layer no red next to the coast.
#[test]
fn land_and_water_layers_do_not_leak_across_a_coast() {
    let t = TempDir::new("leak");
    height_pack(t.path(), 2);
    let (w, h) = (360usize, 180usize);
    let data = raster(w, h, |_, lon| {
        // Pixel width 1 degree; the coast is at lon 0 (land is lon >= 0).
        if lon.abs() < 1.0 {
            [120, 0, 120]
        } else if lon >= 0.0 {
            [200, 40, 30]
        } else {
            [20, 60, 200]
        }
    });
    let tif = t.path().join("colour.tif");
    write_rgb_tiff(&tif, w, h, &data);
    let pack = t.path().join("pack");
    run_bake_colour(&colour_opts(&pack, &tif, 2)).expect("bake colour");
    let ds = Dataset::open(&pack).expect("open");
    let k = ds.colour_levels().expect("colour").1;
    // Just inside land (0.7 degrees east): red, not purple or blue. Just inside water (0.7 west):
    // blue.
    for lat in [-40.0, 0.0, 35.0] {
        let (x, y, z) = lat_lon_to_dir(lat, 0.7);
        let land = ds.colour_at_dir(DVec3::new(x, y, z), k).expect("land");
        assert!(
            land[0] > 150 && land[2] < 80,
            "land layer at lat {lat} is {land:?}"
        );
        let (x, y, z) = lat_lon_to_dir(lat, -0.7);
        let water = ds
            .water_colour_at_dir(DVec3::new(x, y, z), k)
            .expect("water");
        assert!(
            water[2] > 140 && water[0] < 70,
            "water layer at lat {lat} is {water:?}"
        );
    }
    // Far from the coast the layers are the image: red land, blue water.
    let (x, y, z) = lat_lon_to_dir(10.0, 90.0);
    let land = ds.colour_at_dir(DVec3::new(x, y, z), k).expect("land");
    assert!(land[0] > 170 && land[2] < 60, "{land:?}");
    let (x, y, z) = lat_lon_to_dir(10.0, -90.0);
    let water = ds
        .water_colour_at_dir(DVec3::new(x, y, z), k)
        .expect("water");
    assert!(water[2] > 170 && water[0] < 60, "{water:?}");
}

#[test]
fn water_mask_follows_the_height_pack() {
    let t = TempDir::new("mask");
    height_pack(t.path(), 2);
    let (w, h) = (36usize, 18usize);
    let data = raster(w, h, |_, _| [1, 2, 3]);
    let image = RgbImage::from_rgb(w, h, GLOBE, data).expect("image");
    let mask = water_mask(&image, &t.path().join("pack"), 2).expect("mask");
    for r in 0..h {
        for c in 0..w {
            let lon = -180.0 + (c as f64 + 0.5) * 10.0;
            let want = u8::from(lon < 0.0);
            // Pixels within a degree of the coast may go either way (bilinear heights).
            if lon.abs() > 12.0 {
                assert_eq!(mask[r * w + c], want, "row {r} col {c}");
            }
        }
    }
}

#[test]
fn bake_is_identical_at_one_and_four_workers_and_verifies() {
    let t = TempDir::new("det");
    height_pack(t.path(), 1);
    let (w, h) = (180usize, 90usize);
    let data = raster(w, h, |lat, lon| smooth(lat, lon).map(|v| v as u8));
    let tif = t.path().join("colour.tif");
    write_rgb_tiff(&tif, w, h, &data);
    let pack = t.path().join("pack");
    run_bake_colour(&colour_opts(&pack, &tif, 1)).expect("bake 1");
    let a = (
        std::fs::read(pack.join(COLOUR_INDEX_FILE)).expect("idx"),
        std::fs::read(pack.join(COLOUR_PACK_FILE)).expect("pack"),
    );
    let r = verify_dir(&pack).expect("verify");
    let c = r.colour.expect("colour verified");
    assert!(c.tiles > 0 && c.shared_nodes > 0 && c.hashes_checked);
    run_bake_colour(&colour_opts(&pack, &tif, 4)).expect("bake 4");
    let b = (
        std::fs::read(pack.join(COLOUR_INDEX_FILE)).expect("idx"),
        std::fs::read(pack.join(COLOUR_PACK_FILE)).expect("pack"),
    );
    assert_eq!(a, b);
    // The height files are untouched by the colour bake.
    let heights_before = std::fs::read(pack.join("tiles.pack")).expect("heights");
    run_bake_colour(&colour_opts(&pack, &tif, 2)).expect("bake again");
    assert_eq!(
        heights_before,
        std::fs::read(pack.join("tiles.pack")).expect("heights")
    );
    // The attribution line is appended once.
    let attr = std::fs::read_to_string(pack.join("ATTRIBUTION.txt")).expect("attribution");
    assert_eq!(attr.matches("synthetic colour test image").count(), 1);
}

#[test]
fn verify_catches_a_corrupted_colour_pack() {
    let t = TempDir::new("corrupt");
    height_pack(t.path(), 1);
    let (w, h) = (180usize, 90usize);
    let data = raster(w, h, |lat, lon| smooth(lat, lon).map(|v| v as u8));
    let tif = t.path().join("colour.tif");
    write_rgb_tiff(&tif, w, h, &data);
    let pack = t.path().join("pack");
    run_bake_colour(&colour_opts(&pack, &tif, 1)).expect("bake");
    verify_dir(&pack).expect("clean pack verifies");
    let path = pack.join(COLOUR_PACK_FILE);
    let mut bytes = std::fs::read(&path).expect("read");
    let mid = bytes.len() / 2;
    bytes[mid] ^= 0xA5;
    std::fs::write(&path, &bytes).expect("write");
    assert!(verify_dir(&pack).is_err(), "a flipped byte must be caught");
    // With the manifest removed the decode checks still notice truncation.
    std::fs::remove_file(pack.join("colour-manifest.json")).expect("rm manifest");
    bytes.truncate(bytes.len() - 10);
    std::fs::write(&path, &bytes).expect("write");
    assert!(verify_dir(&pack).is_err());
}

#[test]
fn a_height_only_pack_still_verifies() {
    let t = TempDir::new("old");
    height_pack(t.path(), 1);
    let r = verify_dir(&t.path().join("pack")).expect("verify");
    assert!(r.colour.is_none());
    let ds = Dataset::open(&t.path().join("pack")).expect("open");
    assert!(ds.colour().is_none());
}

/// Writes the sub-rectangle `[col0, col0 + w) x [row0, row0 + h)` of a global image as its own
/// georeferenced GeoTIFF.
#[allow(clippy::too_many_arguments)]
fn write_piece(
    path: &Path,
    global: &[u8],
    gw: usize,
    gh: usize,
    row0: usize,
    col0: usize,
    w: usize,
    h: usize,
) {
    let (dx, dy) = (360.0 / gw as f64, 180.0 / gh as f64);
    let mut data = Vec::with_capacity(w * h * 3);
    for r in row0..row0 + h {
        data.extend_from_slice(&global[(r * gw + col0) * 3..(r * gw + col0 + w) * 3]);
    }
    let file = std::io::BufWriter::new(std::fs::File::create(path).expect("create"));
    let mut enc = TiffEncoder::new(file).expect("encoder");
    let mut img = enc.new_image::<RGB8>(w as u32, h as u32).expect("image");
    img.rows_per_strip(5).expect("rps");
    img.encoder()
        .write_tag(Tag::ModelPixelScaleTag, &[dx, dy, 0.0][..])
        .expect("scale");
    img.encoder()
        .write_tag(
            Tag::ModelTiepointTag,
            &[
                0.0,
                0.0,
                0.0,
                -180.0 + col0 as f64 * dx,
                90.0 - row0 as f64 * dy,
                0.0,
            ][..],
        )
        .expect("tiepoint");
    img.write_data(&data).expect("data");
}

/// The streaming bake of a four-piece mosaic equals a whole-image reference: windows with their
/// margin reproduce the global classification and dilation, so the output does not depend on how
/// the source is cut or read. The image is a hash of the pixel, so any window mismatch shows.
#[test]
fn streaming_mosaic_bake_equals_the_in_memory_bake() {
    let t = TempDir::new("stream");
    height_pack(t.path(), 2);
    let (w, h) = (240usize, 120usize);
    let mut data = Vec::with_capacity(w * h * 3);
    for i in 0..w * h {
        let mut x = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xA5A5;
        x ^= x >> 29;
        x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        // Mostly bright with some almost-black and grey pixels so every cleaning rule fires.
        let pick = (x >> 8) % 7;
        let px = match pick {
            0 => [3, 4, 5],
            1 => [90, 95, 100],
            _ => [
                (x >> 16) as u8 | 0x40,
                (x >> 24) as u8 | 0x20,
                (x >> 32) as u8,
            ],
        };
        data.extend_from_slice(&px);
    }
    let pieces = t.path().join("pieces");
    std::fs::create_dir_all(&pieces).expect("dir");
    let mut sources = Vec::new();
    for (name, r0, c0) in [("a1", 0, 0), ("b1", 0, 120), ("a2", 60, 0), ("b2", 60, 120)] {
        let p = pieces.join(format!("{name}.tif"));
        write_piece(&p, &data, w, h, r0, c0, 120, 60);
        sources.push(p);
    }
    let pack = t.path().join("pack");
    let mut o = colour_opts(&pack, &sources[0], 3);
    o.sources = sources;
    run_bake_colour(&o).expect("streaming bake");
    // Reference: whole image, whole-image mask, plain reprojection of each layer.
    let image = RgbImage::from_rgb(w, h, GLOBE, data).expect("image");
    let mask = water_mask(&image, &pack, 2).expect("mask");
    let (land, water) = land_water_images(&image, &mask);
    let land_src = RgbTileSource::new(land, 16).expect("land source");
    let water_src = RgbTileSource::new(water, 16).expect("water source");
    let layer =
        |f: &str, p: &str| planetary_dataset::ColourLayer::open_files(&pack, f, p).expect("layer");
    let land_layer = layer(COLOUR_INDEX_FILE, COLOUR_PACK_FILE);
    let water_layer = layer(
        planetary_dataset::COLOUR_WATER_INDEX_FILE,
        planetary_dataset::COLOUR_WATER_PACK_FILE,
    );
    let mut compared = 0;
    for id in PatchId::level_iter(2) {
        let want_land = land_src.finest_tile(id).expect("ref land");
        let want_water = water_src.finest_tile(id).expect("ref water");
        assert!(
            *land_layer.tile(id).expect("tile") == want_land,
            "land tile {:#x} differs from the whole-image reference",
            id.raw()
        );
        assert!(
            *water_layer.tile(id).expect("tile") == want_water,
            "water tile {:#x} differs from the whole-image reference",
            id.raw()
        );
        compared += 1;
    }
    assert_eq!(compared, 96);
}
