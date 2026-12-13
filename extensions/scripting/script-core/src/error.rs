use thiserror::Error;

/// A script failure, always with the file name and the 1-based line it happened on (0 when the
/// interpreter has no position, for example a missing function).
#[derive(Debug, Clone, PartialEq, Error)]
pub enum ScriptError {
    #[error("{file}:{line}:{column}: syntax error: {message}")]
    Parse {
        file: String,
        line: usize,
        column: usize,
        message: String,
    },
    #[error("{file}:{line}:{column}: {message}")]
    Runtime {
        file: String,
        line: usize,
        column: usize,
        message: String,
    },
    /// The call used more operations than `Limits::max_operations`. The interpreter gives no
    /// position for this stop, so `line` is where `function` (the called one) is defined.
    #[error("{file}:{line}: operation budget of {limit} exceeded in `{function}`")]
    Budget {
        file: String,
        function: String,
        line: usize,
        limit: u64,
    },
    /// A size, depth or call-level limit was hit (string, array, map, expression or recursion).
    /// `line` is where `function` (the called one) is defined, as for `Budget`.
    #[error("{file}:{line}: limit exceeded in `{function}`: {what}")]
    Limit {
        file: String,
        function: String,
        line: usize,
        what: String,
    },
    /// The host refused a call.
    #[error("{file}:{line}: host function `{function}` failed: {message}")]
    Host {
        file: String,
        line: usize,
        function: String,
        message: String,
    },
    #[error("{file}: no function `{name}` with {arity} argument(s)")]
    MissingFunction {
        file: String,
        name: String,
        arity: usize,
    },
    #[error("{file}: a value of type `{ty}` cannot cross the host boundary")]
    Value { file: String, ty: String },
    #[error("{path}: {message}")]
    Io { path: String, message: String },
}
