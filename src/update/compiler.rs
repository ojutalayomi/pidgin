use std::path::{Path, PathBuf};
use std::process::Command;

const RELEASES_API: &str = "https://api.github.com/repos/ojutalayomi/pidgin/releases/latest";
const RELEASES_PAGE: &str = "https://github.com/ojutalayomi/pidgin/releases";

// Update the compiler to the latest version
pub fn update_compiler() -> Result<(), String> {
    println!("Pidgin Compiler Update");
    println!("=====================");

    let platform = detect_platform()?;
    println!("Detected platform: {platform}");

    let current_version = env!("CARGO_PKG_VERSION");
    println!("Current version: v{current_version}");

    println!("Checking for latest version...");
    let latest_tag = match get_latest_version() {
        Ok(tag) => tag,
        Err(e) => {
            println!("⚠️  Could not check for updates: {e}");
            println!("To get the latest version, please visit:");
            println!("{RELEASES_PAGE}");
            return Ok(());
        }
    };
    println!("Latest version: {latest_tag}");

    let current = parse_version(current_version)
        .ok_or_else(|| format!("Cannot parse current version '{current_version}'"))?;
    let latest = parse_version(&latest_tag)
        .ok_or_else(|| format!("Cannot parse latest release tag '{latest_tag}'"))?;

    if latest <= current {
        println!("✓ You already have the latest version!");
        return Ok(());
    }

    println!("Downloading update...");
    download_and_install_update(&latest_tag, platform)?;

    println!("✓ Update completed successfully!");
    println!("New version: {latest_tag}");
    Ok(())
}

fn detect_platform() -> Result<&'static str, String> {
    if cfg!(target_os = "windows") {
        Ok("windows-x86_64")
    } else if cfg!(target_os = "macos") {
        Ok(if cfg!(target_arch = "aarch64") {
            "macos-aarch64"
        } else {
            "macos-x86_64"
        })
    } else if cfg!(target_os = "linux") {
        Ok(if cfg!(target_arch = "aarch64") {
            "linux-aarch64"
        } else {
            "linux-x86_64"
        })
    } else {
        Err("Unsupported platform".to_string())
    }
}

/// Parse "v1.2.3" / "1.2.3" (ignoring any "-pre"/"+build" suffix) into a comparable tuple.
fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let core = text.trim().trim_start_matches('v');
    let core = core.split(['-', '+']).next()?;
    let mut parts = core.split('.').map(|p| p.parse::<u64>().ok());
    let version = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(version)
}

// Get the latest release tag from GitHub
fn get_latest_version() -> Result<String, String> {
    // -f: fail on HTTP errors (404, rate limiting) instead of returning the error body.
    let output = Command::new("curl")
        .args([
            "-fsSL",
            "-H",
            "Accept: application/vnd.github+json",
            RELEASES_API,
        ])
        .output()
        .map_err(|e| format!("Failed to execute curl: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "Failed to fetch the latest release: {}",
            stderr.trim()
        ));
    }

    let response: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("Invalid response from GitHub: {e}"))?;
    response
        .get("tag_name")
        .and_then(|tag| tag.as_str())
        .filter(|tag| !tag.is_empty())
        .map(str::to_string)
        .ok_or_else(|| "GitHub response did not include a release tag".to_string())
}

/// Removes the temporary download directory however the update ends.
struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

