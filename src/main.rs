#![allow(dead_code)]

// Import the token module
mod token; // Handles token definitions and tokenization
           // Import the lexer module
mod lexer; // Handles lexical analysis (tokenizing source code)
           // Import the ast module
mod ast; // Defines the abstract syntax tree (AST) structures
         // Import the parser module
mod parser; // Handles parsing tokens into AST
            // Import the interpreter module
mod interpreter; // Handles interpreting/executing the AST
                 // Import the update module
mod builtins;
mod update; // Handles compiler updates // Handles built-in functions
use crate::interpreter::Interpreter;
use std::env; // Import for reading command-line arguments
use std::fs; // Import for file system operations
use std::io::{self, Write}; // Import for input/output
use std::path::Path;

// The main entry point of the program
fn main() {
    restore_default_sigpipe();
    let args: Vec<String> = env::args().collect();
    let Some(run_result) = parse_and_run_cli(&args) else {
        return;
    };
    if let Err(e) = run_result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

/// Rust ignores SIGPIPE, so writing to a closed pipe (`pidgin file.pg | head -1`) makes
/// `println!` panic with "Broken pipe". Restore the Unix default so pidgin exits quietly
/// when its reader goes away, like other command-line tools.
fn restore_default_sigpipe() {
    #[cfg(unix)]
    // SAFETY: called at the start of main before any other threads exist; SIG_DFL is a
    // valid disposition for SIGPIPE.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
}

/// Parse argv and dispatch. Returns `None` after handling help/version/update/REPL without error.
fn parse_and_run_cli(args: &[String]) -> Option<Result<(), String>> {
    if args.len() <= 1 {
        run_prompt();
        return None;
    }

    #[derive(Clone, Copy, PartialEq)]
    enum Dump {
        Tokens,
        Ast,
        Types,
    }

    let mut quiet = false;
    let mut dump: Option<Dump> = None;
    let mut positional: Vec<String> = Vec::new();

    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "-q" | "--quiet" => quiet = true,
            "--tokens" => {
                dump = Some(Dump::Tokens);
            }
            "--ast" => {
                dump = Some(Dump::Ast);
            }
            "--types" => {
                dump = Some(Dump::Types);
            }
            "--help" | "--h" => {
                print_help();
                return None;
            }
            "--version" | "--v" | "-v" => {
                display_version();
                return None;
            }
            flag if flag.starts_with('-') => {
                eprintln!("Unknown flag: {flag}");
                eprintln!(
                    "Available flags: --quiet/-q, --tokens, --ast, --types, --help, --version/-v"
                );
                eprintln!(
                    "Usage: pidgin <file.pg> [--quiet] [--tokens|--ast|--types|--help|--version]"
                );
                std::process::exit(1);
            }
            other => positional.push(other.to_string()),
        }
    }

    if positional.is_empty() {
        if dump.is_some() {
            return Some(Err(
                "--tokens, --ast, and --types require a .pg file path".to_string()
            ));
        }
        run_prompt();
        return None;
    }

    if positional.len() > 1 {
        return Some(Err(
            "Too many arguments — expected exactly one script path (or \"run\").".to_string(),
        ));
    }

    let path_raw = &positional[0];
    if path_raw == "update" {
        if dump.is_some() {
            return Some(Err(
                "\"update\" cannot be combined with dump flags.".to_string()
            ));
        }
        if let Err(e) = update::compiler::update_compiler() {
            eprintln!("Error: {e}");
            std::process::exit(1);
        }
        return None;
    }

    let path = if path_raw == "run" {
        "./main.pg".to_string()
    } else {
        path_raw.clone()
    };

    // Check file extension (for all file operations)
    if !path.ends_with(".pg") {
        let dot_index = path.rfind('.').unwrap_or(path.len());
        let ext = &path[dot_index..];
        return Some(Err(format!("Expected .pg file but got {ext} from {path}")));
    }

    if let Some(mode) = dump {
        match mode {
            Dump::Tokens => return Some(display_tokens(&path)),
            Dump::Ast => return Some(display_ast(&path)),
            Dump::Types => return Some(display_types(&path)),
        }
    }

    Some(run_file(&path, quiet))
}

