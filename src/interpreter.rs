use crate::ast::{BinaryOp, Expr, FunctionParameter, Program, Stmt, UnaryOp}; // Import AST types
use crate::builtins::env as env_builtins; // Environment variable functions
use crate::builtins::file_io; // Import file I/O functions
use crate::builtins::http; // Import HTTP functions
use crate::builtins::json; // Import JSON functions
use crate::builtins::module_loader; // Import module loader
use crate::builtins::regex; // Import regex functions
use crate::token::TokenInfo; // Import necessary types from the Token module
use chrono::{DateTime, Datelike, Local};
use std::cell::RefCell;
use std::collections::HashMap; // Import HashMap for variable storage
use std::fmt;
use std::io::{self, Write};
use std::rc::Rc;
use std::sync::Arc;

// Define a custom result type for handling returns
#[derive(Debug, Clone)]
pub enum ControlFlow {
    None,
    Return(Value),
    /// Self-tail call: callee has already evaluated argument values for the enclosing function.
    TailRecursive(Vec<Value>),
    /// `break;` — leave the innermost loop (the parser only allows it inside loops)
    Break,
    /// `continue;` — skip to the next iteration of the innermost loop
    Continue,
}

#[allow(dead_code)]
#[derive(Clone)]
pub enum Value {
    Number(f64),    // Numeric value
    String(String), // String value
    Boolean(bool),  // Boolean value
    // Arrays and objects are shared references: assigning or passing one shares it, and
    // changes made through any reference (including `this` in methods) are seen by all.
    FixedArray(ArrayRef),
    DynamicArray(ArrayRef),
    Object(ObjectRef), // Object with key-value pairs
    Class {
        name: String,
        superclass: Option<String>,
        prototype: HashMap<String, Value>,
    },
    Date(DateTime<Local>), // Date/time value
    Nil,                   // Nil (no value)
    /// A user function: parameters, body, and the scope it was declared in (None for
    /// top-level functions). Keeping that scope alive is what makes closures work.
    Function(Vec<FunctionParameter>, Box<Stmt>, Option<ScopeRef>),
    NativeFunction(std::sync::Arc<dyn Fn(Vec<Value>) -> Result<Value, String> + Send + Sync>), // Native function
}

/// The variables of one function call, linked to the scope the function was declared in.
/// Lookups walk this chain, then the globals (lexical scoping).
pub struct Scope {
    vars: RefCell<HashMap<String, Value>>,
    parent: Option<ScopeRef>,
}
pub type ScopeRef = Rc<Scope>;

impl Scope {
    fn new(vars: HashMap<String, Value>, parent: Option<ScopeRef>) -> ScopeRef {
        Rc::new(Scope {
            vars: RefCell::new(vars),
            parent,
        })
    }
}

/// Shared, mutable array storage.
pub type ArrayRef = Rc<RefCell<Vec<Value>>>;
/// Shared, mutable object storage.
pub type ObjectRef = Rc<RefCell<HashMap<String, Value>>>;

/// How deep printing, JSON conversion and `==` follow nested arrays/objects. Objects can
/// contain themselves (`o.self = o`), so this keeps those operations from recursing forever.
const MAX_NESTING: usize = 64;

impl Value {
    /// A new dynamic array `{...}`.
    pub fn array(items: Vec<Value>) -> Value {
        Value::DynamicArray(Rc::new(RefCell::new(items)))
    }

    /// A new fixed array `[...]`.
    pub fn fixed_array(items: Vec<Value>) -> Value {
        Value::FixedArray(Rc::new(RefCell::new(items)))
    }

    /// A new object.
    pub fn object(fields: HashMap<String, Value>) -> Value {
        Value::Object(Rc::new(RefCell::new(fields)))
    }

    fn render(&self, depth: usize) -> String {
        if depth > MAX_NESTING {
            return "...".to_string();
        }
        match self {
            Value::FixedArray(arr) => {
                let items: Vec<String> = arr.borrow().iter().map(|v| v.render(depth + 1)).collect();
                format!("[{}]", items.join(", "))
            }
            Value::DynamicArray(arr) => {
                let items: Vec<String> = arr.borrow().iter().map(|v| v.render(depth + 1)).collect();
                format!("{{{}}}", items.join(", "))
            }
            Value::Object(obj) => {
                let pairs: Vec<String> = obj
                    .borrow()
                    .iter()
                    .filter(|(key, _)| key.as_str() != "__proto")
                    .map(|(key, value)| format!("{key}: {}", value.render(depth + 1)))
                    .collect();
                format!("{{ {} }}", pairs.join(", "))
            }
            other => other.to_string(),
        }
    }

    fn json_at(&self, depth: usize) -> serde_json::Value {
        if depth > MAX_NESTING {
            return serde_json::Value::Null;
        }
        match self {
            Value::FixedArray(arr) | Value::DynamicArray(arr) => serde_json::Value::Array(
                arr.borrow().iter().map(|v| v.json_at(depth + 1)).collect(),
            ),
            Value::Object(map) => serde_json::Value::Object(
                map.borrow()
                    .iter()
                    .filter(|(key, _)| key.as_str() != "__proto")
                    .map(|(k, v)| (k.clone(), v.json_at(depth + 1)))
                    .collect(),
            ),
            other => other.to_json(),
        }
    }

    fn equal_at(&self, other: &Value, depth: usize) -> bool {
        if depth > MAX_NESTING {
            return false;
        }
        match (self, other) {
            (Value::FixedArray(a), Value::FixedArray(b))
            | (Value::DynamicArray(a), Value::DynamicArray(b)) => {
                if Rc::ptr_eq(a, b) {
                    return true;
                }
                let (a, b) = (a.borrow(), b.borrow());
                a.len() == b.len()
                    && a.iter()
                        .zip(b.iter())
                        .all(|(x, y)| x.equal_at(y, depth + 1))
            }
            (Value::Object(a), Value::Object(b)) => {
                if Rc::ptr_eq(a, b) {
                    return true;
                }
                let (a, b) = (a.borrow(), b.borrow());
                a.len() == b.len()
                    && a.iter()
                        .all(|(k, v)| b.get(k).is_some_and(|w| v.equal_at(w, depth + 1)))
            }
            _ => self.is_equal_scalar(other),
        }
    }
}

impl std::fmt::Debug for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Value::Number(n) => write!(f, "Number({:?})", n),
            Value::String(s) => write!(f, "String({:?})", s),
            Value::Boolean(b) => write!(f, "Boolean({:?})", b),
            Value::FixedArray(_) => write!(f, "FixedArray({})", self.render(0)),
            Value::DynamicArray(_) => write!(f, "DynamicArray({})", self.render(0)),
            Value::Object(_) => write!(f, "Object({})", self.render(0)),
            Value::Class {
                name,
                superclass,
                prototype,
            } => write!(
                f,
                "Class(name={name:?}, superclass={superclass:?}, prototype={prototype:?})"
            ),
            Value::Date(dt) => write!(f, "Date({:?})", dt),
            Value::Nil => write!(f, "Nil"),
            Value::Function(params, ..) => write!(f, "Function({:?}, <body>)", params),
            Value::NativeFunction(_) => write!(f, "NativeFunction(<fn>)"),
        }
    }
}

// Implement Display trait for Value
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Number(n) => write!(f, "{n}"), // Convert number to string
            Value::String(s) => write!(f, "{s}"), // Clone string
            Value::Boolean(b) => write!(f, "{b}"), // Convert bool to string
            Value::Nil => write!(f, "nil"),       // Nil as "nil"
            Value::Function(params, ..) => {
                let params_str = params
                    .iter()
                    .map(|p| p.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                write!(f, "function({params_str}) {{ ... }}")
            }
            Value::FixedArray(_) | Value::DynamicArray(_) | Value::Object(_) => {
                write!(f, "{}", self.render(0))
            }
            Value::Class { name, .. } => write!(f, "<class {name}>"),
            Value::Date(dt) => {
                write!(f, "{}", dt.format("%Y-%m-%d %H:%M:%S"))
            }
            Value::NativeFunction(_) => write!(f, "<native function>"),
        }
    }
}

// Implement methods for Value
impl Value {
    // Convert Value to serde_json::Value for JSON serialization
    pub fn to_json(&self) -> serde_json::Value {
        match self {
            Value::Nil => serde_json::Value::Null,
            Value::Boolean(b) => serde_json::Value::Bool(*b),
            // Whole numbers as integers (1, not 1.0); NaN/infinity have no JSON form.
            Value::Number(n) if n.fract() == 0.0 && n.abs() < 9_007_199_254_740_992.0 => {
                serde_json::Value::Number(serde_json::Number::from(*n as i64))
            }
            Value::Number(n) => serde_json::Number::from_f64(*n)
                .map(serde_json::Value::Number)
                .unwrap_or(serde_json::Value::Null),
            Value::String(s) => serde_json::Value::String(s.clone()),
            Value::FixedArray(_) | Value::DynamicArray(_) | Value::Object(_) => self.json_at(0),
            Value::Function(..) => serde_json::Value::String("[Function]".to_string()),
            Value::Date(datetime) => serde_json::Value::String(datetime.to_rfc3339()),
            Value::NativeFunction(_) => serde_json::Value::String("[Native Function]".to_string()),
            Value::Class { name, .. } => serde_json::Value::String(format!("[Class:{name}]")),
        }
    }

    // Convert serde_json::Value to Value
    pub fn from_json(json_val: serde_json::Value) -> Value {
        match json_val {
            serde_json::Value::Null => Value::Nil,
            serde_json::Value::Bool(b) => Value::Boolean(b),
            serde_json::Value::Number(n) => Value::Number(n.as_f64().unwrap_or(0.0)),
            serde_json::Value::String(s) => Value::String(s),
            serde_json::Value::Array(arr) => {
                let values: Vec<Value> = arr.into_iter().map(Value::from_json).collect();
                Value::fixed_array(values)
            }
            serde_json::Value::Object(obj) => {
                let mut map = HashMap::new();
                for (k, v) in obj {
                    map.insert(k, Value::from_json(v));
                }
                Value::object(map)
            }
        }
    }

