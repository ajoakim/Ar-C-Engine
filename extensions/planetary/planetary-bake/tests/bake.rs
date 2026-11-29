//! Bake tool tests on synthetic rasters (no real dataset is read, nothing is downloaded).

use std::path::{Path, PathBuf};

use planetary_bake::bake::{BakeOptions, run_bake, tiff_spec};
use planetary_bake::catalog;
use planetary_bake::fetch::{FetchOutcome, FetchRequest, curl_args, run_fetch};
use planetary_bake::hash::{sha256_hex, verify_file};
use planetary_bake::raster::{GridExtent, Mosaic, NODATA, RawSource, RowSource, TiffSource};
use planetary_bake::reproject::{dir_to_lat_lon, lat_lon_to_dir};
use planetary_bake::verify::verify_dir;
use planetary_core::{PatchId, vertex_dir};
use planetary_dataset::{Dataset, HeightProvider};
use tiff::encoder::{TiffEncoder, colortype::GrayI16};
use tiff::tags::Tag;

struct TempDir(PathBuf);
impl TempDir {
    fn new(name: &str) -> TempDir {
        let p =
            std::env::temp_dir().join(format!("planetary-bake-test-{}-{name}", std::process::id()));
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

/// Smooth analytic field of latitude and longitude in degrees (metres).
fn field(lat: f64, lon: f64) -> f64 {
    let (la, lo) = (lat.to_radians(), lon.to_radians());
    1500.0 * (2.0 * la).sin() * lo.cos() + 600.0 * la.cos() * la.cos() - 300.0
}

fn write_geotiff(
    path: &Path,
    w: usize,
    h: usize,
    e: GridExtent,
    rps: u32,
    f: impl Fn(f64, f64) -> f64,
) {
    let (dx, dy) = ((e.east - e.west) / w as f64, (e.north - e.south) / h as f64);
    let mut data = Vec::with_capacity(w * h);
    for r in 0..h {
        for c in 0..w {
            let lat = e.north - (r as f64 + 0.5) * dy;
            let lon = e.west + (c as f64 + 0.5) * dx;
            data.push(f(lat, lon).round() as i16);
        }
    }
    let file = std::io::BufWriter::new(std::fs::File::create(path).expect("create"));
    let mut enc = TiffEncoder::new(file).expect("encoder");
    let mut img = enc.new_image::<GrayI16>(w as u32, h as u32).expect("image");
    img.rows_per_strip(rps).expect("rps");
    img.encoder()
        .write_tag(Tag::ModelPixelScaleTag, &[dx, dy, 0.0][..])
        .expect("scale");
    img.encoder()
        .write_tag(
            Tag::ModelTiepointTag,
            &[0.0, 0.0, 0.0, e.west, e.north, 0.0][..],
        )
        .expect("tiepoint");
    img.write_data(&data).expect("data");
}

const GLOBE: GridExtent = GridExtent {
    west: -180.0,
    south: -90.0,
    east: 180.0,
    north: 90.0,
};

#[test]
fn geotiff_georeference_and_windowed_strip_reads() {
    let dir = TempDir::new("strips");
    let path = dir.path().join("a.tif");
    let e = GridExtent {
        west: 10.0,
        south: 20.0,
        east: 50.0,
        north: 45.0,
    };
    write_geotiff(&path, 40, 25, e, 7, |la, lo| la * 10.0 + lo);
    let src = TiffSource::open(&path, None).expect("open");
    assert_eq!((src.width(), src.height()), (40, 25));
    let got = src.extent();
    assert!((got.west - 10.0).abs() < 1e-9 && (got.north - 45.0).abs() < 1e-9);
    assert!((got.east - 50.0).abs() < 1e-9 && (got.south - 20.0).abs() < 1e-9);
    let all = src.read_rows(0, 25).expect("rows");
    // A row range crossing strip boundaries equals the same rows of the whole image.
    let part = src.read_rows(5, 19).expect("rows");
    assert_eq!(part, all[5 * 40..19 * 40]);
    // Cell (row 3, col 4): centre lat 45 - 3.5, lon 10 + 4.5.
    let want = ((45.0 - 3.5) * 10.0 + 14.5f64).round() as i16;
    assert_eq!(all[3 * 40 + 4], want);
    // Mosaic windows are sub-rectangles of that image.
    let m = Mosaic::new(vec![Box::new(src)]).expect("mosaic");
    let w = m.read_window(5, 19, 3, 30).expect("window");
    assert_eq!(w.get(7, 9), all[7 * 40 + 9]);
    assert_eq!(w.get(0, 0), NODATA, "outside the window");
    // The override replaces the tags.
    let moved = TiffSource::open(
        &path,
        Some(GridExtent {
            west: 0.0,
            south: 0.0,
            east: 40.0,
            north: 25.0,
        }),
    )
    .expect("open");
    assert_eq!(moved.extent().west, 0.0);
}

#[test]
fn mosaic_joins_aligned_tiles_and_rejects_misaligned() {
    let dir = TempDir::new("mosaic");
    let (pa, pb, pc) = (
        dir.path().join("a.tif"),
        dir.path().join("b.tif"),
        dir.path().join("c.tif"),
    );
    let f = |la: f64, lo: f64| la + 2.0 * lo;
    write_geotiff(
        &pa,
        20,
        10,
        GridExtent {
            west: 0.0,
            south: 0.0,
            east: 20.0,
            north: 10.0,
        },
        4,
        f,
    );
    write_geotiff(
        &pb,
        20,
        10,
        GridExtent {
            west: 20.0,
            south: 0.0,
            east: 40.0,
            north: 10.0,
        },
        4,
        f,
    );
    write_geotiff(
        &pc,
        20,
        10,
        GridExtent {
            west: 20.5,
            south: 0.0,
            east: 40.5,
            north: 10.0,
        },
        4,
        f,
    );
    let sa = Box::new(TiffSource::open(&pa, None).expect("a")) as Box<dyn RowSource>;
    let sb = Box::new(TiffSource::open(&pb, None).expect("b")) as Box<dyn RowSource>;
    let m = Mosaic::new(vec![sa, sb]).expect("mosaic");
    assert_eq!((m.width, m.height), (40, 10));
    let w = m
        .read_window(0, 10, 15, 25)
        .expect("window across the seam");
    assert_eq!(
        f64::from(w.get(2, 16)),
        (10.0 - 2.5 + 2.0 * 16.5f64).round()
    );
    assert_eq!(
        f64::from(w.get(2, 21)),
        (10.0 - 2.5 + 2.0 * 21.5f64).round()
    );
    let sa = Box::new(TiffSource::open(&pa, None).expect("a")) as Box<dyn RowSource>;
    let sc = Box::new(TiffSource::open(&pc, None).expect("c")) as Box<dyn RowSource>;
    assert!(Mosaic::new(vec![sa, sc]).is_err());
}

#[test]
fn raw_grids_are_read_and_size_checked() {
    let dir = TempDir::new("raw");
    let p = dir.path().join("g.i16");
    let vals: Vec<i16> = (0..12).map(|v| v * 100 - 500).collect();
    let bytes: Vec<u8> = vals.iter().flat_map(|v| v.to_le_bytes()).collect();
    std::fs::write(&p, &bytes).expect("write");
    let e = GridExtent {
        west: 0.0,
        south: 0.0,
        east: 4.0,
        north: 3.0,
    };
    let s = RawSource::open(&p, 4, 3, e, false, Some(-500.0)).expect("open");
    let rows = s.read_rows(1, 3).expect("rows");
    assert_eq!(rows, vec![-100, 0, 100, 200, 300, 400, 500, 600]);
    assert_eq!(
        s.read_rows(0, 1).expect("rows")[0],
        NODATA,
        "-500 is the nodata value"
    );
    assert!(RawSource::open(&p, 5, 3, e, false, None).is_err());
}

fn global_opts(out: &Path, src: &Path, workers: usize, level: u8) -> BakeOptions {
    BakeOptions {
        out: out.to_path_buf(),
        sources: vec![tiff_spec(src)],
        finest_level: level,
        tile_intervals: 16,
        workers,
        fill_missing: None,
        hash_sources: true,
        attribution: "synthetic test field".into(),
        dataset_id: "synthetic".into(),
    }
}

fn max_error(ds: &Dataset, cell_deg: f64) -> f64 {
    let mut worst = 0.0f64;
    let k = ds.max_sample_level();
    let finest = k - 4;
    for id in PatchId::level_iter(finest) {
        let tile = ds.tile(id).expect("tile");
        for j in 0..=16u32 {
            for i in 0..=16u32 {
                let d = vertex_dir(id, 16, i, j);
                let (lat, lon) = dir_to_lat_lon(d.x, d.y, d.z);
                let err = (f64::from(tile.get(i, j)) - field(lat, lon)).abs();
                worst = worst.max(err);
            }
        }
    }
    let _ = cell_deg;
    worst
}

#[test]
fn reprojection_of_an_analytic_raster_is_accurate() {
    let dir = TempDir::new("reproject");
    // Source finer than the nodes (area average) and coarser than the nodes (interpolation).
    for (w, h, level, tol) in [(360usize, 180usize, 2u8, 2.0f64), (180, 90, 3, 3.0)] {
        let src = dir.path().join(format!("g{w}.tif"));
        write_geotiff(&src, w, h, GLOBE, 16, field);
        let out = dir.path().join(format!("out{w}"));
        let r = run_bake(&global_opts(&out, &src, 2, level)).expect("bake");
        assert_eq!(
            r.tiles,
            (0..=level).map(|l| 6usize << (2 * l)).sum::<usize>()
        );
        let ds = Dataset::open(&out).expect("open");
        let worst = max_error(&ds, 360.0 / w as f64);
        assert!(
            worst <= tol,
            "{w}x{h} level {level}: max node error {worst} m > {tol} m"
        );
        // The index heights span the field's range.
        let (mut lo, mut hi) = (i16::MAX, i16::MIN);
        for e in ds.index().entries() {
            lo = lo.min(e.min);
            hi = hi.max(e.max);
        }
        assert!(lo < -1500 && hi > 1500, "range {lo}..{hi}");
        assert!(ds.max_sample_level() >= 4);
        let rep = verify_dir(&out).expect("verify");
        assert!(rep.hashes_checked && rep.shared_nodes > 0);
    }
}

#[test]
fn bake_bytes_are_identical_at_one_and_four_workers() {
    let dir = TempDir::new("workers");
    let src = dir.path().join("g.tif");
    write_geotiff(&src, 180, 90, GLOBE, 10, field);
    let (a, b) = (dir.path().join("w1"), dir.path().join("w4"));
    run_bake(&global_opts(&a, &src, 1, 2)).expect("bake 1");
    run_bake(&global_opts(&b, &src, 4, 2)).expect("bake 4");
    for f in ["index.bin", "tiles.pack"] {
        assert_eq!(
            std::fs::read(a.join(f)).expect("a"),
            std::fs::read(b.join(f)).expect("b"),
            "{f}"
        );
    }
    assert!(a.join("manifest.json").exists() && a.join("ATTRIBUTION.txt").exists());
    // Flipping one byte of the pack is caught by verify.
    let mut pack = std::fs::read(b.join("tiles.pack")).expect("pack");
    let n = pack.len() / 2;
    pack[n] ^= 0x55;
    std::fs::write(b.join("tiles.pack"), pack).expect("write");
    assert!(verify_dir(&b).is_err());
}

#[test]
fn missing_source_coverage_is_an_error_unless_filled() {
    let dir = TempDir::new("holes");
    let src = dir.path().join("half.tif");
    write_geotiff(
        &src,
        90,
        90,
        GridExtent {
            west: 0.0,
            south: -90.0,
            east: 180.0,
            north: 90.0,
        },
        8,
        field,
    );
    let mut o = global_opts(&dir.path().join("o1"), &src, 2, 1);
    assert!(run_bake(&o).is_err(), "half a globe must not bake silently");
    o.out = dir.path().join("o2");
    o.fill_missing = Some(-1);
    run_bake(&o).expect("filled bake");
    let ds = Dataset::open(&o.out).expect("open");
    assert!(ds.index().entries().iter().any(|e| e.min == -1));
}

#[test]
fn direction_to_lat_lon_round_trips() {
    for (lat, lon) in [
        (0.0, 0.0),
        (45.0, 90.0),
        (-30.0, -120.0),
        (89.0, 10.0),
        (10.0, 179.5),
    ] {
        let (x, y, z) = lat_lon_to_dir(lat, lon);
        let (la, lo) = dir_to_lat_lon(x, y, z);
        assert!(
            (la - lat).abs() < 1e-9 && (lo - lon).abs() < 1e-9,
            "{lat},{lon} -> {la},{lo}"
        );
    }
    // Pole is +Y, lon 0 is +X, east is -Z.
    let (la, _) = dir_to_lat_lon(0.0, 1.0, 0.0);
    assert!((la - 90.0).abs() < 1e-9);
    let (_, lo) = dir_to_lat_lon(0.0, 0.0, -1.0);
    assert!((lo - 90.0).abs() < 1e-9);
}

#[test]
fn sha256_known_vectors_and_file_verification() {
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    let dir = TempDir::new("sha");
    let p = dir.path().join("f.bin");
    std::fs::write(&p, b"abc").expect("write");
    verify_file(
        &p,
        "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD",
    )
    .expect("match");
    let err = verify_file(&p, "00").expect_err("mismatch");
    assert!(err.to_string().contains("checksum mismatch"));
}

#[test]
fn downloads_need_an_explicit_flag_and_tests_never_start_one() {
    let spec = catalog::find("gebco2026-ice").expect("catalogue");
    assert!(spec.url.starts_with("https://"));
    let dir = TempDir::new("fetch");
    let cache = dir.path().join("cache");
    let req = FetchRequest {
        spec,
        cache_dir: cache.clone(),
        download: false,
        sha256: None,
        exact_size: None,
    };
    match run_fetch(&req).expect("dry run") {
        FetchOutcome::DryRun { text } => {
            assert!(text.contains("Nothing was downloaded"));
            assert!(text.contains("Public domain"));
        }
        other => panic!("expected a dry run, got {other:?}"),
    }
    assert!(
        !cache.exists(),
        "a dry run must not even create the cache directory"
    );
    let args = curl_args(spec.url, &cache.join("x.zip"), true);
    assert!(args.iter().any(|a| a == "--fail") && args.iter().any(|a| a == "--continue-at"));
    assert!(args.iter().any(|a| a == "--retry-all-errors"));
    assert_eq!(args.last().map(String::as_str), Some(spec.url));
    assert!(
        !curl_args(spec.url, &cache.join("x.zip"), false)
            .iter()
            .any(|a| a == "--continue-at")
    );
    // An already present complete file is verified, not re-fetched. A tiny file is only complete
    // for a spec with a tiny lower bound; the real spec would treat it as partial.
    let small: &'static catalog::DatasetSpec = Box::leak(Box::new(catalog::DatasetSpec {
        min_bytes: 3,
        ..*spec
    }));
    std::fs::create_dir_all(&cache).expect("cache");
    std::fs::write(cache.join(spec.file_name), b"abc").expect("file");
    let req = FetchRequest {
        spec: small,
        cache_dir: cache,
        download: true,
        sha256: Some(sha256_hex(b"abc")),
        exact_size: Some(3),
    };
    assert!(matches!(
        run_fetch(&req).expect("present"),
        FetchOutcome::Present { pinned: true, .. }
    ));
}
