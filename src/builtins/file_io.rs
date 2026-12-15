use crate::interpreter::Value;
use std::collections::HashMap;
use std::fs;
use std::sync::Arc;

// Register file I/O functions with the interpreter globals
pub fn register(globals: &mut HashMap<String, Value>) {
    globals.insert(
        "readFile".to_string(),
        Value::NativeFunction(Arc::new(|args| {
            if let Some(Value::String(path)) = args.first() {
                fs::read_to_string(path)
                    .map(Value::String)
                    .map_err(|e| format!("readFile error: {e}"))
            } else {
                Err("readFile expects a string path".to_string())
            }
        })),
    );
    globals.insert(
        "writeFile".to_string(),
        Value::NativeFunction(Arc::new(|args| {
            if let (Some(Value::String(path)), Some(Value::String(data))) =
                (args.first(), args.get(1))
            {
                fs::write(path, data)
                    .map(|_| Value::Nil)
                    .map_err(|e| format!("writeFile error: {e}"))
            } else {
                Err("writeFile expects (string path, string data)".to_string())
            }
        })),
    );
}

// Read file function - to be called from interpreter
pub fn read_file(path: &str) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("readFile error: {e}"))
}

// Write file function - to be called from interpreter
pub fn write_file(path: &str, data: &str) -> Result<(), String> {
    fs::write(path, data).map_err(|e| format!("writeFile error: {e}"))
}
