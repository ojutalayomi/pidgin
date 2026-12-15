//! Build script:
//! - stamps the build time into the binary as `PIDGIN_BUILD_DATE` (shown by `pidgin --version`);
//! - embeds every `stdlib/*.pg` file (generated `$OUT_DIR/stdlib_modules.rs`) so standard
//!   library imports work wherever pidgin is installed.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (days, rem) = (secs / 86_400, secs % 86_400);
    let (year, month, day) = civil_from_days(days as i64);
    println!(
        "cargo:rustc-env=PIDGIN_BUILD_DATE={year:04}-{month:02}-{day:02} {:02}:{:02}:{:02} UTC",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    );
    // Restamp whenever the sources change.
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=Cargo.toml");

    embed_stdlib();
}

/// Write `STDLIB_MODULES: &[(&str, &str)]` = (file name, source) for each `stdlib/*.pg`.
fn embed_stdlib() {
    println!("cargo:rerun-if-changed=stdlib");
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let stdlib_dir = manifest_dir.join("stdlib");

    let mut files: Vec<PathBuf> = std::fs::read_dir(&stdlib_dir)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok().map(|e| e.path()))
                .filter(|path| path.extension().is_some_and(|ext| ext == "pg"))
                .collect()
        })
        .unwrap_or_default();
    files.sort();

    let mut code = String::from("pub static STDLIB_MODULES: &[(&str, &str)] = &[\n");
    for path in &files {
        println!("cargo:rerun-if-changed={}", path.display());
        let name = path.file_name().unwrap().to_string_lossy();
        code.push_str(&format!(
            "    ({name:?}, include_str!({:?})),\n",
            path.display().to_string()
        ));
    }
    code.push_str("];\n");

    let out = Path::new(&std::env::var("OUT_DIR").unwrap()).join("stdlib_modules.rs");
    std::fs::write(out, code).expect("failed to write stdlib_modules.rs");
}

/// Days since 1970-01-01 to (year, month, day), from Howard Hinnant's `civil_from_days`.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}
