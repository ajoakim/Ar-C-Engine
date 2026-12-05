//! Data types of an app's interactive settings menu. Plain std types so apps can build them in
//! the default (egui-free) build; `debug-ui` draws them.

/// Value of one menu row.
#[derive(Debug, Clone, PartialEq)]
pub enum SettingValue {
    Bool(bool),
    /// Radio row; `selected` is clamped into range when drawn.
    Choice {
        options: &'static [&'static str],
        selected: usize,
    },
    /// Non-finite or inverted bounds draw the item disabled.
    Slider {
        value: f32,
        min: f32,
        max: f32,
    },
    /// Read-only text (startup values).
    Label(String),
}

/// One menu row.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingItem {
    pub id: &'static str,
    pub label: &'static str,
    pub value: SettingValue,
    /// `Some(reason)` greys the item and shows the reason ("restart needed", "needs ARC_RT=1").
    pub disabled: Option<&'static str>,
}
