//! The F1 settings menu of the flight: the items, the mapping of a changed item onto the app's
//! fields, and the menu key handling. Everything here is egui-free (the items are plain data from
//! the SDK), so it is built and tested in the default build; only the two `App` hooks that hand
//! the items to the SDK sit behind the `debug-overlay` feature.

use engine_sdk::{
    CloudQuality, InputEvent, KeyCode, RayTracingSettings, SettingItem, SettingValue,
};

use crate::user_settings::{self, UserSettings};
use crate::{
    DEFAULT_DAY_MINUTES, EXPOSURE_EV_MAX, LOOKAHEAD_MAX_S, PlanetaryApp, SUN_GLARE_MAX,
    SUN_SIZE_MAX, SUN_SIZE_MIN, SunRun, lookahead::LookaheadParams, rt_culling,
};

const QUALITIES: &[&str] = &["low", "medium", "high"];
const SUNS: &[&str] = &["configured", "follow", "day cycle", "real time"];
const RESTART: Option<&str> = Some("restart needed");
/// RT shadow cost choices (quick 261205-clm): resolution, rays per pixel, distance cap in metres.
const SHADOW_RES: &[&str] = &["full", "half"];
const SHADOW_RAYS: &[&str] = &["4", "2", "1"];
const SHADOW_RAY_COUNTS: [u32; 3] = [4, 2, 1];
const SHADOW_DIST: &[&str] = &["unlimited", "100 km", "30 km", "10 km"];
const SHADOW_DIST_M: [f32; 4] = [0.0, 100_000.0, 30_000.0, 10_000.0];

/// Read-only startup values the menu lists (the present mode is added at setup).
pub(crate) fn startup_lines(s: &crate::AppSettings) -> Vec<(&'static str, String)> {
    vec![
        (
            "dataset",
            s.dataset_dir
                .as_ref()
                .map_or_else(|| "procedural".to_string(), |d| d.display().to_string()),
        ),
        ("topology", s.topology.name().to_string()),
        (
            "generator",
            format!("v{}", s.terrain.terrain.generator_version),
        ),
        ("relief scale", s.terrain.terrain.relief_scale.to_string()),
        (
            "bathymetry scale",
            s.terrain.terrain.bathymetry_scale.to_string(),
        ),
        ("workers", s.terrain.workers.to_string()),
        (
            "RT device",
            if s.rt_device { "on" } else { "off (ARC_RT=1)" }.to_string(),
        ),
    ]
}

/// The `--rt` token of a combination, `None` when no effect is on. Every field that differs from
/// the default is written, so a menu edit keeps what the file or the CLI set.
fn rt_token(rt: Option<RayTracingSettings>) -> Option<String> {
    let r = rt.filter(RayTracingSettings::any)?;
    let parts = [
        (r.shadows, "shadows"),
        (r.ambient_occlusion, "ao"),
        (r.reflections, "reflections"),
        (r.denoise, "denoise"),
        (r.morph_blas, "morph_blas"),
        (r.shadow_half, "shadow_half"),
    ];
    let mut out: Vec<String> = parts
        .iter()
        .filter(|(on, _)| *on)
        .map(|(_, n)| (*n).to_string())
        .collect();
    if r.shadow_samples != RayTracingSettings::all().shadow_samples {
        out.push(format!("shadow_rays={}", r.shadow_samples));
    }
    if r.shadow_max_m > 0.0 {
        out.push(format!("shadow_km={}", r.shadow_max_m / 1000.0));
    }
    Some(out.join(","))
}

fn value_of<'a>(items: &'a [SettingItem], id: &str) -> Option<&'a SettingValue> {
    items.iter().find(|i| i.id == id).map(|i| &i.value)
}

fn bool_row(
    id: &'static str,
    label: &'static str,
    on: bool,
    off: Option<&'static str>,
) -> SettingItem {
    SettingItem {
        id,
        label,
        value: SettingValue::Bool(on),
        disabled: off,
    }
}

fn slider_row(
    id: &'static str,
    label: &'static str,
    value: f32,
    (min, max): (f32, f32),
    off: Option<&'static str>,
) -> SettingItem {
    SettingItem {
        id,
        label,
        value: SettingValue::Slider { value, min, max },
        disabled: off,
    }
}

