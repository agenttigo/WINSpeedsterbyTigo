use sha2::{Digest, Sha256};
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::Duration;
use ws_types::{AppUpdateInfo, DownloadedUpdateInfo};

const REPO_API_BASE: &str = "https://api.github.com/repos/agenttigo/WINSpeedsterbyTigo";
const ALLOWED_RELEASE_PREFIX: &str =
    "https://github.com/agenttigo/WINSpeedsterbyTigo/releases/";
const ALLOWED_ASSET_HOSTS: &[&str] = &[
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];
const MAX_JSON_BYTES: u64 = 512 * 1024;
const MAX_CHECKSUM_BYTES: u64 = 64 * 1024;
const MAX_INSTALLER_BYTES: u64 = 150 * 1024 * 1024;
const MAX_DOWNLOAD_SECS: u64 = 180;

pub fn is_valid_semver(raw: &str) -> bool {
    let trimmed = raw.trim().trim_start_matches('v');
    if trimmed.is_empty() || trimmed.len() > 24 {
        return false;
    }
    let parts: Vec<&str> = trimmed.split('.').collect();
    if parts.len() != 3 {
        return false;
    }
    parts
        .iter()
        .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches('v');
    let mut parts = trimmed.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(c), Some(l)) => l > c,
        _ => false,
    }
}

fn has_disallowed_url_path_chars(url: &str) -> bool {
    if url.contains('\\') || url.contains('#') {
        return true;
    }
    // Check traversal and encoded separators only in the path segment so signed SAS MIME types (e.g. %2F) remain valid.
    let path_lower = url.split('?').next().unwrap_or(url).to_ascii_lowercase();
    path_lower.contains("..")
        || path_lower.contains("%2e")
        || path_lower.contains("%2f")
        || path_lower.contains("%5c")
}

pub fn is_allowed_release_url(url: &str) -> bool {
    let t = url.trim();
    if t.is_empty() || t.len() > 1024 || t.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return false;
    }
    if t.contains('@') || has_disallowed_url_path_chars(t) {
        return false;
    }
    t.starts_with(ALLOWED_RELEASE_PREFIX)
}

pub fn is_allowed_download_url(url: &str) -> bool {
    let t = url.trim();
    if !t.starts_with("https://")
        || t.len() > 2048
        || t.chars().any(|c| c.is_control() || c.is_whitespace())
        || has_disallowed_url_path_chars(t)
    {
        return false;
    }
    let rest = &t["https://".len()..];
    let authority = rest.split(['/', '?']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') || authority.contains(':') {
        return false;
    }
    let host = authority.to_ascii_lowercase();
    if host == "github.com" {
        return t.starts_with(ALLOWED_RELEASE_PREFIX);
    }
    ALLOWED_ASSET_HOSTS.contains(&host.as_str())
}

pub fn parse_sha256_manifest(manifest: &str, filename: &str) -> Option<String> {
    let target = filename.trim().to_ascii_lowercase();
    for line in manifest.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.splitn(2, |c: char| c.is_whitespace());
        let hash = parts.next()?.trim();
        let name_raw = parts.next()?.trim().trim_start_matches('*');
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let base = name_raw
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(name_raw)
            .to_ascii_lowercase();
        if base == target {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn build_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(30))
        .redirects(0)
        .build()
}

fn get_with_strict_redirects(agent: &ureq::Agent, initial_url: &str) -> Result<ureq::Response, String> {
    let mut url = initial_url.to_string();
    for _ in 0..4 {
        let is_api_url = url.starts_with("https://api.github.com/repos/agenttigo/WINSpeedsterbyTigo/")
            && !has_disallowed_url_path_chars(&url);
        if !is_api_url && !is_allowed_download_url(&url) {
            return Err("Refusing unexpected update URL or redirect target.".to_string());
        }
        let mut req = agent.get(&url).set("User-Agent", "WINSpeedster-Updater");
        if is_api_url {
            req = req.set("Accept", "application/vnd.github+json");
        }
        let resp = req.call();
        match resp {
            Ok(r) => {
                let status = r.status();
                if matches!(status, 301 | 302 | 303 | 307 | 308) {
                    let loc = r
                        .header("location")
                        .ok_or_else(|| "Redirect missing Location header.".to_string())?;
                    if !is_allowed_download_url(loc) {
                        return Err("Update redirect points to an untrusted host.".to_string());
                    }
                    url = loc.to_string();
                    continue;
                }
                if !(200..300).contains(&status) {
                    return Err(format!("GitHub returned HTTP {status} while fetching update."));
                }
                return Ok(r);
            }
            Err(ureq::Error::Status(_code @ (301 | 302 | 303 | 307 | 308), r)) => {
                let loc = r
                    .header("location")
                    .ok_or_else(|| "Redirect missing Location header.".to_string())?;
                if !is_allowed_download_url(loc) {
                    return Err("Update redirect points to an untrusted host.".to_string());
                }
                url = loc.to_string();
            }
            Err(ureq::Error::Status(404, _)) => {
                return Err("No published release was found on GitHub.".to_string());
            }
            Err(ureq::Error::Status(code, _)) => {
                return Err(format!("GitHub returned HTTP {code} while checking updates."));
            }
            Err(ureq::Error::Transport(_)) => {
                return Err("Network error while checking updates.".to_string());
            }
        }
    }
    Err("Too many redirects while fetching update.".to_string())
}

