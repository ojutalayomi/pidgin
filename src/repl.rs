//! Interactive REPL: line editing and persistent history (rustyline), multi-line input,
//! automatic display of expression values, and `:` commands.

use crate::ast::{Expr, Stmt};
use crate::interpreter::{Interpreter, Value};
use crate::{lexer, parser};
use rustyline::error::ReadlineError;
use rustyline::DefaultEditor;
use std::io::{IsTerminal, Write};
use std::path::PathBuf;

const PROMPT: &str = "pidgin> ";
const CONTINUATION_PROMPT: &str = "   ...> ";
const HISTORY_FILE: &str = ".pidgin_history";

/// Start the interactive REPL.
pub fn run() {
    if let Err(e) = crate::builtins::env::load_dotenv_files(None) {
        eprintln!("Warning: {e}");
    }

    let interactive = std::io::stdin().is_terminal();
    if interactive {
        println!(
            "Pidgin v{} REPL. Type :help for commands, :quit to exit.",
            env!("CARGO_PKG_VERSION")
        );
    }

    let mut editor = match DefaultEditor::new() {
        Ok(editor) => editor,
        Err(e) => {
            eprintln!("Error: could not start the REPL: {e}");
            return;
        }
    };
    let history = history_path();
    if let Some(path) = &history {
        let _ = editor.load_history(path); // missing on first run
    }

    let mut session = Session::new();
    let mut buffer = String::new();
    loop {
        let prompt = if buffer.is_empty() {
            PROMPT
        } else {
            CONTINUATION_PROMPT
        };
        match editor.readline(prompt) {
            Ok(line) => {
                // A blank line while continuing submits the entry as-is (shows the error),
                // so an unclosed bracket never traps the user.
                let force_submit = !buffer.is_empty() && line.trim().is_empty();
                if !buffer.is_empty() {
                    buffer.push('\n');
                }
                buffer.push_str(&line);
                if !force_submit && is_incomplete(&buffer) {
                    continue; // keep reading: unclosed bracket, block comment or `string`
                }
                let entry = std::mem::take(&mut buffer);
                if entry.trim().is_empty() {
                    continue;
                }
                let _ = editor.add_history_entry(entry.trim_end());
                if session.handle(&entry) == Flow::Exit {
                    break;
                }
            }
            Err(ReadlineError::Interrupted) => {
                // Ctrl-C: abandon the current (possibly multi-line) entry
                if !buffer.is_empty() {
                    buffer.clear();
                } else if interactive {
                    println!("(Use :quit or Ctrl-D to exit)");
                }
            }
            Err(ReadlineError::Eof) => {
                if !buffer.trim().is_empty() {
                    let entry = std::mem::take(&mut buffer);
                    session.handle(&entry); // run whatever was left (piped input)
                }
                break;
            }
            Err(e) => {
                eprintln!("Error reading input: {e}");
                break;
            }
        }
    }

    if let Some(path) = &history {
        let _ = editor.save_history(path);
    }
    if interactive {
        println!("Goodbye!");
    }
}

fn history_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(PathBuf::from(home).join(HISTORY_FILE))
}

#[derive(PartialEq, Debug)]
pub enum Flow {
    Continue,
    Exit,
}

/// REPL state: one interpreter whose variables and functions persist between entries.
pub struct Session {
    interpreter: Interpreter,
    entry_count: usize,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    pub fn new() -> Self {
        Self {
            interpreter: Interpreter::new_with_source(None, String::new(), "repl".to_string()),
            entry_count: 0,
        }
    }

    /// Handle one complete entry (a command or Pidgin code).
    pub fn handle(&mut self, entry: &str) -> Flow {
        let trimmed = entry.trim();
        // Bare words kept from the original REPL
        let command = match trimmed {
            "exit" | "quit" => ":quit",
            "help" => ":help",
            "clear" => ":clear",
            other => other,
        };
        if let Some(rest) = command.strip_prefix(':') {
            return self.command(rest.trim());
        }
        if let Err(e) = self.run_code(entry) {
            report(&e);
        }
        Flow::Continue
    }

