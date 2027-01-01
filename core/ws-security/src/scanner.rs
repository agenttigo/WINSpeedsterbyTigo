use chrono::Utc;
use rayon::prelude::*;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;
use uuid::Uuid;
use walkdir::WalkDir;
use ws_cleaner::is_protected_path;
use ws_platform::SystemProvider;
use ws_types::{
    SecurityScanMode, SecurityScanResult, ThreatFinding, ThreatSeverity, ThreatSource,
    CANCELLED_ERR,
};

const MAX_SCAN_FILE_BYTES: u64 = 25 * 1024 * 1024;
const CONTENT_SAMPLE_BYTES: usize = 2 * 1024 * 1024;
const DEFAULT_MAX_SCAN_DEPTH: usize = 32;
const MAX_COLLECTED_FILES: usize = 250_000;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ThreatRule {
    name: String,
    title: String,
    description_hu: String,
    description_en: String,
    severity: ThreatSeverity,
    require_all: Vec<String>,
    require_any: Vec<String>,
}

fn load_rules() -> Vec<ThreatRule> {
    let raw = include_str!("../rules/threat_rules.json");
    serde_json::from_str(raw).expect("embedded threat_rules.json must be valid JSON")
}

pub fn compute_sha256(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65_536];
    loop {
        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for b in digest {
        hex.push_str(&format!("{b:02x}"));
    }
    Ok(hex)
}

fn has_double_extension_masquerade(file_name: &str) -> bool {
    let lower = file_name.to_lowercase();
    let patterns = [
        ".pdf.exe", ".doc.exe", ".docx.exe", ".xls.exe", ".xlsx.exe",
        ".jpg.exe", ".png.exe", ".txt.exe", ".pdf.scr", ".jpg.scr",
        ".png.scr", ".xlsx.scr", ".txt.bat", ".pdf.vbs", ".doc.cmd",
        ".pdf.ps1", ".jpg.bat",
    ];
    patterns.iter().any(|p| lower.ends_with(p))
}

fn is_scannable_content_file(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "ps1" | "psm1" | "bat" | "cmd" | "vbs" | "vbe" | "js" | "jse" | "wsf" | "hta"
            | "py" | "txt" | "cfg" | "conf" | "ini" | "json" | "xml" | "reg"
            | "exe" | "dll" | "scr" | "msi" | "com"
    )
}

fn inspect_file(path: &Path, rules: &[ThreatRule]) -> Vec<ThreatFinding> {
    let mut findings = Vec::new();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let path_str = path.to_string_lossy().to_string();

    let mut cached_sha: Option<String> = None;
    let mut get_sha = || -> Option<String> {
        if cached_sha.is_none() {
            cached_sha = compute_sha256(path).ok();
        }
        cached_sha.clone()
    };

    if has_double_extension_masquerade(&name) {
        findings.push(ThreatFinding {
            id: Uuid::new_v4().to_string(),
            title: format!("Double-extension masquerade: {name}"),
            description_hu: "Dokumentumnak vagy képnek álcázott futtatható fájl (kettős kiterjesztés).".to_string(),
            description_en: "Executable disguised with a document or image double extension.".to_string(),
            severity: ThreatSeverity::High,
            source: ThreatSource::Heuristic,
            file_path: Some(path_str.clone()),
            sha256: get_sha(),
            rule_name: "WS_Heuristic_DoubleExtension".to_string(),
            can_quarantine: true,
        });
    }

    if !is_scannable_content_file(path) {
        return findings;
    }

    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return findings;
    };
    if meta.file_type().is_symlink() || !meta.is_file() {
        return findings;
    }
    let Ok(file) = File::open(path) else {
        return findings;
    };
    let mut buf = Vec::new();
    let _ = file.take(CONTENT_SAMPLE_BYTES as u64).read_to_end(&mut buf);
    if buf.is_empty() {
        return findings;
    }

    // Lossy lowercase UTF-8 conversion is safe and fast for ASCII/script IOC matching
    let haystack = String::from_utf8_lossy(&buf).to_lowercase();

    for rule in rules {
        let all_match = rule
            .require_all
            .iter()
            .all(|needle| haystack.contains(needle));
        if !all_match {
            continue;
        }
        let any_match = rule.require_any.is_empty()
            || rule
                .require_any
                .iter()
                .any(|needle| haystack.contains(needle));
        if !any_match {
            continue;
        }

        findings.push(ThreatFinding {
            id: Uuid::new_v4().to_string(),
            title: rule.title.clone(),
            description_hu: rule.description_hu.clone(),
            description_en: rule.description_en.clone(),
            severity: rule.severity,
            source: ThreatSource::SignatureEngine,
            file_path: Some(path_str.clone()),
            sha256: get_sha(),
            rule_name: rule.name.clone(),
            can_quarantine: true,
        });
    }

    findings
}

fn collect_files(
    roots: &[(PathBuf, Option<usize>)],
    whitelist: &[String],
    cancel: &AtomicBool,
) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    for (root, max_depth) in roots {
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED_ERR.to_string());
        }
        if files.len() >= MAX_COLLECTED_FILES {
            break;
        }
        let Ok(meta) = std::fs::symlink_metadata(root) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_dir() {
            continue;
        }
        let walker = WalkDir::new(root)
            .follow_links(false)
            .follow_root_links(false)
            .max_depth(max_depth.unwrap_or(DEFAULT_MAX_SCAN_DEPTH));
        for entry in walker.into_iter().filter_map(Result::ok) {
            if cancel.load(Ordering::Relaxed) {
                return Err(CANCELLED_ERR.to_string());
            }
            if files.len() >= MAX_COLLECTED_FILES {
                break;
            }
            if !entry.file_type().is_file() {
                continue;
            }
            let p = entry.path();
            if is_protected_path(p, whitelist) {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                if meta.len() > 0 && meta.len() <= MAX_SCAN_FILE_BYTES {
                    files.push(p.to_path_buf());
                }
            }
        }
    }
    Ok(files)
}

