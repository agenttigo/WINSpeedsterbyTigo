use chrono::Utc;
#[cfg(not(windows))]
use directories::ProjectDirs;
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use uuid::Uuid;
use ws_cleaner::is_protected_path;
use ws_types::QuarantineEntry;

const XOR_KEY: u8 = 0xA5;
const STREAM_BUF_SIZE: usize = 65_536;
const MAX_QUARANTINE_FILE_BYTES: u64 = 256 * 1024 * 1024;
const MAX_INDEX_BYTES: u64 = 10 * 1024 * 1024;

static INDEX_LOCK: Mutex<()> = Mutex::new(());

pub fn default_quarantine_root() -> PathBuf {
    #[cfg(windows)]
    {
        let base = std::env::var("PROGRAMDATA")
            .ok()
            .filter(|v| {
                let b = v.as_bytes();
                b.len() >= 3
                    && b[0].is_ascii_alphabetic()
                    && b[1] == b':'
                    && (b[2] == b'\\' || b[2] == b'/')
                    && !v.contains('\0')
            })
            .unwrap_or_else(|| r"C:\ProgramData".to_string());
        PathBuf::from(base).join("WINSpeedster").join("quarantine")
    }
    #[cfg(not(windows))]
    {
        if let Some(proj) = ProjectDirs::from("io", "tigo", "WINSpeedster") {
            proj.data_local_dir().join("quarantine")
        } else {
            std::env::temp_dir()
                .join("WINSpeedsterData")
                .join("quarantine")
        }
    }
}

fn index_path(root: &Path) -> PathBuf {
    root.join("quarantine_index.json")
}

fn validate_entry_id(entry_id: &str) -> Result<String, String> {
    let trimmed = entry_id.trim();
    Uuid::parse_str(trimmed)
        .map(|u| u.to_string())
        .map_err(|_| format!("Invalid quarantine entry id: {entry_id}"))
}

fn validate_local_path_shape(raw: &str) -> Result<(), String> {
    if raw.trim().is_empty() || raw.len() > 4096 || raw.contains('\0') {
        return Err("Invalid file path.".to_string());
    }
    if raw.starts_with(r"\\") || raw.starts_with("//") {
        return Err("UNC and device paths are not permitted.".to_string());
    }
    let p = Path::new(raw);
    if !p.is_absolute()
        || p.components()
            .any(|c| matches!(c, Component::ParentDir))
    {
        return Err("Path must be absolute without parent traversal.".to_string());
    }
    Ok(())
}

fn set_owner_only_perms(_path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(_path, fs::Permissions::from_mode(0o600));
    }
}

fn open_private_new(path: &Path) -> Result<File, String> {
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path).map_err(|e| e.to_string())
}

fn load_index(root: &Path) -> Vec<QuarantineEntry> {
    let Ok(file) = File::open(index_path(root)) else {
        return Vec::new();
    };
    let mut raw = String::new();
    if file
        .take(MAX_INDEX_BYTES)
        .read_to_string(&mut raw)
        .is_err()
    {
        return Vec::new();
    }
    serde_json::from_str(&raw).unwrap_or_default()
}

fn save_index(root: &Path, items: &[QuarantineEntry]) -> Result<(), String> {
    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(items).map_err(|e| e.to_string())?;
    let tmp = root.join(format!(".index.{}.tmp", Uuid::new_v4()));
    {
        let mut f = open_private_new(&tmp)?;
        f.write_all(json.as_bytes()).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
    }
    set_owner_only_perms(&tmp);
    let target = index_path(root);
    if let Err(e) = fs::rename(&tmp, &target) {
        let _ = fs::remove_file(&target);
        if let Err(e2) = fs::rename(&tmp, &target) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("Failed to persist quarantine index: {e}; {e2}"));
        }
    }
    Ok(())
}

fn hex_digest(bytes: &[u8]) -> String {
    let mut hex = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        hex.push_str(&format!("{b:02x}"));
    }
    hex
}

