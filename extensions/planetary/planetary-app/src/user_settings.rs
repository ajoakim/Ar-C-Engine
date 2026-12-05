//! The settings file (`planetary_flight.ron`) written by the F1 menu and read at start.
//!
//! Plain std types only (no engine types), so the file format stays independent of the engine.
//! Every field is optional: `None` means "not set, use the default or the command line".

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// File the flight example reads and the menu writes, in the current directory.
pub const USER_SETTINGS_FILE: &str = "planetary_flight.ron";

/// Saved settings. Runtime fields are editable from the menu; the startup fields are hand-edit
/// only (they need a restart, so the menu lists them read-only).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UserSettings {
    pub clouds: Option<bool>,
    /// `low`, `medium` or `high`.
    pub cloud_quality: Option<String>,
    pub atmosphere: Option<bool>,
    pub haze: Option<bool>,
    pub post: Option<bool>,
    pub auto_exposure: Option<bool>,
    pub sun_streaks: Option<bool>,
    pub orbit_detail: Option<bool>,
    pub rt_casters: Option<bool>,
    pub exposure_ev: Option<f32>,
    pub sun_glare: Option<f32>,
    pub sun_size: Option<f32>,
    /// Same tokens as `--sun`.
    pub sun: Option<String>,
    pub lookahead_s: Option<f64>,
    /// Same comma-joined token as `--rt`, for example `shadows,ao,denoise`.
    pub rt: Option<String>,
    // Startup-only values (hand-edited).
    pub dataset: Option<PathBuf>,
    pub topology: Option<String>,
    pub present_mode: Option<String>,
    pub generator: Option<u32>,
    pub relief: Option<f64>,
    pub bathymetry_scale: Option<f64>,
    pub workers: Option<usize>,
}

/// Reads `path`. `Ok(None)` when the file does not exist.
///
/// # Errors
/// A message naming the path when the file cannot be read or parsed.
pub fn load(path: &Path) -> Result<Option<UserSettings>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    ron::from_str(&text)
        .map(Some)
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Writes `s` to `path` through a temporary file and a rename, so a crash never leaves a torn
/// file.
///
/// # Errors
/// A message naming the path when the write or the rename fails.
pub fn save(path: &Path, s: &UserSettings) -> Result<(), String> {
    let text = ron::ser::to_string_pretty(s, ron::ser::PrettyConfig::default())
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Cloud quality token of `--cloud-quality` and the file (`low`, `medium`, `high`).
#[must_use]
pub fn parse_cloud_quality(s: &str) -> Option<engine_sdk::CloudQuality> {
    match s {
        "low" => Some(engine_sdk::CloudQuality::Low),
        "medium" => Some(engine_sdk::CloudQuality::Medium),
        "high" => Some(engine_sdk::CloudQuality::High),
        _ => None,
    }
}

/// Present-mode token of `--present-mode` and the file; `None` for a missing or unknown value.
#[must_use]
pub fn parse_present_mode(v: Option<&str>) -> Option<engine_sdk::PresentModeSetting> {
    engine_sdk::PresentModeSetting::parse(v?).ok()
}

/// True for a valid `--rt` token list: `off`, `none`, `0`, or comma-joined tokens that
/// `RayTracingSettings::apply_token` accepts (`shadows`, `ao`, `reflections`, `all`, `denoise`,
/// `morph_blas`, `shadow_half`, `shadow_rays=<1..16>`, `shadow_km=<km>`). The same parser as the
/// CLI, so the file accepts exactly what `--rt` does; `from_mode` itself ignores unknown tokens.
#[must_use]
pub fn rt_tokens_valid(s: &str) -> bool {
    matches!(s.trim(), "off" | "none" | "0")
        || s.split(',')
            .all(|t| engine_sdk::RayTracingSettings::all().apply_token(t))
}

/// True when the run must be reproducible: the file is neither read nor written.
#[must_use]
pub fn is_reproducible_run(cli: &[String]) -> bool {
    cli.iter().any(|a| {
        matches!(
            a.as_str(),
            "--headless" | "--bench-descent" | "--bench-stream" | "--replay-path"
        )
    })
}

/// Collects file tokens and warnings; the CLI decides what the file may still set.
struct Emit<'a> {
    cli: &'a [String],
    out: Vec<String>,
    warns: Vec<String>,
}

