//! Testing support: the `assert` / `assertEqual` builtins and the `pidgin test` command.

use crate::interpreter::Value;
use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::sync::Arc;

/// Register `assert(condition, message?)` and `assertEqual(actual, expected, message?)`.
pub fn register(globals: &mut HashMap<String, Value>) {
    globals.insert(
        "assert".to_string(),
        Value::NativeFunction(Arc::new(|args| match args.as_slice() {
            [condition] | [condition, _] if is_truthy(condition) => Ok(Value::Nil),
            [_] => Err("Assertion failed".to_string()),
            [_, message] => Err(format!("Assertion failed: {message}")),
            _ => Err("assert expects (condition) or (condition, message)".to_string()),
        })),
    );
    globals.insert(
        "assertEqual".to_string(),
        Value::NativeFunction(Arc::new(|args| match args.as_slice() {
            [actual, expected] | [actual, expected, _] if actual.is_equal(expected) => {
                Ok(Value::Nil)
            }
            [actual, expected] => Err(format!(
                "Assertion failed: expected {}, got {}",
                show(expected),
                show(actual)
            )),
            [actual, expected, message] => Err(format!(
                "Assertion failed: {message} (expected {}, got {})",
                show(expected),
                show(actual)
            )),
            _ => Err(
                "assertEqual expects (actual, expected) or (actual, expected, message)".to_string(),
            ),
        })),
    );
}

fn is_truthy(value: &Value) -> bool {
    !matches!(value, Value::Nil | Value::Boolean(false))
}

/// Strings are quoted so `"1"` and `1` are told apart in failure messages.
fn show(value: &Value) -> String {
    match value {
        Value::String(s) => format!("{s:?}"),
        other => other.to_string(),
    }
}

fn is_test_file(path: &std::path::Path) -> bool {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy())
        .unwrap_or_default();
    name.ends_with("_test.pg") || name.starts_with("test_")
}

/// `pidgin test [--typecheck] [paths...]`: run test files and report. Returns the exit code.
pub fn run(args: &[String]) -> i32 {
    let typecheck = args.iter().any(|a| a == "--typecheck");
    let paths: Vec<String> = args
        .iter()
        .filter(|a| *a != "--typecheck")
        .cloned()
        .collect();
    let search: Vec<String> = if paths.is_empty() {
        vec![if std::path::Path::new("tests").is_dir() {
            "tests"
        } else {
            "."
        }
        .to_string()]
    } else {
        paths.clone()
    };
    let files = match crate::formatter::collect_pg_files(&search) {
        // Explicitly named files always run; directories contribute *_test.pg / test_*.pg.
        Ok(files) => files
            .into_iter()
            .filter(|f| paths.iter().any(|p| std::path::Path::new(p) == f) || is_test_file(f))
            .collect::<Vec<_>>(),
        Err(e) => {
            eprintln!("Error: {e}");
            return 2;
        }
    };
    if files.is_empty() {
        println!(
            "No test files found (looking for *_test.pg or test_*.pg in {}).",
            search.join(", ")
        );
        return 0;
    }
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(e) => {
            eprintln!("Error: cannot find the pidgin executable: {e}");
            return 2;
        }
    };

    let (mut passed, mut failed) = (0, 0);
    for file in &files {
        // `// expect: error` must fail; `// expect: typecheck-error` must fail only when
        // type checking is on.
        let expect_error = std::fs::read_to_string(file).is_ok_and(|src| {
            src.lines().any(|l| {
                let l = l.trim();
                l == "// expect: error" || (typecheck && l == "// expect: typecheck-error")
            })
        });
        let mut cmd = Command::new(&exe);
        cmd.arg(file).stdin(Stdio::null());
        if typecheck {
            cmd.env("PIDGIN_TYPE_CHECK", "1");
        }
        let output = match cmd.output() {
            Ok(output) => output,
            Err(e) => {
                println!("✗ {} (could not run: {e})", file.display());
                failed += 1;
                continue;
            }
        };
        let ok = output.status.success() != expect_error;
        if ok {
            passed += 1;
            println!("✓ {}", file.display());
        } else {
            failed += 1;
            println!("✗ {}", file.display());
            if expect_error {
                println!("    expected an error, but it ran successfully");
            } else {
                let stderr = String::from_utf8_lossy(&output.stderr);
                for line in stderr.lines().filter(|l| !l.trim().is_empty()).take(6) {
                    println!("    {line}");
                }
            }
        }
    }
    println!();
    println!("{passed} passed, {failed} failed");
    i32::from(failed > 0)
}