    // Check if the value is truthy (for conditionals)
    /// Runtime type name, matching the type-annotation names where possible.
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Number(n) if n.fract() == 0.0 => "Integer",
            Value::Number(_) => "Float",
            Value::String(_) => "String",
            Value::Boolean(_) => "Boolean",
            Value::FixedArray(_) => "Array",
            Value::DynamicArray(_) => "DynamicArray",
            Value::Object(_) => "Object",
            Value::Class { .. } => "Class",
            Value::Date(_) => "Date",
            Value::Nil => "Nil",
            Value::Function(..) | Value::NativeFunction(_) => "Function",
        }
    }

    fn is_truthy(&self) -> bool {
        match self {
            Value::Boolean(b) => *b, // Boolean: use its value
            Value::Nil => false,     // Nil is always false
            _ => true,               // All other values are truthy
        }
    }

    /// `==`: compares array and object contents (not identity).
    pub(crate) fn is_equal(&self, other: &Value) -> bool {
        self.equal_at(other, 0)
    }

    fn is_equal_scalar(&self, other: &Value) -> bool {
        match (self, other) {
            (Value::Number(a), Value::Number(b)) => a == b,
            (Value::String(a), Value::String(b)) => a == b,
            (Value::Boolean(a), Value::Boolean(b)) => a == b,
            (Value::Nil, Value::Nil) => true,
            (Value::NativeFunction(_), _) | (_, Value::NativeFunction(_)) => false,
            (Value::Class { name: a, .. }, Value::Class { name: b, .. }) => a == b,
            _ => false,
        }
    }
}

/// The message of an error without its source-location context (for `catch (e)`).
fn error_summary(message: &str) -> String {
    let first = message.split("\n   --> ").next().unwrap_or(message).trim();
    first.strip_prefix("error: ").unwrap_or(first).to_string()
}

/// Find `name` on an object or along its `__proto` chain. Also returns the fields of the
/// object that defines it (the method's owner, which `super` starts from).
fn lookup_in_proto_chain(start: &ObjectRef, name: &str) -> Option<(Value, HashMap<String, Value>)> {
    let mut cur = start.clone();
    for _ in 0..64 {
        let next = {
            let fields = cur.borrow();
            if let Some(v) = fields.get(name) {
                return Some((v.clone(), fields.clone()));
            }
            match fields.get("__proto") {
                Some(Value::Object(next)) => next.clone(),
                _ => return None,
            }
        };
        cur = next;
    }
    None
}

// Define the Interpreter struct, which executes the AST
pub struct Interpreter {
    pub(crate) globals: HashMap<String, Value>, // Store global variables
    /// Call frames: locals + argument slots for nested user calls (avoid cloning all globals).
    call_stack: Vec<ScopeRef>,
    /// Active user function names matching `call_stack`; used only for tail-call detection.
    fn_ctx: Vec<String>,
    /// Stack of method-owner prototypes for supporting `super.*()` inside methods.
    method_owner_stack: Vec<HashMap<String, Value>>,
    tokens: Option<Vec<TokenInfo>>,
    current: usize,    // Current position in the token stream
    source: String,    // Source code for error reporting
    file_path: String, // File path for error reporting
    /// When true, skip stdout/stderr from program `print` / `printLn` / `printErr` and readLine prompts.
    quiet: bool,
}

// Implement methods for Interpreter
impl Interpreter {
    // Create a new Interpreter
    pub fn new(tokens: Option<Vec<TokenInfo>>) -> Self {
        let mut interp = Self {
            globals: HashMap::new(), // Start with empty globals
            call_stack: Vec::new(),
            fn_ctx: Vec::new(),
            method_owner_stack: Vec::new(),
            tokens: Some(tokens.unwrap_or_default()),
            current: 0, // Start at the first token
            source: String::new(),
            file_path: String::new(),
            quiet: false,
        };
        interp.register_natives();
        interp
    }

    // Create a new Interpreter with source code for better error reporting
    pub fn new_with_source(
        tokens: Option<Vec<TokenInfo>>,
        source: String,
        file_path: String,
    ) -> Self {
        let mut interp = Self {
            globals: HashMap::new(),
            call_stack: Vec::new(),
            fn_ctx: Vec::new(),
            method_owner_stack: Vec::new(),
            tokens: Some(tokens.unwrap_or_default()),
            current: 0,
            source,
            file_path,
            quiet: false,
        };
        interp.register_natives();
        interp
    }

    /// Register built-in native functions (file I/O, JSON, regex, HTTP, env, test hooks).
    fn register_natives(&mut self) {
        file_io::register(&mut self.globals);
        json::register(&mut self.globals);
        regex::register(&mut self.globals);
        http::register(&mut self.globals);
        env_builtins::register(&mut self.globals);
        crate::builtins::testing::register(&mut self.globals);
        crate::builtins::system::register(&mut self.globals);
        // Test hook used by tests/*.pg: aborts the program so the test exits non-zero.
        self.globals.insert(
            "__assert_fail".to_string(),
            Value::NativeFunction(Arc::new(|_args| Err("Assertion failed".to_string()))),
        );
    }

    pub fn set_quiet(&mut self, quiet: bool) {
        self.quiet = quiet;
    }

    /// Path of the file being executed (for module resolution). Empty in REPL.
    pub(crate) fn file_path(&self) -> &str {
        &self.file_path
    }

    /// Declare a variable in the current scope (`let`, function/class declarations,
    /// imports): a local inside a function call, otherwise a global.
    pub(crate) fn define_var(&mut self, name: &str, value: Value) {
        if let Some(scope) = self.call_stack.last() {
            scope.vars.borrow_mut().insert(name.to_string(), value);
        } else {
            self.globals.insert(name.to_string(), value);
        }
    }

    /// Update an existing variable (`x = ...`, `x++`, in-place array methods) where it is
    /// defined, searching scopes in the same order as lookups, so a function can update a
    /// global. Assigning to a name that does not exist yet defines it in the current scope.
    pub(crate) fn assign_var(&mut self, name: &str, value: Value) {
        let mut scope = self.call_stack.last().cloned();
        while let Some(current) = scope {
            if let Some(slot) = current.vars.borrow_mut().get_mut(name) {
                *slot = value;
                return;
            }
            scope = current.parent.clone();
        }
        if let Some(slot) = self.globals.get_mut(name) {
            *slot = value;
            return;
        }
        self.define_var(name, value);
    }

    fn lookup_var_clone(&self, name: &str) -> Option<Value> {
        // The current call's scope, then the scopes it was declared in, then globals.
        let mut scope = self.call_stack.last().cloned();
        while let Some(current) = scope {
            if let Some(v) = current.vars.borrow().get(name) {
                return Some(v.clone());
            }
            scope = current.parent.clone();
        }
        self.globals.get(name).cloned()
    }

    fn check_fn_arity(
        fn_label: &str,
        params: &[FunctionParameter],
        got: usize,
    ) -> Result<(), String> {
        let required = params.iter().take_while(|p| !p.optional).count();
        if got < required || got > params.len() {
            return Err(format!(
                "Function '{fn_label}' expects {}..{} arguments, got {got}",
                required,
                params.len()
            ));
        }
        Ok(())
    }

    fn finalize_call_argv(
        params: &[FunctionParameter],
        mut raw: Vec<Value>,
        fn_label: &str,
    ) -> Result<Vec<Value>, String> {
        Self::check_fn_arity(fn_label, params, raw.len())?;
        while raw.len() < params.len() {
            raw.push(Value::Nil);
        }
        Ok(raw)
    }

    fn invoke_user_function(
        &mut self,
        fn_name: &str,
        params: &[FunctionParameter],
        body: &Stmt,
        captured: Option<ScopeRef>,
        mut argv: Vec<Value>,
    ) -> Result<Value, String> {
        loop {
            argv = Self::finalize_call_argv(params, argv, fn_name)?;

            let mut bindings = HashMap::with_capacity(params.len().saturating_add(2));
            for (i, param) in params.iter().enumerate() {
                bindings.insert(param.name.clone(), argv[i].clone());
            }

            // The call's scope links to the scope the function was declared in.
            self.call_stack.push(Scope::new(bindings, captured.clone()));
            self.fn_ctx.push(fn_name.to_string());

            let flow_result = self.execute_stmt(body);

            self.fn_ctx.pop();

            match flow_result {
                Ok(ControlFlow::TailRecursive(mut next_argv)) => {
                    self.call_stack.pop();
                    next_argv = Self::finalize_call_argv(params, next_argv, fn_name)?;
                    argv = next_argv;
                    continue;
                }
                Ok(ControlFlow::Return(v)) => {
                    self.call_stack.pop();
                    return Ok(v);
                }
                Ok(ControlFlow::None) => {
                    self.call_stack.pop();
                    return Ok(Value::Nil);
                }
                // The parser rejects these outside loops; this is a safety net.
                Ok(ControlFlow::Break | ControlFlow::Continue) => {
                    self.call_stack.pop();
                    return Err("`break`/`continue` can only be used inside a loop".to_string());
                }
                Err(e) => {
                    self.call_stack.pop();
                    return Err(e);
                }
            }
        }
    }

    /// Evaluate format and arguments (same side effects as printing) without producing output.
    fn evaluate_print_exprs(&mut self, format: &Expr, arguments: &[Expr]) -> Result<(), String> {
        let format_value = self.evaluate_expr(format)?;
        if !arguments.is_empty() && !matches!(format_value, Value::String(_)) {
            return Err("Format string must be a string".to_string());
        }
        for arg in arguments {
            let _ = self.evaluate_expr(arg)?;
        }
        Ok(())
    }

    // Generate a Rust-style error message
    fn error_with_context(&self, message: &str, line: usize, column: usize) -> String {
        let mut error = format!("{}\n", message);

        if !self.file_path.is_empty() {
            error.push_str(&format!("   --> {}:{line}:{column}\n", self.file_path));
        }

        // Get the source line if available
        if !self.source.is_empty() {
            let lines: Vec<&str> = self.source.lines().collect();
            if line > 0 && line <= lines.len() {
                let source_line = lines[line - 1];
                error.push_str("    |\n");
                error.push_str(&format!("{line:4} | {source_line}\n"));
                error.push_str(&format!("    | {}^", " ".repeat(column - 1)));
            }
        }

        error
    }

    // Interpret a program (execute all statements)
    /// Add `delta` to the numeric variable named by `operand` (for ++ and --), returning
    /// its (old, new) values.
    fn step_variable(
        &mut self,
        operand: &Expr,
        delta: f64,
        op: &str,
    ) -> Result<(Value, Value), String> {
        let Expr::Identifier { name, .. } = operand else {
            return Err(format!("{op} can only be applied to a variable"));
        };
        match self.evaluate_expr(operand)? {
            Value::Number(n) => {
                let new = Value::Number(n + delta);
                self.assign_var(name, new.clone());
                Ok((Value::Number(n), new))
            }
            other => Err(format!(
                "{op} needs a number, but '{name}' is {}",
                other.type_name()
            )),
        }
    }

    /// Convert a numeric index to a slot in an array of length `len`.
    fn array_slot(index: f64, len: usize) -> Result<usize, String> {
        if index < 0.0 || index.fract() != 0.0 || index as usize >= len {
            return Err(format!(
                "Index {index} out of bounds for array of length {len}"
            ));
        }
        Ok(index as usize)
    }

