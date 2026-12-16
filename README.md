# Pidgin Compiler

A modern programming language compiler built in Rust that supports advanced programming constructs including arrays, objects, dates, and method calls. Can run any `.pg` file on any computer with a simple, clean syntax.

## Quick Start

### Run Programs Instantly

```bash
# Run a program directly
pidgin examples/hello.pg

# Start interactive mode
pidgin

# Show debug information
pidgin examples/hello.pg --tokens
pidgin examples/hello.pg --ast
```

### Install System-Wide

```bash
# Install so you can use 'pidgin' from anywhere
./install.sh

# Or install system-wide (requires sudo)
sudo ./install.sh
```

```powershell
# Install so you can use 'pidgin' from anywhere for windows
./install.bat
```

## Features

### Core Language Features
- **Variables**: `let x = 10;`
- **Arithmetic**: `+`, `-`, `*`, `/`, `%`, `**`, and `+=`, `-=`, `*=`, `/=`, `%=`
- **Comparisons**: `==`, `!=`, `<`, `>`, `<=`, `>=` (numbers, and strings alphabetically)
- **Logical operators**: `&&`, `||` (short-circuiting) and `!`
- **Increment/decrement**: `x++`, `++x`, `x--`, `--x` (update the variable)
- **Conditionals**: `if`, `else`
- **Loops**: `while`, `for`, `for (x in list)` (arrays, strings, object keys), with `break` and `continue`
- **Element and field assignment**: `list[i] = x`, `obj.name = x`, and reading `obj.name`
- **String concatenation**: `"Hello " + "World"`
- **Comments**: `// line comment`, `# line comment`, `/* block */`, `/** block **/`
- **Print statements**: `print "Hello, World!";`
- **Functions**: Typed parameters (`name: String`, optional `x?: Integer`, generics `<T>`), return values, recursion, and nested functions
- **Closures**: Inner functions keep their enclosing function's variables alive
- **Error handling**: `try { ... } catch (e) { ... }` and `throw "message";`
- **Classes**: `class`, `extends`, `new`, `this`, `super`; methods can change `this`

### Advanced Data Types
- **Fixed Arrays**: `[1, 2, 3, 4, 5]` - Immutable arrays with fixed size
- **Dynamic Arrays**: `{1, 2, 3}` - Mutable arrays that can grow/shrink
- **Objects**: `Object()` - Key-value storage containers
- Arrays and objects are **shared references**: assigning or passing one shares it, so changes are visible through every variable that refers to it (`==` still compares contents)
- **Dates**: `Date()` - Date and time manipulation
- **Booleans**: `true`, `false`
- **Nil**: `nil` - Represents absence of value

### Array Operations
```pidgin
// Fixed arrays (immutable)
let fixed = [1, 2, 3, 4, 5];
let first = fixed[0];              // Zero-based indexing
let length = fixed.length();       // Get array length

// Dynamic arrays (mutable)
let dynamic = {10, 20, 30};
dynamic = dynamic.push(40);        // Add element
let popped = dynamic.pop();        // Remove and return last element
dynamic = dynamic.clear();         // Remove all elements
```

### Anonymous Functions and Array Methods
```pidgin
let nums = {1, 2, 3, 4};
let doubled = nums.map(function(n: Integer) { return n * 2; });
let evens = nums.filter(function(n) { return n % 2 == 0; });                  // parameter types are inferred
let total = nums.reduce(function(acc, n) { return acc + n; }, 0);
printLn "{} {} {} {}", doubled, evens, total, nums.join("-");
// Also: forEach, find, findIndex, some, every, sort, contains, indexOf

function area(w: Integer, h: Integer): Integer { return w * h; }  // return type
let person = {name: "Bo", age: 3};                                // object literal
let names: list<String> = {"Ada", "Bo"};                          // typed list: names.push(3) is a type error
function apply(x: Integer, f: function(Integer) -> Integer): Integer { return f(x); }
let c = "hello"[0];                                               // string indexing
```