fn scan_collected_files<F>(
    files: &[PathBuf],
    rules: &[ThreatRule],
    cancel: &AtomicBool,
    on_progress: &F,
) -> Result<Vec<ThreatFinding>, String>
where
    F: Fn(u64, u64) + Sync,
{
    let total = files.len() as u64;
    let done = AtomicUsize::new(0);
    let step = (total / 40).max(1);
    files
        .par_iter()
        .map(|p| {
            if cancel.load(Ordering::Relaxed) {
                return Err(CANCELLED_ERR.to_string());
            }
            let findings = inspect_file(p, rules);
            let cur = (done.fetch_add(1, Ordering::Relaxed) + 1) as u64;
            if cur == 1 || cur == total || cur.is_multiple_of(step) {
                on_progress(cur, total);
            }
            Ok(findings)
        })
        .try_reduce(Vec::new, |mut acc, mut part| {
            acc.append(&mut part);
            Ok(acc)
        })
}

fn sort_findings(findings: &mut [ThreatFinding]) {
    findings.sort_by(|a, b| b.severity.cmp(&a.severity).then_with(|| a.title.cmp(&b.title)));
}

pub fn scan_directory(root: &Path, whitelist: &[String]) -> Result<SecurityScanResult, String> {
    let cancel = AtomicBool::new(false);
    scan_directory_cancellable(root, whitelist, &cancel, |_, _| {})
}

pub fn scan_directory_cancellable<F>(
    root: &Path,
    whitelist: &[String],
    cancel: &AtomicBool,
    on_progress: F,
) -> Result<SecurityScanResult, String>
where
    F: Fn(u64, u64) + Sync,
{
    if cancel.load(Ordering::Relaxed) {
        return Err(CANCELLED_ERR.to_string());
    }
    let root_meta = std::fs::symlink_metadata(root)
        .map_err(|_| format!("Scan path does not exist: {}", root.display()))?;
    if root_meta.file_type().is_symlink() || !root_meta.is_dir() {
        return Err("Scan path must be a real directory (symlinks are not permitted).".to_string());
    }
    let start = Instant::now();
    let rules = load_rules();
    let files = collect_files(&[(root.to_path_buf(), None)], whitelist, cancel)?;
    let scanned_files = files.len() as u64;
    let mut findings = scan_collected_files(&files, &rules, cancel, &on_progress)?;
    sort_findings(&mut findings);

    Ok(SecurityScanResult {
        mode: SecurityScanMode::CustomFolder,
        scanned_files,
        duration_ms: start.elapsed().as_millis() as u64,
        findings,
        defender_summary: None,
        scanned_at: Utc::now().to_rfc3339(),
    })
}

pub fn run_quick_scan(
    provider: &dyn SystemProvider,
    whitelist: &[String],
) -> Result<SecurityScanResult, String> {
    let cancel = AtomicBool::new(false);
    run_quick_scan_cancellable(provider, whitelist, &cancel, |_, _| {})
}

pub fn run_quick_scan_cancellable<F>(
    provider: &dyn SystemProvider,
    whitelist: &[String],
    cancel: &AtomicBool,
    on_progress: F,
) -> Result<SecurityScanResult, String>
where
    F: Fn(u64, u64) + Sync,
{
    if cancel.load(Ordering::Relaxed) {
        return Err(CANCELLED_ERR.to_string());
    }
    let start = Instant::now();
    let rules = load_rules();
    let mut roots = Vec::new();
    for (raw, depth) in [
        ("%TEMP%", Some(4)),
        ("%USERPROFILE%\\Downloads", Some(4)),
        ("%LOCALAPPDATA%\\Temp", Some(4)),
        ("%APPDATA%", Some(3)),
    ] {
        if let Some(p) = provider.expand_env_path(raw) {
            if p.exists() {
                roots.push((p, depth));
            }
        }
    }
    let files = collect_files(&roots, whitelist, cancel)?;
    let scanned_files = files.len() as u64;
    let mut findings = scan_collected_files(&files, &rules, cancel, &on_progress)?;
    sort_findings(&mut findings);

    Ok(SecurityScanResult {
        mode: SecurityScanMode::Quick,
        scanned_files,
        duration_ms: start.elapsed().as_millis() as u64,
        findings,
        defender_summary: None,
        scanned_at: Utc::now().to_rfc3339(),
    })
}

pub fn run_defender_scan(
    provider: &dyn SystemProvider,
    target_path: Option<&Path>,
) -> Result<SecurityScanResult, String> {
    let start = Instant::now();
    let (mut findings, summary) = provider.run_defender_scan(target_path)?;
    sort_findings(&mut findings);

    Ok(SecurityScanResult {
        mode: SecurityScanMode::DefenderQuick,
        scanned_files: 0,
        duration_ms: start.elapsed().as_millis() as u64,
        findings,
        defender_summary: Some(summary),
        scanned_at: Utc::now().to_rfc3339(),
    })
}
