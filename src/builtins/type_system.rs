use crate::ast::{BinaryOp, Expr, Program, Stmt, TypeAnnotation, UnaryOp};
use std::collections::{HashMap, HashSet};
use std::path::Path;

// Keywords that cannot be used as variable or function names
const RESERVED_KEYWORDS: &[&str] = &[
    "let",
    "if",
    "else",
    "while",
    "break",
    "continue",
    "assert",
    "random_float",
    "file_exists",
    "file_append",
    "time_millis",
    "assertEqual",
    "try",
    "catch",
    "throw",
    "function",
    "return",
    "get",
    "from",
    "print",
    "printLn",
    "printErr",
    "true",
    "false",
    "nil",
    "pub",
    "class",
    "extends",
    "new",
    "this",
    "super",
    // built-ins
    "readLine",
    "Date",
    "Object",
    "readFile",
    "writeFile",
    "JSON_parse",
    "JSON_stringify",
    "JSON_stringify_pretty",
    "JSON_has_key",
    "JSON_get",
    "JSON_keys",
    "JSON_values",
    "JSON_length",
    "JSON_type",
    "regex_isMatch",
    "regex_findAll",
    "regex_replace",
    "http_get",
    "http_status",
    "http_get_json",
    "getEnv",
    "setEnv",
    "envVars",
];

#[derive(Debug, Clone, PartialEq)]
pub enum Type {
    Integer,
    Float,
    String,
    Boolean,
    Nil,
    Void,             // for functions that don't return anything
    Array(Box<Type>), // homogeneous fixed array
    DynamicArray,     // untyped dynamic array
    /// Dynamic array whose element type is declared: `list<Integer>`.
    List(Box<Type>),
    Object, // untyped object
    /// Instance of a user-defined class (tracks class name for method lookup).
    Instance(String),
    Date,
    /// Generic type parameter, e.g. `T` in `function id<T>(x: T)`.
    Generic(String),
    Function(Vec<Type>, Box<Type>),
    // Union types for better type inference
    Union(Vec<Type>),
    // Generic types for built-in functions
    BuiltinFunction(String), // Built-in function name for type inference
    /// Statically unknown type (dynamic array elements, parsed JSON, ...). Compatible with
    /// everything; checks are deferred to runtime.
    Any,
}

impl Type {
    /// Check if this type is compatible with another type
    pub fn is_compatible_with(&self, other: &Type) -> bool {
        if self == other {
            return true;
        }

        // Handle numeric compatibility
        match (self, other) {
            (Type::Any, _) | (_, Type::Any) => true,
            (Type::Generic(_), _) | (_, Type::Generic(_)) => true,
            (Type::Integer, Type::Float) | (Type::Float, Type::Integer) => true,
            (Type::Array(inner1), Type::Array(inner2)) => inner1.is_compatible_with(inner2),
            (Type::Array(_), Type::DynamicArray) | (Type::DynamicArray, Type::Array(_)) => true,
            // A callback may take fewer parameters than it is offered.
            (Type::Function(p1, r1), Type::Function(p2, r2)) => {
                p1.len() <= p2.len()
                    && p1.iter().zip(p2).all(|(a, b)| a.is_compatible_with(b))
                    && r1.is_compatible_with(r2)
            }
            (Type::List(a), Type::List(b)) => a.is_compatible_with(b),
            (Type::List(a), Type::Array(b)) | (Type::Array(a), Type::List(b)) => {
                a.is_compatible_with(b)
            }
            (Type::List(_), Type::DynamicArray) | (Type::DynamicArray, Type::List(_)) => true,
            (Type::Union(types), _) => types.iter().any(|t| t.is_compatible_with(other)),
            (_, Type::Union(types)) => types.iter().any(|t| self.is_compatible_with(t)),
            (Type::Instance(_), Type::Object) | (Type::Object, Type::Instance(_)) => true,
            (Type::Instance(a), Type::Instance(b)) => a == b,
            _ => false,
        }
    }

    /// Get the most specific common type between two types
    pub fn common_type(&self, other: &Type) -> Type {
        if self == other {
            return self.clone();
        }

        match (self, other) {
            (Type::Any, _) | (_, Type::Any) => Type::Any,
            (Type::Generic(_), t) | (t, Type::Generic(_)) => t.clone(),
            // Numeric types: promote to float if either is float
            (Type::Integer, Type::Float) | (Type::Float, Type::Integer) => Type::Float,
            (Type::Integer, Type::Integer) => Type::Integer,
            (Type::Float, Type::Float) => Type::Float,

            // Array types: preserve fixed array type if compatible
            (Type::Array(inner1), Type::Array(inner2)) => {
                if inner1.is_compatible_with(inner2) {
                    Type::Array(inner1.clone())
                } else {
                    Type::DynamicArray
                }
            }
            (Type::List(a), Type::List(b)) if a.is_compatible_with(b) => Type::List(a.clone()),
            (Type::Array(_), Type::DynamicArray) | (Type::DynamicArray, Type::Array(_)) => {
                Type::DynamicArray
            }
            (Type::List(_) | Type::Array(_) | Type::DynamicArray, Type::List(_))
            | (Type::List(_), Type::Array(_) | Type::DynamicArray) => Type::DynamicArray,

            // Default to Nil for incompatible types
            _ => Type::Nil,
        }
    }

    /// Get a human-readable description of the type
    pub fn describe(&self) -> String {
        self.describe_rustlike()
    }

    /// Rust-like type rendering (Cursor/Rust analyzer style), but keeping Pidgin type names.
    pub fn describe_rustlike(&self) -> String {
        self.fmt_rustlike(TypePrecedence::Top)
    }

    fn fmt_rustlike(&self, ctx: TypePrecedence) -> String {
        match self {
            Type::Integer => "Integer".to_string(),
            Type::Float => "Float".to_string(),
            Type::String => "String".to_string(),
            Type::Boolean => "Boolean".to_string(),
            Type::Nil => "Nil".to_string(),
            Type::Void => "Void".to_string(),
            Type::DynamicArray => "DynamicArray".to_string(),
            Type::List(inner) => format!("list<{}>", inner.fmt_rustlike(TypePrecedence::TypeArg)),
            Type::Object => "Object".to_string(),
            Type::Instance(c) => format!("Instance({c})"),
            Type::Date => "Date".to_string(),
            Type::BuiltinFunction(name) => format!("BuiltinFunction '{name}'"),
            Type::Generic(name) => name.clone(),
            Type::Any => "Any".to_string(),

            Type::Array(inner) => format!("Vec<{}>", inner.fmt_rustlike(TypePrecedence::TypeArg)),
            Type::Function(params, ret) => {
                let param_str = params
                    .iter()
                    .map(|t| t.fmt_rustlike(TypePrecedence::Top))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "fn({param_str}) -> {}",
                    ret.fmt_rustlike(TypePrecedence::ReturnType)
                )
            }
            Type::Union(types) => {
                let type_str = types
                    .iter()
                    .map(|t| t.fmt_rustlike(TypePrecedence::UnionMember))
                    .collect::<Vec<_>>()
                    .join(" | ");
                if matches!(ctx, TypePrecedence::TypeArg | TypePrecedence::ReturnType) {
                    format!("({type_str})")
                } else {
                    type_str
                }
            }
        }
    }

    fn substitute(&self, subs: &HashMap<String, Type>) -> Type {
        match self {
            Type::Generic(name) => subs.get(name).cloned().unwrap_or_else(|| self.clone()),
            Type::Array(inner) => Type::Array(Box::new(inner.substitute(subs))),
            Type::List(inner) => Type::List(Box::new(inner.substitute(subs))),
            Type::Function(params, ret) => Type::Function(
                params.iter().map(|t| t.substitute(subs)).collect(),
                Box::new(ret.substitute(subs)),
            ),
            Type::Union(types) => {
                Type::Union(types.iter().map(|t| t.substitute(subs)).collect()).normalized()
            }
            Type::Instance(_) => self.clone(),
            other => other.clone(),
        }
    }

    pub fn normalized(self) -> Type {
        match self {
            Type::Union(types) => {
                let members = normalize_union_members(types);
                // A union that may be anything is just "anything".
                if members.contains(&Type::Any) {
                    Type::Any
                } else {
                    Type::Union(members)
                }
            }
            other => other,
        }
    }
}

fn normalize_union_members(types: Vec<Type>) -> Vec<Type> {
    // Flatten nested unions, remove duplicates, and provide a stable order.
    let mut flat: Vec<Type> = Vec::new();
    let mut stack = types;
    while let Some(t) = stack.pop() {
        match t {
            Type::Union(inner) => {
                for i in inner {
                    stack.push(i);
                }
            }
            other => flat.push(other),
        }
    }

    // Deduplicate by describe() (stable + structural enough for this language’s type set).
    // This avoids needing Hash/Eq on Type while still making unions canonical.
    flat.sort_by_key(|a| a.describe());
    flat.dedup_by(|a, b| a.describe() == b.describe());
    flat
}

#[derive(Clone, Copy)]
enum TypePrecedence {
    Top,
    TypeArg,
    ReturnType,
    UnionMember,
}