impl PlanetaryApp {
    /// The menu rows for the current state: runtime settings first, then the startup values.
    #[must_use]
    pub fn settings_items(&self) -> Vec<SettingItem> {
        let post_on = self.post.is_some();
        let needs_post = (!post_on).then_some("needs post");
        let airless = self.generated_airless.then_some("airless world");
        let no_clouds = self.generated_desert.is_some().then_some("no clouds");
        let sky_off = airless
            .or(no_clouds)
            .or_else(|| (!(post_on && self.atmosphere)).then_some("needs post and atmosphere"));
        let rt_off = if !self.rt_device {
            Some("needs ARC_RT=1")
        } else {
            needs_post
        };
        let rt = self.post_cfg.ray_tracing;
        let flag = |f: fn(&RayTracingSettings) -> bool| rt.as_ref().is_some_and(f);
        let shadow_off = rt_off.or_else(|| (!flag(|r| r.shadows)).then_some("needs RT shadows"));
        let choice = |id, label, options, selected| SettingItem {
            id,
            label,
            value: SettingValue::Choice { options, selected },
            disabled: shadow_off,
        };
        let (rays, dist) = rt.map_or((0, 0), |r| {
            (
                SHADOW_RAY_COUNTS
                    .iter()
                    .position(|n| *n == r.shadow_samples)
                    .unwrap_or(0),
                SHADOW_DIST_M
                    .iter()
                    .position(|m| *m == r.shadow_max_m)
                    .unwrap_or(0),
            )
        });
        let quality = QUALITIES
            .iter()
            .position(|q| *q == quality_name(self.clouds_cfg.quality))
            .unwrap_or(1);
        let mut items = vec![
            bool_row("post", "HDR post chain", post_on, None),
            bool_row("atmosphere", "Atmosphere", self.atmosphere, airless),
            bool_row("haze", "Haze", self.haze, airless),
            bool_row("clouds", "Clouds", self.clouds.is_some(), sky_off),
            SettingItem {
                id: "cloud_quality",
                label: "Cloud quality",
                value: SettingValue::Choice {
                    options: QUALITIES,
                    selected: quality,
                },
                disabled: sky_off,
            },
            slider_row(
                "exposure_ev",
                "Exposure (stops)",
                self.post_cfg.exposure_ev,
                (-EXPOSURE_EV_MAX, EXPOSURE_EV_MAX),
                needs_post,
            ),
            bool_row(
                "auto_exposure",
                "Auto exposure",
                self.post_cfg.auto_exposure.is_some(),
                needs_post,
            ),
            slider_row(
                "sun_glare",
                "Sun glare",
                self.post_cfg.sun_glare,
                (0.0, SUN_GLARE_MAX),
                needs_post,
            ),
            slider_row(
                "sun_size",
                "Sun size",
                self.post_cfg.sun_size,
                (SUN_SIZE_MIN, SUN_SIZE_MAX),
                needs_post,
            ),
            bool_row(
                "sun_streaks",
                "Sun streaks",
                self.post_cfg.sun_streaks,
                needs_post,
            ),
            SettingItem {
                id: "sun",
                label: "Sun",
                value: SettingValue::Choice {
                    options: SUNS,
                    selected: self.sun_choice,
                },
                disabled: None,
            },
            bool_row(
                "orbit_detail",
                "Orbit detail",
                self.orbit_detail,
                self.dataset.is_none().then_some("needs --dataset"),
            ),
            slider_row(
                "lookahead_s",
                "Lookahead (s)",
                self.lookahead_s as f32,
                (0.0, LOOKAHEAD_MAX_S as f32),
                None,
            ),
            bool_row("rt_shadows", "RT shadows", flag(|r| r.shadows), rt_off),
            choice(
                "rt_shadow_res",
                "RT shadow resolution",
                SHADOW_RES,
                usize::from(flag(|r| r.shadow_half)),
            ),
            choice("rt_shadow_rays", "RT shadow rays", SHADOW_RAYS, rays),
            choice("rt_shadow_dist", "RT shadow distance", SHADOW_DIST, dist),
            bool_row(
                "rt_ao",
                "RT ambient occlusion",
                flag(|r| r.ambient_occlusion),
                rt_off,
            ),
            bool_row(
                "rt_reflections",
                "RT reflections",
                flag(|r| r.reflections),
                rt_off,
            ),
            bool_row(
                "rt_denoise",
                "RT denoise",
                flag(|r| r.denoise),
                rt_off.or_else(|| rt.is_none().then_some("needs an RT effect")),
            ),
            bool_row(
                "rt_casters",
                "RT off-screen casters",
                self.rt_casters_cfg,
                rt_off,
            ),
        ];
        items.extend(self.startup_lines.iter().map(|(label, text)| SettingItem {
            id: label,
            label,
            value: SettingValue::Label(text.clone()),
            disabled: RESTART,
        }));
        items
    }

