// Define the Token enum, representing all possible token types in the language
#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    // Literals
    Number(f64),        // Numeric literal token, stores a floating-point value
    Identifier(String), // Identifier token, stores the variable/function name
    String(String),     // String literal token, stores the string value

    // Operators
    Plus,         // '+' operator token
    Minus,        // '-' operator token
    Star,         // '*' operator token
    Slash,        // '/' operator token
    Percent,      // '%' remainder operator token
    PlusEqual,    // '+=' compound assignment
    MinusEqual,   // '-=' compound assignment
    StarEqual,    // '*=' compound assignment
    SlashEqual,   // '/=' compound assignment
    PercentEqual, // '%=' compound assignment
    Assign,       // '=' assignment operator token
    Equal,        // '==' equality operator token
    NotEqual,     // '!=' not-equal operator token
    Bang,         // '!' logical not (unary)
    Less,         // '<' less-than operator token
    Greater,      // '>' greater-than operator token
    LessEqual,    // '<=' less-than-or-equal operator token
    GreaterEqual, // '>=' greater-than-or-equal operator token

    // Keywords
    Let,      // 'let' keyword token
    If,       // 'if' keyword token
    Else,     // 'else' keyword token
    While,    // 'while' keyword token
    For,      // 'for' keyword token
    Break,    // 'break' keyword
    Continue, // 'continue' keyword
    Try,      // 'try' keyword
    Catch,    // 'catch' keyword
    Throw,    // 'throw' keyword
    Print,    // 'print' keyword token
    PrintLn,  // 'printLn' keyword token
    PrintErr, // 'printErr' keyword token
    Function, // 'function' keyword token
    True,     // 'true' boolean literal token
    False,    // 'false' boolean literal token
    Nil,      // 'nil' literal token
    Return,   // 'return' keyword token
    Get,      // 'get' keyword token for module imports
    From,     // 'from' keyword token for module imports
    Pub,      // 'pub' keyword token

    // Class / OOP keywords
    Class,   // 'class'
    Extends, // 'extends'
    New,     // 'new'
    This,    // 'this'
    Super,   // 'super'

    // Delimiters
    LeftParen,    // '(' left parenthesis token
    RightParen,   // ')' right parenthesis token
    LeftBrace,    // '{' left brace token
    RightBrace,   // '}' right brace token
    LeftBracket,  // '[' left bracket token
    RightBracket, // ']' right bracket token
    Semicolon,    // ';' semicolon token
    Comma,        // ',' comma token
    Dot,          // '.' dot token
    Backtick,     // '`' backtick token

    Arrow,       // '->' arrow token
    ArrowLeft,   // '<-' arrow token
    Colon,       // ':' colon token
    ColonEqual,  // ':=' colon-equal token
    AssignRight, // '=> ' arrow-right token
    Imply,       // '<=>' imply token
    Comment,     // '#' comment token
    Pipe,        // '|'

    // Tenary operators
    PipePipe,           // '||' Shortand 'or' token
    QuestionMark,       // '?' question token
    ColonColon,         // '::' Shortand 'and' token
    DoubleQuestionMark, // '??' Shortand 'nullish' token
    DoubleAmpersand,    // '&&' Shortand 'and' token
    DoubleAsterisk,     // '**' Shortand 'power' token
    DoublePlus,         // '++' Shortand 'concat' token
    DoubleMinus,        // '--' Shortand 'decrement' token
    DoubleSlash,        // '//' Shortand 'floor division' token
    DoublePercent,      // '%%' Shortand 'modulo' token
    DoubleCaret,        // '^^' Shortand 'bitwise xor' token

    // Type annotations
    IntType,    // 'int' type keyword
    FloatType,  // 'float' type keyword
    StringType, // 'string' type keyword
    BoolType,   // 'bool' type keyword
    ArrayType,  // 'array' type keyword
    ObjectType, // 'object' type keyword
    DateType,   // 'date' type keyword
    NilType,    // 'nil' type keyword

    // Special
    Newline, // Newline token (for line breaks)
    Eof,     // End-of-file token
}

// Define the TokenInfo struct, which stores a token and its position in the source code
#[derive(Debug, Clone)]
pub struct TokenInfo {
    pub token: Token,  // The token itself
    pub line: usize,   // The line number where the token appears
    pub column: usize, // The column number where the token appears
}

// Implement methods for TokenInfo
impl TokenInfo {
    // Create a new TokenInfo with the given token, line, and column
    pub fn new(token: Token, line: usize, column: usize) -> Self {
        Self {
            token,
            line,
            column,
        } // Return a new TokenInfo instance
    }
}
