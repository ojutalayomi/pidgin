//! Small native builtins used by the standard library modules: randomness, file checks
//! and a clock.

use crate::interpreter::Value;
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

thread_local! {
    /// xorshift64* state, seeded from the clock and process id. Not for security use.
    static RNG: Cell<u64> = Cell::new(seed());
}

fn seed() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    (nanos ^ (u64::from(std::process::id()) << 32)) | 1
}

/// A random float in [0, 1).
fn next_float() -> f64 {
    RNG.with(|state| {
        let mut x = state.get();
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        state.set(x);
        let bits = x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11; // 53 random bits
        bits as f64 / (1u64 << 53) as f64
    })
}

pub fn register(globals: &mut HashMap<String, Value>) {
    globals.insert(
        "random_float".to_string(),
        Value::NativeFunction(Arc::new(|args| {
            if !args.is_empty() {
                return Err("random_float does not take arguments".to_string());
            }
            Ok(Value::Number(next_float()))
        })),
    );
    globals.insert(
        "file_exists".to_string(),
        Value::NativeFunction(Arc::new(|args| match args.as_slice() {
            [Value::String(path)] => Ok(Value::Boolean(std::path::Path::new(path).exists())),
            _ => Err("file_exists expects (path: String)".to_string()),
        })),
    );
    globals.insert(
        "file_append".to_string(),
        Value::NativeFunction(Arc::new(|args| match args.as_slice() {
            [Value::String(path), Value::String(text)] => {
                use std::io::Write;
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
                    .and_then(|mut f| f.write_all(text.as_bytes()))
                    .map(|_| Value::Nil)
                    .map_err(|e| format!("file_append error: {e}"))
            }
            _ => Err("file_append expects (path: String, text: String)".to_string()),
        })),
    );
    globals.insert(
        "time_millis".to_string(),
        Value::NativeFunction(Arc::new(|args| {
            if !args.is_empty() {
                return Err("time_millis does not take arguments".to_string());
            }
            let millis = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis() as f64)
                .unwrap_or(0.0);
            Ok(Value::Number(millis))
        })),
    );
}

#[cfg(test)]
mod tests {
    use super::next_float;

    #[test]
    fn random_floats_are_in_range_and_vary() {
        let values: Vec<f64> = (0..1000).map(|_| next_float()).collect();
        assert!(values.iter().all(|v| (0.0..1.0).contains(v)));
        let mean = values.iter().sum::<f64>() / values.len() as f64;
        assert!((0.4..0.6).contains(&mean), "mean {mean}");
        assert!(values.windows(2).any(|w| w[0] != w[1]));
    }
}
