use crate::safety::is_protected_path;
use chrono::Utc;
use rayon::prelude::*;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Instant, UNIX_EPOCH};
use walkdir::WalkDir;
use ws_types::{DuplicateGroup, DuplicateScanResult, FileEntry, CANCELLED_ERR};

const PARTIAL_WINDOW: usize = 4096;
const MAX_WALK_DEPTH: usize = 32;
const MAX_WALK_ENTRIES: usize = 500_000;

fn to_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

fn partial_hash(path: &Path, size: u64) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; PARTIAL_WINDOW];

    let read_head = file.read(&mut buf).ok()?;
    hasher.update(&buf[..read_head]);

    if size > PARTIAL_WINDOW as u64 {
        let tail_start = size.saturating_sub(PARTIAL_WINDOW as u64);
        file.seek(SeekFrom::Start(tail_start)).ok()?;
        let read_tail = file.read(&mut buf).ok()?;
        hasher.update(&buf[..read_tail]);
    }
    hasher.update(size.to_le_bytes());
    Some(to_hex(&hasher.finalize()))
}

fn full_hash(path: &Path, cancel: &AtomicBool) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65_536];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Some(to_hex(&hasher.finalize()))
}

fn make_file_entry(path: &Path, size: u64) -> FileEntry {
    let modified_ts = path
        .metadata()
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string_lossy().to_string());
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    FileEntry {
        path: path.to_string_lossy().to_string(),
        name,
        size_bytes: size,
        modified_ts,
        extension,
    }
}

pub fn find_duplicates(
    root: &Path,
    min_size_bytes: u64,
    whitelist: &[String],
) -> Result<DuplicateScanResult, String> {
    find_duplicates_with_progress(root, min_size_bytes, whitelist, |_, _, _, _, _| {})
}

pub fn find_duplicates_with_progress<F>(
    root: &Path,
    min_size_bytes: u64,
    whitelist: &[String],
    on_progress: F,
) -> Result<DuplicateScanResult, String>
where
    F: Fn(u64, u64, &str, &str, Option<String>),
{
    let cancel = AtomicBool::new(false);
    find_duplicates_with_progress_cancellable(root, min_size_bytes, whitelist, &cancel, on_progress)
}

pub fn find_duplicates_with_progress_cancellable<F>(
    root: &Path,
    min_size_bytes: u64,
    whitelist: &[String],
    cancel: &AtomicBool,
    on_progress: F,
) -> Result<DuplicateScanResult, String>
where
    F: Fn(u64, u64, &str, &str, Option<String>),
{
    if cancel.load(Ordering::Relaxed) {
        return Err(CANCELLED_ERR.to_string());
    }
    let root_meta = std::fs::symlink_metadata(root)
        .map_err(|_| format!("Path does not exist: {}", root.display()))?;
    if root_meta.file_type().is_symlink() || !root_meta.is_dir() {
        return Err("Scan root must be a real directory (symlinks are not permitted).".to_string());
    }
    let start = Instant::now();
    let min_bytes = min_size_bytes.max(1);

    // Stage 1: Group by exact file size
    on_progress(
        1,
        3,
        "1/3: Fájlok feltérképezése és méret szerinti csoportosítás",
        "1/3: Discovering files and grouping by exact size",
        None,
    );
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    let mut scanned_files = 0u64;

    for entry in WalkDir::new(root)
        .follow_links(false)
        .follow_root_links(false)
        .max_depth(MAX_WALK_DEPTH)
        .into_iter()
        .take(MAX_WALK_ENTRIES)
        .filter_map(Result::ok)
    {
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED_ERR.to_string());
        }
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if is_protected_path(path, whitelist) {
            continue;
        }
        if let Ok(meta) = entry.metadata() {
            scanned_files += 1;
            let size = meta.len();
            if size >= min_bytes {
                by_size.entry(size).or_default().push(path.to_path_buf());
            }
        }
    }

    let size_candidates: Vec<(u64, Vec<PathBuf>)> = by_size
        .into_iter()
        .filter(|(_, paths)| paths.len() > 1)
        .collect();

    // Stage 2: Fast partial SHA-256 (head 4 KB + tail 4 KB)
    on_progress(
        2,
        3,
        "2/3: Gyors előszűrés (első és utolsó 4 KB hash)",
        "2/3: Fast partial hash pre-filter (head and tail 4 KB)",
        Some(format!("{} csoport / groups", size_candidates.len())),
    );
    let partial_groups_res: Result<Vec<(u64, Vec<PathBuf>)>, String> = size_candidates
        .into_par_iter()
        .map(|(size, paths)| {
            if cancel.load(Ordering::Relaxed) {
                return Err(CANCELLED_ERR.to_string());
            }
            let mut map: HashMap<String, Vec<PathBuf>> = HashMap::new();
            for p in paths {
                if cancel.load(Ordering::Relaxed) {
                    return Err(CANCELLED_ERR.to_string());
                }
                if let Some(h) = partial_hash(&p, size) {
                    map.entry(h).or_default().push(p);
                }
            }
            Ok(map
                .into_values()
                .filter(|g| g.len() > 1)
                .map(|g| (size, g))
                .collect::<Vec<_>>())
        })
        .try_reduce(Vec::new, |mut acc, mut part| {
            acc.append(&mut part);
            Ok(acc)
        });
    let partial_groups = partial_groups_res?;

    // Stage 3: Full SHA-256 verification
    on_progress(
        3,
        3,
        "3/3: Teljes SHA-256 ellenőrzés",
        "3/3: Full SHA-256 verification",
        Some(format!("{} jelölt csoport / candidates", partial_groups.len())),
    );
    let groups_res: Result<Vec<DuplicateGroup>, String> = partial_groups
        .into_par_iter()
        .map(|(size, paths)| {
            if cancel.load(Ordering::Relaxed) {
                return Err(CANCELLED_ERR.to_string());
            }
            let mut map: HashMap<String, Vec<PathBuf>> = HashMap::new();
            for p in paths {
                if cancel.load(Ordering::Relaxed) {
                    return Err(CANCELLED_ERR.to_string());
                }
                if let Some(h) = full_hash(&p, cancel) {
                    map.entry(h).or_default().push(p);
                }
            }
            if cancel.load(Ordering::Relaxed) {
                return Err(CANCELLED_ERR.to_string());
            }
            Ok(map
                .into_iter()
                .filter(|(_, g)| g.len() > 1)
                .map(|(hash, mut g)| {
                    g.sort();
                    let wasted = size.saturating_mul((g.len() as u64).saturating_sub(1));
                    let files = g.iter().map(|p| make_file_entry(p, size)).collect();
                    DuplicateGroup {
                        hash,
                        size_bytes: size,
                        wasted_bytes: wasted,
                        files,
                    }
                })
                .collect::<Vec<_>>())
        })
        .try_reduce(Vec::new, |mut acc, mut part| {
            acc.append(&mut part);
            Ok(acc)
        });
    let mut groups = groups_res?;

    groups.sort_by(|a, b| b.wasted_bytes.cmp(&a.wasted_bytes));
    let total_duplicate_files = groups
        .iter()
        .map(|g| g.files.len().saturating_sub(1) as u64)
        .sum();
    let total_wasted_bytes = groups
        .iter()
        .fold(0u64, |acc, g| acc.saturating_add(g.wasted_bytes));

    Ok(DuplicateScanResult {
        root_path: root.to_string_lossy().to_string(),
        groups,
        total_duplicate_files,
        total_wasted_bytes,
        scanned_files,
        duration_ms: start.elapsed().as_millis() as u64,
        scanned_at: Utc::now().to_rfc3339(),
    })
}