// Run a Pidgin source file
fn run_file(path: &str, quiet: bool) -> Result<(), String> {
    let source = fs::read_to_string(path).map_err(|e| format!("Failed to read file: {e}"))?; // Read file contents
    run_with_file_path(&source, path, quiet) // Run the source code with file path
}

// Run source code with file path for better error reporting
fn run_with_file_path(source: &str, file_path: &str, quiet: bool) -> Result<(), String> {
    let mut lexer = lexer::Lexer::new(source); // Create a lexer
    let tokens = lexer.tokenize()?; // Tokenize the source code
    let mut parser =
        parser::Parser::new_with_source(tokens.clone(), source.to_string(), file_path.to_string()); // Create a parser with source code and file path
    let program = parser.parse()?; // Parse tokens into AST

    // Type check the program (optional - can be disabled)
    if std::env::var("PIDGIN_TYPE_CHECK").is_ok() {
        println!("Type checking...");
        let mut type_env = builtins::type_system::TypeEnv::new();
        if let Err(type_error) = builtins::type_system::check_program_with_main(
            &program,
            &mut type_env,
            Some(Path::new(file_path)),
        ) {
            return Err(format!("Type Error: {}", type_error));
        }
    }

    let mut interpreter = Interpreter::new_with_source(
        Some(tokens.clone()),
        source.to_string(),
        file_path.to_string(),
    ); // Create interpreter with source code and file path
    interpreter.set_quiet(quiet);
    interpreter.interpret(program, tokens) // Interpret the AST
}

// Start a REPL (Read-Eval-Print Loop) prompt
fn run_prompt() {
    println!("Welcome to Pidgin REPL! Type 'exit' or 'quit' to exit, 'help' for help.");
    let mut interpreter = Interpreter::new_with_source(None, String::new(), "repl".to_string()); // Create a new interpreter with source context
    let stdin = io::stdin(); // Get standard input
    let mut stdout = io::stdout(); // Get standard output
    loop {
        print!("pidgin> "); // Print prompt
        stdout.flush().unwrap(); // Flush output buffer
        let mut buffer = String::new(); // Buffer for user input
        match stdin.read_line(&mut buffer) {
            Ok(0) => {
                println!("\nExiting...");
                break; // Exit on EOF
            }
            Ok(_) => {
                let input = buffer.trim();
                if input.is_empty() {
                    continue; // Skip empty lines
                }

                match input {
                    ":version" | ":v" => {
                        display_version();
                        continue;
                    }
                    "exit" | "quit" => {
                        println!("Goodbye!");
                        break;
                    }
                    "help" => {
                        print_help();
                        continue;
                    }
                    "clear" => {
                        // Clear screen (works on most terminals)
                        print!("\x1B[2J\x1B[1;1H");
                        stdout.flush().unwrap();
                        continue;
                    }
                    _ => {
                        if let Err(e) = run_with_interpreter(&buffer, &mut interpreter) {
                            eprintln!("Error: {e}");
                        }
                    }
                }
            }
            Err(e) => {
                eprintln!("Error reading input: {e}");
                break;
            }
        }
    }
}

// Print help information for the REPL
fn print_help() {
    println!("Pidgin Compiler Usage:");
    println!("  pidgin <file.pg>              - Run a Pidgin program");
    println!("  pidgin [--quiet|-q] <file.pg> - Run without program print/readLine prompt output");
    println!("  pidgin <file.pg> --tokens     - Show tokens for a file");
    println!("  pidgin <file.pg> --ast        - Show AST for a file");
    println!("  pidgin <file.pg> --help       - Show this help message");
    println!("  pidgin <file.pg> --version    - Show version information");
    println!("  pidgin update                 - Update to latest version");
    println!("  pidgin                         - Start interactive REPL");
    println!();
    println!("Pidgin REPL Commands:");
    println!("  exit, quit    - Exit the REPL");
    println!("  help          - Show this help message");
    println!("  clear         - Clear the screen");
    println!();
    println!("Pidgin Language Syntax:");
    println!("  let x = 10;           - Variable declaration");
    println!("  print x;              - Print a value");
    println!("  x = 20;               - Variable assignment");
    println!("  if (x > 5) {{ ... }}    - Conditional statement");
    println!("  while (x < 10) {{ ... }} - Loop statement");
    println!("  // comment            - Single-line comment");
    println!();
    println!("Examples:");
    println!("  let greeting = \"Hello, World!\";");
    println!("  print greeting;");
    println!("  let sum = 10 + 20;");
    println!("  print sum;");
}

