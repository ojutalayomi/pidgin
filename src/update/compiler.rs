use std::path::{Path, PathBuf};
use std::process::Command;

const API_BASE: &str = "https://api.github.com/repos/ojutalayomi/pidgin";
const RELEASES_PAGE: &str = "https://github.com/ojutalayomi/pidgin/releases";

// Update the compiler to the latest version
pub fn update_compiler() -> Result<(), String> {
    remove_leftover_binaries();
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

/// One published release, as listed by `pidgin versions`.
struct Release {
    tag: String,
    published: String, // YYYY-MM-DD
    prerelease: bool,
    has_platform_build: bool,
}

/// `pidgin versions`: list every published release, marking the installed and latest ones.
pub fn list_versions() -> Result<(), String> {
    let platform = detect_platform()?;
    let current = format!("v{}", env!("CARGO_PKG_VERSION"));
    let releases = fetch_releases(platform)?;
    if releases.is_empty() {
        println!("No releases found. See {RELEASES_PAGE}");
        return Ok(());
    }
    let latest = latest_stable(&releases).map(|r| r.tag.clone());

    println!("Available Pidgin versions ({platform}):");
    for release in &releases {
        let mut notes = Vec::new();
        if release.tag == current {
            notes.push("installed");
        }
        if latest.as_deref() == Some(release.tag.as_str()) {
            notes.push("latest");
        }
        if release.prerelease {
            notes.push("pre-release");
        }
        if !release.has_platform_build {
            notes.push("no build for this platform");
        }
        let marker = if release.tag == current { "*" } else { " " };
        let notes = if notes.is_empty() {
            String::new()
        } else {
            format!("  ({})", notes.join(", "))
        };
        println!("{marker} {:<10} {}{notes}", release.tag, release.published);
    }
    println!();
    println!(
        "Install one with: pidgin install <version>   (e.g. pidgin install {})",
        releases[0].tag
    );
    Ok(())
}

/// `pidgin install <version>`: install a specific release (newer or older than the current one).
pub fn install_version(requested: &str) -> Result<(), String> {
    remove_leftover_binaries();
    let platform = detect_platform()?;
    let tag = normalize_tag(requested)
        .ok_or_else(|| format!("'{requested}' is not a version (expected e.g. 0.2.1 or v0.2.1)"))?;
    let current = format!("v{}", env!("CARGO_PKG_VERSION"));

    if tag == current {
        println!("✓ Pidgin {tag} is already installed.");
        return Ok(());
    }

    println!("Installing Pidgin {tag} (currently {current}) for {platform}...");
    // Fails with a clear message when the release (or a build for this platform) is missing.
    let release = github_json(&format!("{API_BASE}/releases/tags/{tag}")).map_err(|e| {
        format!("Release {tag} not found ({e}). Run `pidgin versions` to see what is available.")
    })?;
    let has_build = parse_releases(std::slice::from_ref(&release), platform)
        .first()
        .is_some_and(|r| r.has_platform_build);
    if !has_build {
        return Err(format!(
            "Release {tag} has no {platform} build. Run `pidgin versions` to see which versions you can install."
        ));
    }

    download_and_install_update(&tag, platform)?;

    println!("✓ Installed Pidgin {tag}");
    if parse_version(&tag) < parse_version(&current) {
        println!("To return to the latest version later, run `pidgin update`.");
    }
    Ok(())
}

/// Accept "0.2.1", "v0.2.1" or "V0.2.1" and return the canonical tag "v0.2.1".
fn normalize_tag(text: &str) -> Option<String> {
    let (major, minor, patch) = parse_version(text.trim().trim_start_matches(['v', 'V']))?;
    Some(format!("v{major}.{minor}.{patch}"))
}

fn latest_stable(releases: &[Release]) -> Option<&Release> {
    releases
        .iter()
        .filter(|r| !r.prerelease)
        .max_by_key(|r| parse_version(&r.tag))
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

/// HTTP client for GitHub (built in, so updating needs no curl/unzip, including on Windows).
fn http_client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        // GitHub's API rejects requests without a User-Agent.
        .user_agent(concat!("pidgin/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|e| format!("Failed to start HTTP client: {e}"))
}

/// GET `url` and return the body, failing on HTTP errors (404, rate limiting, ...).
fn http_get(url: &str, accept: &str) -> Result<Vec<u8>, String> {
    let response = http_client()?
        .get(url)
        .header("Accept", accept)
        .send()
        .map_err(|e| format!("request to {url} failed: {e}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("request to {url} failed: HTTP {status}"));
    }
    response
        .bytes()
        .map(|b| b.to_vec())
        .map_err(|e| format!("failed to read response from {url}: {e}"))
}

/// GET a GitHub API URL and parse the JSON body.
fn github_json(url: &str) -> Result<serde_json::Value, String> {
    let body = http_get(url, "application/vnd.github+json")?;
    serde_json::from_slice(&body).map_err(|e| format!("Invalid response from GitHub: {e}"))
}

// Get the latest release tag from GitHub
fn get_latest_version() -> Result<String, String> {
    github_json(&format!("{API_BASE}/releases/latest"))?
        .get("tag_name")
        .and_then(|tag| tag.as_str())
        .filter(|tag| !tag.is_empty())
        .map(str::to_string)
        .ok_or_else(|| "GitHub response did not include a release tag".to_string())
}

/// All published (non-draft) releases with a semver tag, newest version first.
fn fetch_releases(platform: &str) -> Result<Vec<Release>, String> {
    let body = github_json(&format!("{API_BASE}/releases?per_page=100"))?;
    let items = body
        .as_array()
        .ok_or_else(|| "Unexpected response from GitHub (expected a list)".to_string())?;
    Ok(parse_releases(items, platform))
}

fn parse_releases(items: &[serde_json::Value], platform: &str) -> Vec<Release> {
    let asset_name = format!("pidgin-{platform}.zip");
    let mut releases: Vec<Release> = items
        .iter()
        .filter(|r| !r["draft"].as_bool().unwrap_or(false))
        .filter_map(|r| {
            let tag = r["tag_name"].as_str()?.to_string();
            parse_version(&tag)?;
            Some(Release {
                published: r["published_at"]
                    .as_str()
                    .unwrap_or("")
                    .chars()
                    .take(10)
                    .collect(),
                prerelease: r["prerelease"].as_bool().unwrap_or(false),
                has_platform_build: r["assets"].as_array().is_some_and(|assets| {
                    assets
                        .iter()
                        .any(|a| a["name"].as_str() == Some(asset_name.as_str()))
                }),
                tag,
            })
        })
        .collect();
    releases.sort_by_key(|r| std::cmp::Reverse(parse_version(&r.tag)));
    releases
}

/// Removes the temporary download directory however the update ends.
struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn executable_name() -> &'static str {
    if cfg!(windows) {
        "pidgin.exe"
    } else {
        "pidgin"
    }
}

/// Extract `pidgin-<platform>/<executable>` from a release zip. Only that one entry is
/// read, into memory, so the archive's other paths are never written anywhere.
fn extract_executable(zip_bytes: &[u8], platform: &str) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let wanted = format!("pidgin-{platform}/{}", executable_name());
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip_bytes))
        .map_err(|e| format!("Downloaded file is not a valid zip archive: {e}"))?;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Failed to read the release archive: {e}"))?;
        // Archives made on Windows may use `\` as the separator.
        let Ok(name) = entry.name() else {
            continue; // undecodable name: not the entry we want
        };
        if name.replace('\\', "/") == wanted {
            let mut bytes = Vec::with_capacity(entry.size() as usize);
            entry
                .read_to_end(&mut bytes)
                .map_err(|e| format!("Failed to extract {wanted}: {e}"))?;
            return Ok(bytes);
        }
    }
    Err(format!("{wanted} not found in the downloaded release"))
}

