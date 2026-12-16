# Pidgin Language Reference

## Overview
Pidgin is a simple, dynamically-typed programming language designed for ease of use and readability. It features a clean syntax with built-in support for common data types, functions, and control structures.

## Data Types

### Basic Types
- **Integer**: Whole numbers (e.g., `42`, `-17`, `0`)
- **Float**: Decimal numbers (e.g., `3.14`, `-2.5`, `0.0`)
- **String**: Text enclosed in double quotes (e.g., `"Hello World"`)
- **Boolean**: Logical values (`true`, `false`)
- **Nil**: Represents absence of value (`nil`)

### Complex Types
- **Array**: Fixed-size collections `[1, 2, 3]`
- **DynamicArray**: Variable-size collections `{1, 2, 3}`
- **Object**: Key-value pairs `{"name": "John", "age": 30}`
- **Date**: Date and time values

## Variables and Declarations

### Variable Declaration
```pidgin
let name = "John";
let age = 25;
let isStudent = true;
let scores = [85, 90, 78];
let person = Object("name" => "Jane", "age" => 30);
```

### Public Variables
```pidgin
pub let publicVar = "accessible from other modules";
```

## Functions

### Function Declaration
Every parameter needs a type. `?` makes a parameter optional (it is `nil` when omitted).
```pidgin
function greet(name: String) {
    return "Hello, " + name;
}

function add(a: Integer, b: Integer) {
    return a + b;
}

function factorial(n: Integer) {
    if (n <= 1) {
        return 1;
    }
    return n * factorial(n - 1);
}
```

A function body can call functions declared later in the file, and can read and update
global variables.

### Closures
A function declared inside another function keeps the outer function's variables alive,
even after the outer function returns:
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
```
Functions see the variables of the scope they were declared in (and globals), not their
caller's local variables.

### Anonymous Functions and Return Types

```pidgin
function add(a: Integer, b: Integer): Integer { return a + b; }
let double = function(n: Integer): Integer { return n * 2; };
let nums = {1, 2, 3}.map(double);
```

A declared return type is checked by the type checker. `Any` accepts any value.

Parameters of an anonymous function may omit their type. The type checker takes it from
how the function is used: for array methods it is the element type (and `Integer` for the
index), and for a parameter declared with a function type it comes from that type.
Otherwise the parameter is `Any`.

```pidgin
let doubled = {1, 2, 3}.map(function(n) { return n * 2; });          // n is Any here
let names: list<String> = {"a", "b"};
let loud = names.map(function(s) { return s + "!"; });               // s is String
```

Function types are written `function(Integer, String) -> Boolean` (the `->` part is optional):

```pidgin
function apply(x: Integer, f: function(Integer) -> Integer): Integer { return f(x); }
printLn apply(4, function(n) { return n + 1; });   // 5
```

### Typed Lists

`list<T>` is a dynamic array whose elements must all be `T`. The type checker enforces it
when you declare it, push or insert into it, assign `xs[i] = v`, and pass it to a function:

```pidgin
let names: list<String> = {"Ada", "Bo"};
names.push("Cy");        // ok
names.push(3);           // Type Error: Cannot add Integer to a list<String>
let first: String = names[0];
```

A plain `{...}` array with no annotation stays unchecked, so it can hold anything.

### Public Functions
```pidgin
pub function publicFunction() {
    return "accessible from other modules";
}
```

### Function Calls
```pidgin
let result = greet("Alice");
let sum = add(5, 3);
let fact = factorial(5);
```

## Control Structures

### If Statements
```pidgin
if (age >= 18) {
    printLn "Adult";
} else {
    printLn "Minor";
}
```

### While Loops
```pidgin
let i = 0;
while (i < 5) {
    printLn "Count: {}", i;
    i = i + 1;
}
```

### For Loops
```pidgin
for (let i = 0; i < 5; i++) {
    printLn "Count: {}", i;
}
```

### for-in Loops
Loop over the elements of an array, the characters of a string, or the keys of an object
(in sorted order). The loop runs over a snapshot, so changing the array inside it is safe.
```pidgin
for (n in {1, 2, 3}) {
    printLn "{}", n;
}
for (let ch in "abc") {
    print ch;
}
let config = Object("host" => "localhost", "port" => 8080);
for (key in config) {
    printLn "{} = {}", key, config.get(key);
}
```

### break and continue
`break` leaves the innermost loop; `continue` skips to its next iteration (in a `for`
loop the update still runs). Both are only allowed inside a loop.
```pidgin
let sum = 0;
for (let i = 0; i < 100; i++) {
    if (i % 2 == 0) { continue; }   // skip even numbers
    if (i > 9) { break; }           // stop after 9
    sum += i;                       // 1 + 3 + 5 + 7 + 9
}
```

### Ternary Operator
```pidgin
let status = age >= 18 ? "adult" : "minor";
let message = isStudent ? "Welcome student!" : "Welcome!";
```

## String Operations

### String Concatenation
```pidgin
let firstName = "John";
let lastName = "Doe";
let fullName = firstName + " " + lastName; // "John Doe"
```

### String Methods

#### replaceChar
```pidgin
let text = "Hello World";

