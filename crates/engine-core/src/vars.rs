//! Runtime variables: typed, documented, optionally ranged values that can be changed live
//! (ADR-0056).
//!
//! A module registers a [`VarDef`] and reads the value each frame or reacts to
//! [`Vars::drain_changed`]. Values change through text ([`Vars::set`], the command interpreter
//! [`Vars::execute`]), a per-user ron file ([`Vars::load_user_layer`]) or an environment string
//! ([`Vars::apply_env_str`]). Names are kept in a `BTreeMap`, so every listing and file has a stable
//! order (ADR-0008).

use std::collections::BTreeMap;

use crate::config::MAX_CONFIG_BYTES;

/// Longest variable name.
const MAX_NAME: usize = 128;
/// Longest text value.
const MAX_TEXT: usize = 4096;
/// Longest console line `execute` accepts.
const MAX_LINE: usize = 1024;
/// Entries kept in [`Vars::rejected`]; later ones are dropped (a hostile file must not grow it).
const MAX_REJECTED: usize = 256;
/// Overrides waiting for a registration that has not happened yet.
const MAX_PENDING: usize = 1024;

/// A variable value.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum VarValue {
    /// On or off.
    Bool(bool),
    /// Signed integer.
    Int(i64),
    /// Finite float.
    Float(f64),
    /// Free text.
    Text(String),
}

impl VarValue {
    fn kind(&self) -> &'static str {
        match self {
            Self::Bool(_) => "bool",
            Self::Int(_) => "int",
            Self::Float(_) => "float",
            Self::Text(_) => "text",
        }
    }
}

impl std::fmt::Display for VarValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bool(v) => write!(f, "{v}"),
            Self::Int(v) => write!(f, "{v}"),
            Self::Float(v) => write!(f, "{v}"),
            Self::Text(v) => write!(f, "{v}"),
        }
    }
}

/// Definition of one variable.
#[derive(Clone, Debug, PartialEq)]
pub struct VarDef {
    /// Lowercase ascii, digits, `_` and `.` separators (for example `render.exposure`).
    pub name: String,
    /// One-line documentation shown by `help` and `list`.
    pub doc: String,
    /// Default value; also fixes the kind.
    pub default: VarValue,
    /// Inclusive numeric range (int and float only), as floats.
    pub range: Option<(f64, f64)>,
}

impl VarDef {
    /// A bool variable.
    pub fn boolean(name: &str, doc: &str, default: bool) -> Self {
        Self::new(name, doc, VarValue::Bool(default), None)
    }

    /// An int variable with an inclusive range.
    pub fn int(name: &str, doc: &str, default: i64, min: i64, max: i64) -> Self {
        Self::new(
            name,
            doc,
            VarValue::Int(default),
            Some((min as f64, max as f64)),
        )
    }

    /// A float variable with an inclusive range.
    pub fn float(name: &str, doc: &str, default: f64, min: f64, max: f64) -> Self {
        Self::new(name, doc, VarValue::Float(default), Some((min, max)))
    }

    /// A text variable.
    pub fn text(name: &str, doc: &str, default: &str) -> Self {
        Self::new(name, doc, VarValue::Text(default.to_owned()), None)
    }

    fn new(name: &str, doc: &str, default: VarValue, range: Option<(f64, f64)>) -> Self {
        Self {
            name: name.to_owned(),
            doc: doc.to_owned(),
            default,
            range,
        }
    }
}