    fn command(&mut self, text: &str) -> Flow {
        let (name, arg) = match text.split_once(char::is_whitespace) {
            Some((name, arg)) => (name, arg.trim()),
            None => (text, ""),
        };
        match name {
            "q" | "quit" | "exit" => return Flow::Exit,
            "h" | "help" | "?" => print_repl_help(),
            "clear" => {
                print!("\x1B[2J\x1B[1;1H");
                let _ = std::io::stdout().flush();
            }
            "v" | "version" => println!("Pidgin Compiler v{}", env!("CARGO_PKG_VERSION")),
            "vars" => self.show_vars(),
            "reset" => {
                *self = Session::new();
                println!("Session reset: all variables and functions cleared.");
            }
            "load" if !arg.is_empty() => self.load(arg),
            "load" => eprintln!("Usage: :load <file.pg>"),
            "type" if !arg.is_empty() => match self.evaluate(arg) {
                Ok(value) => println!("{}", type_name(&value)),
                Err(e) => report(&e),
            },
            "type" => eprintln!("Usage: :type <expression>"),
            other => eprintln!("Unknown command ':{other}'. Type :help for a list of commands."),
        }
        Flow::Continue
    }

    /// Run Pidgin code. If the entry ends with an expression, its value is printed.
    fn run_code(&mut self, source: &str) -> Result<(), String> {
        self.entry_count += 1;
        let name = format!("<repl:{}>", self.entry_count);
        let (program, tokens, source) = parse_entry(source, &name)?;
        self.interpreter.set_source(source, name);

        let mut statements = program.statements;
        let echo = match statements.last() {
            Some(Stmt::Expression(expr)) if should_echo(expr) => match statements.pop() {
                Some(Stmt::Expression(expr)) => Some(expr),
                _ => None,
            },
            _ => None,
        };

        if !statements.is_empty() {
            self.interpreter
                .interpret(crate::ast::Program { statements }, tokens)?;
        }
        if let Some(expr) = echo {
            let value = self.interpreter.eval_expression(&expr)?;
            if !matches!(value, Value::Nil) {
                println!("{}", display_value(&value));
            }
        }
        Ok(())
    }

    /// Evaluate a single expression (used by `:type`).
    fn evaluate(&mut self, source: &str) -> Result<Value, String> {
        let (program, _tokens, source) = parse_entry(source, "<repl:type>")?;
        self.interpreter
            .set_source(source, "<repl:type>".to_string());
        match program.statements.as_slice() {
            [Stmt::Expression(expr)] => self.interpreter.eval_expression(expr),
            _ => Err(":type expects a single expression".to_string()),
        }
    }

    fn load(&mut self, path: &str) {
        let source = match std::fs::read_to_string(path) {
            Ok(source) => source,
            Err(e) => {
                eprintln!("Error: cannot read {path}: {e}");
                return;
            }
        };
        let result = (|| {
            let tokens = lexer::Lexer::new(&source).tokenize()?;
            let program =
                parser::Parser::new_with_source(tokens.clone(), source.clone(), path.to_string())
                    .parse()?;
            self.interpreter
                .set_source(source.clone(), path.to_string());
            self.interpreter.interpret(program, tokens)
        })();
        match result {
            Ok(()) => println!("Loaded {path}"),
            Err(e) => report(&e),
        }
    }

    fn show_vars(&self) {
        let globals = self.interpreter.user_globals();
        if globals.is_empty() {
            println!("(no variables defined)");
            return;
        }
        for (name, value) in globals {
            match value {
                Value::Function(..) | Value::Class { .. } => println!("{name}: {value}"),
                _ => println!("{name}: {} = {}", type_name(&value), display_value(&value)),
            }
        }
    }
}

/// Print an error, adding an `Error:` prefix unless the message already has one.
fn report(error: &str) {
    if error.starts_with("error:") || error.starts_with("Error:") {
        eprintln!("{error}");
    } else {
        eprintln!("Error: {error}");
    }
}

/// Parse a REPL entry. A trailing `;` is optional: if the entry does not parse as written,
/// it is retried with one appended.
fn parse_entry(
    source: &str,
    name: &str,
) -> Result<(crate::ast::Program, Vec<crate::token::TokenInfo>, String), String> {
    let attempt = |text: &str| -> Result<_, String> {
        let tokens = lexer::Lexer::new(text).tokenize()?;
        let program =
            parser::Parser::new_with_source(tokens.clone(), text.to_string(), name.to_string())
                .parse()?;
        Ok((program, tokens, text.to_string()))
    };
    match attempt(source) {
        Ok(parsed) => Ok(parsed),
        Err(original) => {
            let trimmed = source.trim_end();
            if trimmed.ends_with(';') {
                return Err(original);
            }
            attempt(&format!("{trimmed};")).map_err(|_| original)
        }
    }
}

