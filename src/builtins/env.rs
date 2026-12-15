//! Environment variables: the `getEnv` / `setEnv` / `envVars` builtins, `.env` file
//! loading, and compiler settings read from the environment.

use crate::interpreter::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Set to a truthy value to skip loading `.env` files (used by the test runners).
pub const NO_DOTENV_VAR: &str = "PIDGIN_NO_DOTENV";

/// Register the environment builtins with the interpreter globals.
pub fn register(globals: &mut HashMap<String, Value>) {
    // getEnv(name) -> String | nil, getEnv(name, default) -> String | default
    globals.insert(
        "getEnv".to_string(),
        Value::NativeFunction(Arc::new(|args| match args.as_slice() {
            [Value::String(name)] => Ok(std::env::var(name).map_or(Value::Nil, Value::String)),
            [Value::String(name), default] => {
                Ok(std::env::var(name).map_or_else(|_| default.clone(), Value::String))
            }
            _ => Err("getEnv expects (name: String) or (name: String, default)".to_string()),
        })),
    );
    // setEnv(name, value) -> nil; visible to getEnv and to programs started later.
    globals.insert(
        "setEnv".to_string(),
        Value::NativeFunction(Arc::new(|args| match args.as_slice() {
            [Value::String(name), value] => {
                validate_name(name)?;
                let text = match value {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                std::env::set_var(name, text);
                Ok(Value::Nil)
            }
            _ => Err("setEnv expects (name: String, value)".to_string()),
        })),
    );
    // envVars() -> Object of every environment variable (name -> value).
    globals.insert(
        "envVars".to_string(),
        Value::NativeFunction(Arc::new(|args| {
            if !args.is_empty() {
                return Err("envVars does not take arguments".to_string());
            }
            Ok(Value::object(
                std::env::vars()
                    .map(|(k, v)| (k, Value::String(v)))
                    .collect(),
            ))
        })),
    );
}

fn validate_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.contains('=') || name.contains('\0') {
        Err(format!("setEnv: invalid variable name '{name}'"))
    } else {
        Ok(())
    }
}

/// Interpret an environment value as a boolean flag (`1`, `true`, `yes`, `on`).
pub fn is_truthy(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

/// Whether the static type checker should run: `PIDGIN_TYPE_CHECK` (or the alias
/// `PIDGIN_TYPE_CHECKER`) set to a truthy value, from the environment or a `.env` file.
pub fn type_check_enabled() -> bool {
    ["PIDGIN_TYPE_CHECK", "PIDGIN_TYPE_CHECKER"]
        .iter()
        .any(|name| std::env::var(name).is_ok_and(|v| is_truthy(&v)))
}

/// Load `.env` files into the process environment: first the one next to `script` (if
/// given), then the one in the current directory. Variables that are already set are never
/// overridden, so the real environment wins over the script's `.env`, which wins over the
/// working directory's. Returns the files that were loaded.
pub fn load_dotenv_files(script: Option<&Path>) -> Result<Vec<PathBuf>, String> {
    if std::env::var(NO_DOTENV_VAR).is_ok_and(|v| is_truthy(&v)) {
        return Ok(Vec::new());
    }

    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(dir) = script.and_then(Path::parent) {
        let dir = if dir.as_os_str().is_empty() {
            Path::new(".")
        } else {
            dir
        };
        candidates.push(dir.join(".env"));
    }
    candidates.push(PathBuf::from(".env"));

    let mut loaded: Vec<PathBuf> = Vec::new();
    for path in candidates {
        let canonical = match std::fs::canonicalize(&path) {
            Ok(p) if p.is_file() => p,
            _ => continue,
        };
        if loaded.contains(&canonical) {
            continue; // script directory == working directory
        }
        let contents = std::fs::read_to_string(&canonical)
            .map_err(|e| format!("Failed to read {}: {e}", canonical.display()))?;
        let pairs = parse_dotenv(&contents)
            .map_err(|e| format!("Invalid .env file {}: {e}", canonical.display()))?;
        for (key, value) in pairs {
            if std::env::var_os(&key).is_none() {
                std::env::set_var(&key, value);
            }
        }
        loaded.push(canonical);
    }
    Ok(loaded)
}

/// Parse `.env` contents: `KEY=VALUE` lines, optional `export ` prefix, `#` comments,
/// blank lines, and single- or double-quoted values (double quotes support `\n`, `\t`,
/// `\"` and `\\` escapes). Unquoted values end at ` #` (inline comment) and are trimmed.
pub fn parse_dotenv(contents: &str) -> Result<Vec<(String, String)>, String> {
    let mut pairs = Vec::new();
    for (index, raw_line) in contents.lines().enumerate() {
        let line_no = index + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line).trim_start();
        let Some((key, rest)) = line.split_once('=') else {
            return Err(format!("line {line_no}: expected KEY=VALUE"));
        };
        let key = key.trim();
        let key_is_valid = !key.is_empty()
            && !key.starts_with(|c: char| c.is_ascii_digit())
            && key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.');
        if !key_is_valid {
            return Err(format!("line {line_no}: invalid variable name '{key}'"));
        }
        let value = parse_value(rest.trim_start()).map_err(|e| format!("line {line_no}: {e}"))?;
        pairs.push((key.to_string(), value));
    }
    Ok(pairs)
}

