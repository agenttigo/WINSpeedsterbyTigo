use std::fs;
use std::path::{Path, PathBuf};

fn is_ascii_drive_prefix(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

fn strip_extended_local_prefix(s: &str) -> Option<String> {
    let norm = s.replace('\\', "/");
    if let Some(rest) = norm.strip_prefix("//?/") {
        // Reject \\?\UNC\...
        if rest.len() >= 4 && rest[..4].eq_ignore_ascii_case("unc/") {
            return None;
        }
        // Only allow \\?\C:/... extended local drive paths
        if is_ascii_drive_prefix(rest) && (rest.len() == 2 || rest.as_bytes()[2] == b'/') {
            return Some(rest.to_string());
        }
        return None;
    }
    if norm.starts_with("//") {
        // Reject UNC (\\server\share) and device paths (\\.\...)
        return None;
    }
    Some(norm)
}

/// Lexically resolves `.` and `..` segments and lowercases for comparison.
/// Returns `None` for invalid/UNC/device/drive-relative paths or `..` escaping root.
fn lexical_normalize(input: &str) -> Option<String> {
    if input.contains('\0') {
        return None;
    }
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }

    let stripped = strip_extended_local_prefix(trimmed)?;

    // Reject Windows drive-relative paths like "C:Windows\System32"
    if is_ascii_drive_prefix(&stripped) && stripped.len() > 2 && stripped.as_bytes()[2] != b'/' {
        return None;
    }

    let (root_prefix, rest) = if is_ascii_drive_prefix(&stripped) {
        (stripped[..2].to_lowercase(), &stripped[2..])
    } else if stripped.starts_with('/') {
        (String::new(), stripped.as_str())
    } else {
        // Relative path: normalize cleanly but preserve lack of leading slash
        return None;
    };

    let mut stack: Vec<String> = Vec::new();
    for part in rest.split('/') {
        // Strip trailing ASCII dots/spaces that Win32 silently ignores (e.g., "Local." -> "Local")
        let clean = part.trim_end_matches(['.', ' ']);
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            if stack.pop().is_none() {
                return None;
            }
            continue;
        }
        if clean.is_empty() {
            return None;
        }
        stack.push(clean.to_lowercase());
    }

    let joined = stack.join("/");
    if root_prefix.is_empty() {
        if joined.is_empty() {
            Some("/".to_string())
        } else {
            Some(format!("/{joined}"))
        }
    } else if joined.is_empty() {
        Some(root_prefix)
    } else {
        Some(format!("{root_prefix}/{joined}"))
    }
}

fn resolve_canonical_string(path: &Path) -> Option<Option<String>> {
    // Returns:
    // - None: fail closed (symlink or existing path failed to canonicalize)
    // - Some(Some(s)): canonicalized normalized string
    // - Some(None): path and no ancestor exists (rely on lexical check)
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return None;
            }
            let canon = fs::canonicalize(path).ok()?;
            let norm = lexical_normalize(&canon.to_string_lossy())?;
            Some(Some(norm))
        }
        Err(_) => {
            // Walk up ancestors to resolve symlinks like macOS /var -> /private/var
            let mut remainder: Vec<String> = Vec::new();
            let mut cur = path;
            loop {
                if let Some(name) = cur.file_name() {
                    remainder.push(name.to_string_lossy().to_string());
                } else {
                    break;
                }
                match cur.parent() {
                    Some(parent) => {
                        if let Ok(canon_parent) = fs::canonicalize(parent) {
                            let mut combined = PathBuf::from(canon_parent);
                            for seg in remainder.into_iter().rev() {
                                combined.push(seg);
                            }
                            let norm = lexical_normalize(&combined.to_string_lossy())?;
                            return Some(Some(norm));
                        }
                        cur = parent;
                    }
                    None => break,
                }
            }
            Some(None)
        }
    }
}

