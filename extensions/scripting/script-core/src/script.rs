use crate::{ScriptError, Value};
use rhai::packages::{
    BasicArrayPackage, BasicMapPackage, CorePackage, LogicPackage, MoreStringPackage, Package,
};
use rhai::{AST, CallFnOptions, Dynamic, Engine, EvalAltResult, Position, Scope};
use std::any::TypeId;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What the script may call in the application. Implemented by the host crate.
pub trait Host {
    /// A host function the script called. Functions that change the host must buffer the change
    /// (see [`commit`](Self::commit)); reads see the state as it was when the script call began.
    ///
    /// # Errors
    /// A message for the script author (an unknown body, a value out of range).
    fn call(&mut self, name: &str, args: Vec<Value>) -> Result<Value, String>;

    /// The script call returned `Ok`: apply what it buffered.
    ///
    /// # Errors
    /// A buffered change the host cannot apply.
    fn commit(&mut self) -> Result<(), String> {
        Ok(())
    }

    /// The script call failed (error or budget): discard what it buffered.
    fn rollback(&mut self) {}
}

/// The host shared with the script engine. The application keeps its own typed `Rc` to the same
/// object and must not hold a borrow while a script call runs (the call then fails with a host
/// error instead of panicking).
pub type SharedHost = Rc<RefCell<dyn Host>>;

/// A host function the script sees: global name and number of arguments (list a name twice for
/// two arities).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostFn {
    pub name: &'static str,
    pub arity: usize,
}

/// Sandbox limits; every script call gets a fresh budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Interpreter operations per call (statements, calls and loop turns; not wall time).
    pub max_operations: u64,
    pub max_call_levels: usize,
    pub max_expr_depth: usize,
    pub max_string: usize,
    pub max_array: usize,
    pub max_map: usize,
    /// Lines of `print` output kept per script.
    pub max_log_lines: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_operations: 200_000,
            max_call_levels: 32,
            max_expr_depth: 64,
            max_string: 4096,
            max_array: 4096,
            max_map: 1024,
            max_log_lines: 256,
        }
    }
}

#[derive(Clone)]
struct HostFault {
    function: String,
    message: String,
}

const BUDGET: &str = "operation budget";

/// The maths a script gets: `sqrt`, `floor`, `ceiling`, `round`, `int`, `to_float` and `to_int`
/// are IEEE-exact (so is `abs`, `min` and `max` from the core packages). Trigonometry, `exp`,
/// `ln`, `log` and `**` are not offered: they call the C library and differ by platform.
fn register_exact_math(e: &mut Engine) {
    e.register_fn("sqrt", |x: f64| x.sqrt());
    e.register_fn("floor", |x: f64| x.floor());
    e.register_fn("ceiling", |x: f64| x.ceil());
    e.register_fn("round", |x: f64| x.round());
    e.register_fn("int", |x: f64| x.trunc());
    e.register_fn("to_float", |x: i64| x as f64);
    e.register_fn("to_float", |x: f64| x);
    e.register_fn("is_nan", |x: f64| x.is_nan());
    e.register_fn("is_finite", |x: f64| x.is_finite());
    e.register_fn("to_int", |x: f64| -> Result<i64, Box<EvalAltResult>> {
        if x.is_finite() && x.abs() < 9.0e18 {
            Ok(x as i64)
        } else {
            Err(format!("{x} does not fit an integer").into())
        }
    });
}

/// A compiled script with its persistent state (`this` inside its functions).
pub struct Script {
    engine: Engine,
    ast: AST,
    file: String,
    source: String,
    state: Dynamic,
    host: SharedHost,
    limits: Limits,
    log: Rc<RefCell<Vec<String>>>,
    ops: Rc<Cell<u64>>,
}

fn at(pos: Position) -> (usize, usize) {
    (pos.line().unwrap_or(0), pos.position().unwrap_or(0))
}