    /// Call a function value (user function, anonymous function or builtin) with `args`.
    /// A user function receives only as many arguments as it declares, so callbacks can
    /// take `(item)` or `(item, index)`.
    pub(crate) fn call_function_value(
        &mut self,
        function: &Value,
        mut args: Vec<Value>,
    ) -> Result<Value, String> {
        match function {
            Value::Function(params, body, captured) => {
                args.truncate(params.len());
                self.invoke_user_function("<callback>", params, body, captured.clone(), args)
            }
            Value::NativeFunction(f) => f(args),
            other => Err(format!("Expected a function, got {}", other.type_name())),
        }
    }

    /// Array methods that work on both fixed and dynamic arrays (most take a callback).
    /// Returns `None` for methods handled elsewhere (push, pop, length, ...).
    fn array_method(
        &mut self,
        array: &Value,
        items: ArrayRef,
        method: &str,
        arguments: &[Expr],
    ) -> Result<Option<Value>, String> {
        let is_fixed = matches!(array, Value::FixedArray(_));
        let args = |this: &mut Self,
                    count: std::ops::RangeInclusive<usize>|
         -> Result<Vec<Value>, String> {
            if !count.contains(&arguments.len()) {
                let expected = if count.start() == count.end() {
                    count.start().to_string()
                } else {
                    format!("{} to {}", count.start(), count.end())
                };
                return Err(format!(
                    "{method}() expects {expected} argument(s), got {}",
                    arguments.len()
                ));
            }
            arguments.iter().map(|a| this.evaluate_expr(a)).collect()
        };
        // Callbacks run on a snapshot, so they may change the array safely.
        let snapshot = || items.borrow().clone();
        let result = match method {
            "map" => {
                let f = args(self, 1..=1)?.remove(0);
                let mut out = Vec::new();
                for (i, item) in snapshot().into_iter().enumerate() {
                    out.push(self.call_function_value(&f, vec![item, Value::Number(i as f64)])?);
                }
                Value::array(out)
            }
            "filter" => {
                let f = args(self, 1..=1)?.remove(0);
                let mut out = Vec::new();
                for (i, item) in snapshot().into_iter().enumerate() {
                    let keep =
                        self.call_function_value(&f, vec![item.clone(), Value::Number(i as f64)])?;
                    if keep.is_truthy() {
                        out.push(item);
                    }
                }
                Value::array(out)
            }
            "forEach" => {
                let f = args(self, 1..=1)?.remove(0);
                for (i, item) in snapshot().into_iter().enumerate() {
                    self.call_function_value(&f, vec![item, Value::Number(i as f64)])?;
                }
                Value::Nil
            }
            "reduce" => {
                let mut given = args(self, 1..=2)?;
                let f = given.remove(0);
                let mut items_iter = snapshot().into_iter().enumerate();
                let mut acc = match given.pop() {
                    Some(initial) => initial,
                    None => match items_iter.next() {
                        Some((_, first)) => first,
                        None => {
                            return Err(
                                "reduce() of an empty array needs an initial value".to_string()
                            )
                        }
                    },
                };
                for (i, item) in items_iter {
                    acc = self.call_function_value(&f, vec![acc, item, Value::Number(i as f64)])?;
                }
                acc
            }
            "find" | "findIndex" | "some" | "every" => {
                let f = args(self, 1..=1)?.remove(0);
                let mut found = None;
                for (i, item) in snapshot().into_iter().enumerate() {
                    let hit = self
                        .call_function_value(&f, vec![item.clone(), Value::Number(i as f64)])?
                        .is_truthy();
                    if hit != (method == "every") {
                        found = Some((i, item));
                        break;
                    }
                }
                match (method, found) {
                    ("find", Some((_, item))) => item,
                    ("find", None) => Value::Nil,
                    ("findIndex", Some((i, _))) => Value::Number(i as f64),
                    ("findIndex", None) => Value::Number(-1.0),
                    ("some", found) => Value::Boolean(found.is_some()),
                    (_, found) => Value::Boolean(found.is_none()), // every
                }
            }
            "contains" | "indexOf" => {
                let needle = args(self, 1..=1)?.remove(0);
                let position = items.borrow().iter().position(|v| v.is_equal(&needle));
                if method == "contains" {
                    Value::Boolean(position.is_some())
                } else {
                    Value::Number(position.map_or(-1.0, |i| i as f64))
                }
            }
            "join" => {
                let given = args(self, 0..=1)?;
                let separator = match given.first() {
                    None => ",".to_string(),
                    Some(Value::String(sep)) => sep.clone(),
                    Some(other) => {
                        return Err(format!(
                            "join() separator must be a string, got {}",
                            other.type_name()
                        ))
                    }
                };
                let parts: Vec<String> = items.borrow().iter().map(|v| v.to_string()).collect();
                Value::String(parts.join(&separator))
            }
            "sort" => {
                let comparator = args(self, 0..=1)?.pop();
                let mut sorted = snapshot();
                let mut failure: Option<String> = None;
                sorted.sort_by(|a, b| {
                    if failure.is_some() {
                        return std::cmp::Ordering::Equal;
                    }
                    let order = match &comparator {
                        // comparator(a, b) < 0 puts a first, > 0 puts b first
                        Some(f) => match self.call_function_value(f, vec![a.clone(), b.clone()]) {
                            Ok(Value::Number(n)) => n.partial_cmp(&0.0).ok_or_else(|| {
                                "sort() comparator returned NaN".to_string()
                            }),
                            Ok(other) => Err(format!(
                                "sort() comparator must return a number, got {}",
                                other.type_name()
                            )),
                            Err(e) => Err(e),
                        },
                        None => match (a, b) {
                            (Value::Number(x), Value::Number(y)) => x
                                .partial_cmp(y)
                                .ok_or_else(|| "cannot sort NaN".to_string()),
                            (Value::String(x), Value::String(y)) => Ok(x.cmp(y)),
                            _ => Err(format!(
                                "sort() without a comparator needs all numbers or all strings (found {} and {})",
                                a.type_name(),
                                b.type_name()
                            )),
                        },
                    };
                    order.unwrap_or_else(|e| {
                        failure = Some(e);
                        std::cmp::Ordering::Equal
                    })
                });
                if let Some(e) = failure {
                    return Err(e);
                }
                if is_fixed {
                    Value::fixed_array(sorted) // fixed arrays can't change: a sorted copy
                } else {
                    *items.borrow_mut() = sorted; // dynamic arrays sort in place
                    array.clone()
                }
            }
            _ => return Ok(None),
        };
        Ok(Some(result))
    }

    /// Point error messages at new source text (the REPL calls this for each entry).
    pub(crate) fn set_source(&mut self, source: String, file_path: String) {
        self.source = source;
        self.file_path = file_path;
    }

    /// Evaluate a single expression and return its value (REPL expression echo).
    pub(crate) fn eval_expression(&mut self, expr: &Expr) -> Result<Value, String> {
        self.evaluate_expr(expr)
    }

    /// Variables, functions and classes defined by the program (excluding builtins and
    /// internal `__` names), sorted by name.
    pub(crate) fn user_globals(&self) -> Vec<(String, Value)> {
        let mut globals: Vec<(String, Value)> = self
            .globals
            .iter()
            .filter(|(name, value)| {
                !name.starts_with("__") && !matches!(value, Value::NativeFunction(_))
            })
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect();
        globals.sort_by(|a, b| a.0.cmp(&b.0));
        globals
    }

    pub fn interpret(&mut self, program: Program, tokens: Vec<TokenInfo>) -> Result<(), String> {
        self.tokens = Some(tokens);
        self.current = 0; // Reset to the beginning of the token stream
        for statement in program.statements {
            // Loop through all statements
            match self.execute_stmt(&statement)? {
                // Execute each statement
                ControlFlow::Return(_) => {
                    return Err("Return statement not allowed outside function".to_string());
                }
                ControlFlow::TailRecursive(_) => {
                    return Err("Tail-return may only appear inside a user function.".to_string());
                }
                ControlFlow::Break | ControlFlow::Continue => {
                    return Err("`break`/`continue` can only be used inside a loop".to_string())
                }
                ControlFlow::None => continue,
            }
        }
        Ok(()) // Return Ok if all statements executed
    }