// Run source code with a given interpreter (used for REPL and files)
fn run_with_interpreter(source: &str, interpreter: &mut Interpreter) -> Result<(), String> {
    let mut lexer = lexer::Lexer::new(source); // Create a lexer
    let tokens = lexer.tokenize()?; // Tokenize the source code
    let mut parser = parser::Parser::new_with_source(
        tokens.clone(),
        source.to_string(),
        "main.pg".to_string(), // Default file path for REPL
    ); // Create a parser with source code
    let program = parser.parse()?; // Parse tokens into AST

    // Type check the program (optional - can be disabled)
    if std::env::var("PIDGIN_TYPE_CHECK").is_ok() {
        let mut type_env = builtins::type_system::TypeEnv::new();
        if let Err(type_error) = builtins::type_system::check_program(&program, &mut type_env) {
            eprintln!("Type Error: {}", type_error);
            // For now, continue with interpretation even if type checking fails
            // In the future, you might want to return the error instead
        }
    }

    interpreter.interpret(program, tokens) // Interpret the AST
}

// Display tokens for a given file
fn display_tokens(path: &str) -> Result<(), String> {
    let source = fs::read_to_string(path).map_err(|e| format!("Failed to read file: {e}"))?; // Read file contents
    let mut lexer = lexer::Lexer::new(&source); // Create a lexer
    let tokens = lexer.tokenize()?; // Tokenize the source code
    for token in tokens {
        println!("{token:?}"); // Print each token
    }
    Ok(())
}

// Display AST for a given file
fn display_ast(path: &str) -> Result<(), String> {
    let source = fs::read_to_string(path).map_err(|e| format!("Failed to read file: {e}"))?; // Read file contents
    let mut lexer = lexer::Lexer::new(&source); // Create a lexer
    let tokens = lexer.tokenize()?; // Tokenize the source code
    let mut parser = parser::Parser::new_with_source(tokens, source, path.to_string()); // Create a parser with source
    match parser.parse() {
        Ok(program) => {
            println!("AST:\n{:#?}", program); // Print AST with label and pretty formatting
        }
        Err(e) => return Err(format!("Parse error: {e}")), // Print error if parsing fails
    }
    Ok(())
}

// Display inferred types for a given file (for UI/IDE usage)
fn display_types(path: &str) -> Result<(), String> {
    let source = fs::read_to_string(path).map_err(|e| format!("Failed to read file: {e}"))?;
    let mut lexer = lexer::Lexer::new(&source);
    let tokens = lexer.tokenize()?;
    let mut parser =
        parser::Parser::new_with_source(tokens.clone(), source.clone(), path.to_string());
    let program = parser.parse()?;

    let mut type_env = builtins::type_system::TypeEnv::new();
    match builtins::type_system::check_program_with_main(
        &program,
        &mut type_env,
        Some(Path::new(path)),
    ) {
        Ok(()) => {
            // Print a simple JSON-like summary for the UI
            println!("{:#?}", program);
            // Also emit a compact type report for variables and functions
            println!("\n-- TYPES --");
            println!("{}", builtins::type_system::generate_type_report(&type_env));
            Ok(())
        }
        Err(e) => Err(format!("Type Error: {e}")),
    }
}

// Display the version of the compiler
fn display_version() {
    println!("Pidgin Compiler v{}", env!("CARGO_PKG_VERSION"));

    // Get platform information using compile-time constants
    let platform = if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        "unknown"
    };

    let arch = if cfg!(target_arch = "x86_64") {
        "x86_64"
    } else if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else if cfg!(target_arch = "arm") {
        "arm"
    } else {
        "unknown"
    };

    // Stamped at compile time by build.rs
    let build_date = env!("PIDGIN_BUILD_DATE");

    println!("Platform: {platform}-{arch}");
    println!("Build Date: {build_date}");
    // println!("Rust Version: {}", std::env::var("RUSTC_VERSION").unwrap_or("unknown".to_string()));
}
