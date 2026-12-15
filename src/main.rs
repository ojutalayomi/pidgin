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
mod formatter; // `pidgin fmt`
mod repl; // Interactive REPL
mod update; // Handles compiler updates // Handles built-in functions
use crate::interpreter::Interpreter;
use std::env; // Import for reading command-line arguments
use std::fs; // Import for file system operations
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
    // Subcommands with their own flags
    match args.get(1).map(String::as_str) {
        Some("fmt") => std::process::exit(formatter::run(&args[2..])),
        Some("test") => std::process::exit(builtins::testing::run(&args[2..])),
        Some("which") => {
            // Where `get ... from <module>` resolves to (used by the editor extension).
            let Some(module) = args.get(2) else {
                return Some(Err(
                    "Usage: pidgin which <module> [importing-file.pg]".to_string()
                ));
            };
            let importer = args.get(3).map(Path::new);
            return Some(
                match builtins::module_path::resolve_module_file(importer, module) {
                    Some(path) => {
                        println!("{}", path.display());
                        Ok(())
                    }
                    None => Err(format!("Module '{module}' not found")),
                },
            );
        }
        _ => {}
    }

    if args.len() <= 1 {
        repl::run();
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
            "--help" | "--h" | "-h" => {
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
                    "Available flags: --quiet/-q, --tokens, --ast, --types, --help/-h, --version/-v"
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
        repl::run();
        return None;
    }

    // Version management subcommands
    let command = positional[0].as_str();
    if matches!(command, "update" | "versions" | "install") {
        if dump.is_some() {
            return Some(Err(format!(
                "\"{command}\" cannot be combined with --tokens/--ast/--types."
            )));
        }
        let result = match (command, &positional[1..]) {
            ("update", []) => update::compiler::update_compiler(),
            ("versions", []) => update::compiler::list_versions(),
            ("install", [version]) => update::compiler::install_version(version),
            ("install", []) => Err(
                "Usage: pidgin install <version>   (run `pidgin versions` to list them)"
                    .to_string(),
            ),
            _ => Err(format!("Too many arguments for \"{command}\"")),
        };
        if let Err(e) = result {
            eprintln!("Error: {e}");
            std::process::exit(1);
        }
        return None;
    }

    if positional.len() > 1 {
        return Some(Err(
            "Too many arguments — expected exactly one script path (or \"run\").".to_string(),
        ));
    }

    let path_raw = &positional[0];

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
    // .env next to the script, then in the working directory (existing variables win)
    builtins::env::load_dotenv_files(Some(Path::new(path)))?;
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

    // Type check the program (PIDGIN_TYPE_CHECK=1, from the environment or a .env file)
    if builtins::env::type_check_enabled() {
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

// Print command-line help
fn print_help() {
    println!("Pidgin Compiler v{}", env!("CARGO_PKG_VERSION"));
    println!();
    println!("Usage:");
    println!("  pidgin <file.pg>              Run a Pidgin program");
    println!("  pidgin run                    Run ./main.pg");
    println!(
        "  pidgin                        Start the interactive REPL (:help inside for commands)"
    );
    println!();
    println!("Options:");
    println!("  -q, --quiet                   Suppress print output and readLine prompts");
    println!("  --tokens | --ast | --types    Show tokens, AST, or inferred types for a file");
    println!("  -h, --help                    Show this help");
    println!("  -v, --version                 Show version information");
    println!();
    println!("Tools:");
    println!("  pidgin fmt [--check] [paths]  Format .pg files (comments preserved)");
    println!("  pidgin test [--typecheck] [paths]");
    println!("                                Run *_test.pg / test_*.pg files (default: tests/)");
    println!();
    println!("Versions:");
    println!("  pidgin update                 Update to the latest version");
    println!("  pidgin versions               List all released versions");
    println!(
        "  pidgin install <version>      Install a specific version (e.g. pidgin install 0.2.1)"
    );
    println!();
    println!("Environment:");
    println!("  .env files next to the script and in the current directory are loaded");
    println!("  automatically (variables already set take priority). Programs can use");
    println!("  getEnv(name[, default]), setEnv(name, value) and envVars().");
    println!("  PIDGIN_TYPE_CHECK=1           Type-check programs before running them");
    println!("  PIDGIN_NO_DOTENV=1            Do not load .env files");
    println!("  PIDGIN_IMPORT_ROOT=<dir>      Directory used to resolve imports");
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