fn fetch_release_json(url: &str) -> Result<serde_json::Value, String> {
    let agent = build_agent();
    let resp = get_with_strict_redirects(&agent, url)?;
    let mut buf = String::new();
    resp.into_reader()
        .take(MAX_JSON_BYTES)
        .read_to_string(&mut buf)
        .map_err(|e| format!("Failed to read GitHub release response: {e}"))?;
    serde_json::from_str(&buf).map_err(|_| "Malformed GitHub release metadata.".to_string())
}

fn extract_release_assets(
    json: &serde_json::Value,
    expected_version: &str,
) -> (Option<(String, String)>, Option<String>) {
    let expected_installer = format!("WINSpeedster_{expected_version}_x64-setup.exe");
    let mut installer: Option<(String, String)> = None;
    let mut checksums: Option<String> = None;
    if let Some(assets) = json.get("assets").and_then(|v| v.as_array()) {
        for a in assets {
            let name = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let url = a
                .get("browser_download_url")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if !is_allowed_download_url(url) {
                continue;
            }
            if name.eq_ignore_ascii_case("SHA256SUMS.txt") && checksums.is_none() {
                checksums = Some(url.to_string());
            } else if name.eq_ignore_ascii_case(&expected_installer) && installer.is_none() {
                installer = Some((name.to_string(), url.to_string()));
            }
        }
    }
    (installer, checksums)
}

pub fn check_for_update(current_version: &str) -> Result<AppUpdateInfo, String> {
    let url = format!("{REPO_API_BASE}/releases/latest");
    let json = fetch_release_json(&url)?;
    let tag = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let latest_version = tag.trim_start_matches('v').to_string();
    if !is_valid_semver(&latest_version) {
        return Err("Latest release tag is not a valid semantic version.".to_string());
    }
    let release_url = json
        .get("html_url")
        .and_then(|v| v.as_str())
        .filter(|u| is_allowed_release_url(u))
        .unwrap_or("https://github.com/agenttigo/WINSpeedsterbyTigo/releases")
        .to_string();
    let release_notes = json
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .chars()
        .take(4000)
        .collect::<String>();
    let published_at = json
        .get("published_at")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let (installer, checksums_url) = extract_release_assets(&json, &latest_version);
    let (installer_name, installer_url) = match installer {
        Some((n, u)) => (Some(n), Some(u)),
        None => (None, None),
    };

    Ok(AppUpdateInfo {
        current_version: current_version.to_string(),
        update_available: is_newer_version(current_version, &latest_version),
        latest_version,
        release_url,
        installer_name,
        installer_url,
        checksums_url,
        release_notes,
        published_at,
        is_mock: false,
    })
}

