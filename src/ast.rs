// Define type annotation enum
#[derive(Debug, Clone, PartialEq)]
pub enum TypeAnnotation {
    Integer,
    Float,
    String,
    Boolean,
    Array(Box<TypeAnnotation>),
    Object,
    Date,
    Nil,
    /// Generic type variable (e.g. `T` in `function id<T>(x: T) { ... }`).
    TypeVar(String),
    Union(Vec<TypeAnnotation>), // Union types: Type1 | Type2
    /// Any value (checked only at runtime): `Any`
    Any,
    /// A dynamic array `{...}`: `list` or `list<T>` (element type not enforced).
    List(Option<Box<TypeAnnotation>>),
    /// A function: `function(Integer, String) -> Boolean` (the return type is optional).
    Function(Vec<TypeAnnotation>, Option<Box<TypeAnnotation>>),
}

// Function parameter with optional type annotation
#[derive(Debug, Clone)]
pub struct FunctionParameter {
    pub name: String,
    pub type_annotation: Option<TypeAnnotation>,
    pub optional: bool, // For optional parameters with ?
}

// Define the Expr enum, representing all possible expression types in the AST
#[derive(Debug, Clone)]
pub enum Expr {
    Number(f64),    // Numeric literal expression
    String(String), // String literal expression
    Boolean(bool),  // Boolean literal expression
    /// Variable reference. `line`/`column` locate it in the source (0 for synthesized nodes).
    Identifier {
        name: String,
        line: usize,
        column: usize,
    },
    FixedArray(Vec<Expr>),   // For [a, b, c]
    DynamicArray(Vec<Expr>), // For {a, b, c}
    Index {
        array: Box<Expr>, // The array being indexed
        index: Box<Expr>, // The index expression
        line: usize,      // Line number of the index operation
        column: usize,    // Column number of the index operation
    }, // Array indexing: arr[0]
    Nil,                     // Nil literal expression
    Binary {
        left: Box<Expr>,    // Left operand of the binary expression
        operator: BinaryOp, // Operator of the binary expression
        right: Box<Expr>,   // Right operand of the binary expression
        line: usize,        // Line number of the operator
        column: usize,      // Column number of the operator
    },
    Unary {
        operator: UnaryOp,  // Operator of the unary expression
        operand: Box<Expr>, // Operand of the unary expression
        line: usize,        // Line number of the operator
        column: usize,      // Column number of the operator
    },
    Postfix {
        operand: Box<Expr>,  // Operand of the postfix expression
        operator: PostfixOp, // Operator of the postfix expression
        line: usize,         // Line number of the operator
        column: usize,       // Column number of the operator
    },
    Assignment {
        name: String,     // Name of the variable being assigned
        value: Box<Expr>, // Value being assigned to the variable
        line: usize,      // Line number of the assignment
        column: usize,    // Column number of the assignment
    },
    /// Anonymous function: `function(x: Integer): Integer { return x * 2; }`
    Lambda {
        parameters: Vec<FunctionParameter>,
        return_type: Option<TypeAnnotation>,
        body: Box<Stmt>,
    },
    /// Object literal: `{name: "Ada", "age": 36}`
    ObjectLiteral(Vec<(String, Expr)>),
    /// Field read: `obj.name` (nil when the object has no such key).
    Field {
        object: Box<Expr>,
        name: String,
        line: usize,
        column: usize,
    },
    /// Element assignment: `arr[index] = value` (the array is updated in place).
    SetIndex {
        array: Box<Expr>,
        index: Box<Expr>,
        value: Box<Expr>,
        line: usize,
        column: usize,
    },
    /// Field assignment: `obj.name = value` (the object is updated in place).
    SetField {
        object: Box<Expr>,
        name: String,
        value: Box<Expr>,
        line: usize,
        column: usize,
    },
    MethodCall {
        object: Box<Expr>,
        method: String,
        arguments: Vec<Expr>,
        line: usize,   // Line number of the method call
        column: usize, // Column number of the method call
    },
    Transform {
        from: String,
        to: String,
    },
    ReplaceChar {
        target: Box<Expr>,      // Can be index (integer) or string to replace
        replacement: Box<Expr>, // Can be char or string to replace with
    },
    Replace {
        target: Box<Expr>,      // String to replace
        replacement: Box<Expr>, // String to replace with
    },
    ReplaceAll {
        target: Box<Expr>,      // String to replace
        replacement: Box<Expr>, // String to replace with
    },
    FunctionCall {
        name: String,         // Function name
        arguments: Vec<Expr>, // Arguments passed to the function
        line: usize,          // Line of call site
        column: usize,        // Column of call site
    },
    Ternary {
        condition: Box<Expr>,
        then_branch: Box<Expr>,
        else_branch: Box<Expr>,
    },
    New {
        class_name: String,
        arguments: Vec<Expr>,
        line: usize,
        column: usize,
    },
    This {
        line: usize,
        column: usize,
    },
    SuperMethodCall {
        method: String,
        arguments: Vec<Expr>,
        line: usize,
        column: usize,
    },
}

