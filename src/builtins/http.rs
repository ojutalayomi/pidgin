use crate::interpreter::Value;
use std::collections::HashMap;
use std::sync::Arc;

type ResultValue = Result<Value, String>;

pub fn register(globals: &mut HashMap<String, Value>) {
    globals.insert(
        "http_get".to_string(),
        Value::NativeFunction(Arc::new(http_get)),
    );
    globals.insert(
        "http_status".to_string(),
        Value::NativeFunction(Arc::new(http_status)),
    );
    globals.insert(
        "http_get_json".to_string(),
        Value::NativeFunction(Arc::new(http_get_json)),
    );
}

fn require_url(args: &[Value], fn_name: &str) -> Result<String, String> {
    match args.first() {
        Some(Value::String(s)) => Ok(s.clone()),
        _ => Err(format!("{fn_name} expects (string url)")),
    }
}

fn http_get(args: Vec<Value>) -> ResultValue {
    let url = require_url(&args, "http_get")?;
    let resp = reqwest::blocking::get(url).map_err(|e| format!("http_get error: {e}"))?;
    let text = resp
        .text()
        .map_err(|e| format!("http_get error: failed to read body: {e}"))?;
    Ok(Value::String(text))
}

fn http_status(args: Vec<Value>) -> ResultValue {
    let url = require_url(&args, "http_status")?;
    let client = reqwest::blocking::Client::new();
    let resp = client
        .get(url)
        .send()
        .map_err(|e| format!("http_status error: {e}"))?;
    Ok(Value::Number(resp.status().as_u16() as f64))
}

fn http_get_json(args: Vec<Value>) -> ResultValue {
    let url = require_url(&args, "http_get_json")?;
    let resp = reqwest::blocking::get(url).map_err(|e| format!("http_get_json error: {e}"))?;
    let text = resp
        .text()
        .map_err(|e| format!("http_get_json error: failed to read body: {e}"))?;
    let jv = serde_json::from_str::<serde_json::Value>(&text)
        .map_err(|e| format!("http_get_json error: {e}"))?;
    Ok(Value::from_json(jv))
}