    pub(crate) fn execute_stmt(&mut self, stmt: &Stmt) -> Result<ControlFlow, String> {
        match stmt {
            Stmt::Return(expr) => match expr {
                Expr::FunctionCall {
                    name: callee,
                    arguments,
                    ..
                } if Some(callee.as_str()) == self.fn_ctx.last().map(|s| s.as_str()) => {
                    let mut argv = Vec::with_capacity(arguments.len());
                    for arg in arguments {
                        argv.push(self.evaluate_expr(arg)?);
                    }
                    Ok(ControlFlow::TailRecursive(argv))
                }
                _ => {
                    let value = self.evaluate_expr(expr)?;
                    Ok(ControlFlow::Return(value))
                }
            },
            Stmt::Expression(expr) => {
                self.evaluate_expr(expr)?; // Evaluate the expression
                Ok(ControlFlow::None) // No value to return
            }
            Stmt::PrintLn { format, arguments } => {
                if self.quiet {
                    self.evaluate_print_exprs(format, arguments)?;
                } else {
                    self.print_value(format, arguments, false)?;
                    println!();
                }
                Ok(ControlFlow::None)
            }
            Stmt::Print { format, arguments } => {
                if self.quiet {
                    self.evaluate_print_exprs(format, arguments)?;
                } else {
                    self.print_value(format, arguments, false)?;
                }
                Ok(ControlFlow::None)
            }
            Stmt::PrintErr { format, arguments } => {
                if self.quiet {
                    self.evaluate_print_exprs(format, arguments)?;
                } else {
                    self.print_value(format, arguments, true)?;
                    println!();
                }
                Ok(ControlFlow::None)
            }
            Stmt::VarDeclaration {
                pub_flag: _,
                name,
                type_annotation: _,
                initializer,
            } => {
                let value = if let Some(init) = initializer {
                    self.evaluate_expr(init)? // Evaluate initializer if present
                } else {
                    Value::Nil // Otherwise, use Nil
                };
                self.define_var(name, value); // Local when inside a user call
                Ok(ControlFlow::None)
            }
            Stmt::FunctionDeclaration {
                pub_flag: _,
                name,
                generics: _,
                parameters,
                return_type: _, // checked statically
                body,
            } => {
                // Capture the scope it is declared in, so it can use (and keep alive) the
                // enclosing function's variables: closures.
                let function_value = Value::Function(
                    parameters.clone(),
                    body.clone(),
                    self.call_stack.last().cloned(),
                );
                self.define_var(name, function_value);
                Ok(ControlFlow::None)
            }
            Stmt::Import { names, module, .. } => {
                let name_strings: Vec<String> = names.iter().map(|n| n.name.clone()).collect();
                module_loader::load_module(self, &name_strings, module)?;
                Ok(ControlFlow::None)
            }
            Stmt::Block(statements) => {
                for stmt in statements {
                    // Return / break / continue stop the block and propagate outward
                    match self.execute_stmt(stmt)? {
                        ControlFlow::None => continue,
                        flow => return Ok(flow),
                    }
                }
                Ok(ControlFlow::None)
            }
            Stmt::ForIn {
                variable,
                iterable,
                body,
            } => {
                // Iterate over a snapshot, so changing the collection in the loop is safe.
                let items: Vec<Value> = match self.evaluate_expr(iterable)? {
                    Value::FixedArray(items) | Value::DynamicArray(items) => items.borrow().clone(),
                    Value::String(text) => {
                        text.chars().map(|c| Value::String(c.to_string())).collect()
                    }
                    Value::Object(fields) => {
                        // Keys, sorted so the order is the same on every run
                        let mut keys: Vec<String> = fields
                            .borrow()
                            .keys()
                            .filter(|k| k.as_str() != "__proto")
                            .cloned()
                            .collect();
                        keys.sort();
                        keys.into_iter().map(Value::String).collect()
                    }
                    other => {
                        return Err(format!(
                            "for-in can loop over arrays, strings and objects, not {}",
                            other.type_name()
                        ))
                    }
                };
                for item in items {
                    self.define_var(variable, item);
                    match self.execute_stmt(body)? {
                        ControlFlow::Break => break,
                        ControlFlow::None | ControlFlow::Continue => {}
                        flow => return Ok(flow), // return
                    }
                }
                Ok(ControlFlow::None)
            }
            Stmt::Try {
                body,
                error_name,
                handler,
            } => {
                let (calls, fns, owners) = (
                    self.call_stack.len(),
                    self.fn_ctx.len(),
                    self.method_owner_stack.len(),
                );
                match self.execute_stmt(body) {
                    Ok(flow) => Ok(flow),
                    Err(message) => {
                        // Unwind anything the failed code left on the stacks.
                        self.call_stack.truncate(calls);
                        self.fn_ctx.truncate(fns);
                        self.method_owner_stack.truncate(owners);
                        self.define_var(error_name, Value::String(error_summary(&message)));
                        self.execute_stmt(handler)
                    }
                }
            }
            Stmt::Throw(value) => Err(match self.evaluate_expr(value)? {
                Value::String(message) => message,
                other => other.to_string(),
            }),
            Stmt::Break => Ok(ControlFlow::Break),
            Stmt::Continue => Ok(ControlFlow::Continue),
            Stmt::If {
                condition,
                then_branch,
                else_branch,
            } => {
                let condition_value = self.evaluate_expr(condition)?; // Evaluate the condition

                if condition_value.is_truthy() {
                    self.execute_stmt(then_branch) // Execute then branch if true
                } else if let Some(else_stmt) = else_branch {
                    self.execute_stmt(else_stmt) // Execute else branch if present
                } else {
                    Ok(ControlFlow::None)
                }
            }
            Stmt::While { condition, body } => {
                loop {
                    let condition_value = self.evaluate_expr(condition)?; // Evaluate the condition
                    if !condition_value.is_truthy() {
                        break; // Exit loop if condition is false
                    }
                    match self.execute_stmt(body)? {
                        // Execute loop body
                        ControlFlow::Return(value) => return Ok(ControlFlow::Return(value)),
                        ControlFlow::TailRecursive(argv) => {
                            return Ok(ControlFlow::TailRecursive(argv));
                        }
                        ControlFlow::Break => break,
                        ControlFlow::None | ControlFlow::Continue => continue,
                    }
                }
                Ok(ControlFlow::None)
            }
            Stmt::For {
                init,
                condition,
                update,
                body,
            } => {
                // Execute initialization if present
                if let Some(init_stmt) = init {
                    self.execute_stmt(init_stmt)?;
                }

                // Main loop
                loop {
                    // Check condition if present
                    if let Some(cond) = condition {
                        let condition_value = self.evaluate_expr(cond)?;
                        if !condition_value.is_truthy() {
                            break; // Exit loop if condition is false
                        }
                    }

                    // Execute loop body
                    match self.execute_stmt(body)? {
                        ControlFlow::Return(value) => return Ok(ControlFlow::Return(value)),
                        ControlFlow::TailRecursive(argv) => {
                            return Ok(ControlFlow::TailRecursive(argv));
                        }
                        ControlFlow::Break => break,
                        // `continue` still runs the update expression
                        ControlFlow::None | ControlFlow::Continue => {}
                    }

                    // Execute update if present
                    if let Some(upd) = update {
                        self.evaluate_expr(upd)?;
                    }
                }
                Ok(ControlFlow::None)
            }
            Stmt::ClassDeclaration {
                pub_flag: _,
                name,
                superclass,
                methods,
            } => {
                let mut proto = HashMap::new();

                if let Some(super_name) = superclass {
                    let Some(Value::Class { prototype, .. }) = self.globals.get(super_name) else {
                        return Err(format!("Undefined superclass '{}'", super_name));
                    };
                    proto.insert("__proto".to_string(), Value::object(prototype.clone()));
                }

                for m in methods {
                    let Stmt::FunctionDeclaration {
                        name: mname,
                        parameters,
                        body,
                        ..
                    } = m
                    else {
                        return Err("Invalid class body: expected method declarations".to_string());
                    };
                    proto.insert(
                        mname.clone(),
                        Value::Function(
                            parameters.clone(),
                            body.clone(),
                            self.call_stack.last().cloned(),
                        ),
                    );
                }

                let class_val = Value::Class {
                    name: name.clone(),
                    superclass: superclass.clone(),
                    prototype: proto,
                };
                self.define_var(name, class_val);
                Ok(ControlFlow::None)
            }
        }
    }

    fn print_value(
        &mut self,
        format: &Expr,
        arguments: &[Expr],
        is_err: bool,
    ) -> Result<(), String> {
        let format_value = self.evaluate_expr(format)?;

        if arguments.is_empty() {
            // Simple print: print value;
            if is_err {
                eprint!("{format_value}");
            } else {
                print!("{format_value}");
            }
            Ok(())
        } else {
            // Format string print: print "{}", value;
            let format_str = match format_value {
                Value::String(s) => s,
                _ => return Err("Format string must be a string".to_string()),
            };

            // Evaluate all arguments
            let arg_values: Vec<String> = arguments
                .iter()
                .map(|arg| self.evaluate_expr(arg).map(|v| v.to_string()))
                .collect::<Result<_, _>>()?;

            // Replace each '{}' in format_str with the corresponding argument
            let mut formatted = String::new();
            let mut parts = format_str.split("{}");
            let mut args_iter = arg_values.iter();

            if let Some(first) = parts.next() {
                formatted.push_str(first);
            }
            for part in parts {
                if let Some(arg) = args_iter.next() {
                    formatted.push_str(arg);
                } else {
                    formatted.push_str("{}"); // Not enough arguments, keep as is
                }
                formatted.push_str(part);
            }
            // If there are extra arguments, ignore them

            if is_err {
                eprint!("{formatted}"); // Print the value
            } else {
                print!("{formatted}"); // Print the value
            }
            Ok(())
        }
    }

    /// Attach a source location to an error unless an inner expression already did.
    fn add_context_once(&self, msg: String, line: usize, column: usize) -> String {
        if msg.contains("\n   --> ") {
            msg
        } else {
            self.error_with_context(&msg, line, column)
        }
    }

