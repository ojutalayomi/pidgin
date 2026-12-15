//! End-to-end tests of the `pidgin` binary: the REPL (driven through piped stdin) and
//! `.env` / environment-variable support.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const PIDGIN: &str = env!("CARGO_BIN_EXE_pidgin");

/// A fresh scratch directory for one test, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("pidgin-cli-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    fn write(&self, relative: &str, contents: &str) -> PathBuf {
        let path = self.0.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, contents).unwrap();
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A `pidgin` command isolated from the developer's environment.
fn pidgin(cwd: &Path) -> Command {
    let mut cmd = Command::new(PIDGIN);
    cmd.current_dir(cwd)
        .env("HOME", cwd) // REPL history goes to the scratch dir
        .env_remove("PIDGIN_NO_DOTENV")
        .env_remove("PIDGIN_TYPE_CHECK")
        .env_remove("PIDGIN_TYPE_CHECKER");
    cmd
}

fn run_repl(cwd: &Path, input: &str) -> Output {
    let mut child = pidgin(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to start pidgin");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn repl_echoes_values_and_keeps_state() {
    let dir = Scratch::new("repl-state");
    let out = run_repl(
        &dir.0,
        "let x = 10\n\
         x * 2\n\
         \"hi\"\n\
         function add(a: Integer, b: Integer) {\n\
           return a + b;\n\
         }\n\
         add(x, 5)\n\
         x = 99\n\
         let items = {1, \"two\", 3.5}\n\
         items[1].toUpper()\n\
         :type items[2]\n\
         :vars\n",
    );
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "stderr: {}", text(&out.stderr));
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        lines[..5],
        ["20", "\"hi\"", "15", "\"TWO\"", "Float"],
        "stdout:\n{stdout}"
    );
    assert!(stdout.contains("x: Integer = 99"), "stdout:\n{stdout}");
    assert!(stdout.contains("add: function(a, b)"), "stdout:\n{stdout}");
    assert!(
        dir.0.join(".pidgin_history").exists(),
        "history file not written"
    );
}

#[test]
fn repl_reports_errors_and_continues() {
    let dir = Scratch::new("repl-errors");
    let out = run_repl(
        &dir.0,
        "nope + 1\n\
         :bogus\n\
         let broken = (1 +\n\
         \n\
         printLn \"still running\";\n\
         :quit\n\
         printLn \"not reached\";\n",
    );
    let stdout = text(&out.stdout);
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("Undefined variable 'nope'"),
        "stderr:\n{stderr}"
    );
    assert!(
        stderr.contains("Unknown command ':bogus'"),
        "stderr:\n{stderr}"
    );
    assert!(stderr.contains("Expect expression"), "stderr:\n{stderr}");
    assert!(stdout.contains("still running"), "stdout:\n{stdout}");
    assert!(!stdout.contains("not reached"), "stdout:\n{stdout}");
}

#[test]
fn repl_load_and_reset() {
    let dir = Scratch::new("repl-load");
    dir.write(
        "lib.pg",
        "let base = 7;\nfunction triple(n: Integer) { return n * 3; }\n",
    );
    let out = run_repl(&dir.0, ":load lib.pg\ntriple(base)\n:reset\n:vars\n");
    let stdout = text(&out.stdout);
    assert!(stdout.contains("Loaded lib.pg"), "stdout:\n{stdout}");
    assert!(stdout.contains("\n21\n"), "stdout:\n{stdout}");
    assert!(
        stdout.contains("(no variables defined)"),
        "stdout:\n{stdout}"
    );
}

#[test]
fn dotenv_files_are_loaded_with_correct_priority() {
    let dir = Scratch::new("dotenv");
    dir.write(
        "app/.env",
        "# config\nGREETING=\"Hello from .env\"\nSHARED=script-dir\nexport PORT_X=8080\n",
    );
    dir.write("work/.env", "SHARED=working-dir\nWORK_ONLY=yes\n");
    dir.write(
        "app/main.pg",
        "printLn getEnv(\"GREETING\");\n\
         printLn getEnv(\"SHARED\");\n\
         printLn getEnv(\"WORK_ONLY\");\n\
         printLn getEnv(\"PORT_X\");\n\
         printLn getEnv(\"PIDGIN_TEST_MISSING\");\n\
         printLn getEnv(\"PIDGIN_TEST_MISSING\", \"fallback\");\n\
         setEnv(\"MADE_HERE\", 42);\n\
         printLn getEnv(\"MADE_HERE\");\n\
         printLn envVars().has(\"GREETING\");\n",
    );
    let work = dir.0.join("work");

    let out = pidgin(&work).arg("../app/main.pg").output().unwrap();
    assert!(out.status.success(), "stderr: {}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout).lines().collect::<Vec<_>>(),
        [
            "Hello from .env",
            "script-dir",
            "yes",
            "8080",
            "nil",
            "fallback",
            "42",
            "true"
        ]
    );

    // A variable already in the environment wins over .env
    let out = pidgin(&work)
        .arg("../app/main.pg")
        .env("GREETING", "from the shell")
        .output()
        .unwrap();
    assert_eq!(text(&out.stdout).lines().next(), Some("from the shell"));

    // PIDGIN_NO_DOTENV=1 disables loading
    let out = pidgin(&work)
        .arg("../app/main.pg")
        .env("PIDGIN_NO_DOTENV", "1")
        .output()
        .unwrap();
    assert_eq!(text(&out.stdout).lines().next(), Some("nil"));
}