    /// Applies the items named by `changed` (values read from `items`) to the app and, with a
    /// settings file, records them for saving.
    pub fn apply_settings(&mut self, items: &[SettingItem], changed: &[&'static str]) {
        for &id in changed {
            let Some(value) = value_of(items, id) else {
                continue;
            };
            self.apply_one(id, value);
        }
    }

    fn apply_one(&mut self, id: &'static str, value: &SettingValue) {
        let on = matches!(value, SettingValue::Bool(true));
        let num = match *value {
            SettingValue::Slider { value, .. } if value.is_finite() => value,
            _ => 0.0,
        };
        match id {
            "post" => {
                self.post = on.then(|| self.post_cfg.clone());
                self.touch(|u| u.post = Some(on));
            }
            "atmosphere" => {
                self.atmosphere = on;
                self.touch(|u| u.atmosphere = Some(on));
            }
            "haze" => {
                self.haze = on;
                self.touch(|u| u.haze = Some(on));
            }
            "clouds" => {
                self.clouds = on.then(|| self.clouds_cfg.clone());
                self.touch(|u| u.clouds = Some(on));
            }
            "cloud_quality" => {
                let SettingValue::Choice { selected, .. } = *value else {
                    return;
                };
                let name = QUALITIES[selected.min(QUALITIES.len() - 1)];
                let q = parse_quality(name);
                self.clouds_cfg.quality = q;
                if let Some(c) = &mut self.clouds {
                    c.quality = q;
                }
                self.touch(|u| u.cloud_quality = Some(name.to_string()));
            }
            "exposure_ev" => {
                let v = num.clamp(-EXPOSURE_EV_MAX, EXPOSURE_EV_MAX);
                self.edit_post(|p| p.exposure_ev = v);
                self.touch(|u| u.exposure_ev = Some(v));
            }
            "auto_exposure" => {
                self.edit_post(|p| p.auto_exposure = on.then(engine_sdk::AutoExposure::earth_like));
                self.touch(|u| u.auto_exposure = Some(on));
            }
            "sun_glare" => {
                let v = num.clamp(0.0, SUN_GLARE_MAX);
                self.edit_post(|p| p.sun_glare = v);
                self.touch(|u| u.sun_glare = Some(v));
            }
            "sun_size" => {
                let v = num.clamp(SUN_SIZE_MIN, SUN_SIZE_MAX);
                self.edit_post(|p| p.sun_size = v);
                self.touch(|u| u.sun_size = Some(v));
            }
            "sun_streaks" => {
                self.edit_post(|p| p.sun_streaks = on);
                self.touch(|u| u.sun_streaks = Some(on));
            }
            "sun" => {
                let SettingValue::Choice { selected, .. } = *value else {
                    return;
                };
                self.set_sun_choice(selected);
            }
            "orbit_detail" => {
                self.orbit_detail = on && self.dataset.is_some();
                self.touch(|u| u.orbit_detail = Some(on));
            }
            "lookahead_s" => {
                let v = f64::from(num).clamp(0.0, LOOKAHEAD_MAX_S);
                self.lookahead = LookaheadParams::with_horizon(v);
                self.lookahead_s = v;
                // The tracker holds no history while off; a stale pose would predict a jump.
                self.motion.reset();
                self.touch(|u| u.lookahead_s = Some(v));
            }
            "rt_shadows" => self.edit_rt(|r| r.shadows = on),
            "rt_ao" => self.edit_rt(|r| r.ambient_occlusion = on),
            "rt_reflections" => self.edit_rt(|r| r.reflections = on),
            "rt_denoise" => self.edit_rt(|r| r.denoise = on),
            "rt_shadow_res" | "rt_shadow_rays" | "rt_shadow_dist" => {
                let SettingValue::Choice { selected, .. } = *value else {
                    return;
                };
                match id {
                    "rt_shadow_res" => self.edit_rt(|r| r.shadow_half = selected == 1),
                    "rt_shadow_rays" => {
                        let n = SHADOW_RAY_COUNTS[selected.min(SHADOW_RAY_COUNTS.len() - 1)];
                        self.edit_rt(|r| r.shadow_samples = n);
                    }
                    _ => {
                        let m = SHADOW_DIST_M[selected.min(SHADOW_DIST_M.len() - 1)];
                        self.edit_rt(|r| r.shadow_max_m = m);
                    }
                }
            }
            "rt_casters" => {
                self.rt_casters_cfg = on;
                self.refresh_rt();
                self.touch(|u| u.rt_casters = Some(on));
            }
            _ => {}
        }
    }

    /// Runs `f` on the post template and on the live settings.
    fn edit_post(&mut self, f: impl Fn(&mut engine_sdk::PostSettings)) {
        f(&mut self.post_cfg);
        if let Some(p) = &mut self.post {
            f(p);
        }
    }

    /// Edits the RT combination (all effects off gives `None`), then recomputes culling and the
    /// caster selection and records the new token.
    fn edit_rt(&mut self, f: impl FnOnce(&mut RayTracingSettings)) {
        let mut r = self
            .post_cfg
            .ray_tracing
            .unwrap_or_else(|| RayTracingSettings {
                shadows: false,
                ambient_occlusion: false,
                reflections: false,
                ..RayTracingSettings::all()
            });
        f(&mut r);
        self.post_cfg.ray_tracing = r.any().then_some(r);
        self.refresh_rt();
        let token = rt_token(self.post_cfg.ray_tracing);
        self.touch(|u| u.rt = token);
    }

    /// Pushes the RT template to the live settings and re-derives culling and casters, the same
    /// rule the constructor uses.
    fn refresh_rt(&mut self) {
        let rt = self.post_cfg.ray_tracing;
        let (culling, casters) =
            rt_culling(self.culling_cfg, rt, self.rt_casters_cfg, self.rt_device);
        self.frustum_culling = culling;
        self.rt_casters = casters;
        if let Some(p) = &mut self.post {
            p.ray_tracing = rt;
        }
    }

    fn set_sun_choice(&mut self, choice: usize) {
        let choice = choice.min(SUNS.len() - 1);
        self.sun_choice = choice;
        let cycle_minutes = match self.sun_cfg {
            SunRun::Cycle { day_minutes } => day_minutes,
            _ => DEFAULT_DAY_MINUTES,
        };
        let (run, token) = match choice {
            1 => (SunRun::Follow, Some("follow".to_string())),
            2 => (
                SunRun::Cycle {
                    day_minutes: cycle_minutes,
                },
                Some(format!("cycle:{cycle_minutes}")),
            ),
            3 => (
                SunRun::Utc {
                    start_unix: self.utc_cfg.0,
                    scale: self.utc_cfg.1,
                },
                Some("utc".to_string()),
            ),
            _ => (self.sun_cfg, self.sun_file_orig.clone()),
        };
        self.sun_run = run;
        self.touch(|u| u.sun = token);
    }

    /// Runs `f` on the held settings file content and marks it changed; no-op without one.
    fn touch(&mut self, f: impl FnOnce(&mut UserSettings)) {
        if let Some((_, u, dirty)) = &mut self.user {
            f(u);
            *dirty = true;
        }
    }

    /// Writes the settings file when the menu changed it; prints one line, warns on failure.
    pub(crate) fn save_user_settings(&mut self) {
        let Some((path, u, dirty)) = &mut self.user else {
            return;
        };
        if !*dirty {
            return;
        }
        *dirty = false;
        match user_settings::save(path, u) {
            Ok(()) => println!("settings saved to {}", path.display()),
            Err(e) => {
                eprintln!("settings: cannot save {e}");
                engine_sdk::tracing::warn!(error = %e, "settings save failed");
            }
        }
    }

    /// F1 toggles the menu and Esc closes it (saving on every close); true when the key is
    /// handled here and must not reach the flight.
    pub(crate) fn menu_key(&mut self, event: &InputEvent) -> bool {
        let InputEvent::KeyPressed { key, repeat } = *event else {
            return false;
        };
        match key {
            KeyCode::F1 => {
                if !repeat {
                    self.toggle_menu();
                }
                true
            }
            KeyCode::Escape if self.menu_open => {
                self.menu_open = false;
                self.save_user_settings();
                true
            }
            _ => false,
        }
    }

    #[cfg(feature = "debug-overlay")]
    fn toggle_menu(&mut self) {
        self.menu_open = !self.menu_open;
        if !self.menu_open {
            self.save_user_settings();
        }
    }

    #[cfg(not(feature = "debug-overlay"))]
    fn toggle_menu(&mut self) {
        static HINT: std::sync::Once = std::sync::Once::new();
        HINT.call_once(|| println!("settings menu needs --features debug-overlay"));
    }
}

fn quality_name(q: CloudQuality) -> &'static str {
    match q {
        CloudQuality::Low => "low",
        CloudQuality::Medium => "medium",
        CloudQuality::High => "high",
    }
}