### String Methods
```pidgin
let text = "Hello World";
let replaced = text.replaceChar("World", "Pidgin");
// Result: "Hello Pidgin"
```

### Date Operations
```pidgin
let now = Date();                          // Current date/time
let birthday = Date(2024, 1, 15);          // Specific date
let formatted = birthday.format("%Y-%m-%d"); // Format date
let year = birthday.getYear();             // Get year
let month = birthday.getMonth();           // Get month
let day = birthday.getDay();               // Get day
```

### Object Operations
```pidgin
let obj = Object();                        // Create empty object
let person = Object("name", "John", "age", 30);  // Create object with key-value pairs
let config = Object("enabled" => true, "port" => 8080);  // Create object with => syntax
let keys = obj.keys();                     // Get object keys
```

### Built-in Functions
- **`readLine()`**: Read input from console
- **`printErr(message)`**: Print error messages to stderr
- **`Date(...)`**: Create date objects
- **`Object(...)`**: Create object containers with key-value pairs
  - `Object()` - Create empty object
  - `Object("key1", value1, "key2", value2, ...)` - Create object with comma-separated key-value pairs
  - `Object("key1" => value1, "key2" => value2, ...)` - Create object with => syntax
- **`getEnv(name[, default])`**: Read an environment variable (`nil`, or `default`, if unset)
- **`setEnv(name, value)`**: Set an environment variable
- **`envVars()`**: All environment variables as an object

### Environment Variables and `.env`
When you run a program, Pidgin loads `KEY=VALUE` pairs from a `.env` file next to the
script and from one in the current directory. Variables that are already set win, so the
real environment overrides `.env`.

```bash
# .env
API_URL=https://example.com
PIDGIN_TYPE_CHECK=1   # compiler settings can live here too
```

```pidgin
let url = getEnv("API_URL");
let port = getEnv("PORT", "3000");
```

Set `PIDGIN_NO_DOTENV=1` to skip loading `.env` files.

### Module System
Only names declared with `pub` can be imported. `examples/math.pg`:
```pidgin
pub function Beta(x: Integer, y: Integer) {
    return x + y;
}
pub let C = 42;
```

```pidgin
// Import several names (or one: `get Beta from math.pg;`)
get { Beta, C } from math.pg;

let result = Beta(5, C);
```

The standard library is built in and can be imported from anywhere (a `.pg` file of the
same name next to your script takes precedence):

| Module | Functions |
|---|---|
| `math` | `PI`, `E`, `abs`, `min`, `max`, `clamp`, `sqrt`, `pow`, `floor`, `ceil`, `round`, `sum`, `average`, `isEven`, `isOdd`, `gcd`, `factorial` |
| `strings` | `repeat`, `padLeft`, `padRight`, `reverse`, `capitalize`, `isBlank`, `join`, `words` |
| `regex` | `isMatch`, `findAll`, `replace` |
| `http` | `fetch`, `status`, `getJson` |

```pidgin
get { sqrt, PI } from math;
get { padLeft } from strings;
printLn padLeft("" + sqrt(16), 4, "0");   // 0004
```

## Language Grammar

