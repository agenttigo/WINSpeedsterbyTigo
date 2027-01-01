use std::fs;
use std::path::{Component, PathBuf};
use ws_types::AppSettings;

pub fn validate_batch_len<T>(items: &[T], max: usize) -> Result<(), String> {
    if items.is_empty() {
        return Err("Selection must not be empty.".to_string());
    }
    if items.len() > max {
        return Err(format!("Too many items selected (max {max})."));
    }
    Ok(())
}

pub fn validate_text_label(raw: &str, max_len: usize) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Text must not be empty.".to_string());
    }
    if trimmed.chars().count() > max_len {
        return Err(format!("Text exceeds maximum length ({max_len})."));
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err("Control characters are not permitted.".to_string());
    }
    Ok(trimmed.to_string())
}

fn validate_local_path_base(raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 4096 || trimmed.contains('\0') {
        return Err("Invalid path.".to_string());
    }
    if trimmed.starts_with(r"\\") || trimmed.starts_with("//") {
        return Err("UNC and device paths are not permitted.".to_string());
    }
    if trimmed.starts_with('-') {
        return Err("Path must not start with '-'.".to_string());
    }
    let p = PathBuf::from(trimmed);
    if !p.is_absolute()
        || p.components()
            .any(|c| matches!(c, Component::ParentDir))
    {
        return Err("Path must be absolute without parent traversal.".to_string());
    }
    Ok(p)
}

pub fn validate_local_existing_path(raw: &str) -> Result<PathBuf, String> {
    let p = validate_local_path_base(raw)?;
    let meta = fs::symlink_metadata(&p).map_err(|_| "Target path does not exist.".to_string())?;
    if meta.file_type().is_symlink() {
        return Err("Symlinks are not permitted.".to_string());
    }
    fs::canonicalize(&p).map_err(|_| "Unable to resolve target path.".to_string())
}

pub fn validate_local_file_path(raw: &str) -> Result<PathBuf, String> {
    let p = validate_local_path_base(raw)?;
    let meta = fs::symlink_metadata(&p).map_err(|_| "Target file does not exist.".to_string())?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("Target must be a regular file (symlinks are not permitted).".to_string());
    }
    Ok(p)
}

pub fn validate_local_dir_path(raw: &str) -> Result<PathBuf, String> {
    let p = validate_local_path_base(raw)?;
    let meta =
        fs::symlink_metadata(&p).map_err(|_| "Target directory does not exist.".to_string())?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err("Target must be a real directory (symlinks are not permitted).".to_string());
    }
    Ok(p)
}

pub fn is_valid_driver_update_id(id: &str) -> bool {
    let t = id.trim();
    !t.is_empty()
        && t.len() <= 64
        && t.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub fn validate_settings(settings: &AppSettings) -> Result<(), String> {
    if !matches!(settings.language.as_str(), "hu" | "en") {
        return Err("Unsupported language setting.".to_string());
    }
    if !matches!(settings.theme.as_str(), "system" | "light" | "dark") {
        return Err("Unsupported theme setting.".to_string());
    }
    if settings.whitelist_paths.len() > 100 {
        return Err("Whitelist exceeds maximum of 100 entries.".to_string());
    }
    for entry in &settings.whitelist_paths {
        let trimmed = entry.trim();
        if trimmed.is_empty() || trimmed.len() > 4096 || trimmed.chars().any(|c| c.is_control()) {
            return Err("Invalid whitelist path entry.".to_string());
        }
        if trimmed.starts_with(r"\\") || trimmed.starts_with("//") {
            return Err("UNC and device paths cannot be added to the whitelist.".to_string());
        }
        let p = PathBuf::from(trimmed);
        if !p.is_absolute() || p.components().any(|c| matches!(c, Component::ParentDir)) {
            return Err("Whitelist paths must be absolute without parent traversal.".to_string());
        }
        let norm = trimmed.replace('\\', "/").to_ascii_lowercase();
        let segs: Vec<&str> = norm
            .split('/')
            .map(|s| s.trim_end_matches(['.', ' ']))
            .filter(|s| !s.is_empty())
            .collect();
        if segs.is_empty() || (segs.len() == 1 && segs[0].len() == 2 && segs[0].ends_with(':')) {
            return Err("Root paths cannot be added to the whitelist.".to_string());
        }
        let joined = format!("/{}", segs.join("/"));
        let without_drive = if segs[0].len() == 2 && segs[0].ends_with(':') {
            joined.strip_prefix(&format!("/{}", segs[0])).unwrap_or(&joined)
        } else {
            &joined
        };
        let is_broad = matches!(
            without_drive,
            "/users"
                | "/home"
                | "/windows"
                | "/windows/temp"
                | "/programdata"
                | "/program files"
                | "/program files (x86)"
        ) || {
            let parts: Vec<&str> = without_drive.split('/').filter(|s| !s.is_empty()).collect();
            (parts.len() == 2 && matches!(parts[0], "users" | "home"))
                || (parts.len() == 3
                    && parts[0] == "users"
                    && matches!(parts[2], "appdata" | "desktop" | "documents" | "downloads"))
                || (parts.len() == 4
                    && parts[0] == "users"
                    && parts[2] == "appdata"
                    && parts[3] == "local")
                || (parts.len() == 5
                    && parts[0] == "users"
                    && parts[2] == "appdata"
                    && parts[3] == "local"
                    && parts[4] == "temp")
        };
        if is_broad {
            return Err("Overly broad system or user-profile directories cannot be added to the whitelist.".to_string());
        }
    }
    Ok(())
}

/// Removes verbose PowerShell stack traces and caps length before returning errors to the WebView.
pub fn sanitize_ipc_error(err: String) -> String {
    let raw = err.trim();
    if raw.is_empty() {
        return "Operation failed.".to_string();
    }
    let first_line = raw
        .lines()
        .map(str::trim)
        .find(|line| {
            !line.is_empty()
                && !line.starts_with("At line:")
                && !line.starts_with("At ")
                && !line.starts_with("+ ")
                && !line.starts_with("CategoryInfo")
                && !line.starts_with("FullyQualifiedErrorId")
                && !line.starts_with("In Zeile:")
        })
        .unwrap_or("Operation failed.");
    let cleaned = first_line.replace('\0', "");
    if cleaned.chars().count() > 280 {
        let mut s: String = cleaned.chars().take(277).collect();
        s.push_str("...");
        s
    } else {
        cleaned
    }
}