fn parse_value(rest: &str) -> Result<String, String> {
    let mut chars = rest.chars();
    match chars.next() {
        Some(quote @ ('"' | '\'')) => {
            let mut value = String::new();
            let mut escaped = false;
            for c in chars {
                if escaped {
                    value.push(match c {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        other => other, // \" \\ and anything else: the character itself
                    });
                    escaped = false;
                } else if c == '\\' && quote == '"' {
                    escaped = true;
                } else if c == quote {
                    return Ok(value);
                } else {
                    value.push(c);
                }
            }
            Err("unterminated quoted value".to_string())
        }
        _ => {
            let value = match rest.find(" #") {
                Some(idx) => &rest[..idx],
                None => rest,
            };
            Ok(value.trim().to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{is_truthy, parse_dotenv};

    fn parse(text: &str) -> Vec<(String, String)> {
        parse_dotenv(text).unwrap()
    }

    #[test]
    fn parses_common_dotenv_syntax() {
        let pairs = parse(
            "# comment\n\
             \n\
             PLAIN=hello world\n\
             export EXPORTED=1\n\
             SPACED = value  \n\
             INLINE=abc # trailing comment\n\
             DOUBLE=\"a \\\"quoted\\\" line\\nnext\"\n\
             SINGLE='no $escapes \\n here'\n\
             EMPTY=\n\
             URL=postgres://u:p@host/db?x=1#frag\n",
        );
        let get = |k: &str| pairs.iter().find(|(key, _)| key == k).unwrap().1.clone();
        assert_eq!(get("PLAIN"), "hello world");
        assert_eq!(get("EXPORTED"), "1");
        assert_eq!(get("SPACED"), "value");
        assert_eq!(get("INLINE"), "abc");
        assert_eq!(get("DOUBLE"), "a \"quoted\" line\nnext");
        assert_eq!(get("SINGLE"), "no $escapes \\n here");
        assert_eq!(get("EMPTY"), "");
        assert_eq!(get("URL"), "postgres://u:p@host/db?x=1#frag");
    }

    #[test]
    fn rejects_malformed_lines() {
        assert!(parse_dotenv("NOT A PAIR").is_err());
        assert!(parse_dotenv("1BAD=x").is_err());
        assert!(parse_dotenv("BAD KEY=x").is_err());
        assert!(parse_dotenv("OPEN=\"never closed").is_err());
    }

    #[test]
    fn truthy_values() {
        for v in ["1", "true", "TRUE", "yes", "on", " On "] {
            assert!(is_truthy(v), "{v}");
        }
        for v in ["0", "false", "no", "off", "", "2"] {
            assert!(!is_truthy(v), "{v}");
        }
    }
}