fn unify_typevars(
    expected: &Type,
    actual: &Type,
    subs: &mut HashMap<String, Type>,
) -> Result<(), String> {
    match expected {
        Type::Generic(name) => match subs.get(name) {
            None => {
                subs.insert(name.clone(), actual.clone());
                Ok(())
            }
            Some(bound) => {
                if actual.is_compatible_with(bound) {
                    Ok(())
                } else {
                    Err(format!(
                        "Type parameter '{}' was inferred as {}, but this call requires {}",
                        name,
                        bound.describe(),
                        actual.describe()
                    ))
                }
            }
        },
        Type::Array(inner) | Type::List(inner) => match actual {
            Type::Array(a_inner) | Type::List(a_inner) => unify_typevars(inner, a_inner, subs),
            _ => Ok(()),
        },
        Type::Union(types) => {
            // If expected is a union, unify against the first compatible member for generic bindings.
            for t in types {
                if actual.is_compatible_with(t) {
                    return unify_typevars(t, actual, subs);
                }
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

// Convert TypeAnnotation to Type
impl From<TypeAnnotation> for Type {
    fn from(annotation: TypeAnnotation) -> Self {
        match annotation {
            TypeAnnotation::Integer => Type::Integer,
            TypeAnnotation::Float => Type::Float,
            TypeAnnotation::String => Type::String,
            TypeAnnotation::Boolean => Type::Boolean,
            TypeAnnotation::Array(inner) => Type::Array(Box::new((*inner).into())),
            TypeAnnotation::Object => Type::Object,
            TypeAnnotation::Date => Type::Date,
            TypeAnnotation::Nil => Type::Nil,
            TypeAnnotation::Union(types) => {
                Type::Union(types.into_iter().map(|t| t.into()).collect()).normalized()
            }
            TypeAnnotation::TypeVar(name) => Type::Generic(name),
            TypeAnnotation::List(Some(element)) => Type::List(Box::new((*element).into())),
            TypeAnnotation::List(None) => Type::DynamicArray,
            TypeAnnotation::Function(params, ret) => Type::Function(
                params.into_iter().map(Type::from).collect(),
                Box::new(ret.map_or(Type::Any, |r| (*r).into())),
            ),
            TypeAnnotation::Any => Type::Any,
        }
    }
}

#[derive(Debug, Clone)]
pub struct TypeEnv {
    vars: HashMap<String, Type>,
    functions: HashMap<String, Type>,
    // Track built-in function types
    builtins: HashMap<String, Type>,
    /// Optional superclass name per class (`extends`).
    class_super: HashMap<String, Option<String>>,
    /// Per-class method types (method name -> full function type).
    class_methods: HashMap<String, HashMap<String, Type>>,
    /// Stack of class names while type-checking method bodies (`this` / `super`).
    receiver_class_stack: Vec<String>,
    /// Names declared with `let` in each enclosing block. Variable *types* live in `vars`
    /// (the runtime has no block scoping, so variables outlive their block); these sets
    /// only exist to reject a duplicate `let` within the same block.
    block_decls: Vec<HashSet<String>>,
    /// Types of `return` statements seen while checking the current function body.
    return_types: Vec<Type>,
    /// Signatures of functions declared later in an enclosing block. A function body only
    /// runs when called, so it may call a function declared after it; top-level code may not
    /// (at runtime a function exists once its declaration has executed).
    hoisted_functions: HashMap<String, Type>,
    /// Variables declared later in an enclosing block, usable inside function bodies for
    /// the same reason (the body runs after the declaration).
    hoisted_vars: HashMap<String, Type>,
    /// Variables currently holding a fixed `[...]` array literal, which cannot be changed.
    fixed_array_vars: HashSet<String>,
    /// True while checking a function or method body.
    in_function_body: bool,
    /// Declared parameter names (`?` marks optional ones) per function, and per
    /// `Class.method`, for the type report shown by editors.
    param_names: HashMap<String, Vec<String>>,
}

impl TypeEnv {
    pub fn new() -> Self {
        let mut env = TypeEnv {
            vars: HashMap::new(),
            functions: HashMap::new(),
            builtins: HashMap::new(),
            class_super: HashMap::new(),
            class_methods: HashMap::new(),
            receiver_class_stack: Vec::new(),
            block_decls: vec![HashSet::new()],
            return_types: Vec::new(),
            hoisted_functions: HashMap::new(),
            hoisted_vars: HashMap::new(),
            fixed_array_vars: HashSet::new(),
            in_function_body: false,
            param_names: HashMap::new(),
        };

        // Register built-in function types
        env.register_builtins();
        env
    }

    /// Environment for a function body: same builtins as `new()`, plus any user functions
    /// already declared in `outer` (so earlier sibling functions are callable).
    pub fn new_function_scope(outer: &TypeEnv) -> Self {
        let mut env = Self::new();
        // Functions can read globals (and enclosing variables) at runtime.
        env.vars.clone_from(&outer.vars);
        env.functions.clone_from(&outer.functions);
        env.hoisted_functions.clone_from(&outer.hoisted_functions);
        env.hoisted_vars.clone_from(&outer.hoisted_vars);
        env.class_super.clone_from(&outer.class_super);
        env.class_methods.clone_from(&outer.class_methods);
        env.in_function_body = true;
        env.param_names.clone_from(&outer.param_names);
        env
    }

    /// Record the signatures of the functions declared directly in `statements`, so function
    /// bodies can call functions declared later. Their return types are unknown until each
    /// declaration is checked.
    fn hoist_functions(&mut self, statements: &[Stmt]) {
        for stmt in statements {
            if let Stmt::VarDeclaration {
                name,
                type_annotation,
                ..
            } = stmt
            {
                let ty = type_annotation.clone().map(Type::from).unwrap_or(Type::Any);
                self.hoisted_vars.entry(name.clone()).or_insert(ty);
            }
            if let Stmt::FunctionDeclaration {
                name, parameters, ..
            } = stmt
            {
                if parameters.iter().all(|p| p.type_annotation.is_some()) {
                    let params = declared_param_types(parameters);
                    self.hoisted_functions
                        .insert(name.clone(), Type::Function(params, Box::new(Type::Any)));
                }
            }
        }
    }

    pub fn push_receiver_class(&mut self, class_name: String) {
        self.receiver_class_stack.push(class_name);
    }

    pub fn pop_receiver_class(&mut self) {
        self.receiver_class_stack.pop();
    }

    pub fn receiver_class(&self) -> Option<&str> {
        self.receiver_class_stack.last().map(|s| s.as_str())
    }

    /// Walk `class` and its superclasses to find a method's function type.
    pub fn resolve_class_method(&self, start: &str, method: &str) -> Option<Type> {
        let mut class = start.to_string();
        loop {
            if let Some(m) = self.class_methods.get(&class).and_then(|cm| cm.get(method)) {
                return Some(m.clone());
            }
            let next = self.class_super.get(&class)?.as_ref()?.clone();
            class = next;
        }
    }

    fn register_builtins(&mut self) {
        // Core built-ins
        self.builtins.insert(
            "readLine".to_string(),
            Type::Function(
                vec![Type::Union(vec![Type::String, Type::Nil])],
                Box::new(Type::String),
            ), // Optional string argument
        );
        self.builtins.insert(
            "Date".to_string(),
            Type::Function(vec![Type::Nil], Box::new(Type::Date)), // Can take 0 or 3 args
        );
        self.builtins.insert(
            "Object".to_string(),
            Type::Function(vec![Type::Nil], Box::new(Type::Object)), // Variable args: Type::Nil means "any number of any type"
        );

        // File I/O
        self.builtins.insert(
            "readFile".to_string(),
            Type::Function(vec![Type::String], Box::new(Type::String)),
        );
        self.builtins.insert(
            "writeFile".to_string(),
            Type::Function(vec![Type::String, Type::String], Box::new(Type::Nil)),
        );

        // JSON functions with more precise types
        self.builtins.insert(
            "JSON_parse".to_string(),
            Type::Function(vec![Type::String], Box::new(Type::Any)),
        );
        self.builtins.insert(
            "JSON_stringify".to_string(),
            Type::Function(vec![Type::Any], Box::new(Type::String)),
        );
        self.builtins.insert(
            "JSON_stringify_pretty".to_string(),
            Type::Function(vec![Type::Any], Box::new(Type::String)),
        );
        self.builtins.insert(
            "JSON_has_key".to_string(),
            Type::Function(vec![Type::Object, Type::String], Box::new(Type::Boolean)),
        );
        self.builtins.insert(
            "JSON_get".to_string(),
            Type::Function(vec![Type::Object, Type::String], Box::new(Type::Any)),
        );
        self.builtins.insert(
            "JSON_keys".to_string(),
            Type::Function(
                vec![Type::Object],
                Box::new(Type::Array(Box::new(Type::String))),
            ),
        );
        self.builtins.insert(
            "JSON_values".to_string(),
            Type::Function(vec![Type::Object], Box::new(Type::DynamicArray)),
        );
        self.builtins.insert(
            "JSON_length".to_string(),
            Type::Function(
                vec![Type::Union(vec![
                    Type::Object,
                    Type::Array(Box::new(Type::Any)),
                    Type::DynamicArray,
                    Type::String,
                ])],
                Box::new(Type::Integer),
            ),
        );
        self.builtins.insert(
            "JSON_type".to_string(),
            Type::Function(vec![Type::Any], Box::new(Type::String)),
        );

        // Array methods as built-in functions for better type inference
        self.builtins.insert(
            "array_length".to_string(),
            Type::Function(
                vec![Type::Union(vec![
                    Type::Array(Box::new(Type::Nil)),
                    Type::DynamicArray,
                ])],
                Box::new(Type::Integer),
            ),
        );
        self.builtins.insert(
            "array_push".to_string(),
            Type::Function(
                vec![Type::DynamicArray, Type::Nil],
                Box::new(Type::DynamicArray),
            ),
        );
        self.builtins.insert(
            "array_pop".to_string(),
            Type::Function(vec![Type::DynamicArray], Box::new(Type::Any)),
        );

        // Regex
        self.builtins.insert(
            "regex_isMatch".to_string(),
            Type::Function(vec![Type::String, Type::String], Box::new(Type::Boolean)),
        );
        self.builtins.insert(
            "regex_findAll".to_string(),
            Type::Function(
                vec![Type::String, Type::String],
                Box::new(Type::Array(Box::new(Type::String))),
            ),
        );
        self.builtins.insert(
            "regex_replace".to_string(),
            Type::Function(
                vec![Type::String, Type::String, Type::String],
                Box::new(Type::String),
            ),
        );

        // HTTP
        self.builtins.insert(
            "http_get".to_string(),
            Type::Function(vec![Type::String], Box::new(Type::String)),
        );
        self.builtins.insert(
            "http_status".to_string(),
            Type::Function(vec![Type::String], Box::new(Type::Integer)),
        );
        self.builtins.insert(
            "http_get_json".to_string(),
            Type::Function(vec![Type::String], Box::new(Type::Any)),
        );

        // Randomness, files and time (used by the standard library modules)
        self.builtins.insert(
            "random_float".to_string(),
            Type::Function(vec![], Box::new(Type::Float)),
        );
        self.builtins.insert(
            "file_exists".to_string(),
            Type::Function(vec![Type::String], Box::new(Type::Boolean)),
        );
        self.builtins.insert(
            "file_append".to_string(),
            Type::Function(vec![Type::String, Type::String], Box::new(Type::Nil)),
        );
        self.builtins.insert(
            "time_millis".to_string(),
            Type::Function(vec![], Box::new(Type::Integer)),
        );

        // Testing
        self.builtins.insert(
            "assert".to_string(),
            Type::Function(
                vec![Type::Any, make_optional_param_type(Type::String)],
                Box::new(Type::Nil),
            ),
        );
        self.builtins.insert(
            "assertEqual".to_string(),
            Type::Function(
                vec![Type::Any, Type::Any, make_optional_param_type(Type::String)],
                Box::new(Type::Nil),
            ),
        );

        // Environment variables
        self.builtins.insert(
            "getEnv".to_string(),
            Type::Function(
                vec![Type::String, make_optional_param_type(Type::Any)],
                Box::new(Type::Any), // String, nil, or the given default
            ),
        );
        self.builtins.insert(
            "setEnv".to_string(),
            Type::Function(vec![Type::String, Type::Any], Box::new(Type::Nil)),
        );
        self.builtins.insert(
            "envVars".to_string(),
            Type::Function(vec![], Box::new(Type::Object)),
        );

        // Test / assertion hook used by `tests/*.pg` (no-op at type level).
        self.builtins.insert(
            "__assert_fail".to_string(),
            Type::Function(vec![], Box::new(Type::Nil)),
        );
    }

    pub fn declare_var(&mut self, name: &str, ty: Type) -> Result<(), String> {
        if RESERVED_KEYWORDS.contains(&name) {
            return Err(format!(
                "Cannot use reserved keyword '{}' as variable name",
                name
            ));
        }
        let current_block = self
            .block_decls
            .last_mut()
            .expect("type environment always has a block scope");
        if !current_block.insert(name.to_string()) {
            return Err(format!("Variable '{}' already declared", name));
        }
        self.vars.insert(name.to_string(), ty);
        Ok(())
    }

    fn push_block(&mut self) {
        self.block_decls.push(HashSet::new());
    }

    fn pop_block(&mut self) {
        self.block_decls.pop();
    }

    pub fn lookup_var(&self, name: &str) -> Result<Type, String> {
        if let Some(ty) = self.vars.get(name) {
            return Ok(ty.clone());
        }
        // Inside a function body, variables declared later in the enclosing block exist
        // by the time the body runs.
        if self.in_function_body {
            if let Some(ty) = self.hoisted_vars.get(name) {
                return Ok(ty.clone());
            }
        }
        Err(format!("Undefined variable '{}'", name))
    }

    pub fn declare_fn(&mut self, name: &str, ty: Type) -> Result<(), String> {
        if RESERVED_KEYWORDS.contains(&name) {
            return Err(format!(
                "Cannot use reserved keyword '{}' as function name",
                name
            ));
        }
        if self.functions.contains_key(name) {
            Err(format!("Function '{}' already declared", name))
        } else {
            self.functions.insert(name.to_string(), ty);
            Ok(())
        }
    }

    pub fn lookup_fn(&self, name: &str) -> Result<Type, String> {
        // Check built-ins first
        if let Some(builtin_type) = self.builtins.get(name) {
            return Ok(builtin_type.clone());
        }

        // Then check user-defined functions
        if let Some(ty) = self.functions.get(name) {
            return Ok(ty.clone());
        }
        // Inside a function body, functions declared later are callable too.
        if self.in_function_body {
            if let Some(ty) = self.hoisted_functions.get(name) {
                return Ok(ty.clone());
            }
        }
        Err(format!("Undefined function '{}'", name))
    }

    pub fn is_builtin(&self, name: &str) -> bool {
        self.builtins.contains_key(name)
    }
}

impl Default for TypeEnv {
    fn default() -> Self {
        Self::new()
    }
}

/// Check a program for type errors
pub fn check_program(prog: &Program, env: &mut TypeEnv) -> Result<(), String> {
    check_program_with_main(prog, env, None)
}

/// Type-check a program; `main_file` is the path of the source file (for import resolution).
pub fn check_program_with_main(
    prog: &Program,
    env: &mut TypeEnv,
    main_file: Option<&Path>,
) -> Result<(), String> {
    env.hoist_functions(&prog.statements);
    for stmt in &prog.statements {
        check_statement(stmt, env, main_file)?;
    }
    Ok(())
}

/// The declared return type when there is one (checking the body agrees), else the
/// inferred one.
fn resolve_return_type(
    inferred: Type,
    declared: &Option<TypeAnnotation>,
    what: &str,
) -> Result<Type, String> {
    let Some(annotation) = declared else {
        return Ok(inferred);
    };
    let declared_ty = Type::from(annotation.clone());
    if inferred.is_compatible_with(&declared_ty) {
        Ok(declared_ty)
    } else {
        Err(format!(
            "{what} is declared to return {} but returns {}",
            declared_ty.describe(),
            inferred.describe()
        ))
    }
}

/// Types of the array methods that work on fixed and dynamic arrays (map, filter, ...).
/// `None` when `method` isn't one of them or `obj` isn't an array.
fn array_method_type(method: &str, obj: &Type, args: &[Type]) -> Option<Result<Type, String>> {
    let element = match obj {
        Type::Array(element) | Type::List(element) => (**element).clone(),
        Type::DynamicArray => Type::Any,
        _ => return None,
    };
    // Typed receivers keep their element type through filter/map.
    let typed = matches!(obj, Type::Array(_) | Type::List(_));
    let callback_result = |args: &[Type]| match args.first() {
        Some(Type::Function(_, ret)) if typed && !matches!(**ret, Type::Any | Type::Generic(_)) => {
            Type::List(ret.clone())
        }
        _ => Type::DynamicArray,
    };
    let is_callable = |t: &Type| matches!(t, Type::Function(..) | Type::Any | Type::Generic(_));
    let expect = |count: std::ops::RangeInclusive<usize>| -> Result<(), String> {
        if count.contains(&args.len()) {
            Ok(())
        } else {
            Err(format!("{method}() got {} argument(s)", args.len()))
        }
    };
    let callback = || -> Result<(), String> {
        match args.first() {
            Some(t) if is_callable(t) => Ok(()),
            Some(t) => Err(format!(
                "{method}() expects a function, got {}",
                t.describe()
            )),
            None => Err(format!("{method}() expects a function")),
        }
    };
    let result = match method {
        "map" => expect(1..=1).and(callback()).map(|_| callback_result(args)),
        "filter" => expect(1..=1).and(callback()).map(|_| match obj {
            Type::List(_) => obj.clone(),
            _ => Type::DynamicArray,
        }),
        "forEach" => expect(1..=1).and(callback()).map(|_| Type::Nil),
        "reduce" => expect(1..=2).and(callback()).map(|_| Type::Any),
        "find" => expect(1..=1)
            .and(callback())
            .map(|_| Type::Union(vec![element.clone(), Type::Nil]).normalized()),
        "findIndex" => expect(1..=1).and(callback()).map(|_| Type::Integer),
        "some" | "every" => expect(1..=1).and(callback()).map(|_| Type::Boolean),
        "contains" => expect(1..=1).map(|_| Type::Boolean),
        "indexOf" => expect(1..=1).map(|_| Type::Integer),
        "join" => expect(0..=1).and_then(|_| match args.first() {
            None | Some(Type::String | Type::Any) => Ok(Type::String),
            Some(t) => Err(format!(
                "join() separator must be a String, got {}",
                t.describe()
            )),
        }),
        "sort" => expect(0..=1).and_then(|_| match args.first() {
            None => Ok(obj.clone()),
            Some(t) if is_callable(t) => Ok(obj.clone()),
            Some(t) => Err(format!(
                "sort() comparator must be a function, got {}",
                t.describe()
            )),
        }),
        _ => return None,
    };
    Some(result)
}

/// Parameter names as written in the declaration (`x` or `x?`).
fn parameter_labels(parameters: &[crate::ast::FunctionParameter]) -> Vec<String> {
    parameters
        .iter()
        .map(|p| format!("{}{}", p.name, if p.optional { "?" } else { "" }))
        .collect()
}

/// `fn(name: Type, ...) -> Return` when parameter names are known, else the plain type.
fn describe_with_names(ty: &Type, names: Option<&Vec<String>>) -> String {
    match (ty, names) {
        (Type::Function(params, ret), Some(names)) if names.len() == params.len() => {
            let params = names
                .iter()
                .zip(params)
                .map(|(name, ty)| {
                    // An optional parameter's type is `T | Nil`; show it as `name?: T`.
                    let shown = match (name.ends_with('?'), ty) {
                        (true, Type::Union(members)) => {
                            let rest: Vec<Type> = members
                                .iter()
                                .filter(|t| **t != Type::Nil)
                                .cloned()
                                .collect();
                            match rest.as_slice() {
                                [one] => one.describe(),
                                _ => Type::Union(rest).describe(),
                            }
                        }
                        _ => ty.describe(),
                    };
                    format!("{name}: {shown}")
                })
                .collect::<Vec<_>>()
                .join(", ");
            let ret = Type::Function(vec![], ret.clone()).describe();
            let ret = ret.trim_start_matches("fn() ");
            format!("fn({params}) {ret}")
        }
        _ => ty.describe(),
    }
}

/// Parameter types of a declaration; optional parameters (`x?: T`) also accept nil.
fn declared_param_types(parameters: &[crate::ast::FunctionParameter]) -> Vec<Type> {
    parameters
        .iter()
        .map(|param| {
            let base: Type = param
                .type_annotation
                .clone()
                .map(Type::from)
                .unwrap_or(Type::Any);
            if param.optional {
                make_optional_param_type(base)
            } else {
                base
            }
        })
        .collect()
}

/// Resolve `from foo.pg`, type-check the module, verify exports, then merge symbols into `env`.
fn check_import_and_merge(
    env: &mut TypeEnv,
    names: &[crate::ast::ImportName],
    module: &str,
    module_line: usize,
    module_column: usize,
    main_file: Option<&Path>,
) -> Result<(), String> {
    let resolved = crate::builtins::module_path::resolve_module_file(main_file, module);
    let Some(path) = resolved else {
        return Err(format!(
            "Module '{}' not found at line {} column {}",
            module, module_line, module_column
        ));
    };
    let source = std::fs::read_to_string(&path).map_err(|e| {
        format!(
            "Failed to read module '{}': {} at line {} column {}",
            path.display(),
            e,
            module_line,
            module_column
        )
    })?;
    let mut lexer = crate::lexer::Lexer::new(&source);
    let tokens = lexer.tokenize().map_err(|e| {
        format!(
            "Lex error in module '{}': {} at line {} column {}",
            path.display(),
            e,
            module_line,
            module_column
        )
    })?;
    let mut parser =
        crate::parser::Parser::new_with_source(tokens, source, path.display().to_string());
    let program = parser.parse().map_err(|e| {
        format!(
            "Parse error in module '{}': {} at line {} column {}",
            path.display(),
            e,
            module_line,
            module_column
        )
    })?;
    let exports = crate::builtins::module_loader::public_exports_from_ast(&program);
    for name_meta in names {
        if !exports.contains(&name_meta.name) {
            return Err(format!(
                "Cannot import '{}' from '{}' — symbol not found or not declared pub at line {} column {}",
                name_meta.name,
                module,
                name_meta.line,
                name_meta.column
            ));
        }
    }

    let mut mod_env = TypeEnv::new();
    check_program_with_main(&program, &mut mod_env, Some(path.as_path()))?;

    for name_meta in names {
        let name = name_meta.name.as_str();
        if let Some(ty) = mod_env.functions.get(name).cloned() {
            env.declare_fn(name, ty)?;
            if let Some(labels) = mod_env.param_names.get(name) {
                env.param_names.insert(name.to_string(), labels.clone());
            }
        } else if let Some(ty) = mod_env.vars.get(name).cloned() {
            env.declare_var(name, ty)?;
        } else {
            return Err(format!(
                "Cannot import '{}' from '{}' — symbol has no type after analysis at line {} column {}",
                name_meta.name,
                module,
                name_meta.line,
                name_meta.column
            ));
        }
    }

    Ok(())
}

/// Type-check a call when the callee type is already known (`Type::Function`).
fn apply_typed_function_call(
    env: &mut TypeEnv,
    call_name: &str,
    fn_ty: &Type,
    arguments: &[Expr],
    line: usize,
    column: usize,
) -> Result<Type, String> {
    let Type::Function(param_tys, ret_ty) = fn_ty else {
        return Err(format!(
            "'{}' is not callable (got {}) at line {} column {}",
            call_name,
            fn_ty.describe(),
            line,
            column
        ));
    };

    if param_tys.len() == 1 && param_tys[0] == Type::Nil {
        for arg in arguments {
            check_expression(arg, env)?;
        }
        return Ok(*ret_ty.clone());
    }

    if param_tys.len() == 1 && param_tys[0] == Type::Union(vec![Type::String, Type::Nil]) {
        if arguments.len() > 1 {
            return Err(format!(
                "Method '{}' expects 0 or 1 arguments but got {} at line {} column {}",
                call_name,
                arguments.len(),
                line,
                column
            ));
        }
        if arguments.len() == 1 {
            let arg_ty = check_expression(&arguments[0], env)?;
            if !arg_ty.is_compatible_with(&Type::String) {
                return Err(format!(
                    "Argument of method '{}' expects String, got {} at line {} column {}",
                    call_name,
                    arg_ty.describe(),
                    line,
                    column
                ));
            }
        }
        return Ok(*ret_ty.clone());
    }

    if arguments.len() > param_tys.len() {
        return Err(format!(
            "Method '{}' expects at most {} arguments but got {} at line {} column {}",
            call_name,
            param_tys.len(),
            arguments.len(),
            line,
            column
        ));
    }

    for expected in param_tys.iter().skip(arguments.len()) {
        if !Type::Nil.is_compatible_with(expected) {
            return Err(format!(
                "Method '{}' expects at least {} arguments but got {} at line {} column {}",
                call_name,
                min_required_args(param_tys),
                arguments.len(),
                line,
                column
            ));
        }
    }

    for (i, (arg, expected)) in arguments.iter().zip(param_tys.iter()).enumerate() {
        let at = match (arg, expected) {
            // An anonymous function's untyped parameters come from the expected function type.
            (Expr::Lambda { .. }, Type::Function(hints, _)) => {
                check_expression_with_hints(arg, env, hints)?
            }
            _ => check_expression(arg, env)?,
        };
        check_literal_elements(arg, expected, env)?;
        if !at.is_compatible_with(expected) {
            return Err(format!(
                "Argument {} of '{}' expects {}, got {} at line {} column {}",
                i + 1,
                call_name,
                expected.describe(),
                at.describe(),
                line,
                column
            ));
        }
    }

    let mut subs: HashMap<String, Type> = HashMap::new();
    for (arg, expected) in arguments.iter().zip(param_tys.iter()) {
        let at = match (arg, expected) {
            (Expr::Lambda { .. }, Type::Function(hints, _)) => {
                check_expression_with_hints(arg, env, hints)?
            }
            _ => check_expression(arg, env)?,
        };
        unify_typevars(expected, &at, &mut subs)?;
    }

    Ok(ret_ty.substitute(&subs))
}

/// Type of an anonymous function. Parameters without an annotation take the type from
/// `hints` (what the call site expects) and are `Any` when there is none.
fn check_lambda(
    parameters: &[crate::ast::FunctionParameter],
    return_type: &Option<TypeAnnotation>,
    body: &Stmt,
    env: &mut TypeEnv,
    hints: &[Type],
) -> Result<Type, String> {
    let mut param_types = declared_param_types(parameters);
    for (i, param) in parameters.iter().enumerate() {
        if param.type_annotation.is_none() {
            param_types[i] = hints.get(i).cloned().unwrap_or(Type::Any);
        }
    }
    let mut fn_env = TypeEnv::new_function_scope(env);
    for (param, ty) in parameters.iter().zip(&param_types) {
        fn_env.declare_var(&param.name, ty.clone())?;
    }
    let inferred = check_function_body(&mut fn_env, body, None)?;
    let ret = resolve_return_type(inferred, return_type, "Anonymous function")?;
    Ok(Type::Function(param_types, Box::new(ret)))
}

/// Like `check_expression`, but an anonymous function takes its untyped parameter types
/// from `hints`.
fn check_expression_with_hints(
    expr: &Expr,
    env: &mut TypeEnv,
    hints: &[Type],
) -> Result<Type, String> {
    match expr {
        Expr::Lambda {
            parameters,
            return_type,
            body,
        } => check_lambda(parameters, return_type, body, env, hints),
        other => check_expression(other, env),
    }
}

/// Parameter types a callback to an array method receives (element, then index).
fn callback_hints(
    method: &str,
    receiver: &Type,
    arguments: &[Expr],
    env: &mut TypeEnv,
) -> Result<Vec<Type>, String> {
    let element = match receiver {
        Type::Array(e) | Type::List(e) => (**e).clone(),
        Type::DynamicArray => Type::Any,
        _ => return Ok(Vec::new()),
    };
    Ok(match method {
        "map" | "filter" | "forEach" | "find" | "findIndex" | "some" | "every" => {
            vec![element, Type::Integer]
        }
        "sort" => vec![element.clone(), element],
        "reduce" => {
            let accumulator = match arguments.get(1) {
                Some(initial) => check_expression(initial, env)?,
                None => element.clone(),
            };
            vec![accumulator, element, Type::Integer]
        }
        _ => Vec::new(),
    })
}

/// Check a statement for type errors
fn check_statement(stmt: &Stmt, env: &mut TypeEnv, main_file: Option<&Path>) -> Result<(), String> {
    match stmt {
        Stmt::Expression(expr) => {
            check_expression(expr, env)?;
            Ok(())
        }
        Stmt::Return(expr) => {
            let ty = check_expression(expr, env)?;
            env.return_types.push(ty);
            Ok(())
        }
        Stmt::Print { format, arguments }
        | Stmt::PrintLn { format, arguments }
        | Stmt::PrintErr { format, arguments } => {
            check_expression(format, env)?;
            for arg in arguments {
                check_expression(arg, env)?;
            }
            Ok(())
        }
        Stmt::Import {
            names,
            module,
            module_line,
            module_column,
        } => check_import_and_merge(env, names, module, *module_line, *module_column, main_file),
        Stmt::VarDeclaration {
            name,
            type_annotation,
            initializer,
            ..
        } => {
            let annotated_ty = type_annotation.clone().map(Type::from);
            if matches!(initializer, Some(Expr::FixedArray(_))) {
                env.fixed_array_vars.insert(name.clone());
            } else {
                env.fixed_array_vars.remove(name);
            }

            if let Some(init) = initializer {
                let init_ty = check_expression(init, env)?;
                if let Some(annotated_ty) = annotated_ty {
                    check_literal_elements(init, &annotated_ty, env)?;
                    if !init_ty.is_compatible_with(&annotated_ty) {
                        return Err(format!(
                            "Variable '{}' expects type {}, got {}",
                            name,
                            annotated_ty.describe(),
                            init_ty.describe()
                        ));
                    }
                    env.declare_var(name, annotated_ty)?;
                } else {
                    env.declare_var(name, init_ty)?;
                }
            } else if let Some(annotated_ty) = annotated_ty {
                env.declare_var(name, annotated_ty)?;
            } else {
                env.declare_var(name, Type::Nil)?;
            }
            Ok(())
        }
        Stmt::FunctionDeclaration {
            name,
            parameters,
            body,
            return_type: declared_return,
            ..
        } => {
            // Create function type with explicit parameter types
            let param_types: Vec<Type> = parameters
                .iter()
                .map(|param| {
                    if let Some(type_annotation) = &param.type_annotation {
                        let base: Type = type_annotation.clone().into();
                        if param.optional {
                            // Optional params default to `nil` when omitted
                            make_optional_param_type(base)
                        } else {
                            base
                        }
                    } else {
                        // This shouldn't happen as we enforce type annotations above,
                        // but we'll provide a fallback
                        Type::Union(vec![
                            Type::Integer,
                            Type::Float,
                            Type::String,
                            Type::Boolean,
                            Type::DynamicArray,
                            Type::Object,
                        ])
                    }
                })
                .collect();

            // Infer return type from function body
            let mut fn_env = TypeEnv::new_function_scope(env);
            for param in parameters {
                let param_type = if let Some(type_annotation) = &param.type_annotation {
                    let base: Type = type_annotation.clone().into();
                    if param.optional {
                        make_optional_param_type(base)
                    } else {
                        base
                    }
                } else {
                    return Err(format!(
                        "Parameter '{}' must have an explicit type annotation",
                        param.name
                    ));
                };

                fn_env.declare_var(&param.name, param_type)?;
            }

            // Allow recursion: inside its own body the function's return type is the declared
            // one, or unknown until the body has been checked.
            let declared = declared_return.clone().map(Type::from).unwrap_or(Type::Any);
            fn_env.functions.insert(
                name.clone(),
                Type::Function(param_types.clone(), Box::new(declared)),
            );
            let inferred = check_function_body(&mut fn_env, body, main_file)?;
            let return_type =
                resolve_return_type(inferred, declared_return, &format!("Function '{name}'"))?;

            let fn_ty = Type::Function(param_types, Box::new(return_type));
            env.declare_fn(name, fn_ty)?;
            env.param_names
                .insert(name.clone(), parameter_labels(parameters));
            Ok(())
        }
        Stmt::Break | Stmt::Continue => Ok(()), // placement is checked by the parser
        Stmt::ForIn {
            variable,
            iterable,
            body,
        } => {
            let element = match check_expression(iterable, env)? {
                Type::Array(element) | Type::List(element) => *element,
                Type::String => Type::String, // characters
                Type::Object | Type::Instance(_) => Type::String, // keys
                Type::DynamicArray | Type::Any | Type::Union(_) => Type::Any,
                other => {
                    return Err(format!(
                        "for-in can loop over arrays, strings and objects, not {}",
                        other.describe()
                    ))
                }
            };
            env.push_block();
            let result = env
                .declare_var(variable, element)
                .and_then(|_| check_statement(body, env, main_file));
            env.pop_block();
            result
        }
        Stmt::Try {
            body,
            error_name,
            handler,
        } => {
            check_statement(body, env, main_file)?;
            env.push_block();
            let result = env
                .declare_var(error_name, Type::String) // the error message
                .and_then(|_| check_statement(handler, env, main_file));
            env.pop_block();
            result
        }
        Stmt::Throw(value) => check_expression(value, env).map(|_| ()),
        Stmt::Block(statements) => {
            env.hoist_functions(statements);
            env.push_block();
            let result = statements
                .iter()
                .try_for_each(|stmt| check_statement(stmt, env, main_file));
            env.pop_block();
            result
        }
        Stmt::If {
            condition,
            then_branch,
            else_branch,
        } => {
            let cond_ty = check_expression(condition, env)?;
            check_condition(&cond_ty, "If")?;
            check_statement(then_branch, env, main_file)?;
            if let Some(else_stmt) = else_branch {
                check_statement(else_stmt, env, main_file)?;
            }
            Ok(())
        }
        Stmt::While { condition, body } => {
            let cond_ty = check_expression(condition, env)?;
            check_condition(&cond_ty, "While")?;
            check_statement(body, env, main_file)?;
            Ok(())
        }
        Stmt::For {
            init,
            condition,
            update,
            body,
        } => {
            // The loop variable gets its own scope, so consecutive `for (let i ...)` loops are fine.
            env.push_block();
            let result = (|| {
                if let Some(init_stmt) = init {
                    check_statement(init_stmt, env, main_file)?;
                }
                if let Some(cond) = condition {
                    let cond_ty = check_expression(cond, env)?;
                    check_condition(&cond_ty, "For")?;
                }
                if let Some(upd) = update {
                    check_expression(upd, env)?;
                }
                check_statement(body, env, main_file)
            })();
            env.pop_block();
            result
        }
        Stmt::ClassDeclaration {
            pub_flag: _,
            name,
            superclass,
            methods,
        } => {
            env.class_super.insert(name.clone(), superclass.clone());
            env.class_methods.entry(name.clone()).or_default();

            for m in methods {
                let Stmt::FunctionDeclaration {
                    name: method_name,
                    parameters,
                    body,
                    return_type: declared_return,
                    ..
                } = m
                else {
                    continue;
                };

                let mut param_types: Vec<Type> = Vec::with_capacity(parameters.len());
                for param in parameters {
                    let pt = if let Some(type_annotation) = &param.type_annotation {
                        let base: Type = type_annotation.clone().into();
                        if param.optional {
                            make_optional_param_type(base)
                        } else {
                            base
                        }
                    } else {
                        return Err(format!(
                            "Method '{}' of class '{}' must have explicit parameter types",
                            method_name, name
                        ));
                    };
                    param_types.push(pt);
                }

                let mut fn_env = TypeEnv::new_function_scope(env);
                fn_env.push_receiver_class(name.clone());

                for param in parameters {
                    let param_type = if let Some(type_annotation) = &param.type_annotation {
                        let base: Type = type_annotation.clone().into();
                        if param.optional {
                            make_optional_param_type(base)
                        } else {
                            base
                        }
                    } else {
                        return Err(format!(
                            "Parameter '{}' in method '{}::{}' needs a type annotation",
                            param.name, name, method_name
                        ));
                    };
                    fn_env.declare_var(&param.name, param_type)?;
                }

                // Allow recursive `this.method()` calls while the return type is being inferred.
                fn_env
                    .class_methods
                    .entry(name.clone())
                    .or_default()
                    .insert(
                        method_name.clone(),
                        Type::Function(param_types.clone(), Box::new(Type::Any)),
                    );
                let inferred = check_function_body(&mut fn_env, body, main_file)?;
                let return_type = resolve_return_type(
                    inferred,
                    declared_return,
                    &format!("Method '{name}.{method_name}'"),
                )?;
                let fn_ty = Type::Function(param_types, Box::new(return_type));
                env.class_methods
                    .entry(name.clone())
                    .or_default()
                    .insert(method_name.clone(), fn_ty);
                env.param_names.insert(
                    format!("{name}.{method_name}"),
                    parameter_labels(parameters),
                );
                fn_env.pop_receiver_class();
            }
            Ok(())
        }
    }
}

/// Result type of a numeric binary operator (`+` on numbers, `-`, `*`, `/`) on two non-union types.
fn arith_scalar(left: &Type, right: &Type) -> Option<Type> {
    match (left, right) {
        (Type::Any, _) | (_, Type::Any) => Some(Type::Any),
        (Type::Integer, Type::Integer) => Some(Type::Integer),
        (Type::Float, Type::Float)
        | (Type::Integer, Type::Float)
        | (Type::Float, Type::Integer) => Some(Type::Float),
        _ => None,
    }
}

/// Apply `scalar` to every combination of union members; `None` if no combination is valid.
fn map_binop_over_unions(
    left: &Type,
    right: &Type,
    scalar: fn(&Type, &Type) -> Option<Type>,
) -> Option<Type> {
    let members = |t: &Type| match t {
        Type::Union(ts) => ts.clone(),
        other => vec![other.clone()],
    };
    let mut outs = Vec::new();
    for l in members(left) {
        for r in members(right) {
            if let Some(out) = scalar(&l, &r) {
                outs.push(out);
            }
        }
    }
    match outs.len() {
        0 => None,
        1 => Some(outs.remove(0)),
        _ => match Type::Union(outs).normalized() {
            Type::Union(mut ts) if ts.len() == 1 => Some(ts.remove(0)),
            other => Some(other),
        },
    }
}

/// If `expr` is a variable currently holding a fixed `[...]` array, its name.
fn fixed_array_variable(expr: &Expr, env: &TypeEnv) -> Option<String> {
    match expr {
        Expr::Identifier { name, .. } if env.fixed_array_vars.contains(name) => Some(name.clone()),
        Expr::FixedArray(_) => Some("[...]".to_string()),
        _ => None,
    }
}

/// Types whose values are objects with fields (`obj.name`).
fn has_fields(ty: &Type) -> bool {
    match ty {
        Type::Object | Type::Instance(_) | Type::Any => true,
        Type::Union(types) => types.iter().any(has_fields),
        _ => false,
    }
}

/// Conditions (`if`, `while`, `for`, ternary) must be Boolean, or statically unknown.
fn check_condition(ty: &Type, what: &str) -> Result<(), String> {
    if matches!(ty, Type::Boolean | Type::Any) {
        Ok(())
    } else {
        Err(format!(
            "{} condition must be boolean, got {}",
            what,
            ty.describe()
        ))
    }
}

fn check_expression(expr: &Expr, env: &mut TypeEnv) -> Result<Type, String> {
    match expr {
        // Handle actual AST expressions
        Expr::Number(n) => {
            if n.fract() == 0.0 {
                Ok(Type::Integer)
            } else {
                Ok(Type::Float)
            }
        }
        Expr::String(_) => Ok(Type::String),
        Expr::Boolean(_) => Ok(Type::Boolean),
        Expr::Nil => Ok(Type::Nil),
        Expr::Identifier { name, .. } => match env.lookup_var(name) {
            Ok(var_ty) => Ok(var_ty),
            // A function name used as a value: `let f = square;`
            Err(e) => env.lookup_fn(name).map_err(|_| e),
        },

        Expr::FixedArray(elements) => {
            // Fixed arrays: all elements must share type
            let mut elem_iter = elements.iter();
            let first_ty = if let Some(first) = elem_iter.next() {
                check_expression(first, env)?
            } else {
                return Ok(Type::Array(Box::new(Type::Nil)));
            };
            for e in elem_iter {
                let ty = check_expression(e, env)?;
                if !ty.is_compatible_with(&first_ty) {
                    return Err(format!(
                        "Fixed array elements must be compatible types: expected {}, got {}",
                        first_ty.describe(),
                        ty.describe()
                    ));
                }
            }
            Ok(Type::Array(Box::new(first_ty)))
        }
        Expr::DynamicArray(elements) => {
            // Dynamic arrays: always return Type::DynamicArray
            // Element types will be inferred when indexing
            for e in elements {
                check_expression(e, env)?; // Still check element types for errors
            }
            Ok(Type::DynamicArray)
        }

        Expr::Binary {
            left,
            operator,
            right,
            line,
            column,
        } => {
            let lty = check_expression(left, env)?;
            let rty = check_expression(right, env)?;

            match operator {
                BinaryOp::Add => {
                    fn add_scalar(left: &Type, right: &Type) -> Option<Type> {
                        match (left, right) {
                            // String concatenation: if either is String, result is String
                            (Type::String, _) | (_, Type::String) => Some(Type::String),
                            _ => arith_scalar(left, right),
                        }
                    }

                    if let Some(out) = map_binop_over_unions(&lty, &rty, add_scalar) {
                        Ok(out)
                    } else {
                        Err(format!(
                            "Cannot add types {} and {} at line {} column {}",
                            lty.describe(),
                            rty.describe(),
                            line,
                            column
                        ))
                    }
                }
                BinaryOp::Subtract | BinaryOp::Multiply | BinaryOp::Divide | BinaryOp::Modulo => {
                    let result = map_binop_over_unions(&lty, &rty, arith_scalar);
                    if let Some(out) = result {
                        if matches!(operator, BinaryOp::Divide) && out != Type::Any {
                            // Runtime division is floating point: 7 / 2 == 3.5.
                            Ok(Type::Union(vec![Type::Integer, Type::Float]).normalized())
                        } else {
                            Ok(out)
                        }
                    } else {
                        Err(format!(
                            "Cannot apply operator '{:?}' to types {} and {} at line {} column {}",
                            operator,
                            lty.describe(),
                            rty.describe(),
                            line,
                            column
                        ))
                    }
                }
                BinaryOp::Power => {
                    // Exponentiation works on numeric types
                    // Check if both operands are numeric or contain numeric types
                    let lty_numeric = is_numeric_type(&lty);
                    let rty_numeric = is_numeric_type(&rty);

                    if lty_numeric && rty_numeric {
                        // Exponentiation always returns Float for precision
                        Ok(Type::Float)
                    } else {
                        Err(format!(
                            "Cannot apply operator 'Power' to types {} and {} at line {} column {}",
                            lty.describe(),
                            rty.describe(),
                            line,
                            column
                        ))
                    }
                }
                BinaryOp::Equal | BinaryOp::NotEqual => {
                    if can_compare_equality(&lty, &rty) {
                        Ok(Type::Boolean)
                    } else {
                        Err(format!(
                            "Cannot compare types {} and {} for equality at line {} column {}",
                            lty.describe(),
                            rty.describe(),
                            line,
                            column
                        ))
                    }
                }
                BinaryOp::Less
                | BinaryOp::Greater
                | BinaryOp::LessEqual
                | BinaryOp::GreaterEqual => {
                    // Check if both operands can be compared for ordering
                    let lty_comparable = is_comparable_type(&lty);
                    let rty_comparable = is_comparable_type(&rty);

                    if lty_comparable && rty_comparable {
                        Ok(Type::Boolean)
                    } else {
                        Err(format!(
                            "Cannot compare types {} and {} for ordering at line {} column {}",
                            lty.describe(),
                            rty.describe(),
                            line,
                            column
                        ))
                    }
                }
                BinaryOp::And | BinaryOp::Or => {
                    let symbol = if matches!(operator, BinaryOp::And) {
                        "&&"
                    } else {
                        "||"
                    };
                    for (side, ty) in [("Left", &lty), ("Right", &rty)] {
                        if !matches!(ty, Type::Boolean | Type::Any) {
                            return Err(format!(
                                "{side} operand of '{symbol}' must be Boolean, got {} at line {line} column {column}",
                                ty.describe()
                            ));
                        }
                    }
                    Ok(Type::Boolean)
                }
            }
        }

        Expr::Unary {
            operator, operand, ..
        } => {
            let ty = check_expression(operand, env)?;
            match operator {
                UnaryOp::Not => {
                    if matches!(ty, Type::Boolean | Type::Any) {
                        Ok(Type::Boolean)
                    } else {
                        Err(format!(
                            "Cannot apply logical not to type {} (expected Boolean)",
                            ty.describe()
                        ))
                    }
                }
                UnaryOp::Minus => {
                    if is_numeric_type(&ty) {
                        Ok(ty)
                    } else {
                        Err(format!(
                            "Cannot apply unary operator 'Minus' to type {}",
                            ty.describe()
                        ))
                    }
                }
                UnaryOp::Increment | UnaryOp::Decrement => {
                    if is_numeric_type(&ty) {
                        Ok(ty)
                    } else {
                        Err(format!(
                            "Cannot apply unary operator '{:?}' to type {}",
                            operator,
                            ty.describe()
                        ))
                    }
                }
            }
        }

        Expr::ObjectLiteral(fields) => {
            for (_, value) in fields {
                check_expression(value, env)?;
            }
            Ok(Type::Object)
        }
        Expr::Lambda {
            parameters,
            return_type,
            body,
        } => check_lambda(parameters, return_type, body, env, &[]),
        Expr::Field {
            object,
            name,
            line,
            column,
        } => {
            let obj_ty = check_expression(object, env)?;
            if has_fields(&obj_ty) {
                Ok(Type::Any) // object fields can hold any value
            } else {
                Err(format!(
                    "Cannot read field '{name}' of type {} (only objects have fields) at line {line} column {column}",
                    obj_ty.describe()
                ))
            }
        }
        Expr::SetField {
            object,
            name,
            value,
            line,
            column,
        } => {
            let obj_ty = check_expression(object, env)?;
            if !has_fields(&obj_ty) {
                return Err(format!(
                    "Cannot set field '{name}' on type {} (only objects have fields) at line {line} column {column}",
                    obj_ty.describe()
                ));
            }
            check_expression(value, env)
        }
        Expr::SetIndex {
            array,
            index,
            value,
            line,
            column,
        } => {
            if let Some(name) = fixed_array_variable(array, env) {
                return Err(format!(
                    "Cannot assign to an element of '{name}': it is a fixed array [...] (use a dynamic array {{...}}) at line {line} column {column}"
                ));
            }
            let array_ty = check_expression(array, env)?;
            let index_ty = check_expression(index, env)?;
            let value_ty = check_expression(value, env)?;
            if !matches!(index_ty, Type::Integer | Type::Any) {
                return Err(format!(
                    "Array index must be integer, got {} at line {line} column {column}",
                    index_ty.describe()
                ));
            }
            match &array_ty {
                Type::DynamicArray | Type::Any => Ok(value_ty),
                Type::Array(element) | Type::List(element)
                    if value_ty.is_compatible_with(element) =>
                {
                    Ok(value_ty)
                }
                Type::Array(element) | Type::List(element) => Err(format!(
                    "Cannot store {} in an array of {} at line {line} column {column}",
                    value_ty.describe(),
                    element.describe()
                )),
                other => Err(format!(
                    "Cannot index-assign into type {} at line {line} column {column}",
                    other.describe()
                )),
            }
        }
        Expr::Assignment { name, value, .. } => {
            if matches!(**value, Expr::FixedArray(_)) {
                env.fixed_array_vars.insert(name.clone());
            } else {
                env.fixed_array_vars.remove(name);
            }
            // Handle assignment expressions
            let val_ty = check_expression(value, env)?;
            match env.lookup_var(name) {
                Ok(existing_ty) => {
                    if !val_ty.is_compatible_with(&existing_ty) {
                        return Err(format!(
                            "Cannot assign type {} to variable '{}' of type {}",
                            val_ty.describe(),
                            name,
                            existing_ty.describe()
                        ));
                    }
                    env.vars.insert(name.clone(), val_ty.clone());
                }
                Err(_) => {
                    return Err(format!("Undefined variable '{}'", name));
                }
            }
            Ok(val_ty)
        }

        Expr::MethodCall {
            object,
            method,
            arguments,
            line,
            column,
        } => {
            if matches!(
                method.as_str(),
                "push" | "pop" | "insert" | "remove" | "clear"
            ) {
                if let Some(name) = fixed_array_variable(object, env) {
                    return Err(format!(
                        "Cannot call {method}() on '{name}': it is a fixed array [...] (use a dynamic array {{...}}) at line {line} column {column}"
                    ));
                }
            }
            let obj_ty = check_expression(object, env)?;
            let hints = callback_hints(method, &obj_ty, arguments, env)?;
            let arg_tys: Vec<Type> = arguments
                .iter()
                .map(|a| check_expression_with_hints(a, env, &hints))
                .collect::<Result<_, _>>()?;

            if obj_ty == Type::Any {
                // Receiver type unknown until runtime; arguments were still checked above.
                return Ok(Type::Any);
            }
            if let Some(result) = array_method_type(method, &obj_ty, &arg_tys) {
                return result.map_err(|e| format!("{e} at line {line} column {column}"));
            }

            if let Type::Instance(cname) = &obj_ty {
                if let Some(fn_ty) = env.resolve_class_method(cname, method) {
                    return apply_typed_function_call(
                        env, method, &fn_ty, arguments, *line, *column,
                    );
                }
            }

            // `list<T>`: values stored in it must match the element type.
            if let Type::List(element) = &obj_ty {
                let at = |msg: String| format!("{msg} at line {line} column {column}");
                match (method.as_str(), arg_tys.as_slice()) {
                    ("push", [value]) | ("insert", [Type::Integer | Type::Any, value]) => {
                        if !value.is_compatible_with(element) {
                            return Err(at(format!(
                                "Cannot add {} to a {}",
                                value.describe(),
                                obj_ty.describe()
                            )));
                        }
                        return Ok(obj_ty.clone());
                    }
                    ("pop", []) => return Ok((**element).clone()),
                    _ => {}
                }
            }
            let obj_ty = decay_list(&obj_ty);

            // Enhanced method call type checking with comprehensive coverage
            match (method.as_str(), &obj_ty) {
                // Array methods
                ("length", Type::Array(_) | Type::DynamicArray | Type::String) => {
                    if !arg_tys.is_empty() {
                        return Err("length() does not take arguments".to_string());
                    }
                    Ok(Type::Integer)
                }
                ("push", Type::DynamicArray | Type::Array(_)) => {
                    if arg_tys.len() != 1 {
                        return Err(format!(
                            "Array.push() expects 1 argument, got {}",
                            arg_tys.len()
                        ));
                    }
                    Ok(Type::DynamicArray)
                }
                ("pop", Type::DynamicArray | Type::Array(_)) => {
                    if !arg_tys.is_empty() {
                        return Err("Array.pop() does not take arguments".to_string());
                    }
                    Ok(Type::Any) // Returns the popped element
                }
                ("clear", Type::DynamicArray | Type::Array(_)) => {
                    if !arg_tys.is_empty() {
                        return Err("Array.clear() does not take arguments".to_string());
                    }
                    Ok(Type::DynamicArray)
                }
                ("reverse", Type::Array(inner)) => Ok(Type::Array(inner.clone())),
                ("reverse", Type::DynamicArray) => Ok(Type::DynamicArray),
                ("insert", Type::DynamicArray | Type::Array(_)) => {
                    if arg_tys.len() != 2 {
                        return Err(format!(
                            "Array.insert() expects 2 arguments, got {}",
                            arg_tys.len()
                        ));
                    }
                    if arg_tys[0] != Type::Integer {
                        return Err(format!(
                            "Array.insert() index must be integer, got {}",
                            arg_tys[0].describe()
                        ));
                    }
                    Ok(Type::DynamicArray)
                }
                ("remove", Type::DynamicArray | Type::Array(_)) => {
                    if arg_tys.len() != 1 {
                        return Err(format!(
                            "Array.remove() expects 1 argument, got {}",
                            arg_tys.len()
                        ));
                    }
                    if arg_tys[0] != Type::Integer {
                        return Err(format!(
                            "Array.remove() index must be integer, got {}",
                            arg_tys[0].describe()
                        ));
                    }
                    Ok(Type::DynamicArray)
                }
                ("slice", Type::DynamicArray | Type::Array(_)) => {
                    // slice takes two integer arguments (start, end)
                    if arg_tys.len() != 2 {
                        return Err(format!(
                            "DynamicArray.slice() expects 2 arguments, got {}",
                            arg_tys.len()
                        ));
                    }
                    if arg_tys[0] != Type::Integer || arg_tys[1] != Type::Integer {
                        return Err(format!(
                            "DynamicArray.slice() requires integer arguments, got {}",
                            Type::Union(arg_tys).normalized().describe()
                        ));
                    }
                    Ok(Type::DynamicArray)
                }

                // String methods
                ("replaceChar", Type::String) => {
                    // replaceChar can take either (index, string) or (string, string) or transform syntax
                    if arg_tys.len() != 2 {
                        return Err(format!(
                            "String.replaceChar() expects 2 arguments, got {}",
                            arg_tys.len()
                        ));
                    }
                    let ok = matches!(arg_tys[0], Type::Integer | Type::String)
                        && matches!(arg_tys[1], Type::String);
                    if !ok {
                        return Err(format!(
                            "String.replaceChar() expects (Integer | String, String), got ({}, {})",
                            arg_tys[0].describe(),
                            arg_tys[1].describe()
                        ));
                    }
                    Ok(Type::String)
                }
                ("replace" | "replaceAll", Type::String) => {
                    // replace and replaceAll require two string arguments
                    if arg_tys.len() != 2 {
                        return Err(format!(
                            "String.{}() expects 2 arguments, got {}",
                            method,
                            arg_tys.len()
                        ));
                    }
                    if arg_tys[0] != Type::String || arg_tys[1] != Type::String {
                        return Err(format!(
                            "String.{}() requires string arguments, got ({}, {})",
                            method,
                            arg_tys[0].describe(),
                            arg_tys[1].describe()
                        ));
                    }
                    Ok(Type::String)
                }
                ("toUpper" | "toLower" | "trim", Type::String) => {
                    if !arg_tys.is_empty() {
                        return Err(format!("String.{}() does not take arguments", method));
                    }
                    Ok(Type::String)
                }
                ("contains" | "startsWith" | "endsWith", Type::String) => {
                    if arg_tys.len() != 1 || arg_tys[0] != Type::String {
                        return Err(format!(
                            "String.{}() expects 1 string argument, got {}",
                            method,
                            if arg_tys.is_empty() {
                                "no arguments".to_string()
                            } else {
                                arg_tys[0].describe()
                            }
                        ));
                    }
                    Ok(Type::Boolean)
                }
                ("split", Type::String) => {
                    if arg_tys.len() != 1 || arg_tys[0] != Type::String {
                        return Err(format!(
                            "String.split() expects 1 string argument, got {}",
                            if arg_tys.is_empty() {
                                "no arguments".to_string()
                            } else {
                                arg_tys[0].describe()
                            }
                        ));
                    }
                    Ok(Type::DynamicArray)
                }
                ("substring", Type::String) => {
                    if arg_tys.len() != 2
                        || arg_tys[0] != Type::Integer
                        || arg_tys[1] != Type::Integer
                    {
                        return Err(format!(
                            "String.substring() expects 2 integer arguments, got {}",
                            Type::Union(arg_tys).normalized().describe()
                        ));
                    }
                    Ok(Type::String)
                }
                ("toInt", Type::String) => {
                    if !arg_tys.is_empty() {
                        return Err("String.toInt() does not take arguments".to_string());
                    }
                    Ok(Type::Integer)
                }
                ("toFloat", Type::String) => {
                    if !arg_tys.is_empty() {
                        return Err("String.toFloat() does not take arguments".to_string());
                    }
                    Ok(Type::Float)
                }

                // Numeric methods (Integer/Float)
                ("toString", Type::Integer | Type::Float) => {
                    if !arg_tys.is_empty() {
                        return Err("Number.toString() does not take arguments".to_string());
                    }
                    Ok(Type::String)
                }
                ("abs", Type::Integer) => {
                    if !arg_tys.is_empty() {
                        return Err("Integer.abs() does not take arguments".to_string());
                    }
                    Ok(Type::Integer)
                }
                ("abs", Type::Float) => {
                    if !arg_tys.is_empty() {
                        return Err("Float.abs() does not take arguments".to_string());
                    }
                    Ok(Type::Float)
                }
                ("floor" | "ceil" | "round", Type::Integer | Type::Float) => {
                    if !arg_tys.is_empty() {
                        return Err(format!("Number.{}() does not take arguments", method));
                    }
                    Ok(Type::Integer)
                }

                // Date methods
                ("format", Type::Date) => {
                    if arg_tys.len() != 1 || arg_tys[0] != Type::String {
                        return Err("Date.format() expects 1 string argument".to_string());
                    }
                    Ok(Type::String)
                }
                ("getYear" | "getMonth" | "getDay", Type::Date) => {
                    if !arg_tys.is_empty() {
                        return Err(format!("Date.{}() does not take arguments", method));
                    }
                    Ok(Type::Integer)
                }

                // Object protocol (plain objects and class instances)
                ("keys", Type::Object | Type::Instance(_)) => {
                    if !arg_tys.is_empty() {
                        return Err("Object.keys() does not take arguments".to_string());
                    }
                    Ok(Type::Array(Box::new(Type::String)))
                }
                ("get", Type::Object | Type::Instance(_)) => {
                    if arg_tys.len() != 1 || arg_tys[0] != Type::String {
                        return Err(format!(
                            "Object.get() key must be string, got {}",
                            if arg_tys.is_empty() {
                                "no arguments".to_string()
                            } else {
                                arg_tys[0].describe()
                            }
                        ));
                    }
                    Ok(Type::Any) // Stored values can be any type
                }
                ("has", Type::Object | Type::Instance(_)) => {
                    if arg_tys.len() != 1 || arg_tys[0] != Type::String {
                        return Err(format!(
                            "Object.has() key must be string, got {}",
                            if arg_tys.is_empty() {
                                "no arguments".to_string()
                            } else {
                                arg_tys[0].describe()
                            }
                        ));
                    }
                    Ok(Type::Boolean)
                }
                ("set", Type::Object | Type::Instance(_)) => {
                    if arg_tys.len() != 2 || arg_tys[0] != Type::String {
                        return Err(format!(
                            "Object.set() key must be string, got {}",
                            if arg_tys.is_empty() {
                                "no arguments".to_string()
                            } else {
                                arg_tys[0].describe()
                            }
                        ));
                    }
                    Ok(Type::Object)
                }

                // Handle union types for method calls
                (method_name, Type::Union(types)) => {
                    // Try to find a compatible type that supports this method
                    let mut compatible_types = Vec::new();
                    for t in types {
                        if let Ok(method_type) = check_method_call(method_name, t, &arg_tys) {
                            compatible_types.push(method_type);
                        }
                    }

                    if compatible_types.is_empty() {
                        Err(format!(
                            "Method '{}' not found on any type in union {}",
                            method_name,
                            obj_ty.describe()
                        ))
                    } else if compatible_types.len() == 1 {
                        Ok(compatible_types[0].clone())
                    } else {
                        // Multiple compatible types, return union
                        Ok(Type::Union(compatible_types).normalized())
                    }
                }

                _ => Err(format!(
                    "Method '{}' not found on type {}",
                    method,
                    obj_ty.describe()
                )),
            }
        }

        Expr::Index { array, index, .. } => {
            let aty = check_expression(array, env)?;
            let ity = check_expression(index, env)?;
            if !matches!(ity, Type::Integer | Type::Any) {
                return Err(format!(
                    "Array index must be integer, got {}",
                    ity.describe()
                ));
            }
            match &aty {
                Type::Array(inner) | Type::List(inner) => Ok((**inner).clone()),
                Type::String => Ok(Type::String), // a character
                // Dynamic arrays are heterogeneous; element types are only known at runtime.
                Type::DynamicArray | Type::Any => Ok(Type::Any),
                Type::Union(types) => {
                    // If it's a union, check if any of the types are arrays
                    let mut array_types = Vec::new();
                    for ty in types {
                        match ty {
                            Type::Array(inner) | Type::List(inner) => {
                                array_types.push((**inner).clone())
                            }
                            Type::DynamicArray | Type::Any => array_types.push(Type::Any),
                            _ => {}
                        }
                    }
                    if array_types.is_empty() {
                        Err(format!(
                            "Cannot index type {}, only arrays can be indexed",
                            aty.describe()
                        ))
                    } else if array_types.len() == 1 {
                        Ok(array_types.remove(0))
                    } else {
                        Ok(Type::Union(array_types).normalized())
                    }
                }
                _ => Err(format!(
                    "Cannot index type {}, only arrays can be indexed",
                    aty.describe()
                )),
            }
        }

        Expr::FunctionCall {
            name,
            arguments,
            line,
            column,
        } => {
            // A declared function, or a variable holding one (`let f = square; f(2)`).
            let fn_ty = env
                .lookup_fn(name)
                .or_else(|e| match env.lookup_var(name) {
                    Ok(ty @ Type::Function(..)) => Ok(ty),
                    // Unknown at compile time: accept any arguments.
                    Ok(Type::Any) => Ok(Type::Function(vec![Type::Nil], Box::new(Type::Any))),
                    _ => Err(e),
                })
                .map_err(|e| format!("{} at line {} column {}", e, line, column))?;
            if let Type::Function(param_tys, ret_ty) = fn_ty {
                // Handle variable arguments: if first param is Type::Nil, accept any number of args
                if param_tys.len() == 1 && param_tys[0] == Type::Nil {
                    // Variable arguments - check all arguments but don't enforce count
                    for arg in arguments {
                        check_expression(arg, env)?;
                    }
                    Ok(*ret_ty)
                } else if param_tys.len() == 1
                    && param_tys[0] == Type::Union(vec![Type::String, Type::Nil])
                {
                    // Optional argument - can take 0 or 1 arguments
                    if arguments.len() > 1 {
                        return Err(format!(
                            "Function '{}' expects 0 or 1 arguments but got {} at line {} column {}",
                            name,
                            arguments.len(),
                            line,
                            column
                        ));
                    }
                    if arguments.len() == 1 {
                        let arg_ty = check_expression(&arguments[0], env)?;
                        if !arg_ty.is_compatible_with(&Type::String) {
                            return Err(format!(
                                "Argument of function '{}' expects String, got {} at line {} column {}",
                                name,
                                arg_ty.describe(),
                                line,
                                column
                            ));
                        }
                    }
                    Ok(*ret_ty)
                } else {
                    // Fixed arguments - allow omitting trailing optional params (those compatible with Nil)
                    if arguments.len() > param_tys.len() {
                        return Err(format!(
                            "Function '{}' expects at most {} arguments but got {} at line {} column {}",
                            name,
                            param_tys.len(),
                            arguments.len(),
                            line,
                            column
                        ));
                    }

                    // Ensure all missing params are omittable (compatible with nil)
                    for expected in param_tys.iter().skip(arguments.len()) {
                        if !Type::Nil.is_compatible_with(expected) {
                            return Err(format!(
                                "Function '{}' expects at least {} arguments but got {} at line {} column {}",
                                name,
                                min_required_args(&param_tys),
                                arguments.len(),
                                line,
                                column
                            ));
                        }
                    }

                    for (i, (arg, expected)) in arguments.iter().zip(param_tys.iter()).enumerate() {
                        let at = match (arg, expected) {
                            (Expr::Lambda { .. }, Type::Function(hints, _)) => {
                                check_expression_with_hints(arg, env, hints)?
                            }
                            _ => check_expression(arg, env)?,
                        };
                        check_literal_elements(arg, expected, env)?;
                        if !at.is_compatible_with(expected) {
                            return Err(format!(
                                "Argument {} of function '{}' expects {}, got {} at line {} column {}",
                                i + 1,
                                name,
                                expected.describe(),
                                at.describe(),
                                line,
                                column
                            ));
                        }
                    }
                    // Generic specialization: unify generic params with actual arg types, then substitute into return type.
                    let mut subs: HashMap<String, Type> = HashMap::new();
                    for (arg, expected) in arguments.iter().zip(param_tys.iter()) {
                        let at = match (arg, expected) {
                            (Expr::Lambda { .. }, Type::Function(hints, _)) => {
                                check_expression_with_hints(arg, env, hints)?
                            }
                            _ => check_expression(arg, env)?,
                        };
                        unify_typevars(expected, &at, &mut subs)?;
                    }

                    Ok(ret_ty.substitute(&subs))
                }
            } else {
                Err(format!(
                    "'{}' is not a function at line {} column {}",
                    name, line, column
                ))
            }
        }

        Expr::Ternary {
            condition,
            then_branch,
            else_branch,
        } => {
            let cond_ty = check_expression(condition, env)?;
            check_condition(&cond_ty, "Ternary")?;
            let then_ty = check_expression(then_branch, env)?;
            let else_ty = check_expression(else_branch, env)?;
            if then_ty == Type::Any || else_ty == Type::Any {
                return Ok(Type::Any);
            }
            if then_ty != else_ty {
                return Err(format!(
                    "Ternary branches must have same type, got {} and {}",
                    then_ty.describe(),
                    else_ty.describe()
                ));
            }
            Ok(then_ty)
        }
        Expr::Postfix { operand, .. } => {
            // Postfix operators (++, --) work on numeric types
            let operand_ty = check_expression(operand, env)?;
            match operand_ty {
                Type::Integer | Type::Float | Type::Any => Ok(operand_ty),
                _ => Err(format!(
                    "Postfix operators can only be applied to numeric types, got {}",
                    operand_ty.describe()
                )),
            }
        }

        Expr::Transform { .. } => {
            // Transform expressions are used for string replacement
            Ok(Type::String)
        }
        Expr::ReplaceChar { .. } => {
            // ReplaceChar expressions are used for string replacement
            Ok(Type::String)
        }
        Expr::Replace { .. } => {
            // Replace expressions are used for string replacement
            Ok(Type::String)
        }
        Expr::ReplaceAll { .. } => {
            // ReplaceAll expressions are used for string replacement
            Ok(Type::String)
        }
        Expr::New {
            class_name,
            arguments,
            line,
            column,
        } => {
            if !env.class_methods.contains_key(class_name) {
                return Err(format!(
                    "Unknown class '{}' at line {} column {}",
                    class_name, line, column
                ));
            }
            for arg in arguments {
                check_expression(arg, env)?;
            }
            Ok(Type::Instance(class_name.clone()))
        }
        Expr::This { line, column } => {
            let Some(c) = env.receiver_class() else {
                return Err(format!(
                    "`this` outside class method at line {} column {}",
                    line, column
                ));
            };
            Ok(Type::Instance(c.to_string()))
        }
        Expr::SuperMethodCall {
            method,
            arguments,
            line,
            column,
        } => {
            let Some(cur) = env.receiver_class().map(str::to_string) else {
                return Err(format!(
                    "super.{} outside class method at line {} column {}",
                    method, line, column
                ));
            };
            let Some(super_name) = env.class_super.get(&cur).cloned().flatten() else {
                return Err(format!(
                    "Class '{}' has no superclass for super.{} at line {} column {}",
                    cur, method, line, column
                ));
            };
            let fn_ty = env
                .resolve_class_method(&super_name, method)
                .ok_or_else(|| {
                    format!(
                        "Method '{}' not found on superclass of '{}' at line {} column {}",
                        method, cur, line, column
                    )
                })?;
            apply_typed_function_call(env, method, &fn_ty, arguments, *line, *column)
        }
    }
}

/// Type inference for expressions without explicit type annotations
pub fn infer_type(expr: &Expr, env: &TypeEnv) -> Result<Type, String> {
    check_expression(expr, &mut env.clone())
}

/// Check if a type can be used in a boolean context
pub fn is_boolean_context(ty: &Type) -> bool {
    matches!(ty, Type::Boolean)
}

/// Check if a type can be used in a numeric context
pub fn is_numeric_context(ty: &Type) -> bool {
    matches!(ty, Type::Integer | Type::Float)
}

/// Check if a type is numeric or contains numeric types (for union types)
pub fn is_numeric_type(ty: &Type) -> bool {
    match ty {
        Type::Integer | Type::Float | Type::Any => true,
        Type::Union(types) => types
            .iter()
            .any(|t| matches!(t, Type::Integer | Type::Float)),
        _ => false,
    }
}

/// Check if a type can be compared for ordering (numeric types and strings)
pub fn is_comparable_type(ty: &Type) -> bool {
    match ty {
        Type::Integer | Type::Float | Type::String | Type::Any => true,
        Type::Union(types) => types
            .iter()
            .any(|t| matches!(t, Type::Integer | Type::Float | Type::String)),
        _ => false,
    }
}

/// Check if a type can be used in a string context
pub fn is_string_context(ty: &Type) -> bool {
    matches!(ty, Type::String)
}

/// Check if a type can be used in an array context
pub fn is_array_context(ty: &Type) -> bool {
    matches!(ty, Type::Array(_) | Type::DynamicArray | Type::List(_))
}

/// A `list<T>` seen as a plain dynamic array (for operations that don't care about elements).
fn decay_list(ty: &Type) -> Type {
    match ty {
        Type::List(_) => Type::DynamicArray,
        other => other.clone(),
    }
}

/// Check the elements of an array literal against a declared element type
/// (`let xs: list<Integer> = {1, "a"};`).
fn check_literal_elements(expr: &Expr, expected: &Type, env: &mut TypeEnv) -> Result<(), String> {
    let (Type::List(element) | Type::Array(element)) = expected else {
        return Ok(());
    };
    let (Expr::DynamicArray(items) | Expr::FixedArray(items)) = expr else {
        return Ok(());
    };
    for (i, item) in items.iter().enumerate() {
        let item_ty = check_expression(item, env)?;
        if !item_ty.is_compatible_with(element) {
            return Err(format!(
                "Element {} of the array literal is {}, but {} was expected",
                i,
                item_ty.describe(),
                expected.describe()
            ));
        }
    }
    Ok(())
}

/// Check if a type can be used in an object context
pub fn is_object_context(ty: &Type) -> bool {
    matches!(ty, Type::Object)
}

/// Check if a type can be used in a date context
pub fn is_date_context(ty: &Type) -> bool {
    matches!(ty, Type::Date)
}

/// Get the element type of an array type
pub fn get_array_element_type(ty: &Type) -> Option<Type> {
    match ty {
        Type::Array(inner) | Type::List(inner) => Some(*inner.clone()),
        _ => None,
    }
}

/// Check if two types can be compared for equality
pub fn can_compare_equality(left: &Type, right: &Type) -> bool {
    let (left, right) = (&decay_list(left), &decay_list(right));
    match (left, right) {
        // Unknown types, and `x == nil` checks, are always allowed.
        (Type::Any, _) | (_, Type::Any) | (Type::Nil, _) | (_, Type::Nil) => return true,
        (Type::Generic(_), _) | (_, Type::Generic(_)) => return true,
        (Type::Union(ls), r) => return ls.iter().any(|l| can_compare_equality(l, r)),
        (l, Type::Union(rs)) => return rs.iter().any(|r| can_compare_equality(l, r)),
        _ => {}
    }
    matches!(
        (left, right),
        (Type::DynamicArray, Type::DynamicArray)
            | (Type::Instance(_), Type::Instance(_))
            | (Type::Instance(_), Type::Object)
            | (Type::Object, Type::Instance(_))
            | (Type::Integer, Type::Integer)
            | (Type::Float, Type::Float)
            | (Type::Integer, Type::Float)
            | (Type::Float, Type::Integer)
            | (Type::String, Type::String)
            | (Type::Boolean, Type::Boolean)
            | (Type::Nil, Type::Nil)
            | (Type::Array(_), Type::Array(_))
            | (Type::Array(_), Type::DynamicArray)
            | (Type::DynamicArray, Type::Array(_))
            | (Type::Object, Type::Object)
            | (Type::Date, Type::Date)
    )
}

/// Check if two types can be compared for ordering
pub fn can_compare_ordering(left: &Type, right: &Type) -> bool {
    matches!(
        (left, right),
        (Type::Integer, Type::Integer)
            | (Type::Float, Type::Float)
            | (Type::Integer, Type::Float)
            | (Type::Float, Type::Integer)
            | (Type::String, Type::String)
            | (Type::Date, Type::Date)
    )
}

/// Generate a comprehensive type report for debugging
pub fn generate_type_report(env: &TypeEnv) -> String {
    fn section<'a>(
        report: &mut String,
        title: &str,
        entries: impl Iterator<Item = (&'a String, &'a Type)>,
    ) {
        let mut lines: Vec<String> = entries
            .map(|(name, ty)| format!("  {}: {}\n", name, ty.describe()))
            .collect();
        lines.sort();
        report.push_str(title);
        lines.iter().for_each(|line| report.push_str(line));
    }

    let mut report = String::new();
    report.push_str("=== Type System Report ===\n\n");
    section(&mut report, "Variables:\n", env.vars.iter());
    let mut functions: Vec<String> = env
        .functions
        .iter()
        .map(|(name, ty)| {
            let shown = describe_with_names(ty, env.param_names.get(name));
            format!("  {name}: {shown}\n")
        })
        .collect();
    functions.sort();
    report.push_str("\nUser Functions:\n");
    functions.iter().for_each(|line| report.push_str(line));

    // Every method callable on each class (its own and inherited), as `Class.method: type`,
    // so editors can show return types for methods.
    let mut methods: Vec<(String, String)> = Vec::new();
    for class in env.class_methods.keys() {
        let mut names: Vec<&String> = Vec::new();
        let mut current = Some(class.clone());
        while let Some(name) = current {
            if let Some(own) = env.class_methods.get(&name) {
                names.extend(own.keys());
            }
            current = env.class_super.get(&name).cloned().flatten();
        }
        names.sort();
        names.dedup();
        for method in names {
            if let Some(ty) = env.resolve_class_method(class, method) {
                // Parameter names come from whichever class in the chain defines it.
                let mut owner = Some(class.clone());
                let mut labels = None;
                while let Some(name) = owner {
                    if env
                        .class_methods
                        .get(&name)
                        .is_some_and(|m| m.contains_key(method))
                    {
                        labels = env.param_names.get(&format!("{name}.{method}"));
                        break;
                    }
                    owner = env.class_super.get(&name).cloned().flatten();
                }
                methods.push((
                    format!("{class}.{method}"),
                    describe_with_names(&ty, labels),
                ));
            }
        }
    }
    methods.sort();
    report.push_str("\nClass Methods:\n");
    for (name, shown) in &methods {
        report.push_str(&format!("  {name}: {shown}\n"));
    }

    section(&mut report, "\nBuilt-in Functions:\n", env.builtins.iter());
    report
}

/// Helper function to check method calls on a specific type
fn check_method_call(
    method_name: &str,
    obj_type: &Type,
    arg_types: &[Type],
) -> Result<Type, String> {
    if let Some(result) = array_method_type(method_name, obj_type, arg_types) {
        return result;
    }
    match (method_name, obj_type) {
        // Array methods
        ("length", Type::Array(_) | Type::DynamicArray | Type::String) => {
            if !arg_types.is_empty() {
                return Err("length() does not take arguments".to_string());
            }
            Ok(Type::Integer)
        }
        ("push", Type::DynamicArray | Type::Array(_)) => {
            if arg_types.len() != 1 {
                return Err(format!(
                    "Array.push() expects 1 argument, got {}",
                    arg_types.len()
                ));
            }
            Ok(Type::DynamicArray)
        }
        ("pop", Type::DynamicArray | Type::Array(_)) => {
            if !arg_types.is_empty() {
                return Err("Array.pop() does not take arguments".to_string());
            }
            Ok(Type::Any)
        }
        ("clear", Type::DynamicArray | Type::Array(_)) => {
            if !arg_types.is_empty() {
                return Err("Array.clear() does not take arguments".to_string());
            }
            Ok(Type::DynamicArray)
        }
        ("reverse", Type::Array(inner)) => Ok(Type::Array(inner.clone())),
        ("reverse", Type::DynamicArray) => Ok(Type::DynamicArray),
        ("insert", Type::DynamicArray | Type::Array(_)) => {
            if arg_types.len() != 2 || arg_types[0] != Type::Integer {
                return Err(format!(
                    "Array.insert() index must be integer, got {}",
                    if arg_types.is_empty() {
                        "no arguments".to_string()
                    } else {
                        arg_types[0].describe()
                    }
                ));
            }
            Ok(Type::DynamicArray)
        }
        ("remove", Type::DynamicArray | Type::Array(_)) => {
            if arg_types.len() != 1 || arg_types[0] != Type::Integer {
                return Err(format!(
                    "Array.remove() index must be integer, got {}",
                    if arg_types.is_empty() {
                        "no arguments".to_string()
                    } else {
                        arg_types[0].describe()
                    }
                ));
            }
            Ok(Type::DynamicArray)
        }
        ("slice", Type::DynamicArray | Type::Array(_)) => {
            if arg_types.len() != 2
                || arg_types[0] != Type::Integer
                || arg_types[1] != Type::Integer
            {
                return Err("DynamicArray.slice() requires two integer arguments".to_string());
            }
            Ok(Type::DynamicArray)
        }

        // String methods
        ("replaceChar", Type::String) => {
            if arg_types.len() != 2 {
                return Err(format!(
                    "String.replaceChar() expects 2 arguments, got {}",
                    arg_types.len()
                ));
            }
            Ok(Type::String)
        }
        ("toUpper" | "toLower" | "trim", Type::String) => Ok(Type::String),
        ("toInt", Type::String) => {
            if !arg_types.is_empty() {
                return Err("String.toInt() does not take arguments".to_string());
            }
            Ok(Type::Integer)
        }
        ("toFloat", Type::String) => {
            if !arg_types.is_empty() {
                return Err("String.toFloat() does not take arguments".to_string());
            }
            Ok(Type::Float)
        }

        // Date methods
        ("format", Type::Date) => Ok(Type::String),
        ("getYear" | "getMonth" | "getDay", Type::Date) => Ok(Type::Integer),

        // Object protocol on plain objects and instances
        ("keys", Type::Object | Type::Instance(_)) => Ok(Type::Array(Box::new(Type::String))),
        ("get", Type::Object | Type::Instance(_)) => {
            if arg_types.len() != 1 || arg_types[0] != Type::String {
                return Err(format!(
                    "Object.get() key must be string, got {}",
                    if arg_types.is_empty() {
                        "no arguments".to_string()
                    } else {
                        arg_types[0].describe()
                    }
                ));
            }
            Ok(Type::Nil)
        }
        ("has", Type::Object | Type::Instance(_)) => {
            if arg_types.len() != 1 || arg_types[0] != Type::String {
                return Err(format!(
                    "Object.has() key must be string, got {}",
                    if arg_types.is_empty() {
                        "no arguments".to_string()
                    } else {
                        arg_types[0].describe()
                    }
                ));
            }
            Ok(Type::Boolean)
        }
        ("set", Type::Object | Type::Instance(_)) => {
            if arg_types.len() != 2 || arg_types[0] != Type::String {
                return Err(format!(
                    "Object.set() key must be string, got {}",
                    if arg_types.is_empty() {
                        "no arguments".to_string()
                    } else {
                        arg_types[0].describe()
                    }
                ));
            }
            Ok(Type::Object)
        }

        _ => Err(format!(
            "Method '{}' not found on type {}",
            method_name,
            obj_type.describe()
        )),
    }
}

fn make_optional_param_type(base: Type) -> Type {
    match base {
        Type::Union(mut types) => {
            if !types.contains(&Type::Nil) {
                types.push(Type::Nil);
            }
            Type::Union(types).normalized()
        }
        Type::Nil => Type::Nil,
        other => Type::Union(vec![other, Type::Nil]).normalized(),
    }
}

fn min_required_args(param_tys: &[Type]) -> usize {
    // Params are required until we hit a type compatible with nil.
    // This matches the runtime’s “trailing optional” semantics.
    param_tys
        .iter()
        .take_while(|t| !Type::Nil.is_compatible_with(t))
        .count()
}

/// Type-check a function or method body and infer its return type from the `return`
/// statements it contains (`Nil` when there are none, since the runtime returns `nil`).
fn check_function_body(
    fn_env: &mut TypeEnv,
    body: &Stmt,
    main_file: Option<&Path>,
) -> Result<Type, String> {
    fn_env.return_types.clear();
    check_statement(body, fn_env, main_file)?;
    let returns = std::mem::take(&mut fn_env.return_types);
    Ok(match Type::Union(returns).normalized() {
        Type::Union(mut ts) if ts.len() <= 1 => ts.pop().unwrap_or(Type::Nil),
        union => union,
    })
}
