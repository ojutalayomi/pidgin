//! Module loader for importing .pg files in various path formats.
use crate::ast::Program;
use crate::builtins::module_path::resolve_module_file;
use crate::interpreter::{ControlFlow, Interpreter};
use std::collections::HashSet;
use std::fs;
use std::path::Path;

/// Names declared `pub` at module top level (static export surface).
pub fn public_exports_from_ast(program: &Program) -> HashSet<String> {
    let mut public_names = HashSet::new();
    for stmt in &program.statements {
        match stmt {
            crate::ast::Stmt::VarDeclaration {
                pub_flag: true,
                name,
                ..
            } => {
                public_names.insert(name.clone());
            }
            crate::ast::Stmt::FunctionDeclaration {
                pub_flag: true,
                name,
                ..
            } => {
                public_names.insert(name.clone());
            }
            _ => {}
        }
    }
    public_names
}

/// Loads a module and imports specified names into the interpreter's globals.
pub fn load_module(
    interp: &mut Interpreter,
    names: &[String],
    module_path: &str,
) -> Result<(), String> {
    use crate::lexer::Lexer;
    use crate::parser::Parser;

    let importer = if interp.file_path().is_empty() || interp.file_path() == "repl" {
        None
    } else {
        Some(Path::new(interp.file_path()))
    };

    // Use the helper to resolve the module file
    let module_file = match resolve_module_file(importer, module_path) {
        Some(path) => path,
        None => {
            let base = Path::new(module_path)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(module_path);
            return Err(format!(
                "Module '{}' not found. Tried beside importer, cwd, stdlib/{base}, examples/{base}, tests/{base}",
                module_path,
            ));
        }
    };

    let source = fs::read_to_string(&module_file)
        .map_err(|e| format!("Failed to read module '{}': {}", module_file.display(), e))?;

    // Parse the module (use file path + source for parse errors)
    let mut lexer = Lexer::new(&source);
    let tokens = lexer.tokenize()?;
    let module_path_str = module_file.display().to_string();
    let mut parser = Parser::new_with_source(tokens, source, module_path_str);
    let program = parser
        .parse()
        .map_err(|e| format!("Failed to parse module '{}': {}", module_file.display(), e))?;

    // Create a temporary interpreter to execute the module
    let mut module_interpreter = Interpreter::new(None);

    let public_names = public_exports_from_ast(&program);
    for stmt in program.statements {
        match module_interpreter.execute_stmt(&stmt)? {
            ControlFlow::Return(_) => {
                return Err("Return statement not allowed at module level".to_string());
            }
            ControlFlow::TailRecursive(_) => {
                return Err("Tail-return not allowed at module level".to_string());
            }
            ControlFlow::Break | ControlFlow::Continue => {
                return Err("`break`/`continue` can only be used inside a loop".to_string());
            }
            ControlFlow::None => continue,
        }
    }

    // Import the requested names (only if they are public)
    for name in names {
        if !public_names.contains(name) {
            return Err(format!(
                "Cannot import '{}' - only names declared with 'pub' can be imported",
                name
            ));
        }
        if let Some(value) = module_interpreter.globals.get(name) {
            // Respect call-stack overlays (import inside a function stays local like `let`).
            interp.define_var(name, value.clone());
        } else {
            return Err(format!(
                "Name '{}' not found in module '{}'",
                name,
                module_file.display()
            ));
        }
    }

    Ok(())
}