impl Script {
    /// Compile `source` (named `file` in errors) against the host functions it may call.
    ///
    /// # Errors
    /// `ScriptError::Parse` with the line and column of the first syntax error.
    pub fn compile(
        file: &str,
        source: &str,
        limits: Limits,
        host_fns: &[HostFn],
        host: SharedHost,
    ) -> Result<Self, ScriptError> {
        let log = Rc::new(RefCell::new(Vec::<String>::new()));
        let ops = Rc::new(Cell::new(0_u64));
        // A raw engine with the language, arithmetic, comparison, string, array and map packages;
        // the maths package (trigonometry, exp, pow: C library results that differ by platform)
        // is replaced by the exact functions below.
        let mut engine = Engine::new_raw();
        CorePackage::new().register_into_engine(&mut engine);
        LogicPackage::new().register_into_engine(&mut engine);
        BasicArrayPackage::new().register_into_engine(&mut engine);
        BasicMapPackage::new().register_into_engine(&mut engine);
        MoreStringPackage::new().register_into_engine(&mut engine);
        register_exact_math(&mut engine);
        for s in ["eval", "**", "**="] {
            engine.disable_symbol(s);
        }
        // The budget is counted in `on_progress`: the interpreter's own limit reports no line.
        engine.set_max_call_levels(limits.max_call_levels);
        engine.set_max_expr_depths(limits.max_expr_depth, limits.max_expr_depth);
        engine.set_max_string_size(limits.max_string);
        engine.set_max_array_size(limits.max_array);
        engine.set_max_map_size(limits.max_map);
        engine.set_strict_variables(true);
        engine.set_fail_on_invalid_map_property(true);
        let (l1, l2, cap) = (log.clone(), log.clone(), limits.max_log_lines);
        engine.on_print(move |s| {
            let mut l = l1.borrow_mut();
            if l.len() < cap {
                l.push(s.to_owned());
            }
        });
        engine.on_debug(move |s, _, pos| {
            let mut l = l2.borrow_mut();
            if l.len() < cap {
                l.push(format!("line {}: {s}", pos.line().unwrap_or(0)));
            }
        });
        let (counter, budget) = (ops.clone(), limits.max_operations);
        engine.on_progress(move |n| {
            counter.set(n);
            (n > budget).then(|| Dynamic::from(BUDGET))
        });
        for hf in host_fns {
            let (h, name) = (host.clone(), hf.name);
            engine.register_raw_fn(
                name,
                vec![TypeId::of::<Dynamic>(); hf.arity],
                move |ctx, args| {
                    let pos = ctx.call_position();
                    let fault = |message: String| -> Box<EvalAltResult> {
                        EvalAltResult::ErrorRuntime(
                            Dynamic::from(HostFault {
                                function: name.to_owned(),
                                message,
                            }),
                            pos,
                        )
                        .into()
                    };
                    let mut vals = Vec::with_capacity(args.len());
                    for a in args.iter() {
                        vals.push(
                            Value::from_dynamic(a)
                                .map_err(|ty| fault(format!("an argument of type `{ty}`")))?,
                        );
                    }
                    let mut host = h
                        .try_borrow_mut()
                        .map_err(|_| fault("the host is borrowed by the application".to_owned()))?;
                    host.call(name, vals).map(|v| v.to_dynamic()).map_err(fault)
                },
            );
        }
        let ast = engine.compile(source).map_err(|e| {
            let (line, column) = at(e.position());
            ScriptError::Parse {
                file: file.to_owned(),
                line,
                column,
                message: e.err_type().to_string(),
            }
        })?;
        Ok(Self {
            engine,
            ast,
            file: file.to_owned(),
            source: source.to_owned(),
            state: Dynamic::from_map(rhai::Map::new()),
            host,
            limits,
            log,
            ops,
        })
    }

    pub fn file(&self) -> &str {
        &self.file
    }

    pub fn limits(&self) -> Limits {
        self.limits
    }

    /// Whether the script defines `name` with `arity` parameters.
    pub fn has_fn(&self, name: &str, arity: usize) -> bool {
        self.ast
            .iter_functions()
            .any(|f| f.name == name && f.params.len() == arity)
    }

    /// Operations the last call used (all of them, also when it failed).
    pub fn last_operations(&self) -> u64 {
        self.ops.get()
    }

