use ed25519_dalek::{Signature, VerifyingKey};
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
const MAX_SIG_BYTES: u64 = 512;
const MAX_INSTALLER_BYTES: u64 = 150 * 1024 * 1024;
const MAX_DOWNLOAD_SECS: u64 = 180;

// Read by scripts/sign-release.sh and verified against RELEASE_SIGNING_PUBLIC_KEY in unit tests.
#[allow(dead_code)]
pub const RELEASE_SIGNING_PUBLIC_KEY_HEX: &str =
    "0a204fc2df0841d220d0d1c0ecdff5fd7c178bee6acf43646c5b9afc061f341f";
pub const RELEASE_SIGNING_PUBLIC_KEY: [u8; 32] = [
    0x0a, 0x20, 0x4f, 0xc2, 0xdf, 0x08, 0x41, 0xd2, 0x20, 0xd0, 0xd1, 0xc0, 0xec, 0xdf, 0xf5,
    0xfd, 0x7c, 0x17, 0x8b, 0xee, 0x6a, 0xcf, 0x43, 0x64, 0x6c, 0x5b, 0x9a, 0xfc, 0x06, 0x1f,
    0x34, 0x1f,
];

fn parse_hex_bytes<const N: usize>(raw: &str) -> Option<[u8; N]> {
    let trimmed = raw.trim();
    if trimmed.len() != N * 2 || !trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0u8; N];
    let bytes = trimmed.as_bytes();
    for (i, slot) in out.iter_mut().enumerate() {
        let pair = std::str::from_utf8(&bytes[i * 2..i * 2 + 2]).ok()?;
        *slot = u8::from_str_radix(pair, 16).ok()?;
    }
    Some(out)
}

pub fn verify_manifest_signature(
    manifest_bytes: &[u8],
    sig_text: &str,
    pubkey_bytes: &[u8; 32],
) -> Result<(), String> {
    let sig_bytes = parse_hex_bytes::<64>(sig_text)
        .ok_or_else(|| "Malformed Ed25519 signature in SHA256SUMS.txt.sig.".to_string())?;
    let verifying_key = VerifyingKey::from_bytes(pubkey_bytes)
        .map_err(|_| "Invalid embedded Ed25519 public key.".to_string())?;
    let signature = Signature::from_bytes(&sig_bytes);
    verifying_key
        .verify_strict(manifest_bytes, &signature)
        .map_err(|_| "Ed25519 signature verification failed for SHA256SUMS.txt.".to_string())
}

pub fn is_valid_semver(raw: &str) -> bool {
    parse_semver(raw).is_some()
}

fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim();
    let trimmed = trimmed.strip_prefix('v').unwrap_or(trimmed);
    if trimmed.is_empty() || trimmed.len() > 24 {
        return None;
    }
    let mut parts = trimmed.split('.');
    let parse_seg = |seg: &str| -> Option<u64> {
        if seg.is_empty()
            || !seg.bytes().all(|b| b.is_ascii_digit())
            || (seg.len() > 1 && seg.starts_with('0'))
        {
            return None;
        }
        seg.parse::<u64>().ok()
    };
    let major = parse_seg(parts.next()?)?;
    let minor = parse_seg(parts.next()?)?;
    let patch = parse_seg(parts.next()?)?;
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
    if !url.is_ascii() || url.contains('\\') || url.contains('#') {
        return true;
    }
    // Check traversal, double-encoding, and encoded separators only in the path segment so signed SAS MIME types (e.g. %2F) remain valid.
    let path_lower = url.split('?').next().unwrap_or(url).to_ascii_lowercase();
    path_lower.contains("..")
        || path_lower.contains("%2e")
        || path_lower.contains("%2f")
        || path_lower.contains("%5c")
        || path_lower.contains("%25")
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
    let clean_manifest = manifest.trim_start_matches('\u{feff}');
    let mut matched: Option<String> = None;
    for line in clean_manifest.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.splitn(2, |c: char| c.is_whitespace());
        let Some(hash) = parts.next().map(str::trim) else {
            continue;
        };
        let Some(name_raw) = parts.next().map(|s| s.trim().trim_start_matches('*')) else {
            continue;
        };
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        // Require exact filename match (case-insensitive) and reject conflicting duplicate hashes.
        if name_raw.eq_ignore_ascii_case(&target) {
            let normalized = hash.to_ascii_lowercase();
            if let Some(prev) = &matched {
                if prev != &normalized {
                    return None;
                }
            } else {
                matched = Some(normalized);
            }
        }
    }
    matched
}