/// Failure of a variable operation.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum VarError {
    /// The name breaks the naming rule.
    #[error("invalid variable name `{0}`")]
    BadName(String),
    /// The name is already registered.
    #[error("variable `{0}` is already registered")]
    Duplicate(String),
    /// No such variable.
    #[error("unknown variable `{0}`")]
    Unknown(String),
    /// Text did not parse as the variable's kind.
    #[error("`{value}` is not a valid {kind} for `{name}`")]
    Parse {
        /// Variable name.
        name: String,
        /// Expected kind.
        kind: &'static str,
        /// Offending text.
        value: String,
    },
    /// A typed value of the wrong kind.
    #[error("`{name}` is {expected}, got {got}")]
    WrongKind {
        /// Variable name.
        name: String,
        /// Kind of the variable.
        expected: &'static str,
        /// Kind of the value.
        got: &'static str,
    },
    /// Outside the declared range, or a non-finite float.
    #[error("`{name}` = {value} is outside {min}..={max}")]
    OutOfRange {
        /// Variable name.
        name: String,
        /// Offending value.
        value: String,
        /// Lower bound.
        min: f64,
        /// Upper bound.
        max: f64,
    },
    /// A text value is too long or holds control characters (it would break one-line listings).
    #[error("`{0}`: text must be at most {MAX_TEXT} bytes without control characters")]
    BadText(String),
    /// The user-layer file did not parse.
    #[error("invalid variable file: {0}")]
    File(String),
    /// The user-layer text is over the size cap.
    #[error("variable file is {0} bytes, limit is {MAX_CONFIG_BYTES}")]
    TooLarge(u64),
}

#[derive(Clone, Debug)]
struct Entry {
    def: VarDef,
    value: VarValue,
}

/// The variable registry.
#[derive(Clone, Debug, Default)]
pub struct Vars {
    entries: BTreeMap<String, Entry>,
    pending: BTreeMap<String, Pending>,
    changed: Vec<String>,
    generation: u64,
    rejected: Vec<(String, String)>,
}

#[derive(Clone, Debug)]
enum Pending {
    Text(String),
    Typed(VarValue),
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !name.contains("..")
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'.')
}

fn check_range(def: &VarDef, value: &VarValue) -> Result<(), VarError> {
    let (v, shown) = match value {
        VarValue::Int(i) => (*i as f64, i.to_string()),
        VarValue::Float(f) => (*f, f.to_string()),
        _ => return Ok(()),
    };
    let (min, max) = def.range.unwrap_or((f64::NEG_INFINITY, f64::INFINITY));
    // Written as a negated `&&` so a NaN bound rejects everything instead of accepting everything.
    if !(v.is_finite() && v >= min && v <= max) {
        return Err(VarError::OutOfRange {
            name: def.name.clone(),
            value: shown,
            min,
            max,
        });
    }
    Ok(())
}

fn parse_text(def: &VarDef, text: &str) -> Result<VarValue, VarError> {
    let bad = || VarError::Parse {
        name: def.name.clone(),
        kind: def.default.kind(),
        value: text.to_owned(),
    };
    match &def.default {
        VarValue::Bool(_) => match text.to_ascii_lowercase().as_str() {
            "true" | "1" | "on" => Ok(VarValue::Bool(true)),
            "false" | "0" | "off" => Ok(VarValue::Bool(false)),
            _ => Err(bad()),
        },
        VarValue::Int(_) => text.parse().map(VarValue::Int).map_err(|_| bad()),
        VarValue::Float(_) => text.parse().map(VarValue::Float).map_err(|_| bad()),
        VarValue::Text(_) => Ok(VarValue::Text(text.to_owned())),
    }
}

impl Vars {
    /// An empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a rejected entry, up to [`MAX_REJECTED`].
    fn reject(&mut self, name: String, reason: String) {
        if self.rejected.len() < MAX_REJECTED {
            self.rejected.push((name, reason));
        }
    }

    /// Hold an override until its name registers. At the cap a new name is rejected instead.
    fn wait(&mut self, name: String, p: Pending) {
        if self.pending.len() >= MAX_PENDING && !self.pending.contains_key(&name) {
            self.reject(
                name,
                "too many overrides waiting for registration".to_owned(),
            );
        } else {
            self.pending.insert(name, p);
        }
    }

    /// Report a rejected entry from outside (for example an unreadable environment string).
    pub fn note_rejected(&mut self, source: &str, reason: &str) {
        self.reject(source.to_owned(), reason.to_owned());
    }

