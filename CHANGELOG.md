# Changelog

All notable changes to the Pidgin Compiler project will be documented in this file.

## [0.2.10] - 2026-12-16

### Added
- **Typed lists**: `list<T>` is now enforced by the type checker on declaration, `push`/`insert`, `xs[i] = v`, indexing, `for-in`, `map`/`filter` results and function arguments
- **Function types**: `function(Integer, String) -> Boolean` can annotate parameters and variables
- **Anonymous function parameters can omit their type**; the type checker infers it from the array method or expected function type
- `pidgin test` understands `// expect: typecheck-error` (must fail only with `--typecheck`)

### Changed
- **`pidgin fmt` is now a full formatter**: it normalises spacing around operators, commas, colons and brackets, puts each statement on its own line, breaks `{ ... }` blocks, joins `} else {`, indents by nesting and keeps comments, strings and your blank lines (collapsed to one). It verifies that the program's tokens are unchanged before writing

### Fixed
- `{x}` is an array containing `x` again (it used to be read as the bare identifier `x`), and a keyword right after `{` (`{printLn "hi";}`, `{return 1;}`) is no longer mistaken for an identifier

## [0.2.9] - 2026-12-16

### Changed
- All standard library modules are now extracted together into `~/.pidgin/stdlib-<version>/` the first time any one is needed, so the folder can be browsed as a whole

## [0.2.8] - 2026-12-16

### Added
- Standard library files are now extracted to `~/.pidgin/stdlib-<version>/` so editors can open them (go-to-definition)
- **Anonymous functions**: `let double = function(n: Integer) { return n * 2; };`, usable as arguments and closures
- **Array methods taking functions**: `map`, `filter`, `forEach`, `reduce`, `find`, `findIndex`, `some`, `every`, `sort`, plus `contains`, `indexOf`, `join`
- **String indexing**: `"hello"[0]` returns a character
- **Return types**: `function f(): Integer { ... }` (checked by the type checker); `list<T>` for dynamic arrays; `Any` type annotation
- **Object literals**: `{name: "Bo", age: 3}`
- **`pidgin fmt [--check]`** (comment-preserving formatter), **`pidgin test`** (runs `*_test.pg` files) and `pidgin which <module>`
- Builtins `assert`, `assertEqual`, `random_float`, `file_exists`, `file_append`, `time_millis`
- Standard library modules `arrays`, `random`, `files`, `time`, `json`
- Release builds for Apple Silicon (`macos-aarch64`) and ARM Linux (`linux-aarch64`)
- VS Code extension 0.0.16: hover for class names, go-to-definition into standard-library modules, docs and completions for the new features

## [0.2.7] - 2026-12-15

### Added
- **Closures**: functions declared inside functions keep the enclosing variables alive (e.g. counters, adders)
- **`for (x in items)`** over array elements, string characters and object keys (sorted), with `break`/`continue`
- **`try { ... } catch (e) { ... }`** and **`throw value;`**; `e` is the error message
- **Standard library modules** `math` (`PI`, `E`, `abs`, `min`, `max`, `clamp`, `sqrt`, `pow`, `floor`, `ceil`, `round`, `sum`, `average`, `isEven`, `isOdd`, `gcd`, `factorial`) and `strings` (`repeat`, `padLeft`, `padRight`, `reverse`, `capitalize`, `isBlank`, `join`, `words`)
- `pidgin --types` shows parameter names (`isMatch: fn(pattern: String, text: String) -> Boolean`), so editor hovers show them
- VS Code extension 0.0.15: `try`/`catch`/`throw`/`in` keywords, hover docs and completions; `for-in` and `try/catch` snippets

### Changed
- **Arrays and objects are shared references.** Assigning or passing one shares it: changes through any variable (or inside a function) are visible through all of them. `slice`, `keys`, `values` and `JSON_parse` still produce new arrays/objects; `==` still compares contents
- **Methods can change `this`** (`this.x += 1` / `this.set(...)` persist), `init` may omit `return this`, and a subclass without its own `init` now runs its parent's
- **Lexical scoping**: a function sees the variables of the scope it was declared in (and globals), no longer its caller's local variables
- `try`, `catch` and `throw` are reserved words
- `pidgin update` / `pidgin install` no longer leave a `pidgin.backup` behind, download and unpack without `curl`/`unzip` (so they work on Windows), and remove leftovers from older updates
- Minimum Rust version is now 1.89 (the previous 1.70 setting was already out of date)

### Fixed
- `a[-1]` (and fractional indexes) returned the first element; they are now errors
- Nested functions and function values stored in local variables (`let f = square; f(2)`) could not be called inside functions
- The type checker accepts calls to functions, and uses of variables, declared later in the file from inside function bodies (top-level uses before the declaration are still errors, as at runtime); functions can be used as values; `array<T>` parameters accept `push`/`pop`/...; and it now reports changes to variables holding a fixed `[...]` array
- `JSON_length` counted bytes instead of characters for strings
- README and language reference examples that no longer parsed or gave wrong results (every example is now checked against the interpreter)

## [0.2.6] - 2026-12-15