// Index-based replacement
let result1 = text.replaceChar(1, "i");        // "Hillo World"

// String-based replacement (first occurrence)
let result2 = text.replaceChar("World", "Pidgin"); // "Hello Pidgin"
```

#### replace
```pidgin
let text = "Hello Hello World";
let result = text.replace("Hello", "Hi");      // "Hi Hello World"
```

#### replaceAll
```pidgin
let text = "Hello Hello World";
let result = text.replaceAll("Hello", "Hi");   // "Hi Hi World"
```

#### Other String Methods
```pidgin
let text = "  Hello World  ";
let upper = text.toUpper();    // "  HELLO WORLD  "
let lower = text.toLower();    // "  hello world  "
let trimmed = text.trim();     // "Hello World"
```

## Array Operations

### Array Creation
```pidgin
let fixedArray = [1, 2, 3, 4, 5];
let dynamicArray = {1, 2, 3};
```

### Array Methods
```pidgin
let arr = {1, 2, 3};

// Add element
arr.push(4);           // arr becomes {1, 2, 3, 4}

// Remove last element
let last = arr.pop();  // last = 4, arr becomes {1, 2, 3}

// Get length
let len = arr.length(); // len = 3

// Reverse array (in place)
arr.reverse();         // arr becomes {3, 2, 1}

// Insert at index
arr.insert(1, 10);     // arr becomes {3, 10, 2, 1}

// Remove at index
arr.remove(1);         // arr becomes {3, 2, 1}

// Copy part of it (start, end): a new array
let firstTwo = arr.slice(0, 2); // {3, 2}

// Clear array
arr.clear();           // arr becomes {}
```

Arrays and objects are shared references: `let b = arr;` makes `b` refer to the same array,
so `b.push(1)` also changes `arr`, and a function that receives an array can change it.
Use `slice(0, arr.length())` to copy an array.

### Array Methods with Functions

`map`, `filter`, `forEach`, `reduce(fn, initial)`, `find`, `findIndex`, `some`, `every`, `sort([compare])`, and `contains`, `indexOf`, `join(separator)`. Callbacks receive `(element, index)`; extra parameters are optional.

### Array Indexing
```pidgin
let arr = {10, 20, 30, 40};
let first = arr[0];   // 10
let third = arr[2];   // 30
arr[1] = 25;          // arr becomes {10, 25, 30, 40}
arr[1] += 5;          // compound assignment works too: {10, 30, 30, 40}

let grid = {{1, 2}, {3, 4}};
grid[1][0] = 30;      // nested arrays: {{1, 2}, {30, 4}}
```
Element assignment works on dynamic arrays `{...}`; fixed arrays `[...]` cannot be
changed. Assigning outside the array's length is an error.

## Object Operations

### Object Creation
```pidgin
let person = Object("name", "John", "age", 30, "city", "New York");
let emptyObj = Object();
```

### Object Literals

```pidgin
let person = {name: "Bo", age: 3};
```

### Object Fields
Read and write fields with a dot. Reading a field that does not exist gives `nil`.
```pidgin
let person = Object("name" => "John", "age" => 30);
printLn person.name;           // John
person.age += 1;               // 31
person.city = "Boston";        // adds a new field
let missing = person.zip;      // nil

let data = JSON_parse(`{"user": {"name": "Bo"}}`);
printLn data.user.name;        // Bo
```

### Object Methods
```pidgin
let person = Object("name" => "John", "age" => 30);

// Get all keys
let keys = person.keys();      // ["name", "age"]

// Get value by key
let name = person.get("name"); // "John"

// Check if key exists
let hasAge = person.has("age"); // true

// Set or update value
person.set("city", "Boston");  // person becomes {"name": "John", "age": 30, "city": "Boston"}
```

## Date Operations

### Date Creation
```pidgin
let now = Date();                    // Current date and time
let specificDate = Date("2023-12-25"); // Parse from string
let yearMonthDay = Date(2023, 12, 25); // Year, month, day
```

### Date Methods
```pidgin
let christmas = Date(2023, 12, 25);

let year = christmas.getYear();   // 2023
let month = christmas.getMonth(); // 12
let day = christmas.getDay();     // 25

let formatted = christmas.format("%Y-%m-%d"); // "2023-12-25" (strftime-style format)
```

## Built-in Functions

### Input/Output
```pidgin
// Read input from console
let input = readLine();                    // No prompt
let name = readLine("Enter your name: ");  // With prompt