    /// Names of overrides still waiting for a registration. After startup a name left here is
    /// usually a typo.
    pub fn pending_names(&self) -> Vec<&str> {
        self.pending.keys().map(String::as_str).collect()
    }

    /// Register a variable. A value waiting for this name (user file, environment) is applied now;
    /// if it is invalid the default stays and the reason is added to [`Vars::rejected`].
    ///
    /// # Errors
    /// Bad name, duplicate name, or a default outside its own range.
    pub fn register(&mut self, def: VarDef) -> Result<(), VarError> {
        if !valid_name(&def.name) {
            return Err(VarError::BadName(def.name));
        }
        if self.entries.contains_key(&def.name) {
            return Err(VarError::Duplicate(def.name));
        }
        check_range(&def, &def.default)?;
        let name = def.name.clone();
        let value = def.default.clone();
        self.entries.insert(name.clone(), Entry { def, value });
        if let Some(p) = self.pending.remove(&name) {
            let r = match p {
                Pending::Text(t) => self.set(&name, &t).map(|_| ()),
                Pending::Typed(v) => self.set_value(&name, v).map(|_| ()),
            };
            if let Err(e) = r {
                self.reject(name, e.to_string());
            }
        }
        Ok(())
    }

    /// Current value.
    pub fn get(&self, name: &str) -> Option<&VarValue> {
        self.entries.get(name).map(|e| &e.value)
    }

    /// Current bool value (`None` for a missing name or another kind).
    pub fn get_bool(&self, name: &str) -> Option<bool> {
        match self.get(name)? {
            VarValue::Bool(v) => Some(*v),
            _ => None,
        }
    }

    /// Current int value.
    pub fn get_int(&self, name: &str) -> Option<i64> {
        match self.get(name)? {
            VarValue::Int(v) => Some(*v),
            _ => None,
        }
    }

    /// Current float value.
    pub fn get_float(&self, name: &str) -> Option<f64> {
        match self.get(name)? {
            VarValue::Float(v) => Some(*v),
            _ => None,
        }
    }

    /// Current text value.
    pub fn get_text(&self, name: &str) -> Option<&str> {
        match self.get(name)? {
            VarValue::Text(v) => Some(v),
            _ => None,
        }
    }

    /// Set from text, parsed as the variable's kind. Returns whether the value changed.
    ///
    /// # Errors
    /// Unknown name, text that does not parse, or a value outside the range. The value is unchanged.
    pub fn set(&mut self, name: &str, text: &str) -> Result<bool, VarError> {
        let e = self
            .entries
            .get(name)
            .ok_or_else(|| VarError::Unknown(name.to_owned()))?;
        let v = parse_text(&e.def, text)?;
        self.set_value(name, v)
    }

    /// Set from a typed value. Returns whether the value changed.
    ///
    /// # Errors
    /// Unknown name, wrong kind or a value outside the range. The value is unchanged.
    pub fn set_value(&mut self, name: &str, value: VarValue) -> Result<bool, VarError> {
        let e = self
            .entries
            .get_mut(name)
            .ok_or_else(|| VarError::Unknown(name.to_owned()))?;
        if e.def.default.kind() != value.kind() {
            return Err(VarError::WrongKind {
                name: name.to_owned(),
                expected: e.def.default.kind(),
                got: value.kind(),
            });
        }
        check_range(&e.def, &value)?;
        if let VarValue::Text(t) = &value
            && (t.len() > MAX_TEXT || t.chars().any(char::is_control))
        {
            return Err(VarError::BadText(name.to_owned()));
        }
        if e.value == value {
            return Ok(false);
        }
        e.value = value;
        self.generation += 1;
        if !self.changed.iter().any(|n| n == name) {
            self.changed.push(name.to_owned());
        }
        Ok(true)
    }

    /// Restore the default. Returns whether the value changed.
    ///
    /// # Errors
    /// Unknown name.
    pub fn reset(&mut self, name: &str) -> Result<bool, VarError> {
        let d = self
            .entries
            .get(name)
            .ok_or_else(|| VarError::Unknown(name.to_owned()))?
            .def
            .default
            .clone();
        self.set_value(name, d)
    }

