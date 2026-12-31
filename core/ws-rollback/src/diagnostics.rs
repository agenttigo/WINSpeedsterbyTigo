use chrono::Utc;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use ws_types::{DiagnosticExportResult, SystemOverview};

const MAX_LOG_FILE_BYTES: u64 = 1_048_576; // 1 MiB active + 1 MiB rotated = 2 MiB max
const MAX_LINE_CHARS: usize = 512;
const MAX_EXPORT_LOG_BYTES: u64 = 2 * MAX_LOG_FILE_BYTES;

fn ensure_private_dir(dir: &Path) {
    let _ = fs::create_dir_all(dir);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
    }
}

fn is_ascii_drive_prefix(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

fn normalize_for_policy(raw: &str) -> Option<String> {
    if raw.contains('\0') {
        return None;
    }
    let norm = raw.trim().replace('\\', "/");
    let rest = if let Some(r) = norm.strip_prefix("//?/") {
        if r.len() >= 4 && r[..4].eq_ignore_ascii_case("unc/") {
            return None;
        }
        r
    } else if norm.starts_with("//") {
        return None;
    } else {
        norm.as_str()
    };

    // Block Windows Alternate Data Streams (`:` anywhere after the optional drive prefix)
    let after_drive = if is_ascii_drive_prefix(rest) {
        &rest[2..]
    } else {
        rest
    };
    if after_drive.contains(':') {
        return None;
    }

    let drive_prefix = if is_ascii_drive_prefix(rest) {
        rest[..2].to_ascii_lowercase()
    } else {
        String::new()
    };

    let mut stack: Vec<String> = Vec::new();
    for seg in after_drive.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            return None;
        }
        let clean = seg.trim_end_matches(['.', ' ']).to_ascii_lowercase();
        if clean.is_empty() {
            return None;
        }
        stack.push(clean);
    }

    let joined = stack.join("/");
    if drive_prefix.is_empty() {
        Some(if joined.is_empty() {
            "/".to_string()
        } else {
            format!("/{joined}")
        })
    } else {
        Some(if joined.is_empty() {
            drive_prefix
        } else {
            format!("{drive_prefix}/{joined}")
        })
    }
}

fn is_protected_export_norm(norm: &str) -> bool {
    if norm.is_empty() || norm == "/" || (norm.len() == 2 && is_ascii_drive_prefix(norm)) {
        return true;
    }
    let without_drive = if is_ascii_drive_prefix(norm) {
        &norm[2..]
    } else {
        norm
    };
    let protected_prefixes = [
        "/windows",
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
        "/system",
        "/usr",
        "/bin",
        "/sbin",
        "/etc",
        "/private/etc",
        "/library",
    ];
    for prefix in protected_prefixes {
        if without_drive == prefix || without_drive.starts_with(&format!("{prefix}/")) {
            return true;
        }
    }
    let sensitive_markers = [
        "/.ssh",
        "/.gnupg",
        "/.aws",
        "/appdata/roaming/microsoft/protect",
        "/appdata/roaming/microsoft/credentials",
    ];
    for marker in sensitive_markers {
        if without_drive.ends_with(marker) || without_drive.contains(&format!("{marker}/")) {
            return true;
        }
    }
    false
}

fn has_symlink_ancestor(dir: &Path) -> bool {
    let mut cur = PathBuf::new();
    for comp in dir.components() {
        cur.push(comp);
        if matches!(comp, Component::RootDir | Component::Prefix(_)) {
            continue;
        }
        match fs::symlink_metadata(&cur) {
            Ok(m) => {
                if m.file_type().is_symlink() {
                    return true;
                }
            }
            Err(_) => return true,
        }
    }
    false
}

