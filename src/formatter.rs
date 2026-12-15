//! `pidgin fmt`: a conservative, comment-preserving formatter.
//!
//! The lexer discards comments, so formatting from the AST would delete them. Instead this
//! works line by line: it re-indents by bracket depth (4 spaces per level), trims trailing
//! whitespace, collapses runs of blank lines and ends the file with one newline. The inside
//! of multi-line `strings` and `/* comments */` is left exactly as written. Before a result
//! is used, `format_checked` verifies it lexes to the same tokens as the original, so
//! formatting can never change what a program means.

use std::path::{Path, PathBuf};

const INDENT: &str = "    ";

/// Scanner state carried from one line to the next.
#[derive(Clone, Copy, Default)]
struct LineState {
    depth: i32,
    in_block_comment: bool,
    in_backtick_string: bool,
}

/// Format Pidgin source text (without the token check; see `format_checked`).
pub fn format_source(source: &str) -> String {
    let mut state = LineState::default();
    let mut out: Vec<String> = Vec::new();
    let mut blank_run = 0;

    for raw in source.lines() {
        // Lines that start inside a multi-line string or block comment are content: keep them.
        if state.in_backtick_string || state.in_block_comment {
            out.push(raw.trim_end().to_string());
            state = scan_line(raw, state).1;
            blank_run = 0;
            continue;
        }

        let line = raw.trim();
        if line.is_empty() {
            blank_run += 1;
            if blank_run == 1 && !out.is_empty() {
                out.push(String::new());
            }
            continue;
        }
        blank_run = 0;

        let (leading_closers, next) = scan_line(line, state);
        let level = (state.depth - leading_closers).max(0) as usize;
        out.push(format!("{}{}", INDENT.repeat(level), line));
        state = next;
    }

    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    let mut result = out.join("\n");
    result.push('\n');
    result
}

/// Format and verify the result lexes to the same tokens as `source`.
pub fn format_checked(source: &str) -> Result<String, String> {
    let formatted = format_source(source);
    let before = token_kinds(source)?;
    let after = token_kinds(&formatted)
        .map_err(|e| format!("formatting produced invalid code ({e}); file left unchanged"))?;
    if before != after {
        return Err("formatting would change the program's tokens; file left unchanged".into());
    }
    Ok(formatted)
}

fn token_kinds(source: &str) -> Result<Vec<String>, String> {
    let tokens = crate::lexer::Lexer::new(source).tokenize()?;
    Ok(tokens
        .iter()
        // Line breaks are layout, not meaning (the parser skips them).
        .filter(|t| t.token != crate::token::Token::Newline)
        .map(|t| format!("{:?}", t.token))
        .collect())
}

/// Scan one line: how many closing brackets it starts with (for its own indent), and the
/// state after it. Brackets inside strings and comments don't count.
fn scan_line(line: &str, mut state: LineState) -> (i32, LineState) {
    let mut leading_closers = 0;
    let mut at_start = true;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if state.in_block_comment {
            if c == '*' && chars.peek() == Some(&'/') {
                chars.next();
                state.in_block_comment = false;
            }
            continue;
        }
        if state.in_backtick_string {
            match c {
                '\\' => {
                    chars.next();
                }
                '`' => state.in_backtick_string = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => {
                at_start = false;
                while let Some(s) = chars.next() {
                    match s {
                        '\\' => {
                            chars.next();
                        }
                        '"' => break,
                        _ => {}
                    }
                }
            }
            '`' => {
                at_start = false;
                state.in_backtick_string = true;
            }
            '#' => break,
            '/' if chars.peek() == Some(&'/') => break,
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                state.in_block_comment = true;
            }
            '{' | '(' | '[' => {
                at_start = false;
                state.depth += 1;
            }
            '}' | ')' | ']' => {
                if at_start {
                    leading_closers += 1;
                }
                state.depth -= 1;
            }
            c if c.is_whitespace() => {}
            _ => at_start = false,
        }
    }
    (leading_closers, state)
}