    /// Evaluate `object.method(arguments)`.
    fn eval_method_call(
        &mut self,
        object: &Expr,
        method: &str,
        arguments: &[Expr],
    ) -> Result<Value, String> {
        // Evaluate object once at the beginning
        let object_val = self.evaluate_expr(object)?;

        // Remove debug print in production
        // eprintln!("DEBUG: Method '{}' called on object type: {:?}", method, std::mem::discriminant(&object_val));

        // Dynamic dispatch for objects/instances:
        // If the object (or its "__proto" chain) holds a callable under `method`,
        // call it and bind `this` for user-defined functions. Track the owner proto
        // so `super.*()` can resolve to the owner's `__proto`.
        if let Value::Object(obj) = &object_val {
            if let Some((callable, owner)) = lookup_in_proto_chain(obj, method) {
                let mut evaluated_args = Vec::with_capacity(arguments.len());
                for arg in arguments {
                    evaluated_args.push(self.evaluate_expr(arg)?);
                }
                match callable {
                    Value::NativeFunction(f) => {
                        let mut argv = Vec::with_capacity(evaluated_args.len().saturating_add(1));
                        argv.push(object_val.clone());
                        argv.extend(evaluated_args);
                        return f(argv);
                    }
                    Value::Function(params, body, captured) => {
                        let argv = Self::finalize_call_argv(&params, evaluated_args, method)?;
                        let mut bindings = HashMap::with_capacity(params.len().saturating_add(3));
                        bindings.insert("this".to_string(), object_val.clone());
                        for (i, param) in params.iter().enumerate() {
                            bindings.insert(param.name.clone(), argv[i].clone());
                        }

                        self.call_stack.push(Scope::new(bindings, captured));
                        self.fn_ctx.push(method.to_string());
                        self.method_owner_stack.push(owner);
                        let flow_result = self.execute_stmt(body.as_ref());
                        self.method_owner_stack.pop();
                        self.fn_ctx.pop();
                        self.call_stack.pop();
                        return match flow_result? {
                            ControlFlow::Return(v) => Ok(v),
                            ControlFlow::TailRecursive(_) => {
                                Err("Tail-return is only allowed from within a function"
                                    .to_string())
                            }
                            ControlFlow::None => Ok(Value::Nil),
                            ControlFlow::Break | ControlFlow::Continue => {
                                Err("`break`/`continue` can only be used inside a loop".to_string())
                            }
                        };
                    }
                    other => {
                        return Err(format!("Method '{method}' is not callable (got {other})"));
                    }
                }
            }
        }

        if let Value::FixedArray(items) | Value::DynamicArray(items) = &object_val {
            if let Some(result) =
                self.array_method(&object_val, items.clone(), method, arguments)?
            {
                return Ok(result);
            }
        }

        match method {
            "replaceChar" => {
                if let Value::String(original) = &object_val {
                    if arguments.len() != 2 {
                        return Err("replaceChar expects 2 arguments".to_string());
                    }
                    let target_val = self.evaluate_expr(&arguments[0])?;
                    let replacement_val = self.evaluate_expr(&arguments[1])?;

                    match (target_val, replacement_val) {
                        (Value::Number(index), Value::String(repl)) => {
                            let idx = index as usize;
                            if idx >= original.len() {
                                return Err(format!(
                                    "Index {} out of bounds for string of length {}",
                                    idx,
                                    original.len()
                                ));
                            }
                            let mut chars: Vec<char> = original.chars().collect();
                            if !repl.is_empty() {
                                chars[idx] = repl.chars().next().unwrap();
                            }
                            Ok(Value::String(chars.into_iter().collect()))
                        }
                        (Value::String(target_str), Value::String(repl_str)) => {
                            let result = original.replacen(&target_str, &repl_str, 1);
                            Ok(Value::String(result))
                        }
                        _ => Err(
                            "replaceChar requires (index, string) or (string, string) arguments"
                                .to_string(),
                        ),
                    }
                } else {
                    Err("replaceChar method can only be called on strings".to_string())
                }
            }
            "replace" => {
                if let Value::String(original) = &object_val {
                    if arguments.len() != 2 {
                        return Err("replace expects 2 arguments".to_string());
                    }
                    let target_val = self.evaluate_expr(&arguments[0])?;
                    let replacement_val = self.evaluate_expr(&arguments[1])?;

                    if let (Value::String(target_str), Value::String(repl_str)) =
                        (target_val, replacement_val)
                    {
                        let result = original.replacen(&target_str, &repl_str, 1);
                        Ok(Value::String(result))
                    } else {
                        Err("replace expects two string arguments".to_string())
                    }
                } else {
                    Err("replace method can only be called on strings".to_string())
                }
            }
            "replaceAll" => {
                if let Value::String(original) = &object_val {
                    if arguments.len() != 2 {
                        return Err("replaceAll expects 2 arguments".to_string());
                    }
                    let target_val = self.evaluate_expr(&arguments[0])?;
                    let replacement_val = self.evaluate_expr(&arguments[1])?;

                    if let (Value::String(target_str), Value::String(repl_str)) =
                        (target_val, replacement_val)
                    {
                        let result = original.replace(&target_str, &repl_str);
                        Ok(Value::String(result))
                    } else {
                        Err("replaceAll expects two string arguments".to_string())
                    }
                } else {
                    Err("replaceAll method can only be called on strings".to_string())
                }
            }
            "push" => {
                // Array push method: arr.push(value)
                if arguments.len() != 1 {
                    return Err("push expects 1 argument".to_string());
                }
                let arg_val = self.evaluate_expr(&arguments[0])?;
                match object_val {
                    // In place: every reference to the array sees the new element.
                    Value::DynamicArray(arr) => {
                        arr.borrow_mut().push(arg_val);
                        Ok(Value::DynamicArray(arr))
                    }
                    _ => Err("Push method can only be called on dynamic arrays".to_string()),
                }
            }
            "pop" => {
                // Array pop method: arr.pop()
                if arguments.is_empty() {
                    match object_val {
                        Value::DynamicArray(arr) => arr
                            .borrow_mut()
                            .pop()
                            .ok_or_else(|| "Cannot pop from empty array".to_string()),
                        _ => Err("Pop method can only be called on dynamic arrays".to_string()),
                    }
                } else {
                    Err("Pop method does not take arguments".to_string())
                }
            }
            "length" => {
                // Length of an array or string: arr.length(), "abc".length()
                if arguments.is_empty() {
                    match object_val {
                        Value::FixedArray(arr) | Value::DynamicArray(arr) => {
                            Ok(Value::Number(arr.borrow().len() as f64))
                        }
                        // Characters, not bytes: "héllo".length() == 5
                        Value::String(text) => Ok(Value::Number(text.chars().count() as f64)),
                        _ => Err("length() can only be called on arrays and strings".to_string()),
                    }
                } else {
                    Err("Length method does not take arguments".to_string())
                }
            }
            "clear" => {
                // Array clear method: arr.clear()
                if arguments.is_empty() {
                    match object_val {
                        Value::DynamicArray(arr) => {
                            arr.borrow_mut().clear();
                            Ok(Value::DynamicArray(arr))
                        }
                        _ => Err("Clear method can only be called on dynamic arrays".to_string()),
                    }
                } else {
                    Err("Clear method does not take arguments".to_string())
                }
            }
            "format" => {
                // Date format method: date.format("%Y-%m-%d")
                if let Value::Date(dt) = object_val {
                    if arguments.len() != 1 {
                        return Err("Date.format expects 1 argument".to_string());
                    }
                    let fmt_val = self.evaluate_expr(&arguments[0])?;
                    if let Value::String(fmt) = fmt_val {
                        Ok(Value::String(dt.format(&fmt).to_string()))
                    } else {
                        Err("Date.format() requires a string argument".to_string())
                    }
                } else {
                    Err("format method can only be called on Date objects".to_string())
                }
            }
            "getYear" => {
                // Date getYear method: date.getYear()
                if arguments.is_empty() {
                    if let Value::Date(dt) = object_val {
                        Ok(Value::Number(dt.year() as f64))
                    } else {
                        Err("getYear method can only be called on Date objects".to_string())
                    }
                } else {
                    Err("getYear method does not take arguments".to_string())
                }
            }
            "getMonth" => {
                // Date getMonth method: date.getMonth()
                if arguments.is_empty() {
                    if let Value::Date(dt) = object_val {
                        Ok(Value::Number(dt.month() as f64))
                    } else {
                        Err("getMonth method can only be called on Date objects".to_string())
                    }
                } else {
                    Err("getMonth method does not take arguments".to_string())
                }
            }
            "getDay" => {
                // Date getDay method: date.getDay()
                if arguments.is_empty() {
                    if let Value::Date(dt) = object_val {
                        Ok(Value::Number(dt.day() as f64))
                    } else {
                        Err("getDay method can only be called on Date objects".to_string())
                    }
                } else {
                    Err("getDay method does not take arguments".to_string())
                }
            }
            "keys" => {
                // Object keys method: obj.keys()
                if arguments.is_empty() {
                    if let Value::Object(obj) = object_val {
                        let keys = obj
                            .borrow()
                            .keys()
                            .filter(|k| k.as_str() != "__proto") // internal class link
                            .map(|k| Value::String(k.clone()))
                            .collect();
                        Ok(Value::array(keys))
                    } else {
                        Err("keys method can only be called on Object".to_string())
                    }
                } else {
                    Err("keys method does not take arguments".to_string())
                }
            }
            "insert" => {
                // Array insert method: arr.insert(index, value)
                match object_val {
                    Value::DynamicArray(arr) => {
                        if arguments.len() != 2 {
                            return Err("insert() requires exactly two arguments".to_string());
                        }
                        let index_val = self.evaluate_expr(&arguments[0])?;
                        let index = match index_val {
                            Value::Number(n) => n as usize,
                            _ => return Err("insert() index must be a number".to_string()),
                        };
                        let value = self.evaluate_expr(&arguments[1])?;
                        let len = arr.borrow().len();
                        if index > len {
                            return Err(format!(
                                "Insert index {index} out of bounds (array length: {len})"
                            ));
                        }
                        arr.borrow_mut().insert(index, value);
                        Ok(Value::DynamicArray(arr))
                    }
                    _ => Err("insert method can only be called on dynamic arrays".to_string()),
                }
            }
            "remove" => {
                // Array remove method: arr.remove(index)
                if arguments.len() != 1 {
                    return Err("remove() expects 1 argument".to_string());
                }
                let arg_val = self.evaluate_expr(&arguments[0])?;
                if let Value::Number(index) = arg_val {
                    let idx = index as usize;
                    match object_val {
                        Value::DynamicArray(arr) => {
                            let len = arr.borrow().len();
                            if idx >= len {
                                return Err(format!(
                                    "Index {idx} out of bounds for array of length {len}"
                                ));
                            }
                            arr.borrow_mut().remove(idx);
                            Ok(Value::DynamicArray(arr))
                        }
                        _ => Err("Remove method can only be called on dynamic arrays".to_string()),
                    }
                } else {
                    Err("Remove method requires an integer index argument".to_string())
                }
            }
            "slice" => {
                // Array slice method: arr.slice(start, end)
                // Non-mutating: returns a new array
                if let Value::DynamicArray(arr) = object_val {
                    if arguments.len() != 2 {
                        return Err("Slice method requires two arguments (start, end)".to_string());
                    }
                    let start_val = self.evaluate_expr(&arguments[0])?;
                    let end_val = self.evaluate_expr(&arguments[1])?;

                    if let (Value::Number(start), Value::Number(end)) = (start_val, end_val) {
                        let start_idx = start as usize;
                        let end_idx = end as usize;
                        let items = arr.borrow();
                        if start_idx > items.len() || end_idx > items.len() || start_idx > end_idx {
                            return Err(format!(
                                "Invalid slice indices: start={}, end={}, array length={}",
                                start_idx,
                                end_idx,
                                items.len()
                            ));
                        }
                        // A new array: changing the slice does not affect the original.
                        Ok(Value::array(items[start_idx..end_idx].to_vec()))
                    } else {
                        Err("Slice method requires integer start and end arguments".to_string())
                    }
                } else {
                    Err("Slice method can only be called on dynamic arrays".to_string())
                }
            }
            "reverse" => {
                // Array reverse method: arr.reverse()
                if arguments.is_empty() {
                    match object_val {
                        // Dynamic arrays reverse in place.
                        Value::DynamicArray(arr) => {
                            arr.borrow_mut().reverse();
                            Ok(Value::DynamicArray(arr))
                        }
                        // Fixed arrays cannot change: return a reversed copy.
                        Value::FixedArray(arr) => {
                            let mut items = arr.borrow().clone();
                            items.reverse();
                            Ok(Value::fixed_array(items))
                        }
                        _ => Err("reverse method can only be called on arrays".to_string()),
                    }
                } else {
                    Err("reverse method does not take arguments".to_string())
                }
            }
            "toUpper" => {
                // String toUpper method: str.toUpper()
                if arguments.is_empty() {
                    if let Value::String(s) = object_val {
                        Ok(Value::String(s.to_uppercase()))
                    } else {
                        Err("toUpper method can only be called on strings".to_string())
                    }
                } else {
                    Err("toUpper method does not take arguments".to_string())
                }
            }
            "toLower" => {
                // String toLower method: str.toLower()
                if arguments.is_empty() {
                    if let Value::String(s) = object_val {
                        Ok(Value::String(s.to_lowercase()))
                    } else {
                        Err("toLower method can only be called on strings".to_string())
                    }
                } else {
                    Err("toLower method does not take arguments".to_string())
                }
            }
            "trim" => {
                // String trim method: str.trim()
                if arguments.is_empty() {
                    if let Value::String(s) = object_val {
                        Ok(Value::String(s.trim().to_string()))
                    } else {
                        Err("trim method can only be called on strings".to_string())
                    }
                } else {
                    Err("trim method does not take arguments".to_string())
                }
            }
            "contains" => {
                // String contains method: str.contains(substr)
                if let Value::String(s) = object_val {
                    if arguments.len() != 1 {
                        return Err("contains expects 1 argument".to_string());
                    }
                    let needle = self.evaluate_expr(&arguments[0])?;
                    let Value::String(needle) = needle else {
                        return Err("contains expects a string argument".to_string());
                    };
                    Ok(Value::Boolean(s.contains(&needle)))
                } else {
                    Err("contains method can only be called on strings".to_string())
                }
            }
            "startsWith" => {
                // String startsWith method: str.startsWith(prefix)
                if let Value::String(s) = object_val {
                    if arguments.len() != 1 {
                        return Err("startsWith expects 1 argument".to_string());
                    }
                    let prefix = self.evaluate_expr(&arguments[0])?;
                    let Value::String(prefix) = prefix else {
                        return Err("startsWith expects a string argument".to_string());
                    };
                    Ok(Value::Boolean(s.starts_with(&prefix)))
                } else {
                    Err("startsWith method can only be called on strings".to_string())
                }
            }
            "endsWith" => {
                // String endsWith method: str.endsWith(suffix)
                if let Value::String(s) = object_val {
                    if arguments.len() != 1 {
                        return Err("endsWith expects 1 argument".to_string());
                    }
                    let suffix = self.evaluate_expr(&arguments[0])?;
                    let Value::String(suffix) = suffix else {
                        return Err("endsWith expects a string argument".to_string());
                    };
                    Ok(Value::Boolean(s.ends_with(&suffix)))
                } else {
                    Err("endsWith method can only be called on strings".to_string())
                }
            }
            "split" => {
                // String split method: str.split(delimiter)
                if let Value::String(s) = object_val {
                    if arguments.len() != 1 {
                        return Err("split expects 1 argument".to_string());
                    }
                    let delim = self.evaluate_expr(&arguments[0])?;
                    let Value::String(delim) = delim else {
                        return Err("split expects a string argument".to_string());
                    };
                    let parts = if delim.is_empty() {
                        s.chars()
                            .map(|c| Value::String(c.to_string()))
                            .collect::<Vec<_>>()
                    } else {
                        s.split(&delim)
                            .map(|p| Value::String(p.to_string()))
                            .collect::<Vec<_>>()
                    };
                    Ok(Value::array(parts))
                } else {
                    Err("split method can only be called on strings".to_string())
                }
            }
            "substring" => {
                // String substring method: str.substring(start, end)
                if let Value::String(s) = object_val {
                    if arguments.len() != 2 {
                        return Err("substring expects 2 arguments".to_string());
                    }
                    let start = self.evaluate_expr(&arguments[0])?;
                    let end = self.evaluate_expr(&arguments[1])?;
                    let (Value::Number(start), Value::Number(end)) = (start, end) else {
                        return Err("substring expects (Integer, Integer)".to_string());
                    };
                    let start = start as usize;
                    let end = end as usize;
                    if start > end {
                        return Err("substring start must be <= end".to_string());
                    }
                    let chars: Vec<char> = s.chars().collect();
                    if end > chars.len() {
                        return Err(format!(
                            "substring end {} out of bounds for string of length {}",
                            end,
                            chars.len()
                        ));
                    }
                    let out: String = chars[start..end].iter().collect();
                    Ok(Value::String(out))
                } else {
                    Err("substring method can only be called on strings".to_string())
                }
            }
            "toInt" => {
                // String toInt method: str.toInt()
                if let Value::String(s) = object_val {
                    if !arguments.is_empty() {
                        return Err("toInt does not take arguments".to_string());
                    }
                    let trimmed = s.trim();
                    let parsed: i64 = trimmed
                        .parse()
                        .map_err(|_| format!("Cannot convert '{}' to Integer", trimmed))?;
                    Ok(Value::Number(parsed as f64))
                } else {
                    Err("toInt method can only be called on strings".to_string())
                }
            }
            "toFloat" => {
                // String toFloat method: str.toFloat()
                if let Value::String(s) = object_val {
                    if !arguments.is_empty() {
                        return Err("toFloat does not take arguments".to_string());
                    }
                    let trimmed = s.trim();
                    let parsed: f64 = trimmed
                        .parse()
                        .map_err(|_| format!("Cannot convert '{}' to Float", trimmed))?;
                    Ok(Value::Number(parsed))
                } else {
                    Err("toFloat method can only be called on strings".to_string())
                }
            }
            "toString" => {
                // Numeric toString method: num.toString()
                if arguments.is_empty() {
                    if let Value::Number(n) = object_val {
                        Ok(Value::String(n.to_string()))
                    } else {
                        Err("toString method can only be called on numbers".to_string())
                    }
                } else {
                    Err("toString method does not take arguments".to_string())
                }
            }
            "abs" => {
                // Numeric abs method: num.abs()
                if arguments.is_empty() {
                    if let Value::Number(n) = object_val {
                        Ok(Value::Number(n.abs()))
                    } else {
                        Err("abs method can only be called on numbers".to_string())
                    }
                } else {
                    Err("abs method does not take arguments".to_string())
                }
            }
            "floor" => {
                // Numeric floor method: num.floor()
                if arguments.is_empty() {
                    if let Value::Number(n) = object_val {
                        Ok(Value::Number(n.floor()))
                    } else {
                        Err("floor method can only be called on numbers".to_string())
                    }
                } else {
                    Err("floor method does not take arguments".to_string())
                }
            }
            "ceil" => {
                // Numeric ceil method: num.ceil()
                if arguments.is_empty() {
                    if let Value::Number(n) = object_val {
                        Ok(Value::Number(n.ceil()))
                    } else {
                        Err("ceil method can only be called on numbers".to_string())
                    }
                } else {
                    Err("ceil method does not take arguments".to_string())
                }
            }
            "round" => {
                // Numeric round method: num.round()
                if arguments.is_empty() {
                    if let Value::Number(n) = object_val {
                        Ok(Value::Number(n.round()))
                    } else {
                        Err("round method can only be called on numbers".to_string())
                    }
                } else {
                    Err("round method does not take arguments".to_string())
                }
            }
            "set" => {
                // Object set method: obj.set(key, value)
                if let Value::Object(obj) = object_val {
                    if arguments.len() != 2 {
                        return Err("set() requires exactly two arguments".to_string());
                    }
                    let key_val = self.evaluate_expr(&arguments[0])?;
                    let key = match key_val {
                        Value::String(s) => s,
                        _ => {
                            return Err(
                                "set() requires (key, value) arguments where key is a string"
                                    .to_string(),
                            )
                        }
                    };
                    let value = self.evaluate_expr(&arguments[1])?;
                    // In place (objects are shared), returning the object so calls chain:
                    // this.set("a", 1).set("b", 2)
                    obj.borrow_mut().insert(key, value);
                    Ok(Value::Object(obj))
                } else {
                    Err("set method can only be called on objects".to_string())
                }
            }
            "get" => {
                // Object get method: obj.get(key)
                if let Value::Object(obj) = object_val {
                    if arguments.len() != 1 {
                        return Err("get() expects 1 argument".to_string());
                    }
                    let key_val = self.evaluate_expr(&arguments[0])?;
                    let key = match key_val {
                        Value::String(s) => s,
                        _ => return Err("get() requires a string key argument".to_string()),
                    };
                    // nil if the key doesn't exist
                    Ok(obj.borrow().get(&key).cloned().unwrap_or(Value::Nil))
                } else {
                    Err("get method can only be called on objects".to_string())
                }
            }
            "has" => {
                // Object has method: obj.has(key)
                if let Value::Object(obj) = object_val {
                    if arguments.len() != 1 {
                        return Err("has() expects 1 argument".to_string());
                    }
                    let key_val = self.evaluate_expr(&arguments[0])?;
                    let key = match key_val {
                        Value::String(s) => s,
                        _ => return Err("has() requires a string key argument".to_string()),
                    };
                    Ok(Value::Boolean(obj.borrow().contains_key(&key)))
                } else {
                    Err("has method can only be called on objects".to_string())
                }
            }
            _ => Err(format!("Unsupported method: {method}")),
        }
    }