/// Rejects unsafe diagnostic export destinations (UNC, device, traversal, ADS, symlink ancestors, protected OS/user dirs, non-.log/.txt).
pub fn validate_export_path(path: &Path) -> Result<(), String> {
    let raw = path.to_string_lossy();
    if raw.trim().is_empty() || raw.len() > 4096 || raw.contains('\0') {
        return Err("Invalid diagnostic export path.".to_string());
    }
    if raw.starts_with(r"\\") || raw.starts_with("//") {
        return Err("Network and device paths are not permitted.".to_string());
    }
    if !path.is_absolute()
        || path
            .components()
            .any(|c| matches!(c, Component::ParentDir))
    {
        return Err("Diagnostic export path must be absolute without parent traversal.".to_string());
    }
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.trim_end_matches(['.', ' ']))
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Invalid diagnostic export filename.".to_string())?;
    let ext = Path::new(file_name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "log" | "txt") {
        return Err("Diagnostic log must be exported as a .log or .txt file.".to_string());
    }
    let lex_norm = normalize_for_policy(&raw)
        .ok_or_else(|| "Diagnostic export path contains forbidden syntax or ADS.".to_string())?;
    if is_protected_export_norm(&lex_norm) {
        return Err("Refusing to export diagnostic log to a protected directory.".to_string());
    }

    if let Ok(meta) = fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() || meta.is_dir() {
            return Err("Refusing to overwrite a symlink or directory.".to_string());
        }
    }
    let parent = path
        .parent()
        .ok_or_else(|| "Invalid diagnostic export directory.".to_string())?;
    let parent_meta = fs::symlink_metadata(parent)
        .map_err(|_| "Export parent directory does not exist.".to_string())?;
    if parent_meta.file_type().is_symlink() || !parent_meta.is_dir() {
        return Err("Export parent directory must be a real directory.".to_string());
    }
    // Check canonicalized parent path too (catches junctions/symlinks on Windows & Linux).
    // On macOS /var -> /private/var and /tmp -> /private/tmp are standard system links, so skip raw ancestor
    // rejection on Unix only if canonical parent itself passes policy; on Windows check full ancestor chain.
    #[cfg(windows)]
    if has_symlink_ancestor(parent) {
        return Err("Export path must not traverse symlinks or junctions.".to_string());
    }
    let canon_parent = fs::canonicalize(parent)
        .map_err(|_| "Unable to resolve export parent directory.".to_string())?;
    let canon_dest = canon_parent.join(file_name);
    let canon_norm = normalize_for_policy(&canon_dest.to_string_lossy())
        .ok_or_else(|| "Invalid resolved diagnostic export path.".to_string())?;
    if is_protected_export_norm(&canon_norm) {
        return Err("Refusing to export diagnostic log to a protected directory.".to_string());
    }
    let _ = has_symlink_ancestor;
    Ok(())
}

fn scrub_user_profile_paths(input: &str) -> String {
    let mut out = input.to_string();
    for (prefix, replacement) in [
        ("c:\\users\\", "%USERPROFILE%\\"),
        ("c:/users/", "%USERPROFILE%/"),
        ("/users/", "~/"),
        ("/home/", "~/"),
    ] {
        let mut from = 0usize;
        while let Some(rel) = out.to_ascii_lowercase()[from..].find(prefix) {
            let start = from + rel;
            let user_start = start + prefix.len();
            let bytes = out.as_bytes();
            let mut user_end = user_start;
            while user_end < bytes.len()
                && !matches!(bytes[user_end], b'\\' | b'/' | b' ' | b'"' | b'\'' | b':' | b')' | b']')
            {
                user_end += 1;
            }
            if user_end > user_start {
                let user_seg = &out[user_start..user_end].to_ascii_lowercase();
                if matches!(user_seg.as_str(), "public" | "default" | "all users") {
                    from = user_end;
                    continue;
                }
                // Consume trailing separator if present so replacement matches cleanly
                let replace_end = if user_end < bytes.len() && matches!(bytes[user_end], b'\\' | b'/') {
                    user_end + 1
                } else {
                    user_end
                };
                out.replace_range(start..replace_end, replacement);
                from = start + replacement.len();
            } else {
                from = user_start;
            }
            if from >= out.len() {
                break;
            }
        }
    }
    out
}

fn is_bidi_or_line_sep(c: char) -> bool {
    matches!(
        c,
        '\u{2028}'
            | '\u{2029}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
    )
}