    /// Number of successful changes so far.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Names changed since the last call, each once, in order of first change.
    pub fn drain_changed(&mut self) -> Vec<String> {
        std::mem::take(&mut self.changed)
    }

    /// Entries from a layer that could not be applied, as `(name, reason)`.
    pub fn rejected(&self) -> &[(String, String)] {
        &self.rejected
    }

    /// Registered definitions in name order.
    pub fn defs(&self) -> impl Iterator<Item = &VarDef> {
        self.entries.values().map(|e| &e.def)
    }

    /// `name = value` for every variable that differs from its default, for an overlay note list.
    pub fn overlay_lines(&self) -> Vec<String> {
        self.entries
            .iter()
            .filter(|(_, e)| e.value != e.def.default)
            .map(|(n, e)| format!("{n} = {}", e.value))
            .collect()
    }

    /// Apply an override string `name=value;name=value`. Names not registered yet wait until they
    /// register. A bad entry is added to [`Vars::rejected`]; the others still apply.
    pub fn apply_env_str(&mut self, text: &str) {
        for part in text.split(';').map(str::trim).filter(|p| !p.is_empty()) {
            let Some((name, value)) = part.split_once('=') else {
                self.reject(part.to_owned(), "expected name=value".to_owned());
                continue;
            };
            let (name, value) = (name.trim(), value.trim());
            if self.entries.contains_key(name) {
                if let Err(e) = self.set(name, value) {
                    self.reject(name.to_owned(), e.to_string());
                }
            } else if valid_name(name) {
                self.wait(name.to_owned(), Pending::Text(value.to_owned()));
            } else {
                self.reject(
                    name.chars().take(MAX_NAME).collect(),
                    "invalid variable name".to_owned(),
                );
            }
        }
    }

    /// The per-user layer as ron: only values that differ from their default.
    pub fn user_layer_ron(&self) -> String {
        let map: BTreeMap<&str, &VarValue> = self
            .entries
            .iter()
            .filter(|(_, e)| e.value != e.def.default)
            .map(|(n, e)| (n.as_str(), &e.value))
            .collect();
        ron::ser::to_string_pretty(&map, ron::ser::PrettyConfig::default())
            .expect("a map of plain values serialises")
    }

    /// Apply a per-user ron layer (see [`Vars::user_layer_ron`]). Bad entries go to
    /// [`Vars::rejected`]; the rest apply or wait for registration.
    ///
    /// # Errors
    /// Text over the size cap or not valid ron.
    pub fn load_user_layer(&mut self, text: &str) -> Result<(), VarError> {
        if text.len() as u64 > MAX_CONFIG_BYTES {
            return Err(VarError::TooLarge(text.len() as u64));
        }
        let map: BTreeMap<String, VarValue> =
            ron::from_str(text).map_err(|e| VarError::File(e.to_string()))?;
        for (name, value) in map {
            if self.entries.contains_key(&name) {
                if let Err(e) = self.set_value(&name, value) {
                    self.reject(name, e.to_string());
                }
            } else if valid_name(&name) {
                self.wait(name, Pending::Typed(value));
            } else {
                self.reject(
                    name.chars().take(MAX_NAME).collect(),
                    "invalid variable name".to_owned(),
                );
            }
        }
        Ok(())
    }

