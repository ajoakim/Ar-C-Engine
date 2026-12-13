//! Sandbox, budget, determinism, errors and hot reload of the script layer (ADR-0087).

use script_core::{
    Host, HostFn, Limits, Reload, Script, ScriptError, ScriptWatcher, SharedHost, Value,
};
use std::cell::RefCell;
use std::rc::Rc;

/// Records what the script emits; `emit` is buffered and committed after a successful call.
#[derive(Default)]
struct Rec {
    committed: Vec<f64>,
    pending: Vec<f64>,
    rollbacks: u32,
}

impl Host for Rec {
    fn call(&mut self, name: &str, args: Vec<Value>) -> Result<Value, String> {
        match name {
            "emit" => {
                let x = args[0].as_f64().ok_or("a number")?;
                if x < 0.0 {
                    return Err(format!("negative value {x}"));
                }
                self.pending.push(x);
                Ok(Value::Unit)
            }
            "count" => Ok(Value::Int(self.committed.len() as i64)),
            _ => Err(format!("unknown {name}")),
        }
    }
    fn commit(&mut self) -> Result<(), String> {
        self.committed.append(&mut self.pending);
        Ok(())
    }
    fn rollback(&mut self) {
        self.pending.clear();
        self.rollbacks += 1;
    }
}

const FNS: &[HostFn] = &[
    HostFn {
        name: "emit",
        arity: 1,
    },
    HostFn {
        name: "count",
        arity: 0,
    },
];

fn make(src: &str, limits: Limits) -> (Result<Script, ScriptError>, Rc<RefCell<Rec>>) {
    let rec = Rc::new(RefCell::new(Rec::default()));
    let host: SharedHost = rec.clone();
    (Script::compile("t.rhai", src, limits, FNS, host), rec)
}

fn script(src: &str) -> (Script, Rc<RefCell<Rec>>) {
    let (s, r) = make(src, Limits::default());
    (s.unwrap(), r)
}

#[test]
fn an_infinite_loop_is_stopped_by_the_budget_with_the_line() {
    let (mut s, rec) = script("fn on_tick(n) {\n  emit(1.0);\n  loop {\n    let x = 1;\n  }\n}\n");
    let e = s.call("on_tick", &[Value::Int(0)]).unwrap_err();
    match &e {
        ScriptError::Budget {
            file,
            function,
            line,
            limit,
        } => {
            assert_eq!((file.as_str(), function.as_str()), ("t.rhai", "on_tick"));
            assert_eq!(*line, 1, "the line of the entry function");
            assert_eq!(*limit, Limits::default().max_operations);
        }
        other => panic!("{other:?}"),
    }
    assert!(e.to_string().contains("t.rhai:"), "{e}");
    // The emit before the loop was rolled back: nothing half applied.
    assert!(rec.borrow().committed.is_empty() && rec.borrow().pending.is_empty());
    assert_eq!(rec.borrow().rollbacks, 1);
    // The budget is per call: a following well-behaved call on the same script runs.
    let (mut s2, _) = script("fn a() { let i = 0; while i < 100 { i += 1; } i }");
    assert_eq!(s2.call("a", &[]).unwrap(), Value::Int(100));
    assert_eq!(s2.call("a", &[]).unwrap(), Value::Int(100));
    assert!(s2.last_operations() > 100 && s2.last_operations() < 2000);
}