/// Neutralizes control/bidi/line-sep characters (CWE-117), scrubs usernames, caps line length, and redacts secrets.
pub fn redact_log_message(raw: &str) -> String {
    let mut single_line = String::with_capacity(raw.len().min(MAX_LINE_CHARS));
    for ch in raw.chars() {
        if ch.is_control() || is_bidi_or_line_sep(ch) {
            single_line.push(' ');
        } else {
            single_line.push(ch);
        }
    }
    let trimmed = single_line.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let sensitive_markers = [
        "x-apikey",
        "bearer ",
        "basic ",
        "authorization",
        "api_key",
        "apikey",
        "api-key",
        "token",
        "password",
        "secret",
    ];

    let mut result = trimmed.to_string();
    for marker in sensitive_markers {
        let mut search_from = 0usize;
        while let Some(rel) = result.to_ascii_lowercase()[search_from..].find(marker) {
            let start = search_from + rel;
            let after_marker = start + marker.len();
            let bytes = result.as_bytes();
            let is_kv_marker = matches!(
                marker,
                "api_key" | "apikey" | "api-key" | "token" | "password" | "secret"
            );
            let mut cursor = after_marker;
            if is_kv_marker {
                // Skip optional closing quote before ':' or '=' (e.g. `"api_key": "value"`)
                while cursor < bytes.len() && matches!(bytes[cursor], b'"' | b'\'' | b' ') {
                    cursor += 1;
                }
                if cursor >= bytes.len() || !matches!(bytes[cursor], b':' | b'=') {
                    search_from = after_marker;
                    continue;
                }
            }
            let mut val_start = cursor;
            while val_start < bytes.len()
                && matches!(bytes[val_start], b':' | b'=' | b' ' | b'"' | b'\'')
            {
                val_start += 1;
            }
            let mut val_end = val_start;
            while val_end < bytes.len()
                && !matches!(
                    bytes[val_end],
                    b' ' | b'\t' | b';' | b',' | b'&' | b'"' | b'\'' | b')' | b']' | b'}'
                )
            {
                val_end += 1;
            }
            if val_end > val_start {
                result.replace_range(val_start..val_end, "[REDACTED]");
                search_from = val_start + "[REDACTED]".len();
            } else {
                search_from = val_start;
            }
            if search_from >= result.len() {
                break;
            }
        }
    }

    let scrubbed = scrub_user_profile_paths(&result);
    if scrubbed.chars().count() > MAX_LINE_CHARS {
        let mut capped: String = scrubbed.chars().take(MAX_LINE_CHARS - 3).collect();
        capped.push_str("...");
        capped
    } else {
        scrubbed
    }
}

pub struct DiagnosticLogger {
    logs_dir: PathBuf,
    lock: Mutex<()>,
}

impl DiagnosticLogger {
    pub fn new(data_dir: &Path) -> Self {
        let logs_dir = data_dir.join("logs");
        ensure_private_dir(&logs_dir);
        Self {
            logs_dir,
            lock: Mutex::new(()),
        }
    }

    pub fn logs_dir(&self) -> &Path {
        &self.logs_dir
    }

    fn active_log_path(&self) -> PathBuf {
        self.logs_dir.join("ws.log")
    }

    fn rotated_log_path(&self) -> PathBuf {
        self.logs_dir.join("ws.log.1")
    }