fn is_allowed_windows_temp_child(norm: &str) -> bool {
    let sub = if is_ascii_drive_prefix(norm) {
        &norm[2..]
    } else {
        norm
    };
    sub.starts_with("/windows/temp/") || sub.starts_with("/windows/softwaredistribution/download/")
}

fn is_norm_protected(norm: &str, whitelist_norms: &[String]) -> bool {
    if norm.is_empty() || norm == "/" {
        return true;
    }

    // Block Windows drive roots like "c:"
    if norm.len() == 2 && is_ascii_drive_prefix(norm) {
        return true;
    }

    let path_without_drive = if is_ascii_drive_prefix(norm) {
        &norm[2..]
    } else {
        norm
    };

    // Protect all of \Windows EXCEPT files strictly inside \Windows\Temp\ or \Windows\SoftwareDistribution\Download\
    if (path_without_drive == "/windows" || path_without_drive.starts_with("/windows/"))
        && !is_allowed_windows_temp_child(norm)
    {
        return true;
    }

    // Hard-coded critical Windows directories (including WINSpeedster's own Admin-ACL vaults)
    let forbidden_windows_prefixes = [
        "/program files",
        "/program files (x86)",
        "/progra~1",
        "/progra~2",
        "/programdata/winspeedster",
        "/programdata/microsoft/windows defender",
        "/programdata/microsoft/crypto",
        "/programdata/package cache",
        "/recovery",
        "/boot",
        "/efi",
    ];
    for prefix in forbidden_windows_prefixes {
        if path_without_drive == prefix || path_without_drive.starts_with(&format!("{prefix}/")) {
            return true;
        }
    }

    // Hard-coded critical POSIX/macOS directories (exact or prefix)
    let forbidden_posix_prefixes = [
        "/system",
        "/usr",
        "/bin",
        "/sbin",
        "/etc",
        "/private/etc",
        "/library",
    ];
    for prefix in forbidden_posix_prefixes {
        if norm == prefix || norm.starts_with(&format!("{prefix}/")) {
            return true;
        }
    }

    // Sensitive user directories on any OS (including Windows DPAPI/credential vaults)
    let sensitive_markers = [
        "/.ssh",
        "/.gnupg",
        "/.aws",
        "/appdata/roaming/microsoft/protect",
        "/appdata/roaming/microsoft/credentials",
    ];
    for marker in sensitive_markers {
        if path_without_drive.ends_with(marker)
            || path_without_drive.contains(&format!("{marker}/"))
        {
            return true;
        }
    }

    // User-defined whitelist prefixes
    for wl in whitelist_norms {
        if norm == wl || norm.starts_with(&format!("{wl}/")) {
            return true;
        }
    }

    false
}

pub fn is_protected_path(path: &Path, whitelist: &[String]) -> bool {
    let raw = path.to_string_lossy();
    let Some(lexical) = lexical_normalize(&raw) else {
        // Invalid, relative, UNC, device, drive-relative, or root-escaping traversal path -> fail closed
        return true;
    };

    let Some(canonical_opt) = resolve_canonical_string(path) else {
        // Target is a symlink or failed to canonicalize while existing -> fail closed
        return true;
    };

    // Normalize both lexical and canonical forms of whitelist entries
    let mut wl_norms: Vec<String> = Vec::with_capacity(whitelist.len() * 2);
    for entry in whitelist {
        let trimmed = entry.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(n) = lexical_normalize(trimmed) {
            wl_norms.push(n);
        }
        let wl_path = Path::new(trimmed);
        if let Ok(canon) = fs::canonicalize(wl_path) {
            if let Some(cn) = lexical_normalize(&canon.to_string_lossy()) {
                if !wl_norms.contains(&cn) {
                    wl_norms.push(cn);
                }
            }
        }
    }

    if is_norm_protected(&lexical, &wl_norms) {
        return true;
    }

    if let Some(canonical) = canonical_opt {
        if canonical != lexical && is_norm_protected(&canonical, &wl_norms) {
            return true;
        }
    }

    false
}