// Define the BinaryOp enum, representing all possible binary operators
#[derive(Debug, Clone)]
pub enum BinaryOp {
    Add,          // Addition operator
    Subtract,     // Subtraction operator
    Multiply,     // Multiplication operator
    Divide,       // Division operator
    Power,        // Exponentiation operator (**)
    Equal,        // Equality operator
    NotEqual,     // Not-equal operator
    Less,         // Less-than operator
    Greater,      // Greater-than operator
    LessEqual,    // Less-than-or-equal operator
    GreaterEqual, // Greater-than-or-equal operator
    Modulo,       // Remainder operator (%)
    And,          // Logical and (&&), short-circuiting
    Or,           // Logical or (||), short-circuiting
}

// Define the UnaryOp enum, representing all possible unary operators
#[derive(Debug, Clone)]
pub enum UnaryOp {
    Minus,     // Unary minus operator (negation)
    Not,       // Logical not (!)
    Increment, // Increment operator (++)
    Decrement, // Decrement operator (--)
}

// Define the PostfixOp enum, representing all possible postfix operators
#[derive(Debug, Clone)]
pub enum PostfixOp {
    Increment, // Postfix increment operator (++)
    Decrement, // Postfix decrement operator (--)
}

/// Single symbol in a `get { ... } from file.pg` import (with source location).
#[derive(Debug, Clone)]
pub struct ImportName {
    pub name: String,
    pub line: usize,
    pub column: usize,
}

// Define the Stmt enum, representing all possible statement types in the AST
#[derive(Debug, Clone)]
pub enum Stmt {
    Expression(Expr), // Expression statement
    Return(Expr),     // Return statement
    Print {
        format: Expr,         // The format string expression
        arguments: Vec<Expr>, // The arguments to be formatted
    }, // Print statement
    PrintLn {
        format: Expr,         // The format string expression
        arguments: Vec<Expr>, // The arguments to be formatted
    }, // PrintLn statement
    PrintErr {
        format: Expr,         // The format string expression
        arguments: Vec<Expr>, // The arguments to be formatted
    }, // PrintErr statement
    Import {
        names: Vec<ImportName>, // Names to import (can be single or multiple)
        module: String,         // Module file path (e.g. math.pg)
        module_line: usize,     // Line of the start of the module path (first segment)
        module_column: usize,   // Column of the start of the module path
    }, // Import statement: GET Alpha from math.pg;
    VarDeclaration {
        pub_flag: bool,                          // Whether the variable is public
        name: String,                            // Name of the variable being declared
        type_annotation: Option<TypeAnnotation>, // Optional type annotation: let x: Type = ...
        initializer: Option<Expr>,               // Optional initializer expression
    },
    FunctionDeclaration {
        pub_flag: bool,                      // Whether the function is public
        name: String,                        // Name of the function
        generics: Vec<String>,               // Generic type parameters (e.g. T, U)
        parameters: Vec<FunctionParameter>,  // Parameter names with type annotations
        return_type: Option<TypeAnnotation>, // Optional `: Type` after the parameters
        body: Box<Stmt>,                     // Function body
    },
    Block(Vec<Stmt>), // Block statement (a sequence of statements)
    /// `for (item in iterable) body`: arrays (elements), strings (characters), objects (keys)
    ForIn {
        variable: String,
        iterable: Expr,
        body: Box<Stmt>,
    },
    /// `try { body } catch (error) { handler }`: runs `handler` if `body` raises an error,
    /// with the error message in `error`.
    Try {
        body: Box<Stmt>,
        error_name: String,
        handler: Box<Stmt>,
    },
    /// `throw value;` raises an error whose message is the value's text.
    Throw(Expr),
    Break,    // `break;` — leave the innermost loop
    Continue, // `continue;` — next iteration of the innermost loop
    If {
        condition: Expr,                // Condition expression for the if statement
        then_branch: Box<Stmt>,         // Statement to execute if condition is true
        else_branch: Option<Box<Stmt>>, // Optional statement to execute if condition is false
    },
    While {
        condition: Expr, // Condition expression for the while loop
        body: Box<Stmt>, // Body of the while loop
    },
    For {
        init: Option<Box<Stmt>>,   // Initialization statement (optional)
        condition: Option<Expr>,   // Condition expression (optional)
        update: Option<Box<Expr>>, // Update expression (optional)
        body: Box<Stmt>,           // Body of the for loop
    },
    ClassDeclaration {
        pub_flag: bool,
        name: String,
        superclass: Option<String>,
        methods: Vec<Stmt>,
    },
}

// Define the Program struct, representing the root of the AST (a list of statements)
#[derive(Debug)]
pub struct Program {
    pub statements: Vec<Stmt>, // The list of statements in the program
}
