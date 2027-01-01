use crate::safe_delete::{safe_delete_empty_dir_under, safe_delete_file_under};
use crate::safety::is_protected_path;
use chrono::Utc;
use glob::Pattern;
use rayon::prelude::*;
use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Instant, UNIX_EPOCH};
use walkdir::WalkDir;
use ws_platform::SystemProvider;
use ws_types::{
    CleanExecutionResult, CleanRuleOutcome, CleanerRule, CleanerScanItem, CleanerScanResult,
    FileEntry, ScanItemStatus, CANCELLED_ERR,
};

const MAX_SAMPLE_FILES: usize = 25;
const MAX_WALK_DEPTH: usize = 32;
const MAX_WALK_ENTRIES: usize = 500_000;

fn is_real_dir(p: &Path) -> bool {
    fs::symlink_metadata(p)
        .map(|m| m.is_dir() && !is_reparse_meta(&m))
        .unwrap_or(false)
}

pub fn load_default_rules() -> Vec<CleanerRule> {
    let raw = include_str!("../rules/cleaner_rules.json");
    serde_json::from_str(raw).expect("embedded cleaner_rules.json must be valid JSON")
}

fn compile_patterns(patterns: &[String]) -> Vec<Pattern> {
    patterns
        .iter()
        .filter_map(|p| Pattern::new(&p.to_lowercase()).ok())
        .collect()
}

fn matches_patterns(file_name: &str, compiled: &[Pattern]) -> bool {
    if compiled.is_empty() {
        return true;
    }
    let lower = file_name.to_lowercase();
    compiled.iter().any(|p| p.matches(&lower))
}

fn file_entry_from_path(path: &Path, size_bytes: u64, modified_ts: i64) -> FileEntry {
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
        size_bytes,
        modified_ts,
        extension,
    }
}

fn resolve_rule_paths(provider: &dyn SystemProvider, rule: &CleanerRule) -> Vec<PathBuf> {
    let mut resolved = Vec::new();
    for raw in &rule.paths {
        if let Some(p) = provider.expand_env_path(raw) {
            // For Firefox Profiles, dive into cache2 subdirectories only to avoid touching bookmarks/logins
            if rule.id == "browser_firefox_cache" && p.exists() {
                if let Ok(entries) = fs::read_dir(&p) {
                    for entry in entries.flatten() {
                        let cache2 = entry.path().join("cache2");
                        if cache2.exists() {
                            resolved.push(cache2);
                        }
                    }
                }
            } else {
                resolved.push(p);
            }
        }
    }
    resolved
}

