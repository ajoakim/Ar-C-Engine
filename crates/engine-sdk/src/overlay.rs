//! Debug overlay host (feature `egui-overlay`): draws the F3 snapshot an app returns from
//! `App::overlay_frame` and the interactive settings window it returns from `App::settings_menu`,
//! and stages the result on the wgpu backend.

use engine_diagnostics::{DiagnosticsSnapshot, SettingItem};
use engine_platform::{InputEvent, KeyCode, MouseButton};
use engine_render::RenderBackend;
use engine_render_wgpu::{OverlayData, WgpuBackend};

use crate::app::App;

/// Owns the egui context, the overlay clock and the input queued for egui.
///
/// The app owns the menu open/closed state (it answers `settings_menu`); this host only reacts to
/// it. A headless runtime drives it like the window loop does: call [`OverlayHost::push_input`]
/// for each input event and [`OverlayHost::stage`] from the `Runtime::frame_with` hook.
#[derive(Default)]
pub struct OverlayHost {
    ctx: egui::Context,
    time: f64,
    events: Vec<egui::Event>,
    last_pointer: Option<egui::Pos2>,
    menu_open: bool,
    // The previous frame's answers: one frame stale, which is fine for clicks and keys.
    wants_pointer: bool,
    wants_keyboard: bool,
}

/// Scale as `debug_ui` sanitises it, so queued points match the drawn layout.
fn sane_scale(scale_factor: f32) -> f32 {
    if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor.min(8.0)
    } else {
        1.0
    }
}

/// The six keys egui may use to navigate the menu.
fn egui_key(key: KeyCode) -> Option<egui::Key> {
    Some(match key {
        KeyCode::Up => egui::Key::ArrowUp,
        KeyCode::Down => egui::Key::ArrowDown,
        KeyCode::Left => egui::Key::ArrowLeft,
        KeyCode::Right => egui::Key::ArrowRight,
        KeyCode::Enter => egui::Key::Enter,
        KeyCode::Space => egui::Key::Space,
        _ => return None,
    })
}

fn egui_button(button: MouseButton) -> Option<egui::PointerButton> {
    match button {
        MouseButton::Left => Some(egui::PointerButton::Primary),
        MouseButton::Right => Some(egui::PointerButton::Secondary),
        MouseButton::Middle => Some(egui::PointerButton::Middle),
        _ => None,
    }
}