pub fn quarantine_file(
    root: &Path,
    file_path: &Path,
    reason: &str,
    whitelist: &[String],
) -> Result<QuarantineEntry, String> {
    let raw = file_path.to_string_lossy();
    validate_local_path_shape(&raw)?;

    if is_protected_path(file_path, whitelist) {
        return Err(format!(
            "Cannot quarantine protected or whitelisted path: {}",
            file_path.display()
        ));
    }

    let meta = fs::symlink_metadata(file_path)
        .map_err(|_| format!("File not found: {}", file_path.display()))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("Symlinks and non-regular files cannot be quarantined.".to_string());
    }
    if meta.len() > MAX_QUARANTINE_FILE_BYTES {
        return Err("File exceeds maximum quarantine size limit (256 MB).".to_string());
    }

    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let id = Uuid::new_v4().to_string();
    let file_name = file_path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "unknown".to_string());

    let tmp_qbin = root.join(format!("{id}.qbin.tmp"));
    let qbin_path = root.join(format!("{id}.qbin"));

    let mut reader = BufReader::new(File::open(file_path).map_err(|e| e.to_string())?);
    let mut writer = BufWriter::new(open_private_new(&tmp_qbin)?);
    let mut hasher = Sha256::new();
    let mut buf = [0u8; STREAM_BUF_SIZE];
    let mut size_bytes = 0u64;

    loop {
        let n = reader.read(&mut buf).map_err(|e| {
            let _ = fs::remove_file(&tmp_qbin);
            e.to_string()
        })?;
        if n == 0 {
            break;
        }
        size_bytes = size_bytes.saturating_add(n as u64);
        if size_bytes > MAX_QUARANTINE_FILE_BYTES {
            drop(writer);
            let _ = fs::remove_file(&tmp_qbin);
            return Err("File grew beyond maximum quarantine size limit (256 MB).".to_string());
        }
        hasher.update(&buf[..n]);
        for b in &mut buf[..n] {
            *b ^= XOR_KEY;
        }
        if let Err(e) = writer.write_all(&buf[..n]) {
            drop(writer);
            let _ = fs::remove_file(&tmp_qbin);
            return Err(e.to_string());
        }
    }

    writer.flush().map_err(|e| {
        let _ = fs::remove_file(&tmp_qbin);
        e.to_string()
    })?;
    drop(writer);
    drop(reader);

    fs::rename(&tmp_qbin, &qbin_path).map_err(|e| {
        let _ = fs::remove_file(&tmp_qbin);
        e.to_string()
    })?;
    set_owner_only_perms(&qbin_path);

    if let Err(e) = fs::remove_file(file_path) {
        let _ = fs::remove_file(&qbin_path);
        return Err(format!("Could not remove original file: {e}"));
    }

    let sha256 = hex_digest(&hasher.finalize());
    let entry = QuarantineEntry {
        id,
        original_path: raw.to_string(),
        file_name,
        sha256,
        size_bytes,
        reason: reason.trim().chars().take(200).collect(),
        quarantined_at: Utc::now().to_rfc3339(),
    };

    let _guard = INDEX_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut items = load_index(root);
    items.insert(0, entry.clone());
    save_index(root, &items)?;
    Ok(entry)
}

pub fn list_quarantine(root: &Path) -> Vec<QuarantineEntry> {
    let _guard = INDEX_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    load_index(root)
}