fn scan_single_rule(
    provider: &dyn SystemProvider,
    rule: &CleanerRule,
    whitelist: &[String],
    cancel: &AtomicBool,
) -> Result<CleanerScanItem, String> {
    if cancel.load(Ordering::Relaxed) {
        return Err(CANCELLED_ERR.to_string());
    }
    let elevated = provider.is_elevated();

    if rule.is_recycle_bin {
        return Ok(match provider.query_recycle_bin() {
            Ok((bytes, count)) => CleanerScanItem {
                rule_id: rule.id.clone(),
                category: rule.category,
                name_hu: rule.name_hu.clone(),
                name_en: rule.name_en.clone(),
                description_hu: rule.description_hu.clone(),
                description_en: rule.description_en.clone(),
                risk: rule.risk,
                requires_admin: rule.requires_admin,
                default_enabled: rule.default_enabled,
                is_recycle_bin: true,
                file_count: count,
                total_bytes: bytes,
                sample_files: Vec::new(),
                resolved_paths: vec!["Recycle Bin".to_string()],
                status: ScanItemStatus::Ready,
                message: None,
            },
            Err(err) => CleanerScanItem {
                rule_id: rule.id.clone(),
                category: rule.category,
                name_hu: rule.name_hu.clone(),
                name_en: rule.name_en.clone(),
                description_hu: rule.description_hu.clone(),
                description_en: rule.description_en.clone(),
                risk: rule.risk,
                requires_admin: rule.requires_admin,
                default_enabled: rule.default_enabled,
                is_recycle_bin: true,
                file_count: 0,
                total_bytes: 0,
                sample_files: Vec::new(),
                resolved_paths: Vec::new(),
                status: ScanItemStatus::Error,
                message: Some(err),
            },
        });
    }

    if rule.requires_admin && !elevated {
        return Ok(CleanerScanItem {
            rule_id: rule.id.clone(),
            category: rule.category,
            name_hu: rule.name_hu.clone(),
            name_en: rule.name_en.clone(),
            description_hu: rule.description_hu.clone(),
            description_en: rule.description_en.clone(),
            risk: rule.risk,
            requires_admin: true,
            default_enabled: rule.default_enabled,
            is_recycle_bin: false,
            file_count: 0,
            total_bytes: 0,
            sample_files: Vec::new(),
            resolved_paths: Vec::new(),
            status: ScanItemStatus::SkippedAdmin,
            message: Some("Administrator privileges required".to_string()),
        });
    }

    let paths = resolve_rule_paths(provider, rule);
    let existing_paths: Vec<PathBuf> = paths.into_iter().filter(|p| is_real_dir(p)).collect();

    if existing_paths.is_empty() {
        return Ok(CleanerScanItem {
            rule_id: rule.id.clone(),
            category: rule.category,
            name_hu: rule.name_hu.clone(),
            name_en: rule.name_en.clone(),
            description_hu: rule.description_hu.clone(),
            description_en: rule.description_en.clone(),
            risk: rule.risk,
            requires_admin: rule.requires_admin,
            default_enabled: rule.default_enabled,
            is_recycle_bin: false,
            file_count: 0,
            total_bytes: 0,
            sample_files: Vec::new(),
            resolved_paths: Vec::new(),
            status: ScanItemStatus::NotFound,
            message: None,
        });
    }

    let compiled = compile_patterns(&rule.patterns);
    let mut file_count = 0u64;
    let mut total_bytes = 0u64;
    let mut samples: Vec<FileEntry> = Vec::new();
    let mut resolved_str = Vec::new();

    for root in existing_paths {
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED_ERR.to_string());
        }
        resolved_str.push(root.to_string_lossy().to_string());
        for entry in WalkDir::new(&root)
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
            let fname = entry.file_name().to_string_lossy();
            if !matches_patterns(&fname, &compiled) {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                let size = meta.len();
                let modified_ts = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                file_count += 1;
                total_bytes += size;

                if samples.len() < MAX_SAMPLE_FILES {
                    samples.push(file_entry_from_path(path, size, modified_ts));
                } else if let Some(min_pos) = samples
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, f)| f.size_bytes)
                    .map(|(i, _)| i)
                {
                    if size > samples[min_pos].size_bytes {
                        samples[min_pos] = file_entry_from_path(path, size, modified_ts);
                    }
                }
            }
        }
    }

    samples.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));

    Ok(CleanerScanItem {
        rule_id: rule.id.clone(),
        category: rule.category,
        name_hu: rule.name_hu.clone(),
        name_en: rule.name_en.clone(),
        description_hu: rule.description_hu.clone(),
        description_en: rule.description_en.clone(),
        risk: rule.risk,
        requires_admin: rule.requires_admin,
        default_enabled: rule.default_enabled,
        is_recycle_bin: false,
        file_count,
        total_bytes,
        sample_files: samples,
        resolved_paths: resolved_str,
        status: ScanItemStatus::Ready,
        message: None,
    })
}

pub fn scan_rules(
    provider: &dyn SystemProvider,
    rules: &[CleanerRule],
    whitelist: &[String],
) -> CleanerScanResult {
    scan_rules_with_progress(provider, rules, whitelist, |_, _, _, _| {})
}

pub fn scan_rules_with_progress<F>(
    provider: &dyn SystemProvider,
    rules: &[CleanerRule],
    whitelist: &[String],
    on_progress: F,
) -> CleanerScanResult
where
    F: Fn(u64, u64, &str, &str) + Sync,
{
    let cancel = AtomicBool::new(false);
    scan_rules_with_progress_cancellable(provider, rules, whitelist, &cancel, on_progress)
        .expect("non-cancellable scan_rules_with_progress cannot be cancelled")
}

