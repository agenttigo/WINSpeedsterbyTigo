use crate::safety::is_protected_path;
use chrono::Utc;
use rayon::prelude::*;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Instant, UNIX_EPOCH};
use walkdir::WalkDir;
use ws_types::{ExtensionStat, FileEntry, FolderStat, StorageAnalysisResult, CANCELLED_ERR};

const MAX_FOLDERS: usize = 20;
const MAX_LARGEST_FILES: usize = 50;
const MAX_EXTENSIONS: usize = 12;
const MAX_WALK_DEPTH: usize = 32;
const MAX_WALK_ENTRIES: usize = 500_000;

type ExtTotalsMap = HashMap<String, (u64, u64)>;
type WalkDirTotals = (u64, u64, u64, u64, Vec<FileEntry>, ExtTotalsMap);
type DirStatResult = (FolderStat, u64, u64, Vec<FileEntry>, ExtTotalsMap);

fn walk_dir_totals(
    dir: &Path,
    whitelist: &[String],
    cancel: &AtomicBool,
) -> Result<WalkDirTotals, String> {
    let mut total_bytes = 0u64;
    let mut file_count = 0u64;
    let mut dir_count = 0u64;
    let mut skipped = 0u64;
    let mut top_files: Vec<FileEntry> = Vec::new();
    let mut ext_map: HashMap<String, (u64, u64)> = HashMap::new();

    for entry in WalkDir::new(dir)
        .follow_links(false)
        .follow_root_links(false)
        .max_depth(MAX_WALK_DEPTH)
        .into_iter()
        .take(MAX_WALK_ENTRIES)
    {
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED_ERR.to_string());
        }
        let entry = match entry {
            Ok(e) => e,
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        if entry.file_type().is_dir() {
            dir_count += 1;
            continue;
        }
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if is_protected_path(path, whitelist) {
            skipped += 1;
            continue;
        }
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        let size = meta.len();
        total_bytes += size;
        file_count += 1;

        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "(none)".to_string());
        let stat = ext_map.entry(ext.clone()).or_insert((0, 0));
        stat.0 += size;
        stat.1 += 1;

        let should_consider = top_files.len() < MAX_LARGEST_FILES
            || top_files
                .last()
                .map(|f| size > f.size_bytes)
                .unwrap_or(true);
        if should_consider {
            let modified_ts = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let name = entry.file_name().to_string_lossy().to_string();
            top_files.push(FileEntry {
                path: path.to_string_lossy().to_string(),
                name,
                size_bytes: size,
                modified_ts,
                extension: if ext == "(none)" { String::new() } else { ext },
            });
            top_files.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));
            top_files.truncate(MAX_LARGEST_FILES);
        }
    }

    Ok((total_bytes, file_count, dir_count, skipped, top_files, ext_map))
}

pub fn analyze_storage(root: &Path, whitelist: &[String]) -> Result<StorageAnalysisResult, String> {
    analyze_storage_with_progress(root, whitelist, |_, _, _| {})
}

pub fn analyze_storage_with_progress<F>(
    root: &Path,
    whitelist: &[String],
    on_progress: F,
) -> Result<StorageAnalysisResult, String>
where
    F: Fn(u64, u64, &str) + Sync,
{
    let cancel = AtomicBool::new(false);
    analyze_storage_with_progress_cancellable(root, whitelist, &cancel, on_progress)
}

