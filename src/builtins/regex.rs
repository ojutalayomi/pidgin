use crate::interpreter::Value;
use regex::Regex;
use std::collections::HashMap;
use std::sync::Arc;

type ResultValue = Result<Value, String>;

pub fn register(globals: &mut HashMap<String, Value>) {
    globals.insert(
        "regex_isMatch".to_string(),
        Value::NativeFunction(Arc::new(regex_is_match)),
    );
    globals.insert(
        "regex_findAll".to_string(),
        Value::NativeFunction(Arc::new(regex_find_all)),
    );
    globals.insert(
        "regex_replace".to_string(),
        Value::NativeFunction(Arc::new(regex_replace)),
    );
}

fn compile(pattern: &str) -> Result<Regex, String> {
    Regex::new(pattern).map_err(|e| format!("regex error: {e}"))
}

fn regex_is_match(args: Vec<Value>) -> ResultValue {
    let (Some(Value::String(pattern)), Some(Value::String(text))) = (args.first(), args.get(1))
    else {
        return Err("regex_isMatch expects (string pattern, string text)".to_string());
    };
    let re = compile(pattern)?;
    Ok(Value::Boolean(re.is_match(text)))
}

fn regex_find_all(args: Vec<Value>) -> ResultValue {
    let (Some(Value::String(pattern)), Some(Value::String(text))) = (args.first(), args.get(1))
    else {
        return Err("regex_findAll expects (string pattern, string text)".to_string());
    };
    let re = compile(pattern)?;
    let matches: Vec<Value> = re
        .find_iter(text)
        .map(|m| Value::String(m.as_str().to_string()))
        .collect();
    Ok(Value::fixed_array(matches))
}

fn regex_replace(args: Vec<Value>) -> ResultValue {
    let (Some(Value::String(pattern)), Some(Value::String(text)), Some(Value::String(repl))) =
        (args.first(), args.get(1), args.get(2))
    else {
        return Err(
            "regex_replace expects (string pattern, string text, string replacement)".to_string(),
        );
    };
    let re = compile(pattern)?;
    let out = re.replace_all(text, repl.as_str());
    Ok(Value::String(out.into_owned()))
}