pub fn download_and_verify_update(
    current_version: &str,
    expected_version: &str,
    launch: bool,
) -> Result<DownloadedUpdateInfo, String> {
    let clean_ver = expected_version.trim().trim_start_matches('v');
    if !is_valid_semver(clean_ver) {
        return Err("Invalid update version string.".to_string());
    }
    if !is_newer_version(current_version, clean_ver) {
        return Err(
            "Refusing to download a version that is not newer than the installed build."
                .to_string(),
        );
    }
    let meta_url = format!("{REPO_API_BASE}/releases/tags/v{clean_ver}");
    let json = fetch_release_json(&meta_url)?;
    if json.get("draft").and_then(|v| v.as_bool()).unwrap_or(false)
        || json.get("prerelease").and_then(|v| v.as_bool()).unwrap_or(false)
    {
        return Err("Refusing to install draft or prerelease builds.".to_string());
    }
    let tag = json.get("tag_name").and_then(|v| v.as_str()).unwrap_or("").trim();
    if tag != format!("v{clean_ver}") {
        return Err("Release tag mismatch.".to_string());
    }
    let (installer, checksums_url) = extract_release_assets(&json, clean_ver);
    let (installer_name, installer_url) =
        installer.ok_or_else(|| "Installer asset missing from release.".to_string())?;
    let checksums_url =
        checksums_url.ok_or_else(|| "SHA256SUMS.txt is missing from release.".to_string())?;

    // Strict filename guard: single safe basename ending in .exe
    if installer_name.contains('/')
        || installer_name.contains('\\')
        || installer_name.contains("..")
        || !installer_name.to_ascii_lowercase().ends_with(".exe")
    {
        return Err("Invalid installer filename in release metadata.".to_string());
    }

    let agent = build_agent();
    let cs_resp = get_with_strict_redirects(&agent, &checksums_url)?;
    let mut cs_text = String::new();
    cs_resp
        .into_reader()
        .take(MAX_CHECKSUM_BYTES)
        .read_to_string(&mut cs_text)
        .map_err(|e| format!("Failed to read SHA256SUMS.txt: {e}"))?;
    let expected_hash = parse_sha256_manifest(&cs_text, &installer_name)
        .ok_or_else(|| "Installer hash not found in SHA256SUMS.txt.".to_string())?;

    // Create a unique fresh staging directory per download (prevents predictable path & DLL planting)
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let update_dir: PathBuf =
        std::env::temp_dir().join(format!("WINSpeedsterUpdate-{}-{nonce}", std::process::id()));
    fs::create_dir(&update_dir)
        .map_err(|e| format!("Failed to create isolated update directory: {e}"))?;

    let final_path = update_dir.join(&installer_name);
    let mut write_opts = OpenOptions::new();
    write_opts.write(true).create_new(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Exclusive write handle while streaming; closed before reopening read-only for launch.
        write_opts.share_mode(0);
    }
    let mut write_file = write_opts.open(&final_path).map_err(|e| {
        let _ = fs::remove_dir_all(&update_dir);
        format!("Failed to create staging installer file: {e}")
    })?;

    let result = (|| -> Result<DownloadedUpdateInfo, String> {
        let inst_resp = get_with_strict_redirects(&agent, &installer_url)?;
        let mut reader = inst_resp.into_reader().take(MAX_INSTALLER_BYTES + 1);
        let mut buf = [0u8; 65_536];
        let mut total_written: u64 = 0;
        let dl_start = std::time::Instant::now();
        loop {
            if dl_start.elapsed().as_secs() > MAX_DOWNLOAD_SECS {
                drop(write_file);
                return Err("Update download exceeded the maximum allowed duration.".to_string());
            }
            let n = reader
                .read(&mut buf)
                .map_err(|e| format!("Failed while downloading update: {e}"))?;
            if n == 0 {
                break;
            }
            total_written = total_written.saturating_add(n as u64);
            if total_written > MAX_INSTALLER_BYTES {
                return Err("Downloaded installer exceeds maximum allowed size.".to_string());
            }
            write_file
                .write_all(&buf[..n])
                .map_err(|e| format!("Failed to write update file: {e}"))?;
        }
        write_file
            .flush()
            .map_err(|e| format!("Failed to flush update file: {e}"))?;
        // Release the write handle before hashing and launching so CreateProcessW avoids ERROR_SHARING_VIOLATION.
        drop(write_file);

        let mut read_file = {
            let mut last_err = None;
            let mut opened = None;
            for attempt in 0..3u32 {
                let mut read_opts = OpenOptions::new();
                read_opts.read(true);
                #[cfg(windows)]
                {
                    use std::os::windows::fs::OpenOptionsExt;
                    // Allow read/execute mapping while blocking concurrent writes and deletes.
                    read_opts.share_mode(1); // FILE_SHARE_READ
                }
                match read_opts.open(&final_path) {
                    Ok(f) => {
                        opened = Some(f);
                        break;
                    }
                    Err(e) => {
                        let transient = matches!(e.raw_os_error(), Some(32) | Some(33));
                        last_err = Some(e);
                        if transient && attempt < 2 {
                            std::thread::sleep(std::time::Duration::from_millis(150));
                            continue;
                        }
                        break;
                    }
                }
            }
            opened.ok_or_else(|| {
                format!(
                    "Failed to reopen update file read-only: {}",
                    last_err
                        .map(|e| e.to_string())
                        .unwrap_or_else(|| "unknown error".to_string())
                )
            })?
        };

        let mut hasher = Sha256::new();
        loop {
            let n = read_file
                .read(&mut buf)
                .map_err(|e| format!("Failed to verify update file: {e}"))?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }

        let digest = hasher.finalize();
        let mut computed = String::with_capacity(64);
        for b in digest {
            computed.push_str(&format!("{b:02x}"));
        }
        if computed != expected_hash {
            drop(read_file);
            return Err("SHA-256 verification failed. Downloaded file was deleted.".to_string());
        }

        #[cfg(windows)]
        let launched = if launch {
            std::process::Command::new(&final_path)
                .current_dir(&update_dir)
                .spawn()
                .map_err(|e| format!("Verified installer downloaded, but launch failed: {e}"))?;
            true
        } else {
            false
        };
        #[cfg(not(windows))]
        let launched = {
            let _ = launch;
            false
        };
        drop(read_file);

        Ok(DownloadedUpdateInfo {
            version: clean_ver.to_string(),
            installer_path: final_path.to_string_lossy().to_string(),
            sha256: computed,
            verified_checksum: true,
            launched,
        })
    })();

    if result.is_err() {
        let _ = fs::remove_dir_all(&update_dir);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_works() {
        assert!(is_newer_version("0.3.0", "0.4.0"));
        assert!(is_newer_version("0.3.9", "0.10.0"));
        assert!(is_newer_version("0.3.0", "v0.3.1"));
        assert!(!is_newer_version("0.4.0", "0.4.0"));
        assert!(!is_newer_version("0.4.0", "0.3.9"));
        assert!(!is_newer_version("0.4.0", "invalid"));
        assert!(is_valid_semver("0.4.0"));
        assert!(is_valid_semver("v1.2.3"));
        assert!(!is_valid_semver("0.4.0-beta"));
        assert!(!is_valid_semver("../0.4.0"));
    }

    #[test]
    fn url_guards_block_untrusted_hosts_and_http() {
        assert!(is_allowed_release_url(
            "https://github.com/agenttigo/WINSpeedsterbyTigo/releases/tag/v0.4.0"
        ));
        assert!(!is_allowed_release_url(
            "http://github.com/agenttigo/WINSpeedsterbyTigo/releases/tag/v0.4.0"
        ));
        assert!(!is_allowed_release_url(
            "https://evil.example/agenttigo/WINSpeedsterbyTigo/releases/tag/v0.4.0"
        ));
        assert!(!is_allowed_release_url(
            "https://user@github.com/agenttigo/WINSpeedsterbyTigo/releases/tag/v0.4.0"
        ));
        assert!(is_allowed_download_url(
            "https://objects.githubusercontent.com/github-production-release-asset/abc"
        ));
        assert!(is_allowed_download_url(
            "https://release-assets.githubusercontent.com/github-production-release-asset/abc"
        ));
        assert!(!is_allowed_download_url(
            "https://attacker.com/setup.exe"
        ));
        assert!(is_allowed_download_url(
            "https://release-assets.githubusercontent.com/github-production-release-asset/123/abc?sp=r&rsct=application%2Foctet-stream&response-content-type=application%2Foctet-stream"
        ));
        assert!(!is_allowed_download_url(
            "https://release-assets.githubusercontent.com/github-production-release-asset/123%2F..%2Fevil?sp=r"
        ));
        assert!(!is_allowed_download_url(
            "https://release-assets.githubusercontent.com/github-production-release-asset/123%2e%2e/evil?sp=r"
        ));
        assert!(!is_allowed_download_url(
            "https://release-assets.githubusercontent.com/github-production-release-asset/123%5cevil?sp=r"
        ));
        assert!(!is_allowed_download_url(
            "https://release-assets.githubusercontent.com/github-production-release-asset/123#frag"
        ));
        assert!(!is_allowed_download_url(
            r"https://release-assets.githubusercontent.com/github-production-release-asset/123\evil"
        ));
    }

    #[test]
    fn sha256_manifest_parser_matches_exact_basename() {
        let hash = "a".repeat(64);
        let manifest = format!(
            "# comment\n{hash}  WINSpeedster_0.4.0_x64-setup.exe\n{} *target/winspeedster.exe\n",
            "b".repeat(64)
        );
        assert_eq!(
            parse_sha256_manifest(&manifest, "WINSpeedster_0.4.0_x64-setup.exe"),
            Some(hash)
        );
        assert_eq!(
            parse_sha256_manifest(&manifest, "winspeedster.exe"),
            Some("b".repeat(64))
        );
        assert_eq!(parse_sha256_manifest(&manifest, "other.exe"), None);
    }

    #[test]
    fn write_close_reopen_readonly_sha256_sequence() {
        let dir = std::env::temp_dir().join(format!("ws_upd_stage_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("payload.bin");
        let data = b"winspeedster-test-payload";

        let mut writer = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap();
        writer.write_all(data).unwrap();
        writer.flush().unwrap();
        drop(writer);

        let mut reader = OpenOptions::new().read(true).open(&path).unwrap();
        let mut out = Vec::new();
        reader.read_to_end(&mut out).unwrap();
        assert_eq!(out.as_slice(), data);

        let mut hasher = Sha256::new();
        hasher.update(&out);
        let hex = format!("{:x}", hasher.finalize());
        assert_eq!(hex.len(), 64);
        drop(reader);
        let _ = fs::remove_dir_all(&dir);
    }
}