    /// Run one console line (`help`, `list [prefix]`, `get name`, `set name value`, `reset name`)
    /// and return the output lines. Errors are lines starting with `error:`.
    pub fn execute(&mut self, line: &str) -> Vec<String> {
        let line = line.trim();
        if line.len() > MAX_LINE {
            return vec![format!("error: line is longer than {MAX_LINE} bytes")];
        }
        let (cmd, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        let err = |m: String| vec![format!("error: {m}")];
        match cmd {
            "" => Vec::new(),
            "help" => vec![
                "commands: help, list [prefix], get <name>, set <name> <value>, reset <name>"
                    .to_owned(),
            ],
            "list" => self
                .entries
                .values()
                .filter(|e| e.def.name.starts_with(rest))
                .map(|e| format!("{} = {}  ({})", e.def.name, e.value, e.def.doc))
                .collect(),
            "get" => match self.entries.get(rest) {
                Some(e) => vec![format!("{} = {}  ({})", e.def.name, e.value, e.def.doc)],
                None => err(VarError::Unknown(rest.to_owned()).to_string()),
            },
            "set" => match rest.split_once(char::is_whitespace) {
                Some((name, value)) => match self.set(name, value.trim()) {
                    Ok(_) => vec![format!("{name} = {}", self.entries[name].value)],
                    Err(e) => err(e.to_string()),
                },
                None => err("usage: set <name> <value>".to_owned()),
            },
            "reset" => match self.reset(rest) {
                Ok(_) => vec![format!("{rest} = {}", self.entries[rest].value)],
                Err(e) => err(e.to_string()),
            },
            other => err(format!("unknown command `{other}` (try help)")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars() -> Vars {
        let mut v = Vars::new();
        v.register(VarDef::float("render.exposure", "exposure", 1.0, 0.1, 10.0))
            .unwrap();
        v.register(VarDef::int("jobs.workers", "workers", 4, 1, 64))
            .unwrap();
        v.register(VarDef::boolean("debug.wire", "wireframe", false))
            .unwrap();
        v.register(VarDef::text("app.title", "title", "demo"))
            .unwrap();
        v
    }

    #[test]
    fn register_rules() {
        let mut v = vars();
        assert!(matches!(
            v.register(VarDef::boolean("debug.wire", "", true)),
            Err(VarError::Duplicate(_))
        ));
        for bad in ["", "Upper", "a b", ".a", "a.", "a..b"] {
            assert!(matches!(
                v.register(VarDef::boolean(bad, "", true)),
                Err(VarError::BadName(_))
            ));
        }
        assert!(matches!(
            v.register(VarDef::int("x.y", "", 99, 0, 10)),
            Err(VarError::OutOfRange { .. })
        ));
    }

    #[test]
    fn typed_sets_and_rejections_keep_value() {
        let mut v = vars();
        assert_eq!(v.set("render.exposure", "2.5"), Ok(true));
        assert_eq!(v.get_float("render.exposure"), Some(2.5));
        for bad in ["20", "nan", "inf", "abc"] {
            assert!(v.set("render.exposure", bad).is_err(), "{bad}");
        }
        assert_eq!(v.get_float("render.exposure"), Some(2.5));
        assert!(matches!(
            v.set_value("jobs.workers", VarValue::Float(2.0)),
            Err(VarError::WrongKind { .. })
        ));
        for (t, want) in [("on", true), ("0", false), ("TRUE", true), ("off", false)] {
            v.set("debug.wire", t).unwrap();
            assert_eq!(v.get_bool("debug.wire"), Some(want));
        }
        assert!(v.set("debug.wire", "maybe").is_err());
        assert_eq!(v.get_int("render.exposure"), None);
        assert!(matches!(v.set("nope", "1"), Err(VarError::Unknown(_))));
    }

    #[test]
    fn changes_are_observed_once() {
        let mut v = vars();
        assert_eq!(v.set("jobs.workers", "4"), Ok(false));
        assert_eq!(v.generation(), 0);
        v.set("jobs.workers", "8").unwrap();
        v.set("debug.wire", "1").unwrap();
        v.set("jobs.workers", "2").unwrap();
        assert_eq!(v.generation(), 3);
        assert_eq!(v.drain_changed(), ["jobs.workers", "debug.wire"]);
        assert!(v.drain_changed().is_empty());
        v.reset("jobs.workers").unwrap();
        assert_eq!(v.drain_changed(), ["jobs.workers"]);
        assert_eq!(v.overlay_lines(), ["debug.wire = true"]);
    }

    #[test]
    fn hostile_input_is_capped_and_typos_stay_visible() {
        let mut v = Vars::new();
        let env: String = (0..2000).map(|i| format!("x.n{i}=1;")).collect();
        v.apply_env_str(&env);
        assert_eq!(v.pending_names().len(), MAX_PENDING);
        assert!(v.rejected().len() <= MAX_REJECTED);
        let bad: String = (0..1000).map(|i| format!("Bad{i}=1;")).collect();
        v.apply_env_str(&bad);
        assert_eq!(v.rejected().len(), MAX_REJECTED);
        let long = "a".repeat(MAX_NAME + 1);
        assert!(matches!(
            v.register(VarDef::boolean(&long, "", false)),
            Err(VarError::BadName(_))
        ));
        assert!(v.execute(&format!("get {}", "x".repeat(MAX_LINE)))[0].contains("longer"));
        let mut w = Vars::new();
        w.register(VarDef::text("t.name", "", "ok")).unwrap();
        assert!(w.set("t.name", "a\nb").is_err());
        assert!(w.set("t.name", &"a".repeat(MAX_TEXT + 1)).is_err());
        assert_eq!(w.get_text("t.name"), Some("ok"));
        // A NaN bound must not accept every value.
        assert!(
            w.register(VarDef::float("f.x", "", 1.0, f64::NAN, 2.0))
                .is_err()
        );
        w.apply_env_str("typo.name=1");
        assert_eq!(w.pending_names(), ["typo.name"]);
    }

    #[test]
    fn env_layer_waits_for_registration_and_reports_bad_entries() {
        let mut v = Vars::new();
        v.apply_env_str("render.exposure=3; jobs.workers=999;junk;Bad Name=1");
        assert_eq!(v.rejected().len(), 2);
        v.register(VarDef::float("render.exposure", "", 1.0, 0.1, 10.0))
            .unwrap();
        assert_eq!(v.get_float("render.exposure"), Some(3.0));
        v.register(VarDef::int("jobs.workers", "", 4, 1, 64))
            .unwrap();
        assert_eq!(v.get_int("jobs.workers"), Some(4));
        assert_eq!(v.rejected().len(), 3);
    }

    #[test]
    fn user_layer_round_trip_holds_only_non_defaults() {
        let mut a = vars();
        a.set("render.exposure", "2").unwrap();
        a.set("app.title", "x y").unwrap();
        let text = a.user_layer_ron();
        assert!(!text.contains("jobs.workers"));
        let mut b = Vars::new();
        b.load_user_layer(&text).unwrap();
        b.register(VarDef::float("render.exposure", "", 1.0, 0.1, 10.0))
            .unwrap();
        b.register(VarDef::text("app.title", "", "demo")).unwrap();
        assert_eq!(b.get_float("render.exposure"), Some(2.0));
        assert_eq!(b.get_text("app.title"), Some("x y"));
        assert!(b.rejected().is_empty());
        assert!(matches!(
            b.load_user_layer("not ron"),
            Err(VarError::File(_))
        ));
        let big = " ".repeat(MAX_CONFIG_BYTES as usize + 1);
        assert!(matches!(
            b.load_user_layer(&big),
            Err(VarError::TooLarge(_))
        ));
    }

    #[test]
    fn console_commands() {
        let mut v = vars();
        assert_eq!(v.execute("set render.exposure 2"), ["render.exposure = 2"]);
        assert!(v.execute("get render.exposure")[0].starts_with("render.exposure = 2"));
        let all = v.execute("list");
        assert_eq!(all.len(), 4);
        assert!(all[0].starts_with("app.title"));
        assert_eq!(v.execute("list render.").len(), 1);
        assert_eq!(v.execute("reset render.exposure"), ["render.exposure = 1"]);
        assert!(v.execute("set render.exposure 99")[0].starts_with("error:"));
        assert!(v.execute("set render.exposure")[0].starts_with("error:"));
        assert!(v.execute("get nope")[0].starts_with("error:"));
        assert!(v.execute("frobnicate")[0].starts_with("error:"));
        assert_eq!(v.execute("help").len(), 1);
        assert!(v.execute("  ").is_empty());
    }
}