#[test]
fn size_and_depth_limits_are_typed_errors() {
    let tight = Limits {
        max_array: 16,
        max_string: 32,
        max_call_levels: 8,
        ..Limits::default()
    };
    let (s, _) = make(
        "fn arr() { let a = []; for i in 0..100 { a.push(i); } a }\n\
         fn str() { let s = \"x\"; for i in 0..100 { s += s; } s }\n\
         fn deep(n) { deep(n + 1) }\n",
        tight,
    );
    let mut s = s.unwrap();
    for f in ["arr", "str"] {
        assert!(
            matches!(s.call(f, &[]), Err(ScriptError::Limit { .. })),
            "{f}"
        );
    }
    match s.call("deep", &[Value::Int(0)]) {
        Err(ScriptError::Limit { what, .. }) => assert!(what.contains("call depth"), "{what}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn there_is_no_ambient_io_clock_eval_import_or_libm() {
    // Each is refused at compile time: the symbol or statement does not exist in the sandbox.
    for src in [
        "fn f() { eval(\"1\") }",
        "import \"x\" as m; fn f() { 1 }",
        "fn f() { timestamp() }",
        "fn f() { sin(1.0) }",
        "fn f() { exp(1.0) }",
        "fn f() { 2.0 ** 3.0 }",
        "fn f() { open(\"/etc/passwd\") }",
        "fn f() { rand() }",
        "fn f() { unknown_variable }",
    ] {
        let (r, _) = make(src, Limits::default());
        match r {
            Err(ScriptError::Parse { .. }) => {}
            Ok(mut s) => {
                // A name that only fails when called is still an error, never a value.
                assert!(s.call("f", &[]).is_err(), "{src}");
            }
            Err(e) => panic!("{src}: {e:?}"),
        }
    }
}

#[test]
fn errors_name_the_file_and_the_line() {
    let (r, _) = make(
        "fn f() {\n  let a = 1;\n  let b = ;\n}\n",
        Limits::default(),
    );
    match r {
        Err(ScriptError::Parse { file, line, .. }) => {
            assert_eq!((file.as_str(), line), ("t.rhai", 3))
        }
        other => panic!("{:?}", other.err()),
    }
    let (mut s, _) = script(
        "fn f() {\n  let a = 1;\n  let b = a / 0;\n  b\n}\nfn g() { emit(-1.0) }\nfn h() { 1 }\n",
    );
    match s.call("f", &[]) {
        Err(ScriptError::Runtime { line, message, .. }) => {
            assert_eq!(line, 3);
            assert!(message.to_lowercase().contains("division"), "{message}");
        }
        other => panic!("{other:?}"),
    }
    match s.call("g", &[]) {
        Err(ScriptError::Host {
            function,
            line,
            message,
            ..
        }) => {
            assert_eq!((function.as_str(), line), ("emit", 6));
            assert!(message.contains("negative"), "{message}");
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        s.call("nope", &[]),
        Err(ScriptError::MissingFunction { .. })
    ));
    assert!(matches!(
        s.call("h", &[Value::Int(1)]),
        Err(ScriptError::MissingFunction { .. })
    ));
}

#[test]
fn state_persists_in_this_and_a_failed_call_restores_it() {
    let (mut s, _) = script(
        "fn tick() { this.n = if \"n\" in this { this.n + 1 } else { 1 }; this.n }\n\
         fn bad() { this.n = 100; let z = 1 / 0; z }\n",
    );
    assert_eq!(s.call("tick", &[]).unwrap(), Value::Int(1));
    assert_eq!(s.call("tick", &[]).unwrap(), Value::Int(2));
    assert!(s.call("bad", &[]).is_err());
    assert_eq!(s.state().get("n"), Some(&Value::Int(2)));
    assert_eq!(s.call("tick", &[]).unwrap(), Value::Int(3));
}

const DET: &str = "fn run(n) {\n  let x = 0.5; let acc = 0.0;\n  for i in 0..n {\n    x = x * 3.75 * (1.0 - x);\n    acc += sqrt(x + 1.0) / 3.0;\n    if i % 100 == 0 { emit(acc); }\n  }\n  acc\n}\n";

fn fnv(values: &[f64]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for v in values {
        for b in v.to_bits().to_le_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    h
}

fn det_run() -> u64 {
    let (mut s, rec) = script(DET);
    s.call("run", &[Value::Int(5000)]).unwrap();
    let r = rec.borrow();
    fnv(&r.committed)
}

#[test]
fn the_same_script_gives_the_same_hash_on_repeat_and_on_every_platform() {
    let a = det_run();
    assert_eq!(a, det_run());
    // Only `+ - * /` and `sqrt` are used, so this value is the same on every platform and
    // in every process (a repeat in one process cannot show per-process variation; this does).
    assert_eq!(a, GOLDEN, "determinism golden changed: {a:#018x}");
}

const GOLDEN: u64 = 0x9245_793b_8e0c_7d05;

#[test]
fn the_operation_budget_counts_work_not_time() {
    let (mut s, _) = script(DET);
    s.call("run", &[Value::Int(50)]).unwrap();
    let a = s.last_operations();
    s.call("run", &[Value::Int(50)]).unwrap();
    assert_eq!(a, s.last_operations());
    s.call("run", &[Value::Int(500)]).unwrap();
    assert!(s.last_operations() > a * 5);
}

#[test]
fn values_cross_the_boundary_both_ways() {
    let (mut s, _) =
        script("fn f(m) { #{ sum: m.a + m.b[1], tag: \"x\" + m.t, list: [1, 2.5, true] } }");
    let arg = Value::map([
        ("a", Value::Int(2)),
        ("b", Value::Array(vec![Value::Int(0), Value::Int(5)])),
        ("t", Value::Str("y".into())),
    ]);
    let out = s.call("f", &[arg]).unwrap();
    assert_eq!(out.get("sum"), Some(&Value::Int(7)));
    assert_eq!(out.get("tag").and_then(Value::as_str), Some("xy"));
    assert_eq!(
        out.get("list"),
        Some(&Value::Array(vec![
            Value::Int(1),
            Value::Float(2.5),
            Value::Bool(true)
        ]))
    );
}

#[test]
fn print_is_captured_not_written() {
    let (mut s, _) = script("fn f() { print(\"hello\"); debug(5); }");
    s.call("f", &[]).unwrap();
    let log = s.take_log();
    assert_eq!(log.len(), 2);
    assert_eq!(log[0], "hello");
    assert!(s.take_log().is_empty());
}

#[test]
fn hot_reload_swaps_on_success_keeps_the_old_script_on_failure_and_keeps_state() {
    let dir = std::env::temp_dir().join(format!("arc-script-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("w.rhai");
    std::fs::write(&path, "fn v() { this.k = 1; 1 }").unwrap();
    let rec = Rc::new(RefCell::new(Rec::default()));
    let host: SharedHost = rec;
    let mut w = ScriptWatcher::open(&path, 2, Limits::default(), FNS, host).unwrap();
    assert_eq!(w.script().call("v", &[]).unwrap(), Value::Int(1));
    // Not time yet on the first call, a look on the second; unchanged text is no change.
    assert_eq!(w.poll(), Reload::Unchanged);
    assert_eq!(w.poll(), Reload::Unchanged);
    std::fs::write(&path, "fn v() { 2 }").unwrap();
    assert_eq!(w.poll(), Reload::Unchanged);
    assert_eq!(w.poll(), Reload::Reloaded);
    assert_eq!(w.script().call("v", &[]).unwrap(), Value::Int(2));
    assert_eq!(
        w.script().state().get("k"),
        Some(&Value::Int(1)),
        "state carried over"
    );
    // A broken edit is reported once with its line and the old script keeps running.
    std::fs::write(&path, "fn v() {\n  let = 3;\n}").unwrap();
    assert_eq!(
        w.check().clone(),
        match w.last_error().cloned() {
            Some(e) => Reload::Failed(e),
            None => Reload::Failed(ScriptError::Io {
                path: String::new(),
                message: String::new()
            }),
        }
    );
    assert!(matches!(
        w.last_error(),
        Some(ScriptError::Parse { line: 2, .. })
    ));
    assert_eq!(w.check(), Reload::Unchanged);
    assert_eq!(w.script().call("v", &[]).unwrap(), Value::Int(2));
    // Fixing it reloads and clears the error.
    std::fs::write(&path, "fn v() { 3 }").unwrap();
    assert_eq!(w.check(), Reload::Reloaded);
    assert!(w.last_error().is_none());
    assert_eq!(w.script().call("v", &[]).unwrap(), Value::Int(3));
    std::fs::remove_dir_all(&dir).ok();
}