fn parse_quality(name: &str) -> CloudQuality {
    match name {
        "low" => CloudQuality::Low,
        "high" => CloudQuality::High,
        _ => CloudQuality::Medium,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AppSettings, SunSetting};

    fn app(s: AppSettings) -> PlanetaryApp {
        PlanetaryApp::new(s).expect("app")
    }

    fn with(app: &mut PlanetaryApp, id: &'static str, v: SettingValue) {
        let mut items = app.settings_items();
        items.iter_mut().find(|i| i.id == id).expect(id).value = v;
        app.apply_settings(&items, &[id]);
    }

    fn row(app: &PlanetaryApp, id: &str) -> SettingItem {
        app.settings_items()
            .into_iter()
            .find(|i| i.id == id)
            .expect(id)
    }

    fn post_settings() -> AppSettings {
        AppSettings {
            post: true,
            ..AppSettings::default()
        }
    }

    #[test]
    fn items_mirror_the_app_fields() {
        let a = app(post_settings());
        assert_eq!(row(&a, "post").value, SettingValue::Bool(true));
        assert_eq!(row(&a, "clouds").value, SettingValue::Bool(true));
        assert_eq!(
            row(&a, "exposure_ev").value,
            SettingValue::Slider {
                value: -0.7,
                min: -12.0,
                max: 12.0
            }
        );
        assert_eq!(
            row(&a, "cloud_quality").value,
            SettingValue::Choice {
                options: QUALITIES,
                selected: 1
            }
        );
        let ids: Vec<_> = a.settings_items().iter().map(|i| i.id).collect();
        for id in [
            "atmosphere",
            "haze",
            "auto_exposure",
            "sun_glare",
            "sun_size",
            "sun_streaks",
            "sun",
            "orbit_detail",
            "lookahead_s",
            "rt_shadows",
            "rt_shadow_res",
            "rt_shadow_rays",
            "rt_shadow_dist",
            "rt_ao",
            "rt_reflections",
            "rt_denoise",
            "rt_casters",
        ] {
            assert!(ids.contains(&id), "{id}");
        }
    }

    #[test]
    fn clouds_off_then_on_restores_the_template() {
        let mut a = app(post_settings());
        with(
            &mut a,
            "cloud_quality",
            SettingValue::Choice {
                options: QUALITIES,
                selected: 2,
            },
        );
        assert_eq!(a.clouds.as_ref().unwrap().quality, CloudQuality::High);
        with(&mut a, "clouds", SettingValue::Bool(false));
        assert!(a.clouds.is_none());
        with(&mut a, "clouds", SettingValue::Bool(true));
        assert_eq!(a.clouds.as_ref().unwrap().quality, CloudQuality::High);
    }

    #[test]
    fn post_off_then_on_restores_its_settings() {
        let mut a = app(post_settings());
        let slider = |v| SettingValue::Slider {
            value: v,
            min: -12.0,
            max: 12.0,
        };
        with(&mut a, "exposure_ev", slider(2.0));
        assert_eq!(a.post.as_ref().unwrap().exposure_ev, 2.0);
        assert_eq!(a.post_cfg.exposure_ev, 2.0);
        with(
            &mut a,
            "sun_glare",
            SettingValue::Slider {
                value: 3.0,
                min: 0.0,
                max: 8.0,
            },
        );
        with(
            &mut a,
            "sun_size",
            SettingValue::Slider {
                value: 2.0,
                min: 0.1,
                max: 16.0,
            },
        );
        with(&mut a, "sun_streaks", SettingValue::Bool(true));
        with(&mut a, "auto_exposure", SettingValue::Bool(false));
        with(&mut a, "post", SettingValue::Bool(false));
        assert!(a.post.is_none());
        with(&mut a, "post", SettingValue::Bool(true));
        let p = a.post.as_ref().unwrap();
        assert_eq!((p.exposure_ev, p.sun_glare, p.sun_size), (2.0, 3.0, 2.0));
        assert!(p.sun_streaks && p.auto_exposure.is_none());
    }

    #[test]
    fn sun_choices_map_to_runs() {
        let mut a = app(AppSettings {
            sun: SunSetting::Fixed(engine_sdk::Vec3::new(0.0, -1.0, 0.0)),
            utc_start: Some(1.0e9),
            time_scale: 60.0,
            ..AppSettings::default()
        });
        let choice = |i| SettingValue::Choice {
            options: SUNS,
            selected: i,
        };
        with(&mut a, "sun", choice(1));
        assert_eq!(a.sun_run, SunRun::Follow);
        with(&mut a, "sun", choice(2));
        assert_eq!(
            a.sun_run,
            SunRun::Cycle {
                day_minutes: DEFAULT_DAY_MINUTES
            }
        );
        with(&mut a, "sun", choice(3));
        assert_eq!(
            a.sun_run,
            SunRun::Utc {
                start_unix: 1.0e9,
                scale: 60.0
            }
        );
        with(&mut a, "sun", choice(0));
        assert_eq!(a.sun_run, a.sun_cfg);
        // Default start instant without --utc.
        let mut a = app(AppSettings::default());
        with(&mut a, "sun", choice(3));
        assert_eq!(
            a.sun_run,
            SunRun::Utc {
                start_unix: crate::DEFAULT_UTC_START,
                scale: 1.0
            }
        );
    }

    #[test]
    fn lookahead_slider_matches_the_example_params() {
        let mut a = app(AppSettings::default());
        let s = |v| SettingValue::Slider {
            value: v,
            min: 0.0,
            max: 10.0,
        };
        with(&mut a, "lookahead_s", s(3.0));
        assert_eq!(a.lookahead, LookaheadParams::with_horizon(3.0));
        assert_eq!(a.lookahead.base_horizon_s, 1.5);
        with(&mut a, "lookahead_s", s(0.0));
        assert_eq!(a.lookahead, LookaheadParams::off());
    }

    #[test]
    fn rt_items_need_the_device_and_follow_the_culling_rule() {
        let a = app(post_settings());
        assert_eq!(row(&a, "rt_shadows").disabled, Some("needs ARC_RT=1"));
        for id in ["rt_shadow_res", "rt_shadow_rays", "rt_shadow_dist"] {
            assert_eq!(row(&a, id).disabled, Some("needs ARC_RT=1"), "{id}");
        }
        let mut s = post_settings();
        s.set_ray_tracing(None, false, true);
        let mut a = app(s);
        assert_eq!(row(&a, "rt_shadows").disabled, None);
        assert_eq!(row(&a, "rt_denoise").disabled, Some("needs an RT effect"));
        assert_eq!(row(&a, "rt_shadow_res").disabled, Some("needs RT shadows"));
        let on = SettingValue::Bool(true);
        with(&mut a, "rt_shadows", on.clone());
        assert_eq!(row(&a, "rt_shadow_res").disabled, None);
        assert!(!a.frustum_culling, "RT without casters turns culling off");
        assert!(
            a.post
                .as_ref()
                .unwrap()
                .ray_tracing
                .is_some_and(|r| r.shadows)
        );
        with(&mut a, "rt_casters", on);
        assert!(a.frustum_culling && a.rt_casters);
        with(&mut a, "rt_casters", SettingValue::Bool(false));
        with(&mut a, "rt_shadows", SettingValue::Bool(false));
        assert!(a.frustum_culling && !a.rt_casters);
        assert!(a.post.as_ref().unwrap().ray_tracing.is_none());
    }

    #[test]
    fn disabled_reasons() {
        let a = app(AppSettings::default());
        assert_eq!(row(&a, "exposure_ev").disabled, Some("needs post"));
        assert_eq!(
            row(&a, "clouds").disabled,
            Some("needs post and atmosphere")
        );
        assert_eq!(row(&a, "orbit_detail").disabled, Some("needs --dataset"));
        assert_eq!(row(&a, "dataset").disabled, Some("restart needed"));
        assert_eq!(row(&a, "post").disabled, None);
        for id in [
            "topology",
            "generator",
            "relief scale",
            "bathymetry scale",
            "workers",
            "RT device",
        ] {
            let r = row(&a, id);
            assert!(
                matches!(r.value, SettingValue::Label(_)) && r.disabled == RESTART,
                "{id}"
            );
        }
    }

    #[test]
    fn apply_updates_only_the_changed_field_and_marks_dirty() {
        let mut s = post_settings();
        s.user_settings = Some(("unused.ron".into(), UserSettings::default()));
        let mut a = app(s);
        with(&mut a, "haze", SettingValue::Bool(false));
        let (_, u, dirty) = a.user.as_ref().unwrap();
        assert!(*dirty);
        assert_eq!(
            *u,
            UserSettings {
                haze: Some(false),
                ..UserSettings::default()
            }
        );
        // Persistence off: nothing is held.
        let mut a = app(post_settings());
        with(&mut a, "haze", SettingValue::Bool(false));
        assert!(a.user.is_none() && !a.haze);
    }

    #[test]
    fn rt_token_round_trips_through_from_mode() {
        let mut r = RayTracingSettings::from_mode("shadows,ao").unwrap();
        r.denoise = true;
        let t = rt_token(Some(r)).unwrap();
        assert_eq!(t, "shadows,ao,denoise");
        assert_eq!(
            RayTracingSettings::from_mode(&t).map(|r| (r.shadows, r.ambient_occlusion, r.denoise)),
            Some((true, true, true))
        );
        assert_eq!(rt_token(None), None);
        for mode in [
            "shadows,ao,denoise",
            "shadows,shadow_half",
            "shadows,shadow_rays=1",
            "shadows,shadow_rays=16,shadow_km=100",
            "shadows,shadow_km=0.5",
            "shadows,shadow_km=30,shadow_half,shadow_rays=2,denoise,morph_blas",
        ] {
            let r = RayTracingSettings::from_mode(mode).unwrap();
            let t = rt_token(Some(r)).unwrap();
            assert!(user_settings::rt_tokens_valid(&t), "{t}");
            assert_eq!(RayTracingSettings::from_mode(&t), Some(r), "{mode} -> {t}");
        }
    }

    #[test]
    fn shadow_cost_rows_edit_the_rt_settings_and_the_file_token() {
        let mut s = post_settings();
        s.set_ray_tracing(RayTracingSettings::from_mode("shadows"), false, true);
        s.user_settings = Some(("unused.ron".into(), UserSettings::default()));
        let mut a = app(s);
        let pick = |options, selected| SettingValue::Choice { options, selected };
        with(&mut a, "rt_shadow_res", pick(SHADOW_RES, 1));
        with(&mut a, "rt_shadow_rays", pick(SHADOW_RAYS, 2));
        with(&mut a, "rt_shadow_dist", pick(SHADOW_DIST, 1));
        let r = a.post.as_ref().unwrap().ray_tracing.unwrap();
        assert!(r.shadow_half && r.shadow_samples == 1 && r.shadow_max_m == 100_000.0);
        assert_eq!(row(&a, "rt_shadow_res").value, pick(SHADOW_RES, 1));
        assert_eq!(row(&a, "rt_shadow_rays").value, pick(SHADOW_RAYS, 2));
        assert_eq!(row(&a, "rt_shadow_dist").value, pick(SHADOW_DIST, 1));
        let (_, u, _) = a.user.as_ref().unwrap();
        let t = u.rt.as_deref().unwrap();
        assert_eq!(t, "shadows,shadow_half,shadow_rays=1,shadow_km=100");
        assert!(user_settings::rt_tokens_valid(t));
    }

    #[test]
    fn f1_toggles_only_with_the_overlay_feature_and_esc_closes() {
        let mut a = app(AppSettings::default());
        let f1 = InputEvent::KeyPressed {
            key: KeyCode::F1,
            repeat: false,
        };
        assert!(a.menu_key(&f1));
        assert_eq!(a.menu_open, cfg!(feature = "debug-overlay"));
        a.menu_open = true;
        assert!(a.menu_key(&InputEvent::KeyPressed {
            key: KeyCode::Escape,
            repeat: false
        }));
        assert!(!a.menu_open);
        assert!(!a.menu_key(&InputEvent::KeyPressed {
            key: KeyCode::Escape,
            repeat: false
        }));
    }
}