    pub fn log(&self, level: &str, scope: &str, message: &str) {
        let clean_level = match level.to_ascii_uppercase().as_str() {
            "WARN" | "WARNING" => "WARN",
            "ERROR" | "ERR" => "ERROR",
            _ => "INFO",
        };
        let clean_scope: String = scope
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ':' | '.'))
            .take(48)
            .collect();
        let scope_label = if clean_scope.is_empty() {
            "app"
        } else {
            clean_scope.as_str()
        };
        let clean_msg = redact_log_message(message);
        if clean_msg.is_empty() {
            return;
        }
        let line = format!(
            "{} [{}] [{}] {}\n",
            Utc::now().to_rfc3339(),
            clean_level,
            scope_label,
            clean_msg
        );

        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        ensure_private_dir(&self.logs_dir);
        let active = self.active_log_path();
        let rotated = self.rotated_log_path();

        if let Ok(meta) = fs::symlink_metadata(&active) {
            if meta.file_type().is_symlink() {
                return;
            }
            if meta.len().saturating_add(line.len() as u64) > MAX_LOG_FILE_BYTES {
                let _ = fs::remove_file(&rotated);
                let _ = fs::rename(&active, &rotated);
            }
        }

        let mut opts = OpenOptions::new();
        opts.create(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        if fs::symlink_metadata(&active)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false)
        {
            return;
        }
        if let Ok(mut f) = opts.open(&active) {
            let _ = f.write_all(line.as_bytes());
        }
    }

    pub fn info(&self, scope: &str, message: &str) {
        self.log("INFO", scope, message);
    }

    pub fn warn(&self, scope: &str, message: &str) {
        self.log("WARN", scope, message);
    }

    pub fn error(&self, scope: &str, message: &str) {
        self.log("ERROR", scope, message);
    }

    fn read_file_safe(path: &Path, max_bytes: u64) -> String {
        let Ok(meta) = fs::symlink_metadata(path) else {
            return String::new();
        };
        if meta.file_type().is_symlink() || !meta.is_file() {
            return String::new();
        }
        let Ok(file) = File::open(path) else {
            return String::new();
        };
        let mut buf = Vec::new();
        let _ = file.take(max_bytes).read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    }

    pub fn read_recent(&self, max_bytes: u64) -> String {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let cap = max_bytes.min(MAX_EXPORT_LOG_BYTES);
        let active = Self::read_file_safe(&self.active_log_path(), cap);
        if active.len() as u64 >= cap {
            let mut start = active.len().saturating_sub(cap as usize);
            while start < active.len() && !active.is_char_boundary(start) {
                start += 1;
            }
            let aligned = active[start..]
                .find('\n')
                .map(|i| start + i + 1)
                .unwrap_or(start);
            return active[aligned..].to_string();
        }
        let remaining = cap.saturating_sub(active.len() as u64);
        let rotated = Self::read_file_safe(&self.rotated_log_path(), remaining);
        if rotated.is_empty() {
            active
        } else {
            format!("{rotated}{active}")
        }
    }

    pub fn export_report(
        &self,
        overview: &SystemOverview,
        dest_path: &Path,
    ) -> Result<DiagnosticExportResult, String> {
        validate_export_path(dest_path)?;
        let recent_logs = self.read_recent(MAX_EXPORT_LOG_BYTES);
        let header = format!(
            "=== WINSpeedster Diagnostic Report ===\n\
             ExportedAt: {}\n\
             AppVersion: {}\n\
             Platform: {}\n\
             OS: {} {} (Kernel: {})\n\
             CPU: {} ({} cores)\n\
             MemoryTotalBytes: {}\n\
             Elevated: {}\n\
             HelperAvailable: {}\n\
             PortableMode: {}\n\
             MockMode: {}\n\
             === Recent Activity Log ===\n",
            Utc::now().to_rfc3339(),
            redact_log_message(&overview.app_version),
            redact_log_message(&overview.platform_label),
            redact_log_message(&overview.os_name),
            redact_log_message(&overview.os_version),
            redact_log_message(&overview.kernel_version),
            redact_log_message(&overview.cpu_brand),
            overview.cpu_cores,
            overview.total_memory_bytes,
            overview.is_elevated,
            overview.helper_available,
            overview.is_portable,
            overview.is_mock_mode,
        );
        let body = if recent_logs.trim().is_empty() {
            format!("{header}(no log entries yet)\n")
        } else {
            format!("{header}{recent_logs}")
        };
        let line_count = body.lines().count();
        let bytes = body.as_bytes();

        let parent = dest_path
            .parent()
            .ok_or_else(|| "Invalid export directory.".to_string())?;
        let tmp = parent.join(format!(".ws_diag_{}.tmp", uuid::Uuid::new_v4()));
        {
            let mut opts = OpenOptions::new();
            opts.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                opts.mode(0o600);
            }
            let mut f = opts
                .open(&tmp)
                .map_err(|e| format!("Failed to create diagnostic file: {e}"))?;
            f.write_all(bytes)
                .map_err(|e| format!("Failed to write diagnostic file: {e}"))?;
            f.sync_all()
                .map_err(|e| format!("Failed to flush diagnostic file: {e}"))?;
        }
        // Re-verify parent & destination are not symlinks right before replacing
        let parent_ok = fs::symlink_metadata(parent)
            .map(|m| m.is_dir() && !m.file_type().is_symlink())
            .unwrap_or(false);
        let dest_ok = match fs::symlink_metadata(dest_path) {
            Ok(m) => m.is_file() && !m.file_type().is_symlink(),
            Err(_) => true,
        };
        if !parent_ok || !dest_ok {
            let _ = fs::remove_file(&tmp);
            return Err("Export destination changed unexpectedly.".to_string());
        }
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            use windows::core::PCWSTR;
            use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_REPLACE_EXISTING};
            let from: Vec<u16> = tmp
                .as_os_str()
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            let to: Vec<u16> = dest_path
                .as_os_str()
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            let moved = unsafe {
                MoveFileExW(
                    PCWSTR(from.as_ptr()),
                    PCWSTR(to.as_ptr()),
                    MOVEFILE_REPLACE_EXISTING,
                )
            };
            if let Err(e) = moved {
                let _ = fs::remove_file(&tmp);
                return Err(format!("Failed to save diagnostic report: {e}"));
            }
        }
        #[cfg(not(windows))]
        if let Err(e) = fs::rename(&tmp, dest_path) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("Failed to save diagnostic report: {e}"));
        }

        Ok(DiagnosticExportResult {
            path: dest_path.to_string_lossy().to_string(),
            bytes_written: bytes.len() as u64,
            line_count,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ws_diag_test_{label}_{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample_overview() -> SystemOverview {
        SystemOverview {
            host_name: "HOST".into(),
            os_name: "Windows".into(),
            os_version: "11 24H2".into(),
            kernel_version: "26100".into(),
            cpu_brand: "Test CPU".into(),
            cpu_cores: 8,
            cpu_usage_percent: 10.0,
            total_memory_bytes: 16_000_000_000,
            used_memory_bytes: 8_000_000_000,
            memory_usage_percent: 50.0,
            uptime_seconds: 120,
            disks: vec![],
            is_elevated: false,
            helper_available: true,
            is_portable: false,
            is_mock_mode: true,
            platform_label: "Test".into(),
            app_version: "0.5.0".into(),
        }
    }

    #[test]
    fn redact_log_message_neutralizes_newlines_bidi_paths_and_secrets() {
        let raw = "Header x-apikey: supersecret123\r\nAuthorization: Bearer eyJhbGciOi\u{2028}\
                   {\"api_key\": \"json_secret_99\", \"token\": \"tok_88\"} \
                   path=C:\\Users\\Alice\\AppData\\file.tmp";
        let clean = redact_log_message(raw);
        assert!(!clean.contains('\n'));
        assert!(!clean.contains('\r'));
        assert!(!clean.contains('\u{2028}'));
        assert!(!clean.contains("supersecret123"));
        assert!(!clean.contains("eyJhbGciOi"));
        assert!(!clean.contains("json_secret_99"));
        assert!(!clean.contains("tok_88"));
        assert!(!clean.contains("Alice"));
        assert!(clean.contains("%USERPROFILE%\\AppData"));
        assert!(clean.contains("[REDACTED]"));

        let long = "a".repeat(900);
        let capped = redact_log_message(&long);
        assert_eq!(capped.chars().count(), MAX_LINE_CHARS);
        assert!(capped.ends_with("..."));
    }

    #[test]
    fn logger_rotates_handles_utf8_and_exports_safely() {
        let dir = temp_dir("rotate");
        let logger = DiagnosticLogger::new(&dir);
        let payload = "x".repeat(400);
        for i in 0..2_800 {
            logger.info("test_scope", &format!("entry_{i} árvíztűrő {payload}"));
        }
        assert!(logger.rotated_log_path().exists());
        assert!(logger.active_log_path().exists());

        let dest = dir.join("export.log");
        let res = logger.export_report(&sample_overview(), &dest).unwrap();
        assert!(res.bytes_written > 0);
        assert!(res.line_count > 10);
        let exported = fs::read_to_string(&dest).unwrap();
        assert!(exported.contains("WINSpeedster Diagnostic Report"));
        assert!(!exported.contains("HOST"));

        // Reject invalid extensions, ADS, trailing dots, and protected/UNC paths
        assert!(logger.export_report(&sample_overview(), &dir.join("bad.exe")).is_err());
        assert!(validate_export_path(Path::new(r"\\server\share\ws.log")).is_err());
        assert!(validate_export_path(Path::new(r"C:\Windows.\System32\ws.log")).is_err());
        assert!(validate_export_path(Path::new(r"C:\Users\me\evil.exe:ws.log")).is_err());
        assert!(validate_export_path(Path::new(r"C:\ProgramData\WINSpeedster \ws.log")).is_err());
        assert!(validate_export_path(Path::new(r"C:\PROGRA~1\App\ws.log")).is_err());

        // Test read_recent with invalid UTF-8 bytes does not panic
        fs::write(logger.active_log_path(), vec![0xFFu8; 4096]).unwrap();
        let _ = logger.read_recent(1024);

        #[cfg(unix)]
        {
            let real = dir.join("real.txt");
            let link = dir.join("link.log");
            fs::write(&real, b"keep").unwrap();
            std::os::unix::fs::symlink(&real, &link).unwrap();
            assert!(logger.export_report(&sample_overview(), &link).is_err());
            assert_eq!(fs::read_to_string(&real).unwrap(), "keep");
        }

        let _ = fs::remove_dir_all(dir);
    }
}