```
program     → statement* EOF
statement   → printStmt | varDecl | ifStmt | whileStmt | block | exprStmt | funcDecl | importStmt
printStmt   → "print" expression ("(" expression ("," expression)* ")")? ";"
varDecl     → "let" IDENTIFIER ("=" expression)? ";"
ifStmt      → "if" "(" expression ")" statement ("else" statement)?
whileStmt   → "while" "(" expression ")" statement
block       → "{" statement* "}"
exprStmt    → expression ";"
funcDecl    → "function" IDENTIFIER "(" parameters? ")" block
importStmt  → "GET" importList "from" STRING ";"
importList  → IDENTIFIER | "{" IDENTIFIER ("," IDENTIFIER)* "}"

expression  → assignment
assignment  → IDENTIFIER "=" assignment | equality
equality    → comparison (("==" | "!=") comparison)*
comparison  → term ((">" | ">=" | "<" | "<=") term)*
term        → factor (("-" | "+") factor)*
factor      → unary (("/" | "*") unary)*
unary       → "-" unary | primary
primary     → NUMBER | STRING | "true" | "false" | "nil" | IDENTIFIER |
              "(" expression ")" | arrayLiteral | objectLiteral | dateLiteral |
              functionCall | methodCall | arrayIndex
arrayLiteral → "[" (expression ("," expression)*)? "]" | "{" (expression ("," expression)*)? "}"
objectLiteral → "Object" "(" ")"
dateLiteral → "Date" "(" (expression ("," expression)*)? ")"
functionCall → IDENTIFIER "(" (expression ("," expression)*)? ")"
methodCall   → expression "." IDENTIFIER methodArgs
methodArgs   → "(" (expression | transform)? ")"
transform    → "`" IDENTIFIER "->" IDENTIFIER "`"
arrayIndex   → expression "[" expression "]"
```

## Usage

### Running a file:
```bash
# Using cargo (development)
cargo run examples/hello.pg

# Using installed compiler (after installation)
pidgin examples/hello.pg
```

### Interactive REPL:
```bash
# Using cargo (development)
cargo run

# Using installed compiler (after installation)
pidgin
```

```text
pidgin> let x = 10
pidgin> x * 2
20
pidgin> function square(n: Integer) {
   ...>   return n * n;
   ...> }
pidgin> square(x)
100
```

- Arrow keys, Ctrl-R search, and history saved in `~/.pidgin_history`
- Unclosed `(`, `[` or `{` continues on the next line (a blank line submits it anyway)
- The final `;` is optional, and an expression's value is printed
- Commands: `:help`, `:vars`, `:type <expr>`, `:load <file.pg>`, `:reset`, `:clear`, `:version`, `:quit`

### Versions:
```bash
pidgin update              # Update to the latest version
pidgin versions            # List every released version
pidgin install 0.2.1       # Install a specific version (newer or older)
```

### Debug modes:
```bash
# Show tokens
pidgin examples/hello.pg --tokens

# Show AST
pidgin examples/hello.pg --ast
```

## Example Programs

### Hello World
```pidgin
let greeting = "Hello, ";
let name = "World!";
print greeting + name;
```

### Array Operations
```pidgin
// Create and manipulate arrays
let numbers = {1, 2, 3, 4, 5};
print "Original array: {}", numbers;

numbers = numbers.push(6);
print "After push: {}", numbers;

let last = numbers.pop();
print "Popped value: {}", last;
print "Final array: {}", numbers;
```

### Date and Time
```pidgin
let now = Date();
print "Current time: {}", now;

let birthday = Date(2024, 1, 15);
let formatted = birthday.format("%Y-%m-%d");
print "Birthday: {}", formatted;

let year = birthday.getYear();
let month = birthday.getMonth();
let day = birthday.getDay();
print "Components: {}/{}/{}", year, month, day;
```

### String Manipulation
```pidgin
let message = "Hello World";
let updated = message.replaceChar("World", "Pidgin");
print "Original: {}", message;
print "Updated: {}", updated;
```

### Functions
```pidgin
function factorial(n: Integer) {
    if (n <= 1) {
        return 1;
    } else {
        return n * factorial(n - 1);
    }
}

let result = factorial(5);
print "5! = {}", result;
```

### Module Import
```pidgin
// math.pg contains: pub function Beta(x: Integer, y: Integer) { return x + y; }
get Beta from math.pg;
let sum = Beta(10, 20);
print "Sum: {}", sum;
```

