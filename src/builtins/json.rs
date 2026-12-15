use crate::interpreter::Value;
use std::collections::HashMap;
use std::sync::Arc;
type ResultValue = Result<Value, String>;
use serde_json::Value as JsonValue;

pub fn register(scope: &mut HashMap<String, Value>) {
    scope.insert(
        "JSON_parse".to_string(),
        Value::NativeFunction(Arc::new(json_parse)),
    );
    scope.insert(
        "JSON_stringify".to_string(),
        Value::NativeFunction(Arc::new(json_stringify)),
    );
    scope.insert(
        "JSON_stringify_pretty".to_string(),
        Value::NativeFunction(Arc::new(json_stringify_pretty)),
    );
    scope.insert(
        "JSON_has_key".to_string(),
        Value::NativeFunction(Arc::new(json_has_key)),
    );
    scope.insert(
        "JSON_get".to_string(),
        Value::NativeFunction(Arc::new(json_get)),
    );
    scope.insert(
        "JSON_keys".to_string(),
        Value::NativeFunction(Arc::new(json_keys)),
    );
    scope.insert(
        "JSON_values".to_string(),
        Value::NativeFunction(Arc::new(json_values)),
    );
    scope.insert(
        "JSON_length".to_string(),
        Value::NativeFunction(Arc::new(json_length)),
    );
    scope.insert(
        "JSON_type".to_string(),
        Value::NativeFunction(Arc::new(json_type)),
    );
}

/// Strip serde_json's " at line X column Y" suffix (it refers to the JSON text, not the
/// Pidgin source; the interpreter adds the Pidgin call-site location itself).
fn filter_errors(err: String) -> String {
    match err.find(" at line ") {
        Some(idx) => err[..idx].to_string(),
        None => err,
    }
}

fn json_parse(args: Vec<Value>) -> ResultValue {
    if let Some(Value::String(s)) = args.first() {
        match serde_json::from_str::<JsonValue>(s) {
            Ok(jv) => Ok(Value::from_json(jv)),
            Err(e) => Err(format!(
                "JSON_parse error: {}",
                filter_errors(e.to_string())
            )),
        }
    } else {
        Err("JSON_parse expects a JSON string".to_string())
    }
}

fn json_stringify(args: Vec<Value>) -> ResultValue {
    if let Some(val) = args.first() {
        let jv = val.to_json();
        match serde_json::to_string(&jv) {
            Ok(s) => Ok(Value::String(s)),
            Err(e) => Err(format!(
                "JSON_stringify error: {}",
                filter_errors(e.to_string())
            )),
        }
    } else {
        Err("JSON_stringify expects a value".to_string())
    }
}

fn json_stringify_pretty(args: Vec<Value>) -> ResultValue {
    if let Some(val) = args.first() {
        let jv = val.to_json();
        match serde_json::to_string_pretty(&jv) {
            Ok(s) => Ok(Value::String(s)),
            Err(e) => Err(format!(
                "JSON_stringify_pretty error: {}",
                filter_errors(e.to_string())
            )),
        }
    } else {
        Err("JSON_stringify_pretty expects a value".to_string())
    }
}

fn json_has_key(args: Vec<Value>) -> ResultValue {
    if args.len() < 2 {
        return Err("JSON_has_key expects object and key".to_string());
    }

    let obj = &args[0];
    let key = match &args[1] {
        Value::String(s) => s,
        _ => return Err("JSON_has_key expects key to be a string".to_string()),
    };

    match obj {
        Value::Object(map) => Ok(Value::Boolean(map.borrow().contains_key(key))),
        _ => Err("JSON_has_key expects first argument to be an object".to_string()),
    }
}

fn json_get(args: Vec<Value>) -> ResultValue {
    if args.len() < 2 {
        return Err("JSON_get expects object and key".to_string());
    }

    let obj = &args[0];
    let key = match &args[1] {
        Value::String(s) => s,
        _ => return Err("JSON_get expects key to be a string".to_string()),
    };

    match obj {
        Value::Object(map) => Ok(map.borrow().get(key).cloned().unwrap_or(Value::Nil)),
        _ => Err("JSON_get expects first argument to be an object".to_string()),
    }
}

fn json_keys(args: Vec<Value>) -> ResultValue {
    if let Some(obj) = args.first() {
        match obj {
            Value::Object(map) => {
                let keys: Vec<Value> = map
                    .borrow()
                    .keys()
                    .map(|k| Value::String(k.clone()))
                    .collect();
                Ok(Value::fixed_array(keys))
            }
            _ => Err("JSON_keys expects an object".to_string()),
        }
    } else {
        Err("JSON_keys expects an object".to_string())
    }
}

fn json_values(args: Vec<Value>) -> ResultValue {
    if let Some(obj) = args.first() {
        match obj {
            Value::Object(map) => {
                let values: Vec<Value> = map.borrow().values().cloned().collect();
                Ok(Value::fixed_array(values))
            }
            _ => Err("JSON_values expects an object".to_string()),
        }
    } else {
        Err("JSON_values expects an object".to_string())
    }
}

fn json_length(args: Vec<Value>) -> ResultValue {
    if let Some(val) = args.first() {
        match val {
            Value::Object(map) => Ok(Value::Number(map.borrow().len() as f64)),
            Value::FixedArray(arr) | Value::DynamicArray(arr) => {
                Ok(Value::Number(arr.borrow().len() as f64))
            }
            // Characters, not bytes (like "...".length())
            Value::String(s) => Ok(Value::Number(s.chars().count() as f64)),
            _ => Err("JSON_length expects an object, array, or string".to_string()),
        }
    } else {
        Err("JSON_length expects a value".to_string())
    }
}

fn json_type(args: Vec<Value>) -> ResultValue {
    if let Some(val) = args.first() {
        let type_name = match val {
            Value::Nil => "null",
            Value::Boolean(_) => "boolean",
            Value::Number(_) => "number",
            Value::String(_) => "string",
            Value::FixedArray(_) => "array",
            Value::DynamicArray(_) => "array",
            Value::Object(_) => "object",
            Value::Function(..) => "function",
            Value::NativeFunction(_) => "native",
            Value::Date(_) => "date",
            Value::Class { .. } => "class",
        };
        Ok(Value::String(type_name.to_string()))
    } else {
        Err("JSON_type expects a value".to_string())
    }
}