/// `.pg` files under `paths` (files, or directories searched recursively, skipping
/// `target`, `node_modules` and hidden directories).
pub fn collect_pg_files(paths: &[String]) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    let roots: Vec<PathBuf> = if paths.is_empty() {
        vec![PathBuf::from(".")]
    } else {
        paths.iter().map(PathBuf::from).collect()
    };
    for root in roots {
        if root.is_file() {
            files.push(root);
        } else if root.is_dir() {
            walk(&root, &mut files);
        } else {
            return Err(format!("{}: no such file or directory", root.display()));
        }
    }
    files.sort();
    Ok(files)
}

fn walk(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_dir() {
            if !name.starts_with('.') && name != "target" && name != "node_modules" {
                walk(&path, files);
            }
        } else if path.extension().is_some_and(|e| e == "pg") {
            files.push(path);
        }
    }
}

/// `pidgin fmt [--check] [paths...]`. Returns the process exit code.
pub fn run(args: &[String]) -> i32 {
    let check = args.iter().any(|a| a == "--check");
    let paths: Vec<String> = args.iter().filter(|a| *a != "--check").cloned().collect();
    let files = match collect_pg_files(&paths) {
        Ok(files) => files,
        Err(e) => {
            eprintln!("Error: {e}");
            return 2;
        }
    };

    let (mut changed, mut failed) = (0, 0);
    for file in &files {
        let source = match std::fs::read_to_string(file) {
            Ok(source) => source,
            Err(e) => {
                eprintln!("{}: {e}", file.display());
                failed += 1;
                continue;
            }
        };
        match format_checked(&source) {
            Ok(formatted) if formatted == source => {}
            Ok(formatted) => {
                changed += 1;
                if check {
                    println!("Would reformat {}", file.display());
                } else if let Err(e) = std::fs::write(file, formatted) {
                    eprintln!("{}: {e}", file.display());
                    failed += 1;
                } else {
                    println!("Formatted {}", file.display());
                }
            }
            Err(e) => {
                eprintln!("{}: {e}", file.display());
                failed += 1;
            }
        }
    }

    let verb = if check {
        "would be reformatted"
    } else {
        "reformatted"
    };
    println!(
        "{} file(s) checked, {changed} {verb}{}",
        files.len(),
        if failed > 0 {
            format!(", {failed} skipped (errors above)")
        } else {
            String::new()
        }
    );
    if failed > 0 || (check && changed > 0) {
        1
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::{format_checked, format_source};

    #[test]
    fn reindents_by_bracket_depth() {
        let src = "function f(x: Integer) {\nif (x > 1) {\nprintLn \"big\";\n} else {\nprintLn \"small\";\n}\n}\n";
        let expected = "function f(x: Integer) {\n    if (x > 1) {\n        printLn \"big\";\n    } else {\n        printLn \"small\";\n    }\n}\n";
        assert_eq!(format_source(src), expected);
    }

    #[test]
    fn keeps_comments_and_string_contents() {
        let src = "let s = `line one\n   keep   this\nend`;\n/* block\n    comment { */\n// { not a brace\nlet t = \"{ ( [\";   # trailing\n";
        let out = format_checked(src).unwrap();
        assert!(out.contains("   keep   this"));
        assert!(out.contains("    comment { */"));
        assert!(out.contains("// { not a brace"));
        assert!(out.contains("let t = \"{ ( [\";   # trailing"));
        assert!(!out.contains("    let t")); // brackets in strings don't indent
    }

    #[test]
    fn trims_and_collapses_blank_lines() {
        let src = "\n\nlet a = 1;   \n\n\n\nlet b = {\n1,\n2\n};\n\n\n";
        assert_eq!(
            format_source(src),
            "let a = 1;\n\nlet b = {\n    1,\n    2\n};\n"
        );
    }

    #[test]
    fn formatting_is_stable() {
        let src = "class A {\nfunction m() {\nreturn {1,\n2};\n}\n}\n";
        let once = format_source(src);
        assert_eq!(format_source(&once), once);
    }
}