    // Evaluate an expression and return its value
    fn evaluate_expr(&mut self, expr: &Expr) -> Result<Value, String> {
        match expr {
            Expr::Number(n) => Ok(Value::Number(*n)), // Numeric literal
            Expr::String(s) => Ok(Value::String(s.clone())), // String literal
            Expr::Boolean(b) => Ok(Value::Boolean(*b)), // Boolean literal
            Expr::Identifier { name, line, column } => {
                if let Some(value) = self.lookup_var_clone(name) {
                    Ok(value)
                } else if *line > 0 {
                    Err(self.error_with_context(
                        &format!("Undefined variable '{}'.", name),
                        *line,
                        *column,
                    ))
                } else {
                    Err(format!("Undefined variable '{}'.", name))
                }
            }
            Expr::FixedArray(elements) => {
                let mut vals = Vec::new();
                for e in elements {
                    vals.push(self.evaluate_expr(e)?);
                }
                Ok(Value::fixed_array(vals))
            }
            Expr::DynamicArray(elements) => {
                let mut vals = Vec::new();
                for e in elements {
                    vals.push(self.evaluate_expr(e)?);
                }
                Ok(Value::array(vals))
            }
            Expr::Index { array, index, .. } => {
                let array_val = self.evaluate_expr(array)?;
                let index_val = self.evaluate_expr(index)?;

                match (array_val, index_val) {
                    (Value::FixedArray(arr) | Value::DynamicArray(arr), Value::Number(idx)) => {
                        let items = arr.borrow();
                        // Negative and fractional indexes are errors (not silently 0).
                        let slot = Self::array_slot(idx, items.len())?;
                        Ok(items[slot].clone())
                    }
                    // The character at `idx` (characters, not bytes)
                    (Value::String(text), Value::Number(idx)) => {
                        let count = text.chars().count();
                        let slot = Self::array_slot(idx, count)
                            .map_err(|e| e.replace("array", "string"))?;
                        Ok(Value::String(
                            text.chars().nth(slot).unwrap_or_default().to_string(),
                        ))
                    }
                    _ => Err("Can only index arrays with integer indices".to_string()),
                }
            }
            Expr::Binary {
                left,
                operator,
                right,
                line,
                column,
            } => {
                // && and || short-circuit: the right side only runs when it decides the result.
                if matches!(operator, BinaryOp::And | BinaryOp::Or) {
                    let left_true = self.evaluate_expr(left)?.is_truthy();
                    let result = match operator {
                        BinaryOp::And => left_true && self.evaluate_expr(right)?.is_truthy(),
                        _ => left_true || self.evaluate_expr(right)?.is_truthy(),
                    };
                    return Ok(Value::Boolean(result));
                }

                let left_val = &self.evaluate_expr(left)?; // Evaluate left operand
                let right_val = &self.evaluate_expr(right)?; // Evaluate right operand

                match operator {
                    BinaryOp::Add => match (left_val, right_val) {
                        (Value::Number(a), Value::Number(b)) => Ok(Value::Number(a + b)), // Add numbers
                        (Value::String(a), Value::String(b)) => Ok(Value::String(format!("{a}{b}"))), // Concatenate strings
                        (Value::String(a), Value::Number(b)) => Ok(Value::String(format!("{a}{b}"))), // String + number
                        (Value::Number(a), Value::String(b)) => Ok(Value::String(format!("{a}{b}"))), // Number + string
                        (Value::String(a), Value::Boolean(b)) => Ok(Value::String(format!("{a}{b}"))), // String + bool
                        (Value::Boolean(a), Value::String(b)) => Ok(Value::String(format!("{a}{b}"))), // Bool + string
                        _ => {
                            Err(format!("Invalid operands for addition: {left_val:?} + {right_val:?} at line {line} column {column}"))
                        }
                    },
                    BinaryOp::Subtract => match (left_val, right_val) {
                        (Value::Number(a), Value::Number(b)) => Ok(Value::Number(a - b)), // Subtract numbers
                        _ => {
                            Err(format!("Invalid operands for subtraction: {left_val:?} - {right_val:?} at line {line} column {column}"))
                        }
                    },
                    BinaryOp::Multiply => match (left_val, right_val) {
                        (Value::Number(a), Value::Number(b)) => Ok(Value::Number(a * b)), // Multiply numbers
                        _ => {
                            Err(format!("Invalid operands for multiplication: {left_val:?} * {right_val:?} at line {line} column {column}"))
                        }
                    },
                    BinaryOp::Divide => match (left_val, right_val) {
                        (Value::Number(a), Value::Number(b)) => {
                            if *b == 0.0 {
                                Err("Division by zero".to_string()) // Error for division by zero
                            } else {
                                Ok(Value::Number(a / b)) // Divide numbers
                            }
                        }
                        _ => {
                            Err(format!("Invalid operands for division: {left_val:?} / {right_val:?} at line {line} column {column}"))
                        }
                    },
                    BinaryOp::Modulo => match (left_val, right_val) {
                        (Value::Number(a), Value::Number(b)) => {
                            if *b == 0.0 {
                                Err("Modulo by zero".to_string())
                            } else {
                                Ok(Value::Number(a % b)) // sign follows the left operand
                            }
                        }
                        _ => {
                            Err(format!("Invalid operands for remainder: {left_val:?} % {right_val:?} at line {line} column {column}"))
                        }
                    },
                    BinaryOp::Power => match (left_val, right_val) {
                        (Value::Number(a), Value::Number(b)) => {
                            Ok(Value::Number(a.powf(*b))) // Exponentiation
                        }
                        _ => {
                            Err(format!("Invalid operands for exponentiation: {left_val:?} ** {right_val:?} at line {line} column {column}"))
                        }
                    },
                    BinaryOp::Equal => Ok(Value::Boolean(left_val.is_equal(right_val))), // Equality check
                    BinaryOp::NotEqual => Ok(Value::Boolean(!left_val.is_equal(right_val))), // Not-equal check
                    BinaryOp::Greater => match (left_val, right_val) {
                        (Value::Number(a), Value::Number(b)) => Ok(Value::Boolean(a > b)),
                        (Value::String(a), Value::String(b)) => Ok(Value::Boolean(a > b)), // Lexicographic // Greater than
                        _ => {
                            Err(format!("Invalid operands for comparison: {left_val:?} > {right_val:?} at line {line} column {column}"))
                        }
                    },
                    BinaryOp::GreaterEqual => match (left_val, right_val) {
                        (Value::Number(a), Value::Number(b)) => Ok(Value::Boolean(a >= b)),
                        (Value::String(a), Value::String(b)) => Ok(Value::Boolean(a >= b)), // Lexicographic // Greater or equal
                        _ => {
                            Err(format!("Invalid operands for comparison: {left_val:?} >= {right_val:?} at line {line} column {column}"))
                        }
                    },
                    BinaryOp::Less => match (left_val, right_val) {
                        (Value::Number(a), Value::Number(b)) => Ok(Value::Boolean(a < b)),
                        (Value::String(a), Value::String(b)) => Ok(Value::Boolean(a < b)), // Lexicographic // Less than
                        _ => {
                            Err(format!("Invalid operands for comparison: {left_val:?} < {right_val:?} at line {line} column {column}"))
                        }
                    },
                    BinaryOp::LessEqual => match (left_val, right_val) {
                        (Value::Number(a), Value::Number(b)) => Ok(Value::Boolean(a <= b)),
                        (Value::String(a), Value::String(b)) => Ok(Value::Boolean(a <= b)), // Lexicographic // Less or equal
                        _ => {
                            Err(format!("Invalid operands for comparison: {left_val:?} <= {right_val:?} at line {line} column {column}"))
                        }
                    },
                    BinaryOp::And | BinaryOp::Or => unreachable!("handled above"),
                }
            }
            Expr::Unary {
                operator: op @ (UnaryOp::Increment | UnaryOp::Decrement),
                operand,
                ..
            } => {
                // ++x / --x: update the variable and return the new value
                let delta = if matches!(op, UnaryOp::Increment) {
                    1.0
                } else {
                    -1.0
                };
                let (_old, new) = self.step_variable(operand, delta, "++/--")?;
                Ok(new)
            }
            Expr::Unary {
                operator, operand, ..
            } => {
                let operand_val = self.evaluate_expr(operand)?;
                match operator {
                    UnaryOp::Not => match operand_val {
                        Value::Boolean(b) => Ok(Value::Boolean(!b)),
                        _ => Err("Cannot apply logical not to non-boolean value".to_string()),
                    },
                    UnaryOp::Minus => match operand_val {
                        Value::Number(n) => Ok(Value::Number(-n)),
                        _ => Err("Cannot apply unary minus to non-numeric value".to_string()),
                    },
                    UnaryOp::Increment | UnaryOp::Decrement => unreachable!("handled above"),
                }
            }
            Expr::Postfix {
                operand, operator, ..
            } => {
                // x++ / x--: update the variable and return the old value
                let delta = match operator {
                    crate::ast::PostfixOp::Increment => 1.0,
                    crate::ast::PostfixOp::Decrement => -1.0,
                };
                let (old, _new) = self.step_variable(operand, delta, "++/--")?;
                Ok(old)
            }
            Expr::Assignment { name, value, .. } => {
                let val = self.evaluate_expr(value)?;
                self.assign_var(name, val.clone());
                Ok(val)
            }
            Expr::Lambda {
                parameters, body, ..
            } => Ok(Value::Function(
                parameters.clone(),
                body.clone(),
                self.call_stack.last().cloned(), // closures work for anonymous functions too
            )),
            Expr::ObjectLiteral(fields) => {
                let mut map = HashMap::with_capacity(fields.len());
                for (key, value) in fields {
                    let value = self.evaluate_expr(value)?;
                    map.insert(key.clone(), value);
                }
                Ok(Value::object(map))
            }
            Expr::Field { object, name, .. } => match self.evaluate_expr(object)? {
                Value::Object(map) => Ok(map.borrow().get(name).cloned().unwrap_or(Value::Nil)),
                other => Err(format!(
                    "Cannot read field '{name}' of {} (only objects have fields)",
                    other.type_name()
                )),
            },
            Expr::SetIndex {
                array,
                index,
                value,
                ..
            } => {
                let val = self.evaluate_expr(value)?;
                let idx = self.evaluate_expr(index)?;
                // Arrays are shared, so updating the element updates every reference to it.
                match (self.evaluate_expr(array)?, idx) {
                    (Value::DynamicArray(items), Value::Number(i)) => {
                        let mut items = items.borrow_mut();
                        let slot = Self::array_slot(i, items.len())?;
                        items[slot] = val.clone();
                    }
                    (Value::FixedArray(_), _) => {
                        return Err(
                            "Cannot assign to an element of a fixed array [...]; use a dynamic array {...}"
                                .to_string(),
                        )
                    }
                    (Value::DynamicArray(_), other) => {
                        return Err(format!(
                            "Array index must be a number, got {}",
                            other.type_name()
                        ))
                    }
                    (other, _) => {
                        return Err(format!(
                            "Cannot index-assign into {} (only dynamic arrays)",
                            other.type_name()
                        ))
                    }
                }
                Ok(val)
            }
            Expr::SetField {
                object,
                name,
                value,
                ..
            } => {
                let val = self.evaluate_expr(value)?;
                match self.evaluate_expr(object)? {
                    Value::Object(map) => {
                        map.borrow_mut().insert(name.clone(), val.clone());
                    }
                    other => {
                        return Err(format!(
                            "Cannot set field '{name}' on {} (only objects have fields)",
                            other.type_name()
                        ))
                    }
                }
                Ok(val)
            }
            Expr::MethodCall {
                object,
                method,
                arguments,
                line,
                column,
            } => self
                .eval_method_call(object, method, arguments)
                .map_err(|msg| self.add_context_once(msg, *line, *column)),
            Expr::Transform { from: _, to: _ } => {
                Err("Transform should not be evaluated directly".to_string())
            }
            Expr::ReplaceChar {
                target: _,
                replacement: _,
            } => Err("ReplaceChar should not be evaluated directly".to_string()),
            Expr::Replace {
                target: _,
                replacement: _,
            } => Err("Replace should not be evaluated directly".to_string()),
            Expr::ReplaceAll {
                target: _,
                replacement: _,
            } => Err("ReplaceAll should not be evaluated directly".to_string()),
            Expr::FunctionCall {
                name,
                arguments,
                line,
                column,
            } => match self.call_function(name, arguments) {
                Ok(v) => Ok(v),
                Err(msg) => Err(self.error_with_context(&msg, *line, *column)),
            },
            Expr::Nil => Ok(Value::Nil),
            Expr::Ternary {
                condition,
                then_branch,
                else_branch,
            } => {
                let cond_val = self.evaluate_expr(condition)?;
                if cond_val.is_truthy() {
                    self.evaluate_expr(then_branch)
                } else {
                    self.evaluate_expr(else_branch)
                }
            }
            Expr::New {
                class_name,
                arguments,
                ..
            } => {
                let Some(Value::Class { prototype, .. }) = self.globals.get(class_name) else {
                    return Err(format!("Undefined class '{}'", class_name));
                };

                let mut instance = HashMap::new();
                instance.insert("__proto".to_string(), Value::object(prototype.clone()));
                let mut instance_val = Value::object(instance);

                // If init exists (on the class or a parent class), call it: init(args...)
                if let Value::Object(obj) = &instance_val {
                    {
                        if lookup_in_proto_chain(obj, "init").is_some() {
                            // Synthesize a direct method invocation by reusing lookup+invoke logic
                            // through `MethodCall` evaluation path.
                            // Temporarily bind a special name to represent the instance.
                            self.define_var("__new_instance", instance_val.clone());
                            let out = self.evaluate_expr(&Expr::MethodCall {
                                object: Box::new(Expr::Identifier {
                                    name: "__new_instance".to_string(),
                                    line: 0,
                                    column: 0,
                                }),
                                method: "init".to_string(),
                                arguments: arguments.clone(),
                                line: 0,
                                column: 0,
                            });
                            // Best-effort cleanup
                            self.globals.remove("__new_instance");
                            let init_result = out?;
                            if matches!(init_result, Value::Object(_)) {
                                instance_val = init_result;
                            }
                        }
                    }
                }

                Ok(instance_val)
            }
            Expr::This { .. } => self
                .lookup_var_clone("this")
                .ok_or_else(|| "this is only valid inside class methods".to_string()),
            Expr::SuperMethodCall {
                method, arguments, ..
            } => {
                let this_val = self
                    .lookup_var_clone("this")
                    .ok_or_else(|| "super is only valid inside class methods".to_string())?;

                let owner = self
                    .method_owner_stack
                    .last()
                    .cloned()
                    .ok_or_else(|| "super is only valid inside class methods".to_string())?;

                let Some(Value::Object(super_proto)) = owner.get("__proto") else {
                    return Err("Cannot use super: no superclass".to_string());
                };

                // Find method on super prototype chain
                let Some((callable, super_owner)) = lookup_in_proto_chain(super_proto, method)
                else {
                    return Err(format!("Undefined super method '{}'", method));
                };

                let mut evaluated_args = Vec::with_capacity(arguments.len());
                for arg in arguments {
                    evaluated_args.push(self.evaluate_expr(arg)?);
                }

                match callable {
                    Value::NativeFunction(f) => {
                        let mut argv = Vec::with_capacity(evaluated_args.len().saturating_add(1));
                        argv.push(this_val);
                        argv.extend(evaluated_args);
                        f(argv)
                    }
                    Value::Function(params, body, captured) => {
                        let argv = Self::finalize_call_argv(&params, evaluated_args, method)?;
                        let mut bindings = HashMap::with_capacity(params.len().saturating_add(3));
                        bindings.insert("this".to_string(), this_val);
                        for (i, param) in params.iter().enumerate() {
                            bindings.insert(param.name.clone(), argv[i].clone());
                        }

                        self.call_stack.push(Scope::new(bindings, captured));
                        self.fn_ctx.push(method.to_string());
                        self.method_owner_stack.push(super_owner);
                        let flow_result = self.execute_stmt(body.as_ref());
                        self.method_owner_stack.pop();
                        self.fn_ctx.pop();
                        self.call_stack.pop();
                        match flow_result? {
                            ControlFlow::Return(v) => Ok(v),
                            ControlFlow::TailRecursive(_) => {
                                Err("Tail-return is only allowed from within a function"
                                    .to_string())
                            }
                            ControlFlow::None => Ok(Value::Nil),
                            ControlFlow::Break | ControlFlow::Continue => {
                                Err("`break`/`continue` can only be used inside a loop".to_string())
                            }
                        }
                    }
                    other => Err(format!(
                        "Super method '{method}' is not callable (got {other})"
                    )),
                }
            }
        }
    }