pub fn scan_rules_with_progress_cancellable<F>(
    provider: &dyn SystemProvider,
    rules: &[CleanerRule],
    whitelist: &[String],
    cancel: &AtomicBool,
    on_progress: F,
) -> Result<CleanerScanResult, String>
where
    F: Fn(u64, u64, &str, &str) + Sync,
{
    if cancel.load(Ordering::Relaxed) {
        return Err(CANCELLED_ERR.to_string());
    }
    let start = Instant::now();
    let total = rules.len() as u64;
    let done = AtomicUsize::new(0);
    let results: Result<Vec<CleanerScanItem>, String> = rules
        .par_iter()
        .map(|rule| {
            let item = scan_single_rule(provider, rule, whitelist, cancel)?;
            let current = (done.fetch_add(1, Ordering::Relaxed) + 1) as u64;
            on_progress(current, total, &rule.name_hu, &rule.name_en);
            Ok(item)
        })
        .collect();
    let items = results?;

    let total_bytes = items.iter().map(|i| i.total_bytes).sum();
    let total_files = items.iter().map(|i| i.file_count).sum();

    Ok(CleanerScanResult {
        items,
        total_bytes,
        total_files,
        duration_ms: start.elapsed().as_millis() as u64,
        scanned_at: Utc::now().to_rfc3339(),
    })
}

pub fn clean_rules(
    provider: &dyn SystemProvider,
    rules: &[CleanerRule],
    selected_ids: &[String],
    whitelist: &[String],
) -> CleanExecutionResult {
    clean_rules_with_progress(provider, rules, selected_ids, whitelist, |_, _, _, _| {})
}

pub fn clean_rules_with_progress<F>(
    provider: &dyn SystemProvider,
    rules: &[CleanerRule],
    selected_ids: &[String],
    whitelist: &[String],
    on_progress: F,
) -> CleanExecutionResult
where
    F: Fn(u64, u64, &str, &str),
{
    let start = Instant::now();
    let selected: HashSet<&str> = selected_ids.iter().map(|s| s.as_str()).collect();
    let elevated = provider.is_elevated();

    let active_rules: Vec<&CleanerRule> = rules
        .iter()
        .filter(|r| selected.contains(r.id.as_str()) && (!r.requires_admin || elevated))
        .collect();
    let active_total = active_rules.len() as u64;

    let mut total_deleted = 0u64;
    let mut total_freed = 0u64;
    let mut total_skipped = 0u64;
    let mut errors = Vec::new();
    let mut outcomes = Vec::new();

    for (idx, rule) in active_rules.into_iter().enumerate() {
        on_progress((idx + 1) as u64, active_total, &rule.name_hu, &rule.name_en);

        if rule.is_recycle_bin {
            match provider.empty_recycle_bin() {
                Ok((freed, deleted)) => {
                    total_deleted += deleted;
                    total_freed += freed;
                    outcomes.push(CleanRuleOutcome {
                        rule_id: rule.id.clone(),
                        name_hu: rule.name_hu.clone(),
                        name_en: rule.name_en.clone(),
                        deleted_files: deleted,
                        freed_bytes: freed,
                        skipped_files: 0,
                    });
                }
                Err(e) => errors.push(format!("{}: {}", rule.id, e)),
            }
            continue;
        }

        let compiled = compile_patterns(&rule.patterns);
        let paths = resolve_rule_paths(provider, rule);
        let mut deleted = 0u64;
        let mut freed = 0u64;
        let mut skipped = 0u64;

        for root in paths {
            if !is_real_dir(&root) {
                continue;
            }
            for entry in WalkDir::new(&root)
                .follow_links(false)
                .follow_root_links(false)
                .max_depth(MAX_WALK_DEPTH)
                .into_iter()
                .take(MAX_WALK_ENTRIES)
                .filter_map(Result::ok)
            {
                if !entry.file_type().is_file() {
                    continue;
                }
                let path = entry.path();
                if is_protected_path(path, whitelist) || has_reparse_ancestor_from(&root, path) {
                    skipped += 1;
                    continue;
                }
                let fname = entry.file_name().to_string_lossy();
                if !matches_patterns(&fname, &compiled) {
                    continue;
                }
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                match safe_delete_file_under(Some(&root), path, whitelist) {
                    Ok(()) => {
                        deleted += 1;
                        freed += size;
                    }
                    Err(_) => {
                        // Gracefully skip locked/in-use/permission-denied/reparse files
                        skipped += 1;
                    }
                }
            }
        }

        total_deleted += deleted;
        total_freed += freed;
        total_skipped += skipped;
        outcomes.push(CleanRuleOutcome {
            rule_id: rule.id.clone(),
            name_hu: rule.name_hu.clone(),
            name_en: rule.name_en.clone(),
            deleted_files: deleted,
            freed_bytes: freed,
            skipped_files: skipped,
        });
    }

    CleanExecutionResult {
        deleted_files: total_deleted,
        freed_bytes: total_freed,
        skipped_files: total_skipped,
        errors,
        outcomes,
        duration_ms: start.elapsed().as_millis() as u64,
        completed_at: Utc::now().to_rfc3339(),
    }
}

