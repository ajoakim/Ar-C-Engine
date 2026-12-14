//! The in-scene console (HOT-02, ADR-0097): a line editor over [`engine_core::Vars::execute`]
//! drawn with in-scene text labels. `` ` `` toggles it; while open it takes all keyboard input.

use crate::{InputEvent, KeyCode, Label, LabelAlign, LabelSize};
use engine_core::Vars;

/// Output lines kept on screen.
const OUTPUT_LINES: usize = 10;
/// Longest edited line, characters.
const MAX_CHARS: usize = 200;

/// An open or closed console with its edit line and the last output lines.
#[derive(Debug, Clone, Default)]
pub struct Console {
    open: bool,
    line: String,
    output: Vec<String>,
}

impl Console {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn line(&self) -> &str {
        &self.line
    }

    pub fn output(&self) -> &[String] {
        &self.output
    }

    /// Feed one event. Returns `true` when the console used it (the app must not see it): the
    /// toggle key, and every key and text event while open.
    pub fn handle(&mut self, event: &InputEvent, vars: &mut Vars) -> bool {
        match event {
            InputEvent::KeyPressed {
                key: KeyCode::Backquote,
                ..
            } => {
                self.open = !self.open;
                true
            }
            // The text of the toggle key itself follows its key event.
            InputEvent::Text('`') => true,
            _ if !self.open => false,
            InputEvent::Text(c) => {
                if self.line.chars().count() < MAX_CHARS {
                    self.line.push(*c);
                }
                true
            }
            InputEvent::KeyPressed { key, .. } => {
                match key {
                    KeyCode::Backspace => {
                        self.line.pop();
                    }
                    KeyCode::Escape => self.open = false,
                    KeyCode::Enter => {
                        let line = std::mem::take(&mut self.line);
                        self.output.push(format!("> {line}"));
                        self.output.extend(vars.execute(&line));
                        let extra = self.output.len().saturating_sub(OUTPUT_LINES);
                        self.output.drain(..extra);
                    }
                    _ => {}
                }
                true
            }
            InputEvent::KeyReleased { .. } => true,
            _ => false,
        }
    }

    /// Labels for this frame: output lines above the edit line with a cursor, top left.
    pub fn labels(&self) -> Vec<Label> {
        if !self.open {
            return Vec::new();
        }
        let mut lines: Vec<String> = self.output.clone();
        lines.push(format!("> {}_", self.line));
        lines
            .into_iter()
            .enumerate()
            .map(|(i, text)| {
                let mut l = Label::screen(text, 8.0, 8.0 + 18.0 * i as f32);
                l.align = LabelAlign::Left;
                l.size = LabelSize::Scale(2);
                l
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::VarDef;

    fn key(k: KeyCode) -> InputEvent {
        InputEvent::KeyPressed {
            key: k,
            repeat: false,
        }
    }

    fn type_line(c: &mut Console, v: &mut Vars, s: &str) {
        for ch in s.chars() {
            c.handle(&InputEvent::Text(ch), v);
        }
        c.handle(&key(KeyCode::Enter), v);
    }

    #[test]
    fn typed_commands_set_vars_and_keys_do_not_leak_while_open() {
        let mut v = Vars::new();
        v.register(VarDef::float("render.exposure", "exposure", 1.0, 0.1, 10.0))
            .unwrap();
        let mut c = Console::default();
        // Closed: nothing is used.
        assert!(!c.handle(&InputEvent::Text('a'), &mut v));
        assert!(!c.handle(&key(KeyCode::W), &mut v));
        assert!(c.handle(&key(KeyCode::Backquote), &mut v) && c.is_open());
        assert!(c.handle(&InputEvent::Text('`'), &mut v));
        assert!(c.line().is_empty());
        assert!(c.handle(&key(KeyCode::W), &mut v));
        type_line(&mut c, &mut v, "set render.exposure 2.5");
        assert_eq!(v.get_float("render.exposure"), Some(2.5));
        assert!(c.output().last().unwrap().contains("2.5"));
        type_line(&mut c, &mut v, "set render.exposure 99");
        assert!(c.output().last().unwrap().starts_with("error:"));
        assert_eq!(v.get_float("render.exposure"), Some(2.5));
        // Backspace edits, Escape closes.
        c.handle(&InputEvent::Text('x'), &mut v);
        c.handle(&InputEvent::Text('y'), &mut v);
        c.handle(&key(KeyCode::Backspace), &mut v);
        assert_eq!(c.line(), "x");
        assert!(!c.labels().is_empty());
        c.handle(&key(KeyCode::Escape), &mut v);
        assert!(!c.is_open() && c.labels().is_empty());
    }
}