// Print to console
print "Hello World";                       // No newline
printLn "Hello World";                     // With newline
printErr "Error message";                  // To stderr

// File operations
let content = readFile("input.txt");
writeFile("output.txt", "Hello World");
```

### Environment Variables
```pidgin
let home = getEnv("HOME");             // String, or nil if unset
let port = getEnv("PORT", "3000");     // with a default
setEnv("MODE", "production");          // values are converted to text
let all = envVars();                   // Object: name -> value
if (all.has("CI")) { printLn "Running in CI"; }
```

When a program runs, `.env` files are loaded automatically: first the one next to the
script, then the one in the current directory. Variables that are already set are never
overridden. Supported syntax: `KEY=value`, `export KEY=value`, `# comments`, and quoted
values (`"..."` supports `\n`, `\t`, `\"` escapes; `'...'` is literal). Set
`PIDGIN_NO_DOTENV=1` to disable loading.

### JSON Operations
```pidgin
let jsonStr = `{"name": "John", "age": 30}`;   // backtick strings don't need \" escapes
let data = JSON_parse(jsonStr);

let jsonBack = JSON_stringify(data);
let prettyJson = JSON_stringify_pretty(data);

let keys = JSON_keys(data);           // ["name", "age"]
let values = JSON_values(data);       // ["John", 30]
let length = JSON_length(data);       // 2
let type = JSON_type(data.name);      // "string"
let hasKey = JSON_has_key(data, "age"); // true
let age = JSON_get(data, "age");      // 30
```

## Module System

### Importing Modules
Only names declared with `pub` can be imported:
```pidgin
// operations.pg
pub function add(a: Integer, b: Integer) { return a + b; }
pub let VERSION = "1.0";
```
```pidgin
get add from operations.pg;                 // one name
get { add, VERSION } from operations.pg;    // several names
get { sqrt, PI } from math;                 // built-in standard library
```

Built-in modules: `math` (`PI`, `E`, `abs`, `min`, `max`, `clamp`, `sqrt`, `pow`, `floor`,
`ceil`, `round`, `sum`, `average`, `isEven`, `isOdd`, `gcd`, `factorial`), `strings`
(`repeat`, `padLeft`, `padRight`, `reverse`, `capitalize`, `isBlank`, `join`, `words`),
`regex` (`isMatch`, `findAll`, `replace`), `http` (`fetch`, `status`, `getJson`), `arrays`
(`range`, `zip`, `unique`, `flatten`, `chunk`, `first`, `last`, `take`, `drop`, `count`,
`maxOf`, `minOf`), `random` (`randomFloat`, `randomInt`, `chance`, `choice`, `shuffle`),
`files` (`exists`, `readLines`, `writeLines`, `appendLine`), `time` (`millis`, `now`,
`elapsed`, `measure`) and `json` (`parse`, `parseOr`, `stringify`, `pretty`, `getPath`).
A file with the same name next to your script takes precedence.