    // Call a function with given arguments
    fn call_function(&mut self, name: &str, arguments: &[Expr]) -> Result<Value, String> {
        // Check for built-in functions first
        match name {
            "readLine" => self.builtin_read_line(arguments),
            "Date" => self.builtin_date(arguments),
            "Object" => self.builtin_object(arguments),
            "readFile" => self.builtin_read_file(arguments),
            "writeFile" => self.builtin_write_file(arguments),
            _ => {
                // First, check for native functions registered in globals (e.g., JSON_*)
                if let Some(Value::NativeFunction(func)) = self.globals.get(name).cloned() {
                    let mut evaluated_args = Vec::new();
                    for arg in arguments {
                        evaluated_args.push(self.evaluate_expr(arg)?);
                    }
                    // The caller (Expr::FunctionCall) attaches the exact call-site location.
                    return func(evaluated_args);
                }

                // Next, check for user-defined functions
                if let Some(Value::Function(params, body, captured)) = self.lookup_var_clone(name) {
                    let mut argv = Vec::with_capacity(arguments.len());
                    for arg in arguments {
                        argv.push(self.evaluate_expr(arg)?);
                    }
                    return self.invoke_user_function(name, &params, body.as_ref(), captured, argv);
                }

                // Finally, undefined function (call-site location is added by the caller)
                Err(format!("Undefined function '{}'.", name))
            }
        }
    }