    /// `print` and `debug` output since the last call to this function.
    pub fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut *self.log.borrow_mut())
    }

    /// The script's persistent state (`this` in its functions), a map.
    pub fn state(&self) -> Value {
        Value::from_dynamic(&self.state).unwrap_or_default()
    }

    /// Replace the state (a hot reload carries the old one over).
    pub fn set_state(&mut self, state: &Value) {
        self.state = match state.to_dynamic() {
            d if d.is_map() => d,
            _ => Dynamic::from_map(rhai::Map::new()),
        };
    }

    /// Call the script function `name`. Host changes made during the call are committed when it
    /// returns `Ok` and rolled back otherwise; the state is restored on failure too.
    ///
    /// # Errors
    /// Any [`ScriptError`]; the application is left as it was before the call.
    pub fn call(&mut self, name: &str, args: &[Value]) -> Result<Value, ScriptError> {
        if !self.has_fn(name, args.len()) {
            return Err(ScriptError::MissingFunction {
                file: self.file.clone(),
                name: name.to_owned(),
                arity: args.len(),
            });
        }
        let dyn_args: Vec<Dynamic> = args.iter().map(Value::to_dynamic).collect();
        let saved = self.state.clone();
        self.ops.set(0);
        let mut scope = Scope::new();
        let opts = CallFnOptions::new()
            .eval_ast(false)
            .rewind_scope(true)
            .bind_this_ptr(&mut self.state);
        let out = self
            .engine
            .call_fn_with_options::<Dynamic>(opts, &mut scope, &self.ast, name, dyn_args);
        let result = match out {
            Ok(d) => Value::from_dynamic(&d).map_err(|ty| ScriptError::Value {
                file: self.file.clone(),
                ty,
            }),
            Err(e) => Err(self.map_error(name, &e)),
        };
        let result = result.and_then(|v| {
            self.host
                .try_borrow_mut()
                .map_err(|_| "the host is borrowed by the application".to_owned())
                .and_then(|mut h| h.commit())
                .map(|()| v)
                .map_err(|message| ScriptError::Host {
                    file: self.file.clone(),
                    line: 0,
                    function: "commit".to_owned(),
                    message,
                })
        });
        if result.is_err() {
            self.state = saved;
            if let Ok(mut h) = self.host.try_borrow_mut() {
                h.rollback();
            }
        }
        result
    }

    /// Line of `fn name(` in the source (1-based), 0 when not found. The interpreter reports no
    /// position for a budget or limit stop that happened inside a function (it replaces the
    /// position of a system error by the call site, which is none for the entry function), so the
    /// error names the function and the line it is defined on.
    fn def_line(&self, name: &str) -> usize {
        self.source
            .lines()
            .position(|l| {
                l.trim_start()
                    .strip_prefix("fn ")
                    .is_some_and(|r| r.trim_start().starts_with(name))
            })
            .map_or(0, |i| i + 1)
    }

    fn map_error(&self, entry: &str, e: &EvalAltResult) -> ScriptError {
        let file = self.file.clone();
        match e {
            EvalAltResult::ErrorInFunctionCall(_, _, inner, _) => self.map_error(entry, inner),
            EvalAltResult::ErrorTerminated(t, pos) if t.to_string() == BUDGET => {
                ScriptError::Budget {
                    file,
                    function: entry.to_owned(),
                    line: at(*pos).0.max(self.def_line(entry)),
                    limit: self.limits.max_operations,
                }
            }
            EvalAltResult::ErrorStackOverflow(pos) => ScriptError::Limit {
                file,
                function: entry.to_owned(),
                line: at(*pos).0.max(self.def_line(entry)),
                what: format!("call depth over {}", self.limits.max_call_levels),
            },
            EvalAltResult::ErrorDataTooLarge(what, pos) => ScriptError::Limit {
                file,
                function: entry.to_owned(),
                line: at(*pos).0.max(self.def_line(entry)),
                what: what.clone(),
            },
            EvalAltResult::ErrorRuntime(v, pos) => match v.clone().try_cast::<HostFault>() {
                Some(f) => ScriptError::Host {
                    file,
                    line: at(*pos).0,
                    function: f.function,
                    message: f.message,
                },
                None => ScriptError::Runtime {
                    file,
                    line: at(*pos).0,
                    column: at(*pos).1,
                    message: v.to_string(),
                },
            },
            other => {
                let (line, column) = at(other.position());
                ScriptError::Runtime {
                    file,
                    line,
                    column,
                    message: other.to_string(),
                }
            }
        }
    }
}
