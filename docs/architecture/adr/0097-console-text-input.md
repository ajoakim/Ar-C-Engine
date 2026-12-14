# ADR-0097: Text input and the runtime console

Status: accepted (Phase 80, TIN-01..03; closes the HOT-02 carry-over from v1.9)

## Context

HOT-02 (typing a console command that sets a `Var`) was deferred since v1.9 because the platform delivered no text events. Phase 79 added in-scene text, which gives the console something to draw with.

## Decision

- `engine-platform`: `InputEvent::Text(char)`, emitted for the `text` of a pressed `KeyboardInput` and for `Ime::Commit`, one event per character; control characters are dropped (they are keys). `KeyCode::Backquote` and `KeyCode::Backspace` are added. `InputEvent` stays `Copy`.
- `engine-sdk`: `Console` (open flag, edit line, last 10 output lines) over `Vars::execute`, `SceneState::console`. `Runtime::handle_input` offers every event to the console first; the toggle key and, while open, all keys and text are consumed. `Runtime::frame_with` appends `console.labels()` to the frame's labels.
- No flag or env var; the backquote key is the only binding.

## Consequences

- Tested without a window by injected events: `engine-platform` (translation, control characters), `engine-sdk` unit tests (edit, execute, errors, close) and `tests/vars.rs` (through `Runtime::handle_input`, the var changes and the app sees no key while open).
- Not done: IME composition preview (`set_ime_allowed` stays off so plain keys keep their usual path), cursor movement, history, the egui overlay does not take text.
- Winit's `KeyEvent::text` and `Ime` paths are not exercised in CI (a window is needed); the translation function they call is.