    // Built-in function: readLine() - Read input from console
    fn builtin_read_line(&mut self, arguments: &[Expr]) -> Result<Value, String> {
        if !arguments.is_empty() {
            let prompt = self.evaluate_expr(&arguments[0])?;
            if !self.quiet {
                print!("{prompt}");
            }
        }

        io::stdout().flush().unwrap();

        let mut input = String::new();
        match io::stdin().read_line(&mut input) {
            Ok(_) => {
                // Remove trailing newline
                if input.ends_with('\n') {
                    input.pop();
                    if input.ends_with('\r') {
                        input.pop();
                    }
                }
                Ok(Value::String(input))
            }
            Err(e) => Err(format!("Error reading input: {e}")),
        }
    }

    // Built-in function: Date() - Create a new Date object
    fn builtin_date(&mut self, arguments: &[Expr]) -> Result<Value, String> {
        match arguments.len() {
            0 => {
                // Current date and time
                Ok(Value::Date(Local::now()))
            }
            1 => {
                // Parse date from string
                let date_str = self.evaluate_expr(&arguments[0])?;
                if let Value::String(s) = date_str {
                    // Try to parse common date formats
                    use chrono::{NaiveDateTime, TimeZone};

                    // Try ISO format first
                    if let Ok(naive) = NaiveDateTime::parse_from_str(&s, "%Y-%m-%d %H:%M:%S") {
                        Ok(Value::Date(
                            Local
                                .from_local_datetime(&naive)
                                .single()
                                .unwrap_or(Local::now()),
                        ))
                    } else if let Ok(naive_date) = chrono::NaiveDate::parse_from_str(&s, "%Y-%m-%d")
                    {
                        let naive = naive_date.and_hms_opt(0, 0, 0).unwrap();
                        Ok(Value::Date(
                            Local
                                .from_local_datetime(&naive)
                                .single()
                                .unwrap_or(Local::now()),
                        ))
                    } else {
                        Err(format!("Unable to parse date: '{s}'"))
                    }
                } else {
                    Err("Date() argument must be a string".to_string())
                }
            }
            3 => {
                // Year, month, day
                let year = self.evaluate_expr(&arguments[0])?;
                let month = self.evaluate_expr(&arguments[1])?;
                let day = self.evaluate_expr(&arguments[2])?;

                if let (Value::Number(y), Value::Number(m), Value::Number(d)) = (year, month, day) {
                    use chrono::{NaiveDate, TimeZone};
                    if let Some(naive_date) = NaiveDate::from_ymd_opt(y as i32, m as u32, d as u32)
                    {
                        let naive_datetime = naive_date.and_hms_opt(0, 0, 0).unwrap();
                        Ok(Value::Date(
                            Local
                                .from_local_datetime(&naive_datetime)
                                .single()
                                .unwrap_or(Local::now()),
                        ))
                    } else {
                        Err("Invalid date values".to_string())
                    }
                } else {
                    Err("Date() year, month, and day must be numbers".to_string())
                }
            }
            _ => Err("Date() takes 0, 1, or 3 arguments".to_string()),
        }
    }

    // Built-in function: Object() - Create a new Object
    fn builtin_object(&mut self, arguments: &[Expr]) -> Result<Value, String> {
        let mut obj = HashMap::new();

        // If no arguments, return empty object
        if arguments.is_empty() {
            return Ok(Value::object(obj));
        }

        // If odd number of arguments, error
        if !arguments.len().is_multiple_of(2) {
            return Err(
                "Object() requires an even number of arguments (key-value pairs)".to_string(),
            );
        }

        // Process arguments as key-value pairs
        for i in (0..arguments.len()).step_by(2) {
            let key_expr = &arguments[i];
            let value_expr = &arguments[i + 1];

            // Evaluate the key
            let key_val = self.evaluate_expr(key_expr)?;
            let key = match key_val {
                Value::String(s) => s,
                Value::Number(n) => n.to_string(),
                Value::Boolean(b) => b.to_string(),
                _ => return Err("Object() keys must be strings, numbers, or booleans".to_string()),
            };

            // Evaluate the value
            let value = self.evaluate_expr(value_expr)?;

            // Insert into object
            obj.insert(key, value);
        }

        Ok(Value::object(obj))
    }

    // Built-in function: readFile(path)
    fn builtin_read_file(&mut self, arguments: &[Expr]) -> Result<Value, String> {
        if arguments.len() != 1 {
            return Err("readFile expects 1 argument".to_string());
        }
        let path = match self.evaluate_expr(&arguments[0])? {
            Value::String(s) => s,
            _ => return Err("readFile argument must be a string".to_string()),
        };
        match file_io::read_file(&path) {
            Ok(contents) => Ok(Value::String(contents)),
            Err(e) => Err(e),
        }
    }

    // Built-in function: writeFile(path, data)
    fn builtin_write_file(&mut self, arguments: &[Expr]) -> Result<Value, String> {
        if arguments.len() != 2 {
            return Err("writeFile expects 2 arguments".to_string());
        }
        let path = match self.evaluate_expr(&arguments[0])? {
            Value::String(s) => s,
            _ => return Err("writeFile first argument must be a string".to_string()),
        };
        let data = match self.evaluate_expr(&arguments[1])? {
            Value::String(s) => s,
            _ => return Err("writeFile second argument must be a string".to_string()),
        };
        match file_io::write_file(&path, &data) {
            Ok(()) => Ok(Value::Nil),
            Err(e) => Err(e),
        }
    }
}