pub fn delete_specific_files(paths: &[String], whitelist: &[String]) -> CleanExecutionResult {
    let start = Instant::now();
    let mut deleted = 0u64;
    let mut freed = 0u64;
    let mut skipped = 0u64;
    let mut errors = Vec::new();

    for raw in paths {
        if raw.contains('\0') || raw.starts_with(r"\\") || raw.starts_with("//") {
            skipped += 1;
            errors.push("Blocked invalid or network path.".to_string());
            continue;
        }
        let p = Path::new(raw);
        if !p.is_absolute()
            || p.components()
                .any(|c| matches!(c, Component::ParentDir))
        {
            skipped += 1;
            errors.push("Blocked relative or traversal path.".to_string());
            continue;
        }
        let meta = match fs::symlink_metadata(p) {
            Ok(m) => m,
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        if is_reparse_meta(&meta) || !meta.is_file() {
            skipped += 1;
            errors.push("Blocked symlink or non-regular file.".to_string());
            continue;
        }
        if is_protected_path(p, whitelist) {
            skipped += 1;
            errors.push(format!("Blocked protected path: {raw}"));
            continue;
        }
        let size = meta.len();
        match safe_delete_file_under(None, p, whitelist) {
            Ok(()) => {
                deleted += 1;
                freed += size;
            }
            Err(e) => {
                skipped += 1;
                errors.push(format!("{raw}: {e}"));
            }
        }
    }

    CleanExecutionResult {
        deleted_files: deleted,
        freed_bytes: freed,
        skipped_files: skipped,
        errors,
        outcomes: Vec::new(),
        duration_ms: start.elapsed().as_millis() as u64,
        completed_at: Utc::now().to_rfc3339(),
    }
}

fn path_normal_depth(p: &Path) -> usize {
    p.components()
        .filter(|c| matches!(c, Component::Normal(_)))
        .count()
}

fn is_broad_app_data_root(p: &Path) -> bool {
    let norm = p.to_string_lossy().replace('\\', "/").to_lowercase();
    let segs: Vec<&str> = norm
        .split('/')
        .map(|s| s.trim_end_matches(['.', ' ']))
        .filter(|s| !s.is_empty())
        .collect();
    let normalized = format!("/{}", segs.join("/"));
    normalized.ends_with("/appdata")
        || normalized.ends_with("/appdata/local")
        || normalized.ends_with("/appdata/roaming")
        || normalized.ends_with("/appdata/locallow")
        || normalized.ends_with("/programdata")
        || normalized.ends_with("/programdata/winspeedster")
        || normalized.ends_with("/program files")
        || normalized.ends_with("/program files (x86)")
        || normalized.ends_with("/users")
}

fn is_reparse_meta(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_type().is_symlink() || meta.file_attributes() & 0x0000_0400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

/// Returns `true` if `root` or any path component between `root` and `target` is a symlink/junction.
pub fn has_reparse_ancestor_from(root: &Path, target: &Path) -> bool {
    let Ok(rel) = target.strip_prefix(root) else {
        return true;
    };
    let mut cur = root.to_path_buf();
    if fs::symlink_metadata(&cur)
        .map(|m| is_reparse_meta(&m))
        .unwrap_or(true)
    {
        return true;
    }
    for comp in rel.components() {
        cur.push(comp);
        if fs::symlink_metadata(&cur)
            .map(|m| is_reparse_meta(&m))
            .unwrap_or(true)
        {
            return true;
        }
    }
    false
}

/// Safely removes leftover application files or directories confined strictly under `allowed_roots`.
/// Rejects symlinks, ancestor junctions, traversal, UNC paths, protected OS folders, whitelisted paths, and shallow roots.
pub fn delete_leftover_paths_confined(
    paths: &[String],
    allowed_roots: Option<&[PathBuf]>,
    whitelist: &[String],
) -> CleanExecutionResult {
    let start = Instant::now();
    let mut deleted = 0u64;
    let mut freed = 0u64;
    let mut skipped = 0u64;
    let mut errors = Vec::new();

    for raw in paths {
        if raw.contains('\0') || raw.starts_with(r"\\") || raw.starts_with("//") {
            skipped += 1;
            errors.push("Blocked invalid or network path.".to_string());
            continue;
        }
        let p = Path::new(raw);
        if !p.is_absolute()
            || p.components()
                .any(|c| matches!(c, Component::ParentDir))
            || path_normal_depth(p) < 3
            || is_broad_app_data_root(p)
        {
            skipped += 1;
            errors.push(format!("Blocked unsafe or shallow leftover path: {raw}"));
            continue;
        }
        if is_protected_path(p, whitelist) {
            skipped += 1;
            errors.push(format!("Blocked protected path: {raw}"));
            continue;
        }
        let matched_root: Option<&Path> = if let Some(roots) = allowed_roots {
            let found = roots.iter().find(|r| {
                if let (Ok(cr), Ok(cp)) = (fs::canonicalize(r), fs::canonicalize(p)) {
                    cp != cr && cp.starts_with(&cr) && !has_reparse_ancestor_from(r, p)
                } else {
                    false
                }
            });
            if let Some(r) = found {
                Some(r.as_path())
            } else {
                skipped += 1;
                errors.push("Blocked leftover path outside allowed roots.".to_string());
                continue;
            }
        } else {
            None
        };
        let meta = match fs::symlink_metadata(p) {
            Ok(m) => m,
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        if is_reparse_meta(&meta) {
            skipped += 1;
            errors.push("Blocked symlink leftover path.".to_string());
            continue;
        }

        if meta.is_file() {
            let size = meta.len();
            match safe_delete_file_under(matched_root, p, whitelist) {
                Ok(()) => {
                    deleted += 1;
                    freed += size;
                }
                Err(e) => {
                    skipped += 1;
                    errors.push(format!("{raw}: {e}"));
                }
            }
            continue;
        }

        if meta.is_dir() {
            let mut dirs_to_remove = Vec::new();
            for entry in WalkDir::new(p)
                .follow_links(false)
                .follow_root_links(false)
                .contents_first(true)
                .max_depth(MAX_WALK_DEPTH)
                .into_iter()
                .take(MAX_WALK_ENTRIES)
                .filter_map(Result::ok)
            {
                let ep = entry.path();
                if has_reparse_ancestor_from(p, ep) {
                    skipped += 1;
                    continue;
                }
                let em = match fs::symlink_metadata(ep) {
                    Ok(m) => m,
                    Err(_) => {
                        skipped += 1;
                        continue;
                    }
                };
                if is_reparse_meta(&em) {
                    skipped += 1;
                    continue;
                }
                if is_protected_path(ep, whitelist) {
                    skipped += 1;
                    continue;
                }
                if em.is_file() {
                    let size = em.len();
                    // Confine children strictly inside leftover dir `p` to block sibling-root junction swaps.
                    match safe_delete_file_under(Some(p), ep, whitelist) {
                        Ok(()) => {
                            deleted += 1;
                            freed += size;
                        }
                        Err(_) => {
                            skipped += 1;
                        }
                    }
                } else if em.is_dir() {
                    dirs_to_remove.push(ep.to_path_buf());
                }
            }
            for d in dirs_to_remove {
                let dir_root = if d.as_path() == p {
                    matched_root
                } else {
                    Some(p)
                };
                let _ = safe_delete_empty_dir_under(dir_root, &d, whitelist);
            }
        }
    }

    CleanExecutionResult {
        deleted_files: deleted,
        freed_bytes: freed,
        skipped_files: skipped,
        errors,
        outcomes: Vec::new(),
        duration_ms: start.elapsed().as_millis() as u64,
        completed_at: Utc::now().to_rfc3339(),
    }
}

/// Safely removes leftover application files or directories after strict validation.
pub fn delete_leftover_paths(paths: &[String], whitelist: &[String]) -> CleanExecutionResult {
    delete_leftover_paths_confined(paths, None, whitelist)
}