/// Whether to print the value of a trailing expression statement. Assignments are silent.
fn should_echo(expr: &Expr) -> bool {
    !matches!(expr, Expr::Assignment { .. })
}

/// REPL rendering of a value: strings are quoted so `"5"` and `5` look different.
fn display_value(value: &Value) -> String {
    match value {
        Value::String(s) => format!("{s:?}"),
        other => other.to_string(),
    }
}

/// Runtime type name of a value, matching the type-annotation names where possible.
pub fn type_name(value: &Value) -> &'static str {
    match value {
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

/// True when the input cannot be complete yet: an unclosed `(`, `[` or `{`, an open
/// `/* */` comment, or an open `` ` `` string (the only string kind that may span lines).
pub fn is_incomplete(input: &str) -> bool {
    let mut depth: i32 = 0;
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' | '`' => {
                let quote = c;
                let mut closed = false;
                while let Some(s) = chars.next() {
                    if s == '\\' {
                        chars.next();
                    } else if s == quote {
                        closed = true;
                        break;
                    } else if s == '\n' && quote == '"' {
                        closed = true; // "..." cannot span lines; let the parser report it
                        break;
                    }
                }
                if !closed && quote == '`' {
                    return true;
                }
            }
            '#' => {
                for s in chars.by_ref() {
                    if s == '\n' {
                        break;
                    }
                }
            }
            '/' if chars.peek() == Some(&'/') => {
                for s in chars.by_ref() {
                    if s == '\n' {
                        break;
                    }
                }
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut closed = false;
                let mut prev = '\0';
                for s in chars.by_ref() {
                    if prev == '*' && s == '/' {
                        closed = true;
                        break;
                    }
                    prev = s;
                }
                if !closed {
                    return true;
                }
            }
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            _ => {}
        }
    }
    depth > 0
}

fn print_repl_help() {
    println!("REPL commands:");
    println!("  :help, :h          Show this help");
    println!("  :quit, :q          Exit (also Ctrl-D, or `exit`)");
    println!("  :vars              List variables, functions and classes you have defined");
    println!("  :type <expr>       Show the runtime type of an expression (evaluates it)");
    println!("  :load <file.pg>    Run a file in this session, keeping its definitions");
    println!("  :reset             Clear all variables and functions");
    println!("  :clear             Clear the screen");
    println!("  :version, :v       Show the Pidgin version");
    println!();
    println!("Editing:");
    println!("  Up/Down recall history (saved in ~/{HISTORY_FILE}), Ctrl-R searches it.");
    println!("  Unclosed (, [ or {{ continues on the next line; a blank line submits it");
    println!("  anyway, and Ctrl-C cancels it.");
    println!("  The final `;` is optional, and an expression's value is printed:");
    println!("    pidgin> 1 + 2");
    println!("    3");
}

#[cfg(test)]
mod tests {
    use super::{is_incomplete, type_name};
    use crate::interpreter::Value;

    #[test]
    fn detects_incomplete_input() {
        assert!(is_incomplete("function f(x: Integer) {"));
        assert!(is_incomplete("let a = [1,\n2"));
        assert!(is_incomplete("let s = `multi\nline"));
        assert!(is_incomplete("/* open comment"));
        assert!(is_incomplete("if (x > 1) {\n  printLn x;"));

        assert!(!is_incomplete("let x = 1;"));
        assert!(!is_incomplete("function f() {\n return 1;\n}"));
        assert!(!is_incomplete("printLn \"{ not a brace\";"));
        assert!(!is_incomplete("printLn `{`;"));
        assert!(!is_incomplete("let x = 1; // {"));
        assert!(!is_incomplete("let x = 1; # ("));
        assert!(!is_incomplete("/* { */ let y = 2;"));
        assert!(!is_incomplete("printLn \"escaped \\\" {\";"));
        assert!(!is_incomplete("}")); // stray close: let the parser report it
    }

    #[test]
    fn names_runtime_types() {
        assert_eq!(type_name(&Value::Number(3.0)), "Integer");
        assert_eq!(type_name(&Value::Number(3.5)), "Float");
        assert_eq!(type_name(&Value::String("x".into())), "String");
        assert_eq!(type_name(&Value::Nil), "Nil");
        assert_eq!(type_name(&Value::DynamicArray(vec![])), "DynamicArray");
    }
}