impl Emit<'_> {
    fn has(&self, flags: &[&str]) -> bool {
        self.cli.iter().any(|a| flags.contains(&a.as_str()))
    }

    /// A switch: `emit_when` is the file value that needs the flag (the flag flips the default).
    fn switch(&mut self, v: Option<bool>, emit_when: bool, flag: &str) {
        if v == Some(emit_when) && !self.has(&[flag]) {
            self.out.push(flag.to_string());
        }
    }

    /// A valued flag. `ok` is the same check the CLI parse uses; `over` are CLI flags that win.
    fn value<T: ToString>(
        &mut self,
        name: &str,
        v: Option<T>,
        flag: &str,
        over: &[&str],
        ok: impl Fn(&T) -> bool,
    ) {
        let Some(v) = v else { return };
        if self.has(over) {
            return;
        }
        if ok(&v) {
            self.out.push(flag.to_string());
            self.out.push(v.to_string());
        } else {
            self.warns
                .push(format!("{name}: {} is not valid, ignored", v.to_string()));
        }
    }

    fn drop_with_warning(&mut self, name: &str, why: &str) {
        self.warns.push(format!("{name}: ignored, {why}"));
    }
}

/// Turns file values into the flag tokens a user would have typed, to be placed BEFORE the CLI
/// tokens (the example's parse loop is last-wins, so the CLI beats the file). A value that fails
/// the CLI's own check is dropped with a warning, as is any combination the example rejects
/// (`--dataset` with `--generator`). There is no `--clouds` flag: a file `clouds: Some(true)`
/// emits nothing, and the CLI cannot turn back on what the file turned off.
#[must_use]
pub fn file_args(file: &UserSettings, cli: &[String]) -> (Vec<String>, Vec<String>) {
    let mut e = Emit {
        cli,
        out: Vec::new(),
        warns: Vec::new(),
    };
    e.switch(file.clouds, false, "--no-clouds");
    e.switch(file.atmosphere, false, "--no-atmosphere");
    e.switch(file.haze, false, "--no-haze");
    e.switch(file.post, false, "--no-post");
    e.switch(file.auto_exposure, false, "--no-auto-exposure");
    e.switch(file.orbit_detail, false, "--no-orbit-detail");
    e.switch(file.sun_streaks, true, "--sun-streaks");
    e.switch(file.rt_casters, true, "--rt-casters");
    e.value(
        "cloud_quality",
        file.cloud_quality.clone(),
        "--cloud-quality",
        &["--cloud-quality"],
        |v| parse_cloud_quality(v).is_some(),
    );
    e.value(
        "exposure_ev",
        file.exposure_ev,
        "--exposure",
        &["--exposure"],
        |v| v.is_finite() && v.abs() <= crate::EXPOSURE_EV_MAX,
    );
    e.value(
        "sun_glare",
        file.sun_glare,
        "--sun-glare",
        &["--sun-glare"],
        |v| v.is_finite() && (0.0..=crate::SUN_GLARE_MAX).contains(v),
    );
    e.value(
        "sun_size",
        file.sun_size,
        "--sun-size",
        &["--sun-size"],
        |v| v.is_finite() && (crate::SUN_SIZE_MIN..=crate::SUN_SIZE_MAX).contains(v),
    );
    // `--utc` / `--time-scale` select the real-time sky only while the sun is `auto`.
    e.value(
        "sun",
        file.sun.clone(),
        "--sun",
        &["--sun", "--utc", "--time-scale"],
        |v| crate::SunSetting::parse(v).is_some(),
    );
    e.value(
        "lookahead_s",
        file.lookahead_s,
        "--lookahead",
        &["--lookahead"],
        |v| v.is_finite() && (0.0..=crate::LOOKAHEAD_MAX_S).contains(v),
    );
    if let Some(rt) = file.rt.clone() {
        if e.has(&["--rt"]) {
        } else if rt_tokens_valid(&rt) {
            if !matches!(rt.trim(), "off" | "none" | "0") {
                e.out.extend(["--rt".to_string(), rt]);
            }
        } else {
            e.warns.push(format!("rt: {rt} is not valid, ignored"));
        }
    }
    // The example rejects `--dataset` with `--generator`: the CLI wins, else the dataset wins.
    let file_dataset = file.dataset.is_some();
    // A generated planet (`--planet-seed` / `--archetype`) replaces both the dataset and the generator.
    let gen_cli = e.has(&["--planet-seed", "--archetype"]);
    if file_dataset && gen_cli && !e.has(&["--dataset"]) {
        e.drop_with_warning("dataset", "the command line sets a generated planet");
    } else if file_dataset && e.has(&["--generator"]) && !e.has(&["--dataset"]) {
        e.drop_with_warning("dataset", "the command line sets --generator");
    } else {
        e.value(
            "dataset",
            file.dataset
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned()),
            "--dataset",
            &["--dataset"],
            |_| true,
        );
    }
    if gen_cli && file.generator.is_some() && !e.has(&["--generator"]) {
        e.drop_with_warning("generator", "the command line sets a generated planet");
    } else if (file_dataset || e.has(&["--dataset"]))
        && file.generator.is_some()
        && !e.has(&["--generator"])
    {
        e.drop_with_warning("generator", "a dataset replaces the generator");
    } else {
        e.value(
            "generator",
            file.generator,
            "--generator",
            &["--generator"],
            |v| matches!(v, 1..=3),
        );
    }
    e.value(
        "topology",
        file.topology.clone(),
        "--topology",
        &["--topology"],
        |v| crate::TopologyKind::parse(v).is_some(),
    );
    e.value("relief", file.relief, "--relief", &["--relief"], |v| {
        crate::AppSettings::default().set_relief_scale(*v)
    });
    e.value(
        "bathymetry_scale",
        file.bathymetry_scale,
        "--bathymetry-scale",
        &["--bathymetry-scale"],
        |v| crate::AppSettings::default().set_bathymetry_scale(*v),
    );
    e.value("workers", file.workers, "--workers", &["--workers"], |v| {
        *v >= 1
    });
    e.value(
        "present_mode",
        file.present_mode.clone(),
        "--present-mode",
        &["--present-mode"],
        |v| parse_present_mode(Some(v)).is_some(),
    );
    (e.out, e.warns)
}