impl OverlayHost {
    /// Queue `event` for egui while the settings menu is open; true when the app must not see
    /// it. Only a mouse press or wheel over the window, and one of the six navigation keys
    /// while a widget has focus, are consumed. Releases, cursor moves, resize, focus, close and
    /// every other key (F1, Esc, F3 included) always reach the app.
    pub fn push_input(&mut self, event: &InputEvent, scale_factor: f32) -> bool {
        let scale = sane_scale(scale_factor);
        if let InputEvent::CursorMoved { x, y } = *event
            && x.is_finite()
            && y.is_finite()
        {
            self.last_pointer = Some(egui::pos2(x as f32 / scale, y as f32 / scale));
        }
        if !self.menu_open {
            return false;
        }
        let modifiers = egui::Modifiers::NONE;
        match *event {
            InputEvent::CursorMoved { .. } => {
                if let Some(p) = self.last_pointer {
                    self.events.push(egui::Event::PointerMoved(p));
                }
                false
            }
            InputEvent::MouseButtonPressed(b) | InputEvent::MouseButtonReleased(b) => {
                let pressed = matches!(event, InputEvent::MouseButtonPressed(_));
                if let (Some(button), Some(pos)) = (egui_button(b), self.last_pointer) {
                    self.events.push(egui::Event::PointerButton {
                        pos,
                        button,
                        pressed,
                        modifiers,
                    });
                }
                pressed && self.wants_pointer
            }
            InputEvent::MouseWheel { lines_x, lines_y } => {
                self.events.push(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: egui::vec2(lines_x, lines_y),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers,
                });
                self.wants_pointer
            }
            InputEvent::KeyPressed { key, repeat } => egui_key(key).is_some_and(|k| {
                self.events.push(egui::Event::Key {
                    key: k,
                    physical_key: Some(k),
                    pressed: true,
                    repeat,
                    modifiers,
                });
                self.wants_keyboard
            }),
            InputEvent::KeyReleased { key } => {
                if let Some(k) = egui_key(key) {
                    self.events.push(egui::Event::Key {
                        key: k,
                        physical_key: Some(k),
                        pressed: false,
                        repeat: false,
                        modifiers,
                    });
                }
                false
            }
            _ => false,
        }
    }

    /// Tessellate the overlay and settings window for a `size` physical-pixel target;
    /// `scale_factor` (pixels per point) converts the screen to points. Advances the clock and
    /// drains the queued input. Returns the draw data and the ids the user changed.
    fn build_frame(
        &mut self,
        size: (u32, u32),
        scale_factor: f32,
        dt: f64,
        snapshot: Option<&DiagnosticsSnapshot>,
        items: Option<&mut [SettingItem]>,
    ) -> (OverlayData, Vec<&'static str>) {
        if dt.is_finite() && dt > 0.0 {
            self.time += dt;
        }
        let has_menu = items.is_some();
        let out = debug_ui::frame_shapes_with(
            &self.ctx,
            [size.0 as f32, size.1 as f32],
            scale_factor,
            self.time,
            std::mem::take(&mut self.events),
            snapshot,
            items,
        );
        self.wants_pointer = has_menu && out.wants_pointer;
        self.wants_keyboard = has_menu && out.wants_keyboard;
        let data = OverlayData {
            primitives: out.shapes.primitives,
            textures_delta: out.shapes.textures_delta,
            pixels_per_point: out.shapes.pixels_per_point,
        };
        (data, out.changed)
    }

    #[cfg(test)]
    fn build(
        &mut self,
        size: (u32, u32),
        scale_factor: f32,
        dt: f64,
        snapshot: &DiagnosticsSnapshot,
    ) -> OverlayData {
        self.build_frame(size, scale_factor, dt, Some(snapshot), None)
            .0
    }

    /// Forget what egui believes the painter already holds, so the next build carries the full
    /// font atlas again. The clock is kept so egui time never goes backwards.
    fn reset_atlas(&mut self) {
        self.ctx = egui::Context::default();
    }

    /// Everything of [`OverlayHost::stage`] except the backend: ask the app for this frame's
    /// overlay and menu, draw, and hand changed ids back to the app. `None` = nothing to draw.
    fn app_frame(
        &mut self,
        size: (u32, u32),
        scale_factor: f32,
        dt: f64,
        app: &mut dyn App,
    ) -> Option<OverlayData> {
        let snapshot = app.overlay_frame();
        let mut items = app.settings_menu();
        self.menu_open = items.is_some();
        if snapshot.is_none() && items.is_none() {
            self.events.clear();
            self.wants_pointer = false;
            self.wants_keyboard = false;
            return None;
        }
        let (data, changed) = self.build_frame(
            size,
            scale_factor,
            dt,
            snapshot.as_ref(),
            items.as_deref_mut(),
        );
        if !changed.is_empty()
            && let Some(items) = &items
        {
            app.settings_changed(items, &changed);
        }
        Some(data)
    }

    /// Stage this frame's overlay on the backend (call from the `Runtime::frame_with` hook).
    pub fn stage(
        &mut self,
        backend: &mut WgpuBackend,
        app: &mut dyn App,
        scale_factor: f32,
        dt: f64,
    ) {
        if backend.take_overlay_renderer_rebuilt() {
            self.reset_atlas();
        }
        if let Some(data) = self.app_frame(backend.size(), scale_factor, dt, app) {
            backend.set_overlay(data);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_becomes_overlay_data() {
        let snap = DiagnosticsSnapshot::default()
            .gauge("drawn", 12.0)
            .budget("detail", 3.0, 10.0);
        let mut host = OverlayHost::default();
        let mut data = host.build((320, 200), 1.0, 0.016, &snap);
        assert!(!data.primitives.is_empty());
        assert!(!data.textures_delta.is_empty());
        assert!(data.pixels_per_point > 0.0);
        data.textures_delta.clear();
    }

    #[test]
    fn non_finite_dt_and_size_do_not_panic() {
        let mut host = OverlayHost::default();
        let mut data = host.build((0, 0), f32::NAN, f64::NAN, &DiagnosticsSnapshot::default());
        data.textures_delta.clear();
        assert!(host.time.is_finite());
    }

    #[test]
    fn scale_factor_passes_through_and_is_sanitised() {
        let snap = DiagnosticsSnapshot::default().gauge("drawn", 1.0);
        let mut host = OverlayHost::default();
        let mut d = host.build((320, 200), 2.0, 0.016, &snap);
        assert!((d.pixels_per_point - 2.0).abs() < 1e-6);
        d.textures_delta.clear();
        for bad in [f32::NAN, 0.0, -1.0] {
            let mut d = host.build((320, 200), bad, 0.016, &snap);
            assert!((d.pixels_per_point - 1.0).abs() < 1e-6);
            d.textures_delta.clear();
        }
    }

    #[test]
    fn reset_atlas_resends_font_texture() {
        let snap = DiagnosticsSnapshot::default().gauge("drawn", 1.0);
        let mut host = OverlayHost::default();
        let mut d = host.build((320, 200), 1.0, 0.016, &snap);
        d.textures_delta.clear();
        let mut d = host.build((320, 200), 1.0, 0.016, &snap);
        assert!(d.textures_delta.is_empty());
        d.textures_delta.clear();
        host.reset_atlas();
        let mut d = host.build((320, 200), 1.0, 0.016, &snap);
        assert!(!d.textures_delta.is_empty());
        d.textures_delta.clear();
    }

    use crate::app::{AppControl, Resources, SceneState};
    use crate::error::SdkError;
    use engine_diagnostics::SettingValue;

    fn open_host() -> OverlayHost {
        OverlayHost {
            menu_open: true,
            ..OverlayHost::default()
        }
    }

    #[test]
    fn closed_menu_queues_and_consumes_nothing() {
        let mut host = OverlayHost {
            wants_pointer: true,
            wants_keyboard: true,
            ..OverlayHost::default()
        };
        for e in [
            InputEvent::CursorMoved { x: 1.0, y: 2.0 },
            InputEvent::MouseButtonPressed(MouseButton::Left),
            InputEvent::MouseWheel {
                lines_x: 0.0,
                lines_y: 1.0,
            },
            InputEvent::KeyPressed {
                key: KeyCode::Up,
                repeat: false,
            },
        ] {
            assert!(!host.push_input(&e, 1.0));
        }
        assert!(host.events.is_empty());
    }

    #[test]
    fn open_menu_translates_input() {
        let mut host = open_host();
        assert!(!host.push_input(&InputEvent::CursorMoved { x: 200.0, y: 100.0 }, 2.0));
        let p = egui::pos2(100.0, 50.0);
        assert_eq!(host.events, vec![egui::Event::PointerMoved(p)]);
        host.events.clear();
        host.push_input(&InputEvent::MouseButtonPressed(MouseButton::Right), 2.0);
        host.push_input(&InputEvent::MouseButtonReleased(MouseButton::Middle), 2.0);
        host.push_input(&InputEvent::MouseButtonPressed(MouseButton::Back), 2.0);
        assert_eq!(
            host.events,
            vec![
                egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Secondary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Middle,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        );
        host.events.clear();
        host.push_input(
            &InputEvent::MouseWheel {
                lines_x: 0.0,
                lines_y: -1.0,
            },
            2.0,
        );
        assert!(matches!(
            host.events[0],
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                ..
            }
        ));
        host.events.clear();
        for key in [
            KeyCode::Up,
            KeyCode::Down,
            KeyCode::Left,
            KeyCode::Right,
            KeyCode::Enter,
            KeyCode::Space,
        ] {
            host.push_input(&InputEvent::KeyPressed { key, repeat: false }, 1.0);
            host.push_input(&InputEvent::KeyReleased { key }, 1.0);
        }
        assert_eq!(host.events.len(), 12);
        host.events.clear();
        host.push_input(
            &InputEvent::KeyPressed {
                key: KeyCode::W,
                repeat: false,
            },
            1.0,
        );
        assert!(host.events.is_empty());
    }

    #[test]
    fn consumption_rules() {
        let mut host = open_host();
        host.push_input(&InputEvent::CursorMoved { x: 5.0, y: 5.0 }, 1.0);
        let press = InputEvent::MouseButtonPressed(MouseButton::Left);
        let wheel = InputEvent::MouseWheel {
            lines_x: 0.0,
            lines_y: 1.0,
        };
        let nav = InputEvent::KeyPressed {
            key: KeyCode::Up,
            repeat: false,
        };
        assert!(!host.push_input(&press, 1.0));
        assert!(!host.push_input(&wheel, 1.0));
        assert!(!host.push_input(&nav, 1.0));
        host.wants_pointer = true;
        host.wants_keyboard = true;
        assert!(host.push_input(&press, 1.0));
        assert!(host.push_input(&wheel, 1.0));
        assert!(host.push_input(&nav, 1.0));
        for key in [KeyCode::F1, KeyCode::Escape, KeyCode::F3, KeyCode::W] {
            assert!(!host.push_input(&InputEvent::KeyPressed { key, repeat: false }, 1.0));
        }
        for e in [
            InputEvent::MouseButtonReleased(MouseButton::Left),
            InputEvent::KeyReleased { key: KeyCode::Up },
            InputEvent::CursorMoved { x: 1.0, y: 1.0 },
            InputEvent::Resized {
                width: 1,
                height: 1,
            },
            InputEvent::Focused(false),
            InputEvent::CloseRequested,
        ] {
            assert!(!host.push_input(&e, 1.0));
        }
    }

    struct Menu {
        items: Vec<SettingItem>,
        changed: Vec<Vec<&'static str>>,
    }

    impl App for Menu {
        fn setup(&mut self, _: &mut Resources<'_>, _: &mut SceneState) -> Result<(), SdkError> {
            Ok(())
        }
        fn update(&mut self, _: f64, _: &mut SceneState) -> AppControl {
            AppControl::Continue
        }
        fn settings_menu(&mut self) -> Option<Vec<SettingItem>> {
            Some(self.items.clone())
        }
        fn settings_changed(&mut self, _: &[SettingItem], changed: &[&'static str]) {
            self.changed.push(changed.to_vec());
        }
    }

    #[test]
    fn click_reports_changed_ids_once_and_drains_the_queue() {
        let mut app = Menu {
            items: vec![SettingItem {
                id: "a",
                label: "a long label so the centre column of the window is inside the row",
                value: SettingValue::Bool(false),
                disabled: None,
            }],
            changed: Vec::new(),
        };
        let mut host = OverlayHost::default();
        let size = (800, 600);
        let frame = |host: &mut OverlayHost, app: &mut Menu| {
            let mut d = host.app_frame(size, 1.0, 0.016, app).expect("menu drawn");
            d.textures_delta.clear();
        };
        frame(&mut host, &mut app);
        frame(&mut host, &mut app);
        assert!(host.events.is_empty());
        // The row position is not exposed, so probe a vertical line through the window centre.
        for y in (240..360).step_by(3) {
            host.push_input(
                &InputEvent::CursorMoved {
                    x: 400.0,
                    y: f64::from(y),
                },
                1.0,
            );
            frame(&mut host, &mut app);
            host.push_input(&InputEvent::MouseButtonPressed(MouseButton::Left), 1.0);
            host.push_input(&InputEvent::MouseButtonReleased(MouseButton::Left), 1.0);
            frame(&mut host, &mut app);
            assert!(host.events.is_empty());
            if !app.changed.is_empty() {
                break;
            }
        }
        assert_eq!(app.changed, vec![vec!["a"]]);
    }

    #[test]
    fn closed_menu_stages_nothing_and_clears_the_queue() {
        struct Plain;
        impl App for Plain {
            fn setup(&mut self, _: &mut Resources<'_>, _: &mut SceneState) -> Result<(), SdkError> {
                Ok(())
            }
            fn update(&mut self, _: f64, _: &mut SceneState) -> AppControl {
                AppControl::Continue
            }
        }
        let mut host = open_host();
        host.push_input(&InputEvent::CursorMoved { x: 1.0, y: 1.0 }, 1.0);
        assert!(host.app_frame((320, 200), 1.0, 0.016, &mut Plain).is_none());
        assert!(host.events.is_empty());
        assert!(!host.menu_open);
    }
}
