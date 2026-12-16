//! Resolve `from foo.pg` module paths for imports (CLI, interpreter, type checker).
use std::env;
use std::path::{Path, PathBuf};

fn ensure_pg_extension(mut p: PathBuf) -> PathBuf {
    if p.extension().and_then(|s| s.to_str()) != Some("pg") {
        p.set_extension("pg");
    }
    p
}

/// Resolve a module specifier to an existing `.pg` file.
///
/// Resolution order:
/// 0. If `PIDGIN_IMPORT_ROOT` is set (e.g. LSP with a temp buffer file), try paths under that directory first.
/// 1. Beside the importing file (`importer_path`'s parent joined with the module path).
/// 2. Path as given (relative to process cwd or absolute).
/// 3. Under `stdlib/`, `examples/`, `tests/` by filename (repo layout).
/// 4. The standard library embedded in the binary (so `get { isMatch } from regex;` works
///    wherever pidgin is installed); it is written to a per-version cache directory.
pub fn resolve_module_file(importer_path: Option<&Path>, module_spec: &str) -> Option<PathBuf> {
    if let Ok(root) = env::var("PIDGIN_IMPORT_ROOT") {
        let root_path = PathBuf::from(root);
        if root_path.is_dir() {
            let j = root_path.join(module_spec);
            let j_pg = ensure_pg_extension(j.clone());
            if j_pg.exists() {
                return Some(j_pg);
            }
            if j.exists() {
                return Some(j);
            }
        }
    }

    let expanded = if let Some(stripped) = module_spec.strip_prefix('~') {
        env::var_os("HOME")
            .map(|h| PathBuf::from(h).join(stripped))
            .unwrap_or_else(|| PathBuf::from(module_spec))
    } else {
        PathBuf::from(module_spec)
    };

    let candidate = ensure_pg_extension(expanded.clone());

    if let Some(importer) = importer_path {
        if let Some(parent) = importer.parent() {
            let beside = parent.join(&candidate);
            if beside.exists() {
                return Some(beside);
            }
            let beside_raw = ensure_pg_extension(parent.join(module_spec));
            if beside_raw.exists() {
                return Some(beside_raw);
            }
        }
    }

    if candidate.exists() {
        return Some(candidate);
    }

    let file_name = candidate
        .file_name()
        .map(|s| s.to_owned())
        .unwrap_or_else(|| candidate.as_os_str().to_owned());

    for dir in ["stdlib", "examples", "tests"] {
        let alt = Path::new(dir).join(&file_name);
        if alt.exists() {
            return Some(alt);
        }
    }

    embedded_stdlib_module(&file_name.to_string_lossy())
}

include!(concat!(env!("OUT_DIR"), "/stdlib_modules.rs"));

/// Names of the standard library modules built into this binary (e.g. `regex.pg`).
pub fn stdlib_module_names() -> impl Iterator<Item = &'static str> {
    STDLIB_MODULES.iter().map(|(name, _)| *name)
}

/// If `file_name` is a built-in standard library module, materialize it in the cache
/// directory (`~/.pidgin/stdlib-<version>/`, or the temp directory) and return its path.
fn embedded_stdlib_module(file_name: &str) -> Option<PathBuf> {
    let (name, source) = STDLIB_MODULES.iter().find(|(name, _)| *name == file_name)?;
    // Prefer a durable home-directory cache (editors open these files for go-to-definition and
    // the OS may clear the temp directory); fall back to the temp directory.
    let dir_name = format!("stdlib-{}", env!("CARGO_PKG_VERSION"));
    let mut candidates = Vec::new();
    if let Some(home) = env::var_os("HOME").or_else(|| env::var_os("USERPROFILE")) {
        candidates.push(PathBuf::from(home).join(".pidgin").join(&dir_name));
    }
    candidates.push(env::temp_dir().join(format!("pidgin-{dir_name}")));
    candidates.into_iter().find_map(|dir| {
        // Write every module together, so the folder can be browsed as a whole.
        let requested = write_stdlib_file(&dir, name, source);
        for (other, other_source) in STDLIB_MODULES.iter().filter(|(n, _)| n != name) {
            write_stdlib_file(&dir, other, other_source);
        }
        requested
    })
}

fn write_stdlib_file(dir: &Path, name: &str, source: &str) -> Option<PathBuf> {
    let path = dir.join(name);
    let up_to_date = std::fs::read_to_string(&path).is_ok_and(|existing| existing == source);
    if !up_to_date {
        std::fs::create_dir_all(dir).ok()?;
        // Write then rename, so concurrent runs never read a half-written module.
        let staging = dir.join(format!(".{name}.{}", std::process::id()));
        std::fs::write(&staging, source).ok()?;
        std::fs::rename(&staging, &path).ok()?;
    }
    Some(path)
}