// Download, verify and install the update
fn download_and_install_update(version: &str, platform: &str) -> Result<(), String> {
    let download_url = format!(
        "https://github.com/ojutalayomi/pidgin/releases/download/{version}/pidgin-{platform}.zip"
    );

    let temp_dir =
        TempDir(std::env::temp_dir().join(format!("pidgin-update-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&temp_dir.0);
    std::fs::create_dir_all(&temp_dir.0)
        .map_err(|e| format!("Failed to create temp directory: {e}"))?;
    let zip_path = temp_dir.0.join("pidgin.zip");

    println!("Downloading from: {download_url}");
    let status = Command::new("curl")
        .args(["-fL", "-o"])
        .arg(&zip_path)
        .arg(&download_url)
        .status()
        .map_err(|e| format!("Failed to execute curl: {e}"))?;
    if !status.success() {
        return Err(format!(
            "Failed to download update (no {platform} build for {version}?)"
        ));
    }

    println!("Extracting update...");
    let status = Command::new("unzip")
        .arg("-q")
        .arg("-o")
        .arg(&zip_path)
        .arg("-d")
        .arg(&temp_dir.0)
        .status()
        .map_err(|e| format!("Failed to execute unzip: {e}"))?;
    if !status.success() {
        return Err("Failed to extract update".to_string());
    }

    let executable_name = if cfg!(target_os = "windows") {
        "pidgin.exe"
    } else {
        "pidgin"
    };
    let new_executable = temp_dir
        .0
        .join(format!("pidgin-{platform}"))
        .join(executable_name);
    if !new_executable.exists() {
        return Err("Executable not found in downloaded release".to_string());
    }
    make_executable(&new_executable)?;

    // Refuse to install a binary that is not the version it was released as; otherwise
    // every later `pidgin update` would download the same release again.
    verify_downloaded_version(&new_executable, version)?;

    let current_exe = std::env::current_exe()
        .and_then(std::fs::canonicalize) // replace the real file, not a symlink to it
        .map_err(|e| format!("Failed to get current executable path: {e}"))?;
    install_executable(&new_executable, &current_exe)
}

/// Run the downloaded binary's `--version` and check it reports `expected_tag`.
fn verify_downloaded_version(executable: &Path, expected_tag: &str) -> Result<(), String> {
    let output = Command::new(executable)
        .arg("--version")
        .output()
        .map_err(|e| format!("Failed to run downloaded executable: {e}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    // First line looks like "Pidgin Compiler v0.2.0"
    let reported = stdout
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().last())
        .unwrap_or("")
        .to_string();

    if parse_version(&reported).is_some() && parse_version(&reported) == parse_version(expected_tag)
    {
        Ok(())
    } else {
        Err(format!(
            "Release {expected_tag} contains a binary that reports version '{reported}'. \
             The release appears to be mispackaged, so nothing was installed. \
             Please report this at {RELEASES_PAGE}"
        ))
    }
}

fn make_executable(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("Failed to set executable permissions: {e}"))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

/// Replace `current_exe` with `new_exe`, keeping the old binary as `<name>.backup`.
///
/// The new binary is staged next to the current one and then renamed into place, so the
/// running executable is never overwritten in place (which can crash it, and on macOS
/// invalidates its code signature) and an interrupted update never leaves a partial file.
fn install_executable(new_exe: &Path, current_exe: &Path) -> Result<(), String> {
    let staged = current_exe.with_extension("new");
    let backup = current_exe.with_extension("backup");

    std::fs::copy(new_exe, &staged).map_err(|e| {
        format!(
            "Failed to write to {}: {e} (you may need to run the update with sudo)",
            staged.display()
        )
    })?;
    make_executable(&staged)?;

    let result = if cfg!(windows) {
        // Windows cannot replace a running executable, but it can rename it.
        let _ = std::fs::remove_file(&backup);
        std::fs::rename(current_exe, &backup).and_then(|_| std::fs::rename(&staged, current_exe))
    } else {
        std::fs::copy(current_exe, &backup).and_then(|_| std::fs::rename(&staged, current_exe))
    };

    result.map_err(|e| {
        let _ = std::fs::remove_file(&staged);
        format!("Failed to replace executable: {e}")
    })
}

#[cfg(test)]
mod tests {
    use super::{install_executable, parse_version};

    #[test]
    fn install_replaces_binary_and_keeps_backup() {
        let dir = std::env::temp_dir().join(format!("pidgin-install-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let current = dir.join("pidgin");
        let downloaded = dir.join("downloaded");
        std::fs::write(&current, "old binary").unwrap();
        std::fs::write(&downloaded, "new binary").unwrap();

        install_executable(&downloaded, &current).unwrap();

        assert_eq!(std::fs::read_to_string(&current).unwrap(), "new binary");
        assert_eq!(
            std::fs::read_to_string(current.with_extension("backup")).unwrap(),
            "old binary"
        );
        assert!(
            !current.with_extension("new").exists(),
            "staging file left behind"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&current).unwrap().permissions().mode();
            assert_eq!(mode & 0o111, 0o111, "installed binary is not executable");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn parses_versions_with_and_without_prefix() {
        assert_eq!(parse_version("v0.2.0"), Some((0, 2, 0)));
        assert_eq!(parse_version("0.1.20"), Some((0, 1, 20)));
        assert_eq!(parse_version("v1.2.3-beta.1"), Some((1, 2, 3)));
        assert_eq!(parse_version("nope"), None);
        assert_eq!(parse_version("1.2"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
    }

    #[test]
    fn compares_numerically_not_lexically() {
        assert!(parse_version("v0.1.20") > parse_version("v0.1.9"));
        assert!(parse_version("v0.2.0") > parse_version("v0.1.20"));
        assert!(parse_version("v0.1.20") < parse_version("v1.0.0"));
    }
}