/// Result of [`prepare`].
#[derive(Debug, Clone, PartialEq)]
pub struct Prepared {
    /// Arguments to parse: file tokens, then the command line.
    pub args: Vec<String>,
    pub warnings: Vec<String>,
    /// Path and loaded settings when the menu may write the file back; `None` for reproducible
    /// runs and for a file that failed to parse (it is never overwritten).
    pub persist: Option<(PathBuf, UserSettings)>,
}

/// Reads `path` and merges it under `cli` (defaults < file < CLI). Reproducible runs neither read
/// nor write it.
#[must_use]
pub fn prepare(cli: &[String], path: &Path) -> Prepared {
    let mut p = Prepared {
        args: cli.to_vec(),
        warnings: Vec::new(),
        persist: None,
    };
    if is_reproducible_run(cli) {
        return p;
    }
    match load(path) {
        Ok(None) => p.persist = Some((path.to_path_buf(), UserSettings::default())),
        Ok(Some(file)) => {
            let (mut tokens, warns) = file_args(&file, cli);
            tokens.extend(p.args);
            p.args = tokens;
            p.warnings = warns;
            p.persist = Some((path.to_path_buf(), file));
        }
        Err(e) => p.warnings.push(format!("{e} (file left untouched)")),
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("arc-user-settings-{name}"));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn default_round_trips() {
        let text =
            ron::ser::to_string_pretty(&UserSettings::default(), Default::default()).unwrap();
        assert_eq!(
            ron::from_str::<UserSettings>(&text).unwrap(),
            UserSettings::default()
        );
    }

    #[test]
    fn partial_and_unknown_fields_load() {
        let s: UserSettings = ron::from_str("(clouds: Some(false))").unwrap();
        assert_eq!(
            s,
            UserSettings {
                clouds: Some(false),
                ..UserSettings::default()
            }
        );
        let s: UserSettings =
            ron::from_str("(clouds: Some(true), from_the_future: Some(3))").unwrap();
        assert_eq!(s.clouds, Some(true));
    }

    #[test]
    fn malformed_text_is_an_error_naming_the_path() {
        let p = temp_dir("bad").join("bad.ron");
        std::fs::write(&p, "(clouds: Some(").unwrap();
        let e = load(&p).unwrap_err();
        assert!(e.contains("bad.ron"), "{e}");
    }

    #[test]
    fn missing_file_is_none_and_save_round_trips() {
        let d = temp_dir("rt");
        let p = d.join("planetary_flight.ron");
        let _ = std::fs::remove_file(&p);
        assert_eq!(load(&p), Ok(None));
        let s = UserSettings {
            exposure_ev: Some(1.5),
            rt: Some("shadows,ao".into()),
            dataset: Some(PathBuf::from("data/pack")),
            ..UserSettings::default()
        };
        save(&p, &s).unwrap();
        assert_eq!(load(&p).unwrap(), Some(s));
        assert!(
            !d.join("planetary_flight.ron.tmp").exists(),
            "temp file renamed away"
        );
    }

    fn sv(a: &[&str]) -> Vec<String> {
        a.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn reproducible_runs_never_touch_the_file() {
        for f in [
            "--headless",
            "--bench-descent",
            "--bench-stream",
            "--replay-path",
        ] {
            assert!(is_reproducible_run(&sv(&["--no-haze", f])), "{f}");
        }
        assert!(!is_reproducible_run(&sv(&["--no-haze"])));
        let p = temp_dir("repro").join("bad.ron");
        std::fs::write(&p, "(clouds: Some(").unwrap();
        let r = prepare(&sv(&["--headless", "5"]), &p);
        assert_eq!(r.args, sv(&["--headless", "5"]));
        assert!(r.warnings.is_empty() && r.persist.is_none());
    }

    #[test]
    fn prepare_missing_and_malformed() {
        let d = temp_dir("prep");
        let missing = d.join("none.ron");
        let _ = std::fs::remove_file(&missing);
        let r = prepare(&sv(&["--no-haze"]), &missing);
        assert_eq!(r.args, sv(&["--no-haze"]));
        assert_eq!(r.persist, Some((missing, UserSettings::default())));
        let bad = d.join("bad.ron");
        std::fs::write(&bad, "(clouds: Some(").unwrap();
        let r = prepare(&sv(&["--no-haze"]), &bad);
        assert_eq!(r.args, sv(&["--no-haze"]));
        assert_eq!(r.warnings.len(), 1);
        assert!(r.warnings[0].contains("bad.ron"));
        assert!(r.persist.is_none());
        assert_eq!(std::fs::read_to_string(&bad).unwrap(), "(clouds: Some(");
    }

    #[test]
    fn prepare_puts_file_tokens_before_cli() {
        let p = temp_dir("order").join("f.ron");
        std::fs::write(&p, "(clouds: Some(false), exposure_ev: Some(1.0))").unwrap();
        let r = prepare(&sv(&["--sun-streaks"]), &p);
        assert_eq!(
            r.args,
            sv(&["--no-clouds", "--exposure", "1", "--sun-streaks"])
        );
    }

    #[test]
    fn file_tokens_and_cli_precedence() {
        let f = UserSettings {
            clouds: Some(false),
            haze: Some(true),
            sun_streaks: Some(true),
            exposure_ev: Some(1.0),
            rt: Some("shadows,ao".into()),
            sun: Some("follow".into()),
            ..UserSettings::default()
        };
        let (t, w) = file_args(&f, &[]);
        assert!(w.is_empty(), "{w:?}");
        assert_eq!(
            t,
            sv(&[
                "--no-clouds",
                "--sun-streaks",
                "--exposure",
                "1",
                "--sun",
                "follow",
                "--rt",
                "shadows,ao"
            ])
        );
        let (t, _) = file_args(&f, &sv(&["--exposure", "2", "--rt", "all"]));
        assert!(!t.contains(&"--exposure".to_string()) && !t.contains(&"--rt".to_string()));
        for c in [
            sv(&["--utc", "2026-01-01T00:00:00Z"]),
            sv(&["--time-scale", "60"]),
            sv(&["--sun", "utc"]),
        ] {
            let (t, _) = file_args(&f, &c);
            assert!(!t.contains(&"--sun".to_string()), "{c:?}");
        }
    }

    #[test]
    fn bad_values_warn_and_the_rest_applies() {
        let f = UserSettings {
            exposure_ev: Some(99.0),
            sun_glare: Some(f32::NAN),
            sun: Some("moon".into()),
            rt: Some("shadows,shadow".into()),
            cloud_quality: Some("ultra".into()),
            topology: Some("flat".into()),
            present_mode: Some("Fifo".into()),
            generator: Some(7),
            relief: Some(1000.0),
            bathymetry_scale: Some(f64::NAN),
            workers: Some(0),
            lookahead_s: Some(-1.0),
            atmosphere: Some(false),
            ..UserSettings::default()
        };
        let (t, w) = file_args(&f, &[]);
        assert_eq!(t, sv(&["--no-atmosphere"]));
        assert_eq!(w.len(), 12, "{w:?}");
    }

    #[test]
    fn rt_validator_knows_its_tokens() {
        for ok in [
            "off",
            "none",
            "0",
            "shadows",
            "ao,reflections",
            "all,denoise,morph_blas",
            "shadows,shadow_km=30",
            "shadows,shadow_rays=2,shadow_half",
            "shadows, shadow_km=0.5, denoise",
        ] {
            assert!(rt_tokens_valid(ok), "{ok}");
        }
        for bad in [
            "",
            "shadow",
            "shadows,,ao",
            "on",
            "foo",
            "shadows,shadow_rays=0",
            "shadows,shadow_rays=17",
            "shadows,shadow_km=x",
            "shadows,shadow_km=-1",
        ] {
            assert!(!rt_tokens_valid(bad), "{bad}");
        }
        let (t, w) = file_args(
            &UserSettings {
                rt: Some("off".into()),
                ..UserSettings::default()
            },
            &[],
        );
        assert!(t.is_empty() && w.is_empty());
    }

    #[test]
    fn dataset_and_generator_never_collide() {
        let ds = UserSettings {
            dataset: Some(PathBuf::from("pack")),
            ..UserSettings::default()
        };
        let gen3 = UserSettings {
            generator: Some(3),
            ..UserSettings::default()
        };
        // file dataset + CLI --generator: dataset dropped, CLI wins.
        let (t, w) = file_args(&ds, &sv(&["--generator", "2"]));
        assert!(t.is_empty() && w.len() == 1, "{t:?} {w:?}");
        // file generator + CLI --dataset: generator dropped.
        let (t, w) = file_args(&gen3, &sv(&["--dataset", "x"]));
        assert!(t.is_empty() && w.len() == 1, "{t:?} {w:?}");
        // file dataset + file generator: generator dropped, dataset kept.
        let both = UserSettings {
            generator: Some(3),
            ..ds.clone()
        };
        let (t, w) = file_args(&both, &[]);
        assert_eq!(t, sv(&["--dataset", "pack"]));
        assert_eq!(w.len(), 1);
        // CLI --generator alone beats a file generator silently.
        let (t, w) = file_args(&gen3, &sv(&["--generator", "1"]));
        assert!(t.is_empty() && w.is_empty());
    }

    #[test]
    fn generated_planet_flags_drop_file_dataset_and_generator() {
        let both = UserSettings {
            dataset: Some(PathBuf::from("pack")),
            generator: Some(3),
            ..UserSettings::default()
        };
        for flag in [["--planet-seed", "7"], ["--archetype", "ice"]] {
            let (t, w) = file_args(&both, &sv(&flag));
            assert!(t.is_empty(), "{t:?}");
            assert_eq!(w.len(), 2, "{w:?}");
        }
        // CLI flags themselves are never persisted into the emitted tokens.
        let (t, _) = file_args(&UserSettings::default(), &sv(&["--planet-seed", "7"]));
        assert!(t.is_empty());
    }

    #[test]
    fn shared_token_parsers() {
        assert_eq!(parse_present_mode(Some("bogus")), None);
        assert_eq!(parse_present_mode(None), None);
        assert_eq!(parse_present_mode(Some("Fifo")), None);
        assert_eq!(
            parse_present_mode(Some("mailbox")),
            Some(engine_sdk::PresentModeSetting::Mailbox)
        );
        assert!(parse_cloud_quality("high").is_some() && parse_cloud_quality("x").is_none());
    }
}