pub fn restore_quarantine_entry(
    root: &Path,
    entry_id: &str,
    whitelist: &[String],
) -> Result<String, String> {
    let safe_id = validate_entry_id(entry_id)?;

    let entry = {
        let _guard = INDEX_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let items = load_index(root);
        items
            .into_iter()
            .find(|e| e.id == safe_id)
            .ok_or_else(|| format!("Quarantine entry not found: {safe_id}"))?
    };

    validate_local_path_shape(&entry.original_path)?;
    let dest = Path::new(&entry.original_path);
    if is_protected_path(dest, whitelist) {
        return Err("Refusing to restore quarantined file to a protected path.".to_string());
    }
    if fs::symlink_metadata(dest).is_ok() {
        return Err("Refusing to overwrite an existing file or symlink at restore destination.".to_string());
    }

    let qbin_path = root.join(format!("{safe_id}.qbin"));
    let qbin_meta = fs::symlink_metadata(&qbin_path)
        .map_err(|_| "Missing quarantine blob.".to_string())?;
    if qbin_meta.file_type().is_symlink() || !qbin_meta.is_file() {
        return Err("Quarantine blob must be a regular file.".to_string());
    }
    if qbin_meta.len() > MAX_QUARANTINE_FILE_BYTES {
        return Err("Quarantine blob exceeds maximum size limit.".to_string());
    }

    // Stream-decode into a staging file and verify SHA-256 before creating dest
    let staging = root.join(format!(".restore_{safe_id}_{}.tmp", Uuid::new_v4()));
    let mut reader = BufReader::new(File::open(&qbin_path).map_err(|e| e.to_string())?);
    let mut writer = BufWriter::new(open_private_new(&staging)?);
    let mut hasher = Sha256::new();
    let mut buf = [0u8; STREAM_BUF_SIZE];

    loop {
        let n = reader.read(&mut buf).map_err(|e| {
            let _ = fs::remove_file(&staging);
            e.to_string()
        })?;
        if n == 0 {
            break;
        }
        for b in &mut buf[..n] {
            *b ^= XOR_KEY;
        }
        hasher.update(&buf[..n]);
        if let Err(e) = writer.write_all(&buf[..n]) {
            drop(writer);
            let _ = fs::remove_file(&staging);
            return Err(e.to_string());
        }
    }
    writer.flush().map_err(|e| {
        let _ = fs::remove_file(&staging);
        e.to_string()
    })?;
    drop(writer);
    drop(reader);

    let computed = hex_digest(&hasher.finalize());
    if !computed.eq_ignore_ascii_case(entry.sha256.trim()) {
        let _ = fs::remove_file(&staging);
        return Err("Quarantine integrity check failed: SHA-256 mismatch.".to_string());
    }

    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            let _ = fs::remove_file(&staging);
            e.to_string()
        })?;
    }

    // create_new(true) guarantees we never overwrite an existing file or follow a symlink at dest
    let mut dest_file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dest)
        .map_err(|e| {
            let _ = fs::remove_file(&staging);
            format!("Cannot restore to destination: {e}")
        })?;
    let mut staged_reader = File::open(&staging).map_err(|e| {
        let _ = fs::remove_file(&staging);
        let _ = fs::remove_file(dest);
        e.to_string()
    })?;
    if let Err(e) = std::io::copy(&mut staged_reader, &mut dest_file) {
        drop(dest_file);
        drop(staged_reader);
        let _ = fs::remove_file(&staging);
        let _ = fs::remove_file(dest);
        return Err(e.to_string());
    }
    drop(dest_file);
    drop(staged_reader);

    let _ = fs::remove_file(&staging);
    let _ = fs::remove_file(&qbin_path);

    let _guard = INDEX_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut items = load_index(root);
    items.retain(|e| e.id != safe_id);
    save_index(root, &items)?;
    Ok(entry.original_path)
}

pub fn delete_quarantine_entry(root: &Path, entry_id: &str) -> Result<(), String> {
    let safe_id = validate_entry_id(entry_id)?;
    let _guard = INDEX_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut items = load_index(root);
    let before = items.len();
    items.retain(|e| e.id != safe_id);
    if items.len() == before {
        return Err(format!("Quarantine entry not found: {safe_id}"));
    }
    let qbin_path = root.join(format!("{safe_id}.qbin"));
    if qbin_path.exists() {
        let _ = fs::remove_file(&qbin_path);
    }
    save_index(root, &items)
}