pub fn analyze_storage_with_progress_cancellable<F>(
    root: &Path,
    whitelist: &[String],
    cancel: &AtomicBool,
    on_progress: F,
) -> Result<StorageAnalysisResult, String>
where
    F: Fn(u64, u64, &str) + Sync,
{
    if cancel.load(Ordering::Relaxed) {
        return Err(CANCELLED_ERR.to_string());
    }
    let root_meta = fs::symlink_metadata(root)
        .map_err(|_| format!("Path does not exist: {}", root.display()))?;
    if root_meta.file_type().is_symlink() || !root_meta.is_dir() {
        return Err("Path must be a real directory (symlinks are not permitted).".to_string());
    }

    let start = Instant::now();
    let entries = fs::read_dir(root).map_err(|e| format!("Cannot read directory: {e}"))?;

    let mut subdirs = Vec::new();
    let mut root_files = Vec::new();
    let mut skipped_entries = 0u64;

    for entry in entries {
        match entry {
            Ok(e) => {
                let p = e.path();
                if let Ok(ft) = e.file_type() {
                    if ft.is_dir() {
                        subdirs.push(p);
                    } else if ft.is_file() {
                        root_files.push(p);
                    }
                }
            }
            Err(_) => skipped_entries += 1,
        }
    }

    let total_dirs = subdirs.len() as u64;
    let done_dirs = AtomicUsize::new(0);
    let dir_results_res: Result<Vec<DirStatResult>, String> = subdirs
        .par_iter()
        .map(|dir| {
            if cancel.load(Ordering::Relaxed) {
                return Err(CANCELLED_ERR.to_string());
            }
            let (bytes, files, dirs, skip, top, exts) = walk_dir_totals(dir, whitelist, cancel)?;
            let name = dir
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| dir.to_string_lossy().to_string());
            let current = (done_dirs.fetch_add(1, Ordering::Relaxed) + 1) as u64;
            on_progress(current, total_dirs, &name);
            let stat = FolderStat {
                name,
                path: dir.to_string_lossy().to_string(),
                size_bytes: bytes,
                file_count: files,
                share_percent: 0.0,
            };
            Ok((stat, dirs, skip, top, exts))
        })
        .collect();
    let dir_results = dir_results_res?;

    let mut total_bytes = 0u64;
    let mut file_count = 0u64;
    let mut dir_count = 0u64;
    let mut folders: Vec<FolderStat> = Vec::new();
    let mut largest_files: Vec<FileEntry> = Vec::new();
    let mut ext_totals: HashMap<String, (u64, u64)> = HashMap::new();

    for (folder, dirs, skip, mut top, exts) in dir_results {
        total_bytes += folder.size_bytes;
        file_count += folder.file_count;
        dir_count += dirs;
        skipped_entries += skip;
        if folder.size_bytes > 0 || folder.file_count > 0 {
            folders.push(folder);
        }
        largest_files.append(&mut top);
        for (ext, (b, c)) in exts {
            let entry = ext_totals.entry(ext).or_insert((0, 0));
            entry.0 += b;
            entry.1 += c;
        }
    }

    // Account for direct files in root
    let mut root_files_bytes = 0u64;
    let mut root_files_count = 0u64;
    for path in root_files {
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED_ERR.to_string());
        }
        if is_protected_path(&path, whitelist) {
            skipped_entries += 1;
            continue;
        }
        if let Ok(meta) = fs::symlink_metadata(&path) {
            if meta.file_type().is_symlink() || !meta.is_file() {
                skipped_entries += 1;
                continue;
            }
            let size = meta.len();
            root_files_bytes += size;
            root_files_count += 1;
            total_bytes += size;
            file_count += 1;

            let ext = path
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "(none)".to_string());
            let entry = ext_totals.entry(ext.clone()).or_insert((0, 0));
            entry.0 += size;
            entry.1 += 1;

            let modified_ts = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            largest_files.push(FileEntry {
                path: path.to_string_lossy().to_string(),
                name,
                size_bytes: size,
                modified_ts,
                extension: if ext == "(none)" { String::new() } else { ext },
            });
        }
    }

    if root_files_bytes > 0 {
        folders.push(FolderStat {
            name: "(root files)".to_string(),
            path: root.to_string_lossy().to_string(),
            size_bytes: root_files_bytes,
            file_count: root_files_count,
            share_percent: 0.0,
        });
    }

    folders.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));
    if folders.len() > MAX_FOLDERS {
        let rest = folders.split_off(MAX_FOLDERS);
        let rest_bytes: u64 = rest.iter().map(|f| f.size_bytes).sum();
        let rest_files: u64 = rest.iter().map(|f| f.file_count).sum();
        if rest_bytes > 0 {
            folders.push(FolderStat {
                name: "Other".to_string(),
                path: root.to_string_lossy().to_string(),
                size_bytes: rest_bytes,
                file_count: rest_files,
                share_percent: 0.0,
            });
        }
    }
    for f in &mut folders {
        f.share_percent = if total_bytes > 0 {
            (f.size_bytes as f64 / total_bytes as f64 * 100.0) as f32
        } else {
            0.0
        };
    }

    largest_files.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));
    largest_files.truncate(MAX_LARGEST_FILES);

    let mut extensions: Vec<ExtensionStat> = ext_totals
        .into_iter()
        .map(|(extension, (size_bytes, count))| ExtensionStat {
            extension,
            size_bytes,
            file_count: count,
            share_percent: if total_bytes > 0 {
                (size_bytes as f64 / total_bytes as f64 * 100.0) as f32
            } else {
                0.0
            },
        })
        .collect();
    extensions.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));
    extensions.truncate(MAX_EXTENSIONS);

    Ok(StorageAnalysisResult {
        root_path: root.to_string_lossy().to_string(),
        total_bytes,
        file_count,
        dir_count,
        skipped_entries,
        folders,
        largest_files,
        extensions,
        duration_ms: start.elapsed().as_millis() as u64,
        analyzed_at: Utc::now().to_rfc3339(),
    })
}