### Added
- `break` and `continue` in `while` and `for` loops (a parse error outside a loop)
- `%` remainder operator, and compound assignment `+=`, `-=`, `*=`, `/=`, `%=`
- Element assignment `list[i] = x` (also nested: `grid[i][j] = x`) on dynamic arrays
- Field access `obj.name` (missing fields are `nil`) and field assignment `obj.name = x`, including nested `a.b.c = x`
- `pidgin --types` reports class methods (`Class.method: fn(...) -> T`, including inherited ones) and lists every section in sorted order
- VS Code extension 0.0.14: highlighting for `for`, `continue`, `%` and compound operators; `break`/`continue` completions and hover docs; function and method hovers show the return type inferred by the compiler (previously a guess from the first literal `return`, often `Any`)

### Fixed
- Language reference examples that assigned into a fixed array and used `{"key": value}` as an object

## [0.2.5] - 2026-12-15

### Fixed
- Functions can update global variables (`count = count + 1`, `count++`, `items.push(x)` inside a function used to create or modify a local copy); `let` and parameters still create locals
- The type checker treats `obj.get(key)` as `Any` instead of `Nil`, so `this.get("n") + 1` type-checks

### Changed
- VS Code extension 0.0.12: the language server now advertises completions, find references, rename and document outline (previously implemented but never enabled); keyword hover docs rewritten with valid, tested examples, including `class`, `extends`, `new`, `this`, `super`; outline shows classes, typed `let` and generic functions; hover shows declared types

## [0.2.4] - 2026-12-15

### Added
- **Logical operators**: `&&` and `||`, short-circuiting (`&&` binds tighter than `||`)
- **Standard library everywhere**: `stdlib/` modules are embedded in the binary, so `get { isMatch } from regex;` works outside the repository

### Fixed
- `x++` / `++x` / `x--` / `--x` now update the variable (postfix returns the old value, prefix the new one)
- Comparing strings with `<`, `>`, `<=`, `>=` works (alphabetical)
- `JSON_stringify` writes whole numbers as `1`, not `1.0`
- A single `&` is reported as an error instead of being ignored

## [0.2.3] - 2026-12-15

### Added
- **Version management**: `pidgin versions` lists every release; `pidgin install <version>` installs any of them (newer or older)
- **Environment variables**: `getEnv(name[, default])`, `setEnv(name, value)` and `envVars()` builtins
- **`.env` files**: loaded automatically from the script's directory and the current directory (existing variables win; `PIDGIN_NO_DOTENV=1` disables)
- **REPL**: line editing and persistent history (`~/.pidgin_history`), multi-line input, automatic display of expression values, optional trailing `;`, and `:vars`, `:type`, `:load`, `:reset`, `:clear`, `:version`, `:quit` commands
- **VS Code extension**: completions, hover docs, highlighting and type hints for the env builtins; a `getenv` snippet

### Changed
- `PIDGIN_TYPE_CHECK` can be set in `.env`, accepts the alias `PIDGIN_TYPE_CHECKER`, and is only enabled by a truthy value (`1`, `true`, `yes`, `on`)
- The REPL no longer type-checks each entry in isolation (which reported spurious errors for earlier variables)

## [0.1.15] - 2025-01-19

### Added
- **Array Support**: Added fixed-size arrays `[1, 2, 3]` and dynamic arrays `{1, 2, 3}`
- **Array Methods**: Added `length()`, `push()`, `pop()`, and `clear()` methods for dynamic arrays
- **String Replacement**: Added `replaceChar` string method with transform syntax
- **Enhanced Module System**: Improved import system with support for multiple imports
- **Installation Scripts**: Added `install.sh` for Unix-like systems
- **Update Command**: Added `pidgin-compiler update` command for easy updates
- **Windows Support**: Added `install.bat` for Windows
- **Distribution Scripts**: Automated distribution creation for multiple platforms
- **GitHub Actions**: Automated CI/CD pipeline for builds and releases

### Changed
- **Enhanced Error Reporting**: Improved line and column information in error messages
- **Better Type System**: Improved type checking and error messages
- **Updated Documentation**: Comprehensive README with examples and troubleshooting

### Fixed
- **Error Line Reporting**: Fixed incorrect line numbers in error messages
- **Return Value Issues**: Fixed issues with return value reporting
- **Cross-platform Compatibility**: Improved support for different architectures

## [0.1.10] - 2025-01-18

### Added
- **Basic Language Features**: Variables, arithmetic, comparisons, conditionals, loops
- **Function Support**: Function declarations and calls
- **Print Statements**: Basic print functionality with format strings
- **Module Imports**: Basic import system with GET/FROM syntax
- **Interactive REPL**: Command-line interface for testing code
- **Error Handling**: Basic error reporting and handling

### Changed
- **Initial Release**: First public release of the Pidgin compiler

## [0.2.8] - 2026-12-16

### Planned Features
- **Standard Library**: Built-in functions for common operations
- **File I/O**: Reading and writing files
- **Error Recovery**: Better error recovery in parser
- **Optimizations**: Performance improvements
- **IDE Support**: Language server protocol support
- **Package Manager**: Dependency management system

---

## Version Format

This project follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html):
- **MAJOR** version for incompatible API changes
- **MINOR** version for added functionality in a backwards compatible manner
- **PATCH** version for backwards compatible bug fixes

## Release Process

1. Update version in `Cargo.toml`
2. Update this changelog
3. Create a git tag: `git tag v0.1.15`
4. Push the tag: `git push origin v0.1.15`
5. GitHub Actions will automatically build and release 