fn constant_time_eq_hex(a: &str, b: &str) -> bool {
    let ab = a.trim().as_bytes();
    let bb = b.trim().as_bytes();
    if ab.len() != 64 || bb.len() != 64 {
        return false;
    }
    let mut invalid = 0u8;
    let mut diff = 0u8;
    for (&x, &y) in ab.iter().zip(bb.iter()) {
        invalid |= (!x.is_ascii_hexdigit() as u8) | (!y.is_ascii_hexdigit() as u8);
        diff |= x.to_ascii_lowercase() ^ y.to_ascii_lowercase();
    }
    invalid == 0 && diff == 0
}

fn build_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(30))
        .redirects(0)
        .build()
}

fn is_allowed_api_url(url: &str) -> bool {
    let t = url.trim();
    t.len() <= 1024
        && !t.chars().any(|c| c.is_control() || c.is_whitespace())
        && !t.contains('@')
        && !has_disallowed_url_path_chars(t)
        && t.starts_with("https://api.github.com/repos/agenttigo/WINSpeedsterbyTigo/")
}

fn check_no_reparse_ancestors(path: &std::path::Path, require_leaf: bool) -> Result<(), String> {
    let mut current = PathBuf::new();
    let mut parts: Vec<PathBuf> = Vec::new();
    for comp in path.components() {
        current.push(comp);
        parts.push(current.clone());
    }
    for (idx, p) in parts.iter().enumerate() {
        if idx == 0 {
            continue;
        }
        match fs::symlink_metadata(p) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err("Update path contains a symlink or reparse point.".to_string());
                }
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if meta.file_attributes() & 0x0000_0400 != 0 {
                        return Err("Update path contains a reparse point.".to_string());
                    }
                }
            }
            Err(_) if !require_leaf && idx + 1 == parts.len() => continue,
            Err(_) if !require_leaf => return Ok(()),
            Err(_) => return Err("Update path component could not be verified.".to_string()),
        }
    }
    Ok(())
}

fn sweep_stale_update_dirs(base: &std::path::Path) {
    let Ok(entries) = fs::read_dir(base) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("WINSpeedsterUpdate-") {
            continue;
        }
        let p = entry.path();
        if check_no_reparse_ancestors(&p, true).is_err() {
            continue;
        }
        let _ = fs::remove_dir_all(&p);
    }
}

