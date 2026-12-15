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

    None
}
