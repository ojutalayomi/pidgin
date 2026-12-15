//! Runs Pidgin programs end to end against the built `pidgin` binary, so `cargo test`
//! covers the language itself:
//! - every `tests/*.pg` via `scripts/run_pg_tests.sh` (which owns the pass/fail rules),
//!   with and without the static type checker;
//! - every `examples/*.pg`, which must run successfully.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const PIDGIN: &str = env!("CARGO_BIN_EXE_pidgin");

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[cfg(unix)]
fn run_pg_suite(type_check: bool) {
    let mut cmd = Command::new("bash");
    cmd.arg(repo_root().join("scripts/run_pg_tests.sh"))
        .current_dir(repo_root())
        .env("PIDGIN_TEST_BIN", PIDGIN)
        .stdin(Stdio::null());
    if type_check {
        cmd.env("RUN_PG_TESTS_TYPECHECK", "1");
    } else {
        cmd.env_remove("RUN_PG_TESTS_TYPECHECK");
    }
    let output = cmd.output().expect("failed to run scripts/run_pg_tests.sh");
    assert!(
        output.status.success(),
        "Pidgin test suite failed (type check: {type_check})\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
#[cfg(unix)]
fn pg_test_suite() {
    run_pg_suite(false);
}

#[test]
#[cfg(unix)]
fn pg_test_suite_with_type_checking() {
    run_pg_suite(true);
}

fn pg_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()))
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "pg"))
        .collect();
    files.sort();
    files
}

#[test]
fn examples_run_successfully() {
    let examples = pg_files(&repo_root().join("examples"));
    assert!(!examples.is_empty(), "no examples found");

    let failures: Vec<String> = examples
        .iter()
        .filter_map(|example| {
            let output = Command::new(PIDGIN)
                .arg(example)
                .current_dir(repo_root())
                .env("PIDGIN_NO_DOTENV", "1") // ignore any developer .env
                .env_remove("PIDGIN_TYPE_CHECK")
                .env_remove("PIDGIN_TYPE_CHECKER")
                .stdin(Stdio::null()) // examples that read input get EOF
                .output()
                .expect("failed to run pidgin");
            (!output.status.success()).then(|| {
                format!(
                    "{}:\n{}{}",
                    example.display(),
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr)
                )
            })
        })
        .collect();

    assert!(
        failures.is_empty(),
        "{} example(s) failed:\n\n{}",
        failures.len(),
        failures.join("\n")
    );
}