### Closures and Error Handling
```pidgin
function makeCounter() {
    let count = 0;
    function next() {
        count += 1;
        return count;
    }
    return next;
}
let counter = makeCounter();
counter();
printLn "{}", counter();   // 2

try {
    let data = JSON_parse(`{not json`);
} catch (e) {
    printLn "Invalid JSON: {}", e;
}
```

### Fibonacci Sequence
```pidgin
let n = 10;
let a = 0;
let b = 1;
let count = 0;

print a;
print b;

while (count < n - 2) {
    let next = a + b;
    print next;
    a = b;
    b = next;
    count = count + 1;
}
```

### Conditionals
```pidgin
let x = 15;

if (x > 10) {
    print "x is greater than 10";
} else {
    print "x is not greater than 10";
}
```

## Testing

```bash
# Everything: Rust unit tests, every tests/*.pg (with and without type checking) and every example
cargo test

# Only the .pg suite (add RUN_PG_TESTS_TYPECHECK=1 to type-check each file first)
./scripts/run_pg_tests.sh

# A single test
cargo run tests/comprehensive_test.pg
```

### Developer tools

```bash
pidgin fmt [--check] [paths]          # format .pg files (comments preserved)
pidgin test [--typecheck] [paths]     # run *_test.pg / test_*.pg (default: tests/)
pidgin which <module>                 # where `get ... from <module>` resolves
```
Tests use `assert(cond, msg?)` and `assertEqual(actual, expected, msg?)`.

Standard library modules: `math`, `strings`, `regex`, `http`, `arrays`, `random`, `files`, `time`, `json`.

## Architecture

The compiler consists of several components:

1. **Lexer** (`lexer.rs`): Tokenizes the source code with support for all language constructs
2. **Parser** (`parser.rs`): Builds an Abstract Syntax Tree (AST) with method calls and complex expressions
3. **AST** (`ast.rs`): Defines the language's syntax tree nodes including arrays, objects, and methods
4. **Interpreter** (`interpreter.rs`): Executes the AST directly with optimized method dispatch
5. **Tokens** (`token.rs`): Defines all language tokens and their metadata

### Performance Optimizations
- **Single Object Evaluation**: Method calls evaluate the object only once
- **Efficient Method Dispatch**: Uses match statements for fast method resolution
- **Memory Management**: Optimized array and object handling
- **Error Handling**: Comprehensive error messages with line/column information

## Building and Testing

```bash
# Build the compiler
cargo build

# Build optimized release version
cargo build --release

# Run tests
cargo test

# Run examples
cargo run examples/hello.pg
cargo run examples/oop_demo.pg
```

## Distribution

### Create Portable Distribution
```bash
# Create distribution for current platform
./distribute.sh

# Create distributions for all platforms
./build-all-platforms.sh
```

### Install System-Wide
```bash
# Interactive installation
./install.sh

# System-wide installation (requires sudo)
sudo ./install.sh
```

## Documentation

- [Installation Guide](docs/INSTALLATION.md) - How to install system-wide
- [Distribution Guide](docs/DISTRIBUTION.md) - How to create portable distributions
- [Portable Usage Guide](docs/PORTABLE_USAGE.md) - How to use portable distributions
- [Language reference](docs/PIDGIN_LANGUAGE_REFERENCE.md) - Syntax and builtins overview
- [VS Code extension](docs/VSCODE_SETUP.md) - Editor setup for `.pg` files
- [Array documentation](docs/Array.md) - Array types and operations
- [Module import guide](docs/Module_Import.md) - Import system

Additional maintainer-oriented notes live under [`docs/`](docs/) (release setup, type-system notes, changelogs of internal work).

## Performance Features

- **Optimized Method Dispatch**: Eliminated redundant object evaluations
- **Efficient Array Operations**: Fast indexing and method calls
- **Memory-Efficient**: Minimal memory overhead for data structures
- **Fast String Operations**: Optimized string manipulation and formatting

## Future Enhancements

- **Code Generation**: Compile to bytecode or native code
- **Packages**: Third-party modules and package management
- **Concurrency**: Support for parallel execution
- **Web Assembly**: Compile to WASM for web deployment

## Contributing

This is an actively developed programming language demonstrating modern compiler construction in Rust. Contributions are welcome for:

- New language features
- Performance optimizations
- Documentation improvements
- Test coverage expansion
- Bug fixes and error handling

## License

This project is open source and available under the MIT License.