// Download, verify and install the update
fn download_and_install_update(version: &str, platform: &str) -> Result<(), String> {
    let download_url = format!(
        "https://github.com/ojutalayomi/pidgin/releases/download/{version}/pidgin-{platform}.zip"
    );
    println!("Downloading from: {download_url}");
    let zip_bytes = http_get(&download_url, "application/octet-stream").map_err(|e| {
        format!("Failed to download update (no {platform} build for {version}?): {e}")
    })?;
    println!(
        "Downloaded {:.1} MB. Extracting update...",
        zip_bytes.len() as f64 / 1_048_576.0
    );
    let executable = extract_executable(&zip_bytes, platform)?;

    let temp_dir =
        TempDir(std::env::temp_dir().join(format!("pidgin-update-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&temp_dir.0);
    std::fs::create_dir_all(&temp_dir.0)
        .map_err(|e| format!("Failed to create temp directory: {e}"))?;
    let new_executable = temp_dir.0.join(executable_name());
    std::fs::write(&new_executable, executable)
        .map_err(|e| format!("Failed to write the downloaded executable: {e}"))?;
    make_executable(&new_executable)?;

    // Refuse to install a binary that is not the version it was released as; otherwise
    // every later `pidgin update` would download the same release again.
    verify_downloaded_version(&new_executable, version)?;

    let current_exe = std::env::current_exe()
        .and_then(std::fs::canonicalize) // replace the real file, not a symlink to it
        .map_err(|e| format!("Failed to get current executable path: {e}"))?;
    install_executable(&new_executable, &current_exe)
}

/// Delete a previous Windows update's `pidgin.old` (a running .exe cannot be deleted, so
/// the update that replaced it leaves it behind) and any `.backup` from older updaters.
pub fn remove_leftover_binaries() {
    if let Ok(exe) = std::env::current_exe().and_then(std::fs::canonicalize) {
        let _ = std::fs::remove_file(exe.with_extension("old"));
        let _ = std::fs::remove_file(exe.with_extension("backup"));
    }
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

/// Replace `current_exe` with `new_exe` (already verified), leaving no backup behind.
///
/// The new binary is staged next to the current one and then renamed into place, so the
/// running executable is never overwritten in place (which can crash it, and on macOS
/// invalidates its code signature) and an interrupted update never leaves a partial file.
/// Windows cannot replace a running .exe, so there the old one is renamed to `.old` and
/// removed by the next update.
fn install_executable(new_exe: &Path, current_exe: &Path) -> Result<(), String> {
    let staged = current_exe.with_extension("new");

    std::fs::copy(new_exe, &staged).map_err(|e| {
        format!(
            "Failed to write to {}: {e} (you may need to run the update with sudo)",
            staged.display()
        )
    })?;
    make_executable(&staged)?;

    let result = if cfg!(windows) {
        let old = current_exe.with_extension("old");
        let _ = std::fs::remove_file(&old);
        std::fs::rename(current_exe, &old).and_then(|_| {
            std::fs::rename(&staged, current_exe).inspect_err(|_| {
                let _ = std::fs::rename(&old, current_exe); // put the old one back
            })
        })
    } else {
        std::fs::rename(&staged, current_exe)
    };

    result.map_err(|e| {
        let _ = std::fs::remove_file(&staged);
        format!("Failed to replace executable: {e}")
    })
}

#[cfg(test)]
mod tests {
    use super::{
        executable_name, extract_executable, install_executable, normalize_tag, parse_releases,
        parse_version,
    };

    fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        use std::io::Write;
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, data) in entries {
            writer
                .start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn extracts_only_the_executable_from_a_release_zip() {
        let exe = executable_name();
        let zip = make_zip(&[
            ("pidgin-linux-x86_64/README.md", b"readme"),
            (&format!("pidgin-linux-x86_64/{exe}"), b"binary bytes"),
            ("../../evil", b"never written"),
        ]);
        assert_eq!(
            extract_executable(&zip, "linux-x86_64").unwrap(),
            b"binary bytes"
        );
        // Windows-made archives may use backslashes
        let zip = make_zip(&[(&format!("pidgin-windows-x86_64\\{exe}"), b"win")]);
        assert_eq!(extract_executable(&zip, "windows-x86_64").unwrap(), b"win");
        assert!(extract_executable(&zip, "linux-x86_64").is_err());
        assert!(extract_executable(b"not a zip", "linux-x86_64").is_err());
    }

    #[test]
    fn install_replaces_binary_without_leaving_a_backup() {
        let dir = std::env::temp_dir().join(format!("pidgin-install-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let current = dir.join("pidgin");
        let downloaded = dir.join("downloaded");
        std::fs::write(&current, "old binary").unwrap();
        std::fs::write(&downloaded, "new binary").unwrap();

        install_executable(&downloaded, &current).unwrap();

        assert_eq!(std::fs::read_to_string(&current).unwrap(), "new binary");
        assert!(
            !current.with_extension("backup").exists(),
            "backup left behind"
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
    fn normalizes_requested_versions() {
        assert_eq!(normalize_tag("0.2.1").as_deref(), Some("v0.2.1"));
        assert_eq!(normalize_tag("v0.2.1").as_deref(), Some("v0.2.1"));
        assert_eq!(normalize_tag(" V1.0.0 ").as_deref(), Some("v1.0.0"));
        assert_eq!(normalize_tag("latest"), None);
        assert_eq!(normalize_tag("1.2"), None);
    }

    #[test]
    fn parses_release_list() {
        let json = serde_json::json!([
            {"tag_name": "v0.1.9", "published_at": "2025-07-20T10:00:00Z", "prerelease": false,
             "draft": false, "assets": [{"name": "pidgin-macos-x86_64.zip"}]},
            {"tag_name": "v0.2.1", "published_at": "2026-12-15T13:17:35Z", "prerelease": false,
             "draft": false, "assets": [{"name": "pidgin-linux-x86_64.zip"}]},
            {"tag_name": "v0.1.20", "published_at": "2025-07-21T02:25:30Z", "prerelease": true,
             "draft": false, "assets": []},
            {"tag_name": "v9.9.9", "draft": true, "assets": []},
            {"tag_name": "nightly", "draft": false, "assets": []}
        ]);
        let releases = parse_releases(json.as_array().unwrap(), "macos-x86_64");
        let tags: Vec<&str> = releases.iter().map(|r| r.tag.as_str()).collect();
        assert_eq!(tags, ["v0.2.1", "v0.1.20", "v0.1.9"]); // drafts/non-semver dropped, newest first
        assert_eq!(releases[0].published, "2026-12-15");
        assert!(!releases[0].has_platform_build);
        assert!(releases[1].prerelease);
        assert!(releases[2].has_platform_build);
    }

    #[test]
    fn compares_numerically_not_lexically() {
        assert!(parse_version("v0.1.20") > parse_version("v0.1.9"));
        assert!(parse_version("v0.2.0") > parse_version("v0.1.20"));
        assert!(parse_version("v0.1.20") < parse_version("v1.0.0"));
    }
}