fn prepare_update_dir() -> Result<PathBuf, String> {
    let base = directories::ProjectDirs::from("io", "tigo", "WINSpeedster")
        .map(|d| d.cache_dir().to_path_buf())
        .ok_or_else(|| "Failed to resolve private user cache directory.".to_string())?;
    check_no_reparse_ancestors(&base, false)?;
    fs::create_dir_all(&base)
        .map_err(|e| format!("Failed to prepare update cache directory: {e}"))?;
    check_no_reparse_ancestors(&base, true)?;
    sweep_stale_update_dirs(&base);

    let update_dir = base.join(format!("WINSpeedsterUpdate-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&update_dir)
        .map_err(|e| format!("Failed to create isolated update directory: {e}"))?;
    check_no_reparse_ancestors(&update_dir, true)?;
    Ok(update_dir)
}

fn get_with_strict_redirects(agent: &ureq::Agent, initial_url: &str) -> Result<ureq::Response, String> {
    let mut url = initial_url.trim().to_string();
    for _ in 0..4 {
        let is_api_url = is_allowed_api_url(&url);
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
                        .ok_or_else(|| "Redirect missing Location header.".to_string())?
                        .trim();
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
                    .ok_or_else(|| "Redirect missing Location header.".to_string())?
                    .trim();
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
) -> (Option<(String, String)>, Option<String>, Option<String>) {
    let expected_installer = format!("WINSpeedster_{expected_version}_x64-setup.exe");
    let mut installer: Option<(String, String)> = None;
    let mut checksums: Option<String> = None;
    let mut signature: Option<String> = None;
    if let Some(assets) = json.get("assets").and_then(|v| v.as_array()) {
        for a in assets {
            let name = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let url = a
                .get("browser_download_url")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            if !is_allowed_download_url(url) {
                continue;
            }
            if name.eq_ignore_ascii_case("SHA256SUMS.txt") && checksums.is_none() {
                checksums = Some(url.to_string());
            } else if name.eq_ignore_ascii_case("SHA256SUMS.txt.sig") && signature.is_none() {
                signature = Some(url.to_string());
            } else if name.eq_ignore_ascii_case(&expected_installer) && installer.is_none() {
                installer = Some((name.to_string(), url.to_string()));
            }
        }
    }
    (installer, checksums, signature)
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
    let (installer, checksums_url, signature_url) = extract_release_assets(&json, &latest_version);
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
        signature_url,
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
    let (installer, checksums_url, signature_url) = extract_release_assets(&json, clean_ver);
    let (installer_name, installer_url) =
        installer.ok_or_else(|| "Installer asset missing from release.".to_string())?;
    let checksums_url =
        checksums_url.ok_or_else(|| "SHA256SUMS.txt is missing from release.".to_string())?;
    let signature_url = signature_url.ok_or_else(|| {
        "Release signature (SHA256SUMS.txt.sig) is missing. Refusing unverified update."
            .to_string()
    })?;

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
    let mut cs_bytes = Vec::new();
    cs_resp
        .into_reader()
        .take(MAX_CHECKSUM_BYTES + 1)
        .read_to_end(&mut cs_bytes)
        .map_err(|e| format!("Failed to read SHA256SUMS.txt: {e}"))?;
    if cs_bytes.len() as u64 > MAX_CHECKSUM_BYTES {
        return Err("SHA256SUMS.txt exceeds maximum allowed size.".to_string());
    }

    let sig_resp = get_with_strict_redirects(&agent, &signature_url)?;
    let mut sig_text = String::new();
    sig_resp
        .into_reader()
        .take(MAX_SIG_BYTES + 1)
        .read_to_string(&mut sig_text)
        .map_err(|e| format!("Failed to read SHA256SUMS.txt.sig: {e}"))?;
    if sig_text.len() as u64 > MAX_SIG_BYTES {
        return Err("SHA256SUMS.txt.sig exceeds maximum allowed size.".to_string());
    }

    // Verify detached Ed25519 signature over raw manifest bytes before parsing any hashes.
    verify_manifest_signature(&cs_bytes, &sig_text, &RELEASE_SIGNING_PUBLIC_KEY)?;

    let cs_text = std::str::from_utf8(&cs_bytes)
        .map_err(|_| "SHA256SUMS.txt is not valid UTF-8.".to_string())?;
    let expected_hash = parse_sha256_manifest(cs_text, &installer_name)
        .ok_or_else(|| "Installer hash not found in SHA256SUMS.txt.".to_string())?;

    let update_dir = prepare_update_dir()?;

    let final_path = update_dir.join(&installer_name);
    let mut write_opts = OpenOptions::new();
    write_opts.write(true).create_new(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Exclusive write handle while streaming; FILE_FLAG_OPEN_REPARSE_POINT guards against links.
        write_opts.share_mode(0).custom_flags(0x0020_0000);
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
                    // Allow read/execute mapping while blocking writes/deletes and rejecting reparse points.
                    read_opts.share_mode(1).custom_flags(0x0020_0000);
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
        if !constant_time_eq_hex(&computed, &expected_hash) {
            drop(read_file);
            return Err("SHA-256 verification failed. Downloaded file was deleted.".to_string());
        }

        #[cfg(windows)]
        let launched = if launch {
            let sys32 = ws_platform::windows_system32_dir()?;
            std::process::Command::new(&final_path)
                .current_dir(sys32)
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
            verified_signature: true,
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
        assert!(!is_valid_semver("vv1.2.3"));
        assert!(!is_valid_semver("01.02.03"));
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
            "\u{feff}# comment\n{hash}  WINSpeedster_0.4.0_x64-setup.exe\n{} *winspeedster.exe\n",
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
        // Reject conflicting duplicate hashes and subdirectory prefixes.
        let conflict = format!(
            "{}  winspeedster.exe\n{}  winspeedster.exe\n",
            "a".repeat(64),
            "c".repeat(64)
        );
        assert_eq!(parse_sha256_manifest(&conflict, "winspeedster.exe"), None);
        let prefixed = format!("{}  sub/winspeedster.exe\n", "a".repeat(64));
        assert_eq!(parse_sha256_manifest(&prefixed, "winspeedster.exe"), None);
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

    #[test]
    fn constant_time_hex_check() {
        let a = "a".repeat(64);
        let b = "A".repeat(64);
        let c = format!("{}b", "a".repeat(63));
        assert!(constant_time_eq_hex(&a, &b));
        assert!(!constant_time_eq_hex(&a, &c));
        assert!(!constant_time_eq_hex("short", "short"));
    }

    #[test]
    fn ed25519_manifest_signature_checks() {
        use ed25519_dalek::{Signer, SigningKey};
        let sk = SigningKey::from_bytes(&[7u8; 32]);
        let pk = sk.verifying_key().to_bytes();
        let manifest = b"aaaa  WINSpeedster_1.2.0_x64-setup.exe\r\n";
        let sig = sk.sign(manifest);
        let sig_hex: String = sig.to_bytes().iter().map(|b| format!("{b:02x}")).collect();

        assert!(verify_manifest_signature(manifest, &format!("{sig_hex}\n"), &pk).is_ok());

        // 1-byte tampered manifest rejected.
        let tampered = b"aaab  WINSpeedster_1.2.0_x64-setup.exe\r\n";
        assert!(verify_manifest_signature(tampered, &sig_hex, &pk).is_err());

        // Tampered signature rejected.
        let mut bad_sig = sig_hex.clone();
        let flip = if bad_sig.starts_with('0') { "1" } else { "0" };
        bad_sig.replace_range(0..1, flip);
        assert!(verify_manifest_signature(manifest, &bad_sig, &pk).is_err());

        // Wrong public key rejected.
        let wrong_pk = SigningKey::from_bytes(&[9u8; 32]).verifying_key().to_bytes();
        assert!(verify_manifest_signature(manifest, &sig_hex, &wrong_pk).is_err());

        // Malformed / short / non-hex signature rejected.
        assert!(verify_manifest_signature(manifest, "abcd", &pk).is_err());
        assert!(verify_manifest_signature(manifest, &"z".repeat(128), &pk).is_err());
        assert_eq!(
            parse_hex_bytes::<32>(RELEASE_SIGNING_PUBLIC_KEY_HEX),
            Some(RELEASE_SIGNING_PUBLIC_KEY)
        );
    }

    #[test]
    #[ignore = "hits live GitHub release v1.2.0 over HTTPS"]
    fn live_e2e_download_and_verify_v1_2_0() {
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let info = download_and_verify_update("1.1.0", "1.2.0", false)
            .expect("live v1.2.0 download, Ed25519 signature, and SHA-256 verification failed");
        let _cleanup = std::path::Path::new(&info.installer_path)
            .parent()
            .map(|p| Cleanup(p.to_path_buf()));
        assert!(info.verified_checksum);
        assert!(info.verified_signature);
        assert!(!info.launched);
        assert_eq!(info.version, "1.2.0");
    }

    #[test]
    #[ignore = "hits live GitHub release v1.0.3 over HTTPS"]
    fn live_e2e_rejects_unsigned_v1_0_3() {
        let err = download_and_verify_update("1.0.0", "1.0.3", false)
            .expect_err("unsigned v1.0.3 release must be rejected");
        assert!(
            err.to_ascii_lowercase().contains("signature"),
            "unexpected error for unsigned release: {err}"
        );
    }
}