#[test]
fn dotenv_can_enable_type_checking() {
    let dir = Scratch::new("dotenv-typecheck");
    // Runs fine at runtime, but the type checker rejects mixed fixed arrays.
    dir.write("main.pg", "let mixed = [1, \"two\"];\nprintLn \"ran\";\n");

    let out = pidgin(&dir.0).arg("main.pg").output().unwrap();
    assert!(out.status.success(), "without type checking it should run");

    for setting in ["PIDGIN_TYPE_CHECK=1", "PIDGIN_TYPE_CHECKER=true"] {
        dir.write(".env", &format!("{setting}\n"));
        let out = pidgin(&dir.0).arg("main.pg").output().unwrap();
        assert!(
            !out.status.success(),
            "{setting} in .env should enable type checking"
        );
        assert!(text(&out.stderr).contains("Type Error"), "{setting}");
    }

    dir.write(".env", "PIDGIN_TYPE_CHECK=0\n");
    let out = pidgin(&dir.0).arg("main.pg").output().unwrap();
    assert!(
        out.status.success(),
        "PIDGIN_TYPE_CHECK=0 should leave it off"
    );
}

#[test]
fn malformed_dotenv_is_an_error() {
    let dir = Scratch::new("dotenv-bad");
    dir.write(".env", "this is not valid\n");
    dir.write("main.pg", "printLn \"hi\";\n");
    let out = pidgin(&dir.0).arg("main.pg").output().unwrap();
    assert!(!out.status.success());
    assert!(
        text(&out.stderr).contains("line 1: expected KEY=VALUE"),
        "stderr: {}",
        text(&out.stderr)
    );
}

#[test]
fn stdlib_imports_work_outside_the_repository() {
    // A directory with no stdlib/ folder: the embedded standard library must be used.
    let dir = Scratch::new("stdlib");
    dir.write(
        "main.pg",
        "get { isMatch, findAll } from regex;\n\
         printLn \"{}\", isMatch(\"a+\", \"caa\");\n\
         printLn \"{}\", findAll(\"[0-9]+\", \"x1y22\");\n",
    );
    let out = pidgin(&dir.0).arg("main.pg").output().unwrap();
    assert!(out.status.success(), "stderr: {}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout).lines().collect::<Vec<_>>(),
        ["true", "[1, 22]"]
    );
}

#[test]
fn fmt_reindents_and_check_reports() {
    let dir = Scratch::new("fmt");
    let file = dir.write("a.pg", "function f() {\nreturn 1;\n}\n");
    let check = pidgin(&dir.0).args(["fmt", "--check"]).output().unwrap();
    assert!(!check.status.success());
    assert!(String::from_utf8_lossy(&check.stdout).contains("Would reformat"));
    let run = pidgin(&dir.0).arg("fmt").output().unwrap();
    assert!(run.status.success());
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "function f() {\n    return 1;\n}\n"
    );
    assert!(pidgin(&dir.0)
        .args(["fmt", "--check"])
        .output()
        .unwrap()
        .status
        .success());
}

#[test]
fn test_command_runs_test_files() {
    let dir = Scratch::new("testcmd");
    dir.write("tests/ok_test.pg", "assertEqual(1 + 1, 2);\n");
    let ok = pidgin(&dir.0).arg("test").output().unwrap();
    assert!(
        ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ok.stdout)
    );
    dir.write("tests/bad_test.pg", "assertEqual(1, 2, \"nope\");\n");
    let bad = pidgin(&dir.0).arg("test").output().unwrap();
    assert!(!bad.status.success());
}