The standard library is built into the `pidgin` binary and extracted to
`~/.pidgin/stdlib-<version>/` (`%USERPROFILE%\.pidgin\` on Windows) so editors can open the
source. `pidgin which <module>` prints a module's path.

## Operators

### Arithmetic Operators
```pidgin
let a = 10;
let b = 3;

let sum = a + b;      // 13
let diff = a - b;     // 7
let product = a * b;  // 30
let quotient = a / b; // 3.333...
let remainder = a % b; // 1 (the sign follows the left side: -10 % 3 is -1)
let power = a ** 2;   // 100
```

### Assignment Operators
```pidgin
let x = 10;
x += 5;   // 15
x -= 3;   // 12
x *= 2;   // 24
x /= 4;   // 6
x %= 4;   // 2
x++;      // 3   (x-- decrements; ++x / --x return the new value)
```

### Comparison Operators
```pidgin
let x = 5;
let y = 10;

let eq = x == y;      // false
let ne = x != y;      // true
let lt = x < y;       // true
let gt = x > y;       // false
let le = x <= y;      // true
let ge = x >= y;      // false
```

### Logical Operators
```pidgin
let a = true;
let b = false;

let and = a && b;     // false
let or = a || b;      // true
let not = !a;         // false
```

## Type System

### Type Inference
Pidgin automatically infers types from values:
```pidgin
let number = 42;          // Type: Integer
let decimal = 3.14;       // Type: Float
let text = "Hello";       // Type: String
let flag = true;          // Type: Boolean
let empty = nil;          // Type: Nil
let list = [1, 2, 3];    // Type: Array<Integer>
let dynamic = {1, 2, 3}; // Type: DynamicArray
let obj = Object("key" => "value"); // Type: Object
let today = Date();       // Type: Date
```

### Type Checking
Use the `--types` flag to check types:
```bash
pidgin your_file.pg --types
```

To type-check every program before it runs, set `PIDGIN_TYPE_CHECK=1` (or
`PIDGIN_TYPE_CHECKER=1`) in the environment or in a `.env` file. `0`/`false` turn it off.

## Comments

### Single-line Comments
```pidgin
// This is a single-line comment
# Hash-style line comment
let x = 5; // Comment after code
```

### Multi-line Comments
Block comments are delimited by `/*` and `*/`. The doc-style `/** ... **/`
form is also accepted (the extra `*` characters are simply part of the body).
Block comments do not nest.

```pidgin
/*
This is a multi-line comment.
It can span multiple lines.
*/
let y = 10;

/** Doc-style block comment
 *  also supported.
 **/
let z = y + 1;

let a = 1 /* inline block */ + 2;
```

## Error Handling

### try / catch / throw
`try` runs a block; if anything in it raises an error, `catch` runs with the error
message as a string. `throw` raises your own error.
```pidgin
function requirePositive(n: Integer) {
    if (n < 0) {
        throw "expected a positive number, got " + n;
    }
    return n;
}

try {
    requirePositive(-1);
} catch (e) {
    printLn "Problem: {}", e;   // Problem: expected a positive number, got -1
}

try {
    let data = JSON_parse(`{not json`);
} catch (e) {
    printLn "Invalid JSON: {}", e;
}
```
`return`, `break` and `continue` inside `try` work as usual. An uncaught error stops the
program and is reported with its source location.

### Common Error Types
- **Parse Error**: Syntax errors in code
- **Type Error**: Type mismatches
- **Runtime Error**: Errors during execution
- **Undefined Variable**: Using undeclared variables
- **Undefined Function**: Calling non-existent functions

### Error Context
Errors include line and column information for easy debugging:
```
Error: Undefined variable 'x' at line 5 column 10
```

## Best Practices

### Naming Conventions
- Use descriptive variable and function names
- Use camelCase for multi-word identifiers
- Use UPPER_CASE for constants (if supported)

### Code Organization
- Group related functions together
- Use meaningful comments for complex logic
- Keep functions small and focused

### Error Prevention
- Always check array bounds before indexing
- Validate input data before processing
- Handle edge cases in your functions

## Examples

### Complete Program Example
```pidgin
// Simple calculator program
function add(a: Integer, b: Integer) {
    return a + b;
}

function multiply(a: Integer, b: Integer) {
    return a * b;
}

// readLine returns a string; convert it to a number
let num1 = readLine("Enter first number: ").toInt();
let num2 = readLine("Enter second number: ").toInt();

let sum = add(num1, num2);
let product = multiply(num1, num2);

printLn "Sum: {}", sum;
printLn "Product: {}", product;
```

### Array Processing Example
```pidgin
let numbers = {1, 2, 3, 4, 5};
let sum = 0;
let i = 0;

while (i < numbers.length()) {
    sum = sum + numbers[i];
    i = i + 1;
}

printLn "Sum of array: {}", sum;
```

### Object Manipulation Example
```pidgin
let person = Object("name", "Alice", "age", 25, "city", "Boston");

printLn "Name: {}", person.get("name");
printLn "Age: {}", person.get("age");

person.set("age", 26);
person.set("occupation", "Engineer");

let keys = person.keys();
printLn "All keys: {}", JSON_stringify(keys);
```

## Language Limitations

### Current Limitations
- Types are only checked when type checking is on (`PIDGIN_TYPE_CHECK=1`); at runtime annotations are not enforced
- Only annotated `list<T>` arrays are checked element by element; an unannotated `{...}` array can hold anything
- No pointer arithmetic or direct memory management
- Interpreted (tree-walking), so CPU-heavy programs are slow

### Future Enhancements
- Runtime enforcement of type annotations
- Performance optimizations
- Additional standard library modules

## Getting Help

### Command Line Options
```bash
pidgin --help              # Show help
pidgin --ast file.pg       # Show AST
pidgin --types file.pg     # Show type information
pidgin file.pg             # Run program
pidgin fmt [--check] [paths]          # Format .pg files (comments preserved)
pidgin test [--typecheck] [paths]     # Run *_test.pg / test_*.pg files (default: tests/)
pidgin which <module>      # Where `get ... from <module>` resolves
pidgin update              # Update to the latest release
pidgin versions            # List released versions
pidgin install <version>   # Install a specific version
```

### Testing
Test files call `assert(condition, message?)` and `assertEqual(actual, expected, message?)`;
`pidgin test` runs every `*_test.pg` file and reports failures. A line `// expect: error`
marks a file that should fail.

### Debugging
- Use `printLn` statements for debugging
- Check types with `--types` flag
- Examine AST with `--ast` flag
- Look for line/column information in error messages

---

*This reference covers the current implementation of the Pidgin language. For the latest features and updates, check the project documentation and examples.*
