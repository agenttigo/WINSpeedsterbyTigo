use crate::validation::{
    is_valid_driver_update_id, sanitize_ipc_error, validate_batch_len, validate_local_dir_path,
    validate_local_existing_path, validate_local_file_path, validate_settings, validate_text_label,
};
use chrono::Utc;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};
use ws_cleaner::{
    analyze_storage_with_progress_cancellable as run_analyze_storage_cancellable,
    clean_rules_with_progress, delete_leftover_paths, delete_specific_files,
    find_duplicates_with_progress_cancellable as run_find_duplicates_cancellable,
    scan_rules_with_progress, scan_rules_with_progress_cancellable,
};
use ws_helper::HelperRequest;
use ws_platform::SystemProvider;
use ws_rollback::{DiagnosticLogger, RollbackStore};
use ws_types::{
    AppSettings, AppUpdateInfo, AppxPackageItem, CleanExecutionResult, CleanerRule,
    CleanerScanResult, DefenderStatus, DiagnosticExportResult, DnsPreset, DownloadedUpdateInfo,
    DriverBackupInfo, DriverInstallResult, DriverInventorySummary, DriverRepairAction,
    DriverUpdateItem, DuplicateScanResult, HashLookupResult, HistoryEntry, InstalledProgram,
    LeftoverItem, PersistenceAuditResult, ProgramScope, ProgressEvent, QuarantineEntry,
    Recommendation, RecommendationSeverity, RestorePointInfo, SecurityScanMode,
    SecurityScanResult, ServiceItem, ServiceProfile, ServiceStartType, SmartScanSummary,
    StartupImpact, StartupItem, StorageAnalysisResult, SystemOverview, SystemRepairAction,
    SystemRepairResult, ThreatSeverity, TweakItem, UndoPayload, WingetUpgradeItem,
    WingetUpgradeResult, CANCELLED_ERR,
};

fn emit_progress(
    app: &AppHandle,
    op: &str,
    stage_hu: &str,
    stage_en: &str,
    detail: Option<String>,
    current: Option<u64>,
    total: Option<u64>,
) {
    let _ = app.emit(
        "ws://progress",
        ProgressEvent {
            op: op.to_string(),
            stage_hu: stage_hu.to_string(),
            stage_en: stage_en.to_string(),
            detail,
            detail_hu: None,
            detail_en: None,
            current,
            total,
        },
    );
}

#[allow(clippy::too_many_arguments)]
fn emit_progress_localized(
    app: &AppHandle,
    op: &str,
    stage_hu: &str,
    stage_en: &str,
    detail_hu: Option<String>,
    detail_en: Option<String>,
    current: Option<u64>,
    total: Option<u64>,
) {
    let _ = app.emit(
        "ws://progress",
        ProgressEvent {
            op: op.to_string(),
            stage_hu: stage_hu.to_string(),
            stage_en: stage_en.to_string(),
            detail: None,
            detail_hu,
            detail_en,
            current,
            total,
        },
    );
}

const CANCELLABLE_OPS: &[&str] = &[
    "cleaner_scan",
    "storage_map",
    "storage_dup",
    "security_scan",
    "system_repair",
];

pub struct AppState {
    pub provider: Arc<dyn SystemProvider>,
    pub rollback: Arc<RollbackStore>,
    pub logger: Arc<DiagnosticLogger>,
    pub rules: Vec<CleanerRule>,
    pub last_hash_lookup: Mutex<Option<Instant>>,
    pub cancel_tokens: Mutex<HashMap<String, Arc<AtomicBool>>>,
    pub frontend_log_limiter: Mutex<(Instant, u32, String, Instant)>,
}

impl AppState {
    pub fn try_begin_exclusive_op(&self, op: &str) -> Option<Arc<AtomicBool>> {
        let mut map = self.cancel_tokens.lock().unwrap_or_else(|e| e.into_inner());
        if map.contains_key(op) {
            return None;
        }
        let token = Arc::new(AtomicBool::new(false));
        map.insert(op.to_string(), token.clone());
        Some(token)
    }

    pub fn begin_cancel_token(&self, op: &str) -> Arc<AtomicBool> {
        let token = Arc::new(AtomicBool::new(false));
        let mut map = self.cancel_tokens.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(prev) = map.insert(op.to_string(), token.clone()) {
            prev.store(true, Ordering::Relaxed);
        }
        token
    }

    pub fn cancel_op(&self, op: &str) -> bool {
        let map = self.cancel_tokens.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(tok) = map.get(op) {
            tok.store(true, Ordering::Relaxed);
            true
        } else {
            false
        }
    }

    pub fn end_cancel_token(&self, op: &str, token: &Arc<AtomicBool>) {
        let mut map = self.cancel_tokens.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cur) = map.get(op) {
            if Arc::ptr_eq(cur, token) {
                map.remove(op);
            }
        }
    }
}

fn format_mb(bytes: u64) -> String {
    if bytes >= 1024 * 1024 * 1024 {
        format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    } else if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn use_elevated_helper(provider: &dyn SystemProvider) -> bool {
    !provider.is_mock_mode() && !provider.is_elevated() && ws_helper::is_helper_available()
}

fn decode_helper_value<T: serde::de::DeserializeOwned>(val: serde_json::Value) -> Result<T, String> {
    serde_json::from_value(val).map_err(|_| "Unexpected response from elevated helper.".to_string())
}

#[tauri::command]
pub async fn get_system_overview(state: State<'_, AppState>) -> Result<SystemOverview, String> {
    let provider = state.provider.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut overview = provider.get_system_overview();
        overview.helper_available = ws_helper::is_helper_available();
        overview
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()))
}

#[tauri::command]
pub async fn get_cleaner_rules(state: State<'_, AppState>) -> Result<Vec<CleanerRule>, String> {
    Ok(state.rules.clone())
}

#[tauri::command]
pub async fn scan_cleaner(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<CleanerScanResult, String> {
    let provider = state.provider.clone();
    let logger = state.logger.clone();
    let rules = state.rules.clone();
    let whitelist = state.rollback.load_settings().whitelist_paths;
    let cancel = state.begin_cancel_token("cleaner_scan");
    let cancel_worker = cancel.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        scan_rules_with_progress_cancellable(
            provider.as_ref(),
            &rules,
            &whitelist,
            &cancel_worker,
            |cur, tot, hu, en| {
                emit_progress_localized(
                    &app,
                    "cleaner_scan",
                    "Ideiglenes mappák és cache szabályok elemzése",
                    "Scanning temporary folders and cache rules",
                    Some(hu.to_string()),
                    Some(en.to_string()),
                    Some(cur),
                    Some(tot),
                );
            },
        )
    })
    .await
    .map_err(|e| e.to_string());
    state.end_cancel_token("cleaner_scan", &cancel);
    match res {
        Ok(Ok(scan)) => {
            logger.info(
                "cleaner",
                &format!("scan ok files={} bytes={}", scan.total_files, scan.total_bytes),
            );
            Ok(scan)
        }
        Ok(Err(e)) => {
            let safe = sanitize_ipc_error(e);
            if safe.starts_with(CANCELLED_ERR) || safe.starts_with("WS_CANCELLED") {
                logger.info("cleaner", "scan cancelled");
            } else {
                logger.warn("cleaner", &format!("scan failed: {safe}"));
            }
            Err(safe)
        }
        Err(e) => {
            let safe = sanitize_ipc_error(e);
            logger.error("cleaner", &format!("scan task join error: {safe}"));
            Err(safe)
        }
    }
}

#[tauri::command]
pub async fn execute_clean(
    app: AppHandle,
    state: State<'_, AppState>,
    selected_ids: Vec<String>,
) -> Result<CleanExecutionResult, String> {
    let provider = state.provider.clone();
    let rollback = state.rollback.clone();
    let rules = state.rules.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let settings = rollback.load_settings();
        if settings.auto_restore_point {
            emit_progress(
                &app,
                "cleaner_exec",
                "Automatikus visszaállítási pont létrehozása",
                "Creating automatic System Restore Point",
                None,
                None,
                None,
            );
            let desc = format!("WINSpeedster clean {}", Utc::now().format("%Y-%m-%d %H:%M"));
            if use_elevated_helper(provider.as_ref()) {
                let _ = ws_helper::invoke_elevated(&HelperRequest::CreateRestorePoint {
                    description: desc,
                });
            } else if provider.is_elevated() {
                let _ = provider.create_restore_point(&desc);
            }
        }
        let result = clean_rules_with_progress(
            provider.as_ref(),
            &rules,
            &selected_ids,
            &settings.whitelist_paths,
            |cur, tot, hu, en| {
                emit_progress_localized(
                    &app,
                    "cleaner_exec",
                    "Kijelölt szabályok takarítása",
                    "Cleaning selected rules",
                    Some(hu.to_string()),
                    Some(en.to_string()),
                    Some(cur),
                    Some(tot),
                );
            },
        );
        let size_str = format_mb(result.freed_bytes);
        let _ = rollback.append_history(
            "clean",
            format!("{} fájl törölve ({})", result.deleted_files, size_str),
            format!("Removed {} files ({})", result.deleted_files, size_str),
            result.deleted_files,
            result.freed_bytes,
            provider.is_mock_mode(),
        );
        result
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn reset_mock_sandbox(state: State<'_, AppState>) -> Result<(), String> {
    let provider = state.provider.clone();
    tauri::async_runtime::spawn_blocking(move || provider.reset_mock_sandbox())
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn run_smart_scan(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SmartScanSummary, String> {
    let provider = state.provider.clone();
    let rollback = state.rollback.clone();
    let rules = state.rules.clone();

    tauri::async_runtime::spawn_blocking(move || {
        emit_progress(
            &app,
            "smart_scan",
            "Lemezek és memória ellenőrzése",
            "Checking disks and memory",
            None,
            Some(1),
            Some(6),
        );
        let overview = provider.get_system_overview();
        let whitelist = rollback.load_settings().whitelist_paths;

        emit_progress(
            &app,
            "smart_scan",
            "Ideiglenes fájlok és cache-ek vizsgálata",
            "Scanning temporary files and caches",
            None,
            Some(2),
            Some(6),
        );
        let cleaner_scan =
            scan_rules_with_progress(provider.as_ref(), &rules, &whitelist, |_, _, _, _| {});

        emit_progress(
            &app,
            "smart_scan",
            "Visszaállítási pontok ellenőrzése",
            "Checking System Restore Points",
            None,
            Some(3),
            Some(6),
        );
        let restore_points = provider
            .list_restore_points()
            .ok()
            .or_else(ws_platform::load_restore_points_cache)
            .unwrap_or_default();

        emit_progress(
            &app,
            "smart_scan",
            "Indítópult-elemek elemzése",
            "Analyzing startup entries",
            None,
            Some(4),
            Some(6),
        );
        let startup_items = ws_optimizer::list_startup_items(provider.as_ref()).unwrap_or_default();
        let high_impact_startup_count = startup_items
            .iter()
            .filter(|i| i.enabled && i.impact == StartupImpact::High)
            .count();

        emit_progress(
            &app,
            "smart_scan",
            "Illesztőprogramok állapotának ellenőrzése",
            "Checking device driver health",
            None,
            Some(5),
            Some(6),
        );
        let driver_problem_count = ws_drivers::scan_driver_inventory(provider.as_ref())
            .map(|inv| inv.problem_count)
            .unwrap_or(0);

        emit_progress(
            &app,
            "smart_scan",
            "Defender és perzisztencia-ellenőrzés",
            "Checking Defender status and persistence",
            None,
            Some(6),
            Some(6),
        );
        let defender_rt_off = provider
            .get_defender_status()
            .map(|st| !st.realtime_protection)
            .unwrap_or(false);
        let high_audit_count = provider
            .run_persistence_audit()
            .map(|a| {
                a.items
                    .iter()
                    .filter(|i| matches!(i.severity, ThreatSeverity::High | ThreatSeverity::Critical))
                    .count()
            })
            .unwrap_or(0);
        let security_alert_count = high_audit_count + usize::from(defender_rt_off);

        let primary_disk_used_percent = overview
            .disks
            .first()
            .map(|d| d.used_percent)
            .unwrap_or(0.0);
        let memory_used_percent = overview.memory_usage_percent;

        let mut score: i32 = 100;
        let mut recommendations = Vec::new();

        // Disk pressure
        if primary_disk_used_percent >= 90.0 {
            score -= 25;
            recommendations.push(Recommendation {
                id: "disk_critical".into(),
                severity: RecommendationSeverity::Warning,
                title_hu: "Kritikusan telt az elsődleges meghajtó".into(),
                title_en: "Primary drive is critically full".into(),
                detail_hu: format!("Használat: {:.0}%. Vizsgáld át a nagy fájlokat és a takarítható cache-eket.", primary_disk_used_percent),
                detail_en: format!("Usage: {:.0}%. Inspect large files and reclaimable caches.", primary_disk_used_percent),
                action_tab: "storage".into(),
                deduction_points: 25,
            });
        } else if primary_disk_used_percent >= 80.0 {
            score -= 10;
            recommendations.push(Recommendation {
                id: "disk_high".into(),
                severity: RecommendationSeverity::Info,
                title_hu: "Kezd megtelni az elsődleges meghajtó".into(),
                title_en: "Primary drive usage is high".into(),
                detail_hu: format!("Használat: {:.0}%. A tárhely-elemzővel könnyen látható, mi foglalja a helyet.", primary_disk_used_percent),
                detail_en: format!("Usage: {:.0}%. Check the Storage Analyzer to find large folders.", primary_disk_used_percent),
                action_tab: "storage".into(),
                deduction_points: 10,
            });
        }

        // Reclaimable cache
        let reclaimable_bytes = cleaner_scan.total_bytes;
        let mb = reclaimable_bytes as f64 / (1024.0 * 1024.0);
        if reclaimable_bytes >= 5 * 1024 * 1024 * 1024 {
            score -= 25;
            recommendations.push(Recommendation {
                id: "junk_high".into(),
                severity: RecommendationSeverity::Warning,
                title_hu: "Jelentős mennyiségű gyorsítótár található".into(),
                title_en: "Large amount of reclaimable cache found".into(),
                detail_hu: format!("Összesen {} tisztítható {} fájlban.", format_mb(reclaimable_bytes), cleaner_scan.total_files),
                detail_en: format!("{} can be cleaned across {} files.", format_mb(reclaimable_bytes), cleaner_scan.total_files),
                action_tab: "cleaner".into(),
                deduction_points: 25,
            });
        } else if reclaimable_bytes >= 2 * 1024 * 1024 * 1024 {
            score -= 15;
            recommendations.push(Recommendation {
                id: "junk_medium".into(),
                severity: RecommendationSeverity::Warning,
                title_hu: "Több GB cache szabadítható fel".into(),
                title_en: "Multiple GB of cache can be cleared".into(),
                detail_hu: format!("Összesen {} tisztítható {} fájlban.", format_mb(reclaimable_bytes), cleaner_scan.total_files),
                detail_en: format!("{} can be cleaned across {} files.", format_mb(reclaimable_bytes), cleaner_scan.total_files),
                action_tab: "cleaner".into(),
                deduction_points: 15,
            });
        } else if mb >= 500.0 {
            score -= 8;
            recommendations.push(Recommendation {
                id: "junk_low".into(),
                severity: RecommendationSeverity::Info,
                title_hu: "Takarítható ideiglenes fájlok".into(),
                title_en: "Reclaimable temporary files ready".into(),
                detail_hu: format!("Összesen {} tisztítható {} fájlban.", format_mb(reclaimable_bytes), cleaner_scan.total_files),
                detail_en: format!("{} can be cleaned across {} files.", format_mb(reclaimable_bytes), cleaner_scan.total_files),
                action_tab: "cleaner".into(),
                deduction_points: 8,
            });
        } else if reclaimable_bytes > 0 {
            recommendations.push(Recommendation {
                id: "junk_tiny".into(),
                severity: RecommendationSeverity::Good,
                title_hu: "Kevés ideiglenes fájl van jelen".into(),
                title_en: "Minimal temporary files detected".into(),
                detail_hu: format!("Csak {} ({} fájl) tisztítható — a rendszer rendezett.", format_mb(reclaimable_bytes), cleaner_scan.total_files),
                detail_en: format!("Only {} ({} files) found — system storage is clean.", format_mb(reclaimable_bytes), cleaner_scan.total_files),
                action_tab: "cleaner".into(),
                deduction_points: 0,
            });
        }

        // RAM pressure
        if memory_used_percent >= 85.0 {
            score -= 15;
            recommendations.push(Recommendation {
                id: "ram_high".into(),
                severity: RecommendationSeverity::Warning,
                title_hu: "Magas memóriaterhelés".into(),
                title_en: "High memory pressure".into(),
                detail_hu: format!("A RAM {:.0}%-a foglalt. Zárd be a felesleges böngészőfüleket vagy háttérprogramokat.", memory_used_percent),
                detail_en: format!("{:.0}% of RAM is currently in use. Close unused background apps or tabs.", memory_used_percent),
                action_tab: "dashboard".into(),
                deduction_points: 15,
            });
        }

        // Restore points
        if restore_points.is_empty() {
            score -= 10;
            recommendations.push(Recommendation {
                id: "no_restore_point".into(),
                severity: RecommendationSeverity::Info,
                title_hu: "Nincs rendszer-visszaállítási pont".into(),
                title_en: "No System Restore Point found".into(),
                detail_hu: "Módosítások előtt érdemes létrehozni egy biztonsági visszaállítási pontot.".into(),
                detail_en: "Create a safety restore point before making system changes.".into(),
                action_tab: "rollback".into(),
                deduction_points: 10,
            });
        }

        // High-impact startup items
        if high_impact_startup_count >= 3 {
            score -= 8;
            recommendations.push(Recommendation {
                id: "startup_heavy".into(),
                severity: RecommendationSeverity::Info,
                title_hu: "Több nagy terhelésű indítópult-elem aktív".into(),
                title_en: "Several high-impact startup apps are enabled".into(),
                detail_hu: format!(
                    "{} nagy hatású program indul a rendszerrel. Tiltsd le a feleslegeseket a Gyorsítóban.",
                    high_impact_startup_count
                ),
                detail_en: format!(
                    "{} high-impact apps launch at boot. Disable unused ones in Optimizer.",
                    high_impact_startup_count
                ),
                action_tab: "optimizer".into(),
                deduction_points: 8,
            });
        }

        // Driver errors
        if driver_problem_count > 0 {
            score -= 10;
            recommendations.push(Recommendation {
                id: "driver_errors".into(),
                severity: RecommendationSeverity::Warning,
                title_hu: "Hibás illesztőprogram észlelve".into(),
                title_en: "Device driver issue detected".into(),
                detail_hu: format!(
                    "{} eszköz hibakóddal fut. Ellenőrizd a Driver Manager modulban.",
                    driver_problem_count
                ),
                detail_en: format!(
                    "{} device(s) reported an error code. Inspect them in Drivers.",
                    driver_problem_count
                ),
                action_tab: "drivers".into(),
                deduction_points: 10,
            });
        }

        // Security audit / Defender
        if security_alert_count > 0 {
            score -= 10;
            recommendations.push(Recommendation {
                id: "security_alerts".into(),
                severity: RecommendationSeverity::Warning,
                title_hu: "Biztonsági figyelmeztetés található".into(),
                title_en: "Security audit warning detected".into(),
                detail_hu: format!(
                    "{} magas kockázatú tétel vagy kikapcsolt Defender védelem észlelve.",
                    security_alert_count
                ),
                detail_en: format!(
                    "{} high-risk finding(s) or disabled Defender protection detected.",
                    security_alert_count
                ),
                action_tab: "security".into(),
                deduction_points: 10,
            });
        }

        if recommendations.is_empty() {
            recommendations.push(Recommendation {
                id: "all_good".into(),
                severity: RecommendationSeverity::Good,
                title_hu: "Minden alapellenőrzés rendben".into(),
                title_en: "All baseline checks look healthy".into(),
                detail_hu: "Nem találtunk kritikus lemez-, memória- vagy biztonsági hiányosságot.".into(),
                detail_en: "No critical disk, memory, or restore-point issues detected.".into(),
                action_tab: "cleaner".into(),
                deduction_points: 0,
            });
        }

        let health_score = score.clamp(0, 100) as u32;
        Ok(SmartScanSummary {
            health_score,
            reclaimable_bytes,
            reclaimable_files: cleaner_scan.total_files,
            primary_disk_used_percent,
            memory_used_percent,
            restore_point_count: restore_points.len(),
            high_impact_startup_count,
            driver_problem_count,
            security_alert_count,
            recommendations,
            cleaner_scan,
            scanned_at: Utc::now().to_rfc3339(),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn analyze_storage(
    app: AppHandle,
    state: State<'_, AppState>,
    root_path: String,
) -> Result<StorageAnalysisResult, String> {
    let valid_path = validate_local_dir_path(&root_path)?;
    let whitelist = state.rollback.load_settings().whitelist_paths;
    let logger = state.logger.clone();
    let cancel = state.begin_cancel_token("storage_map");
    let cancel_worker = cancel.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        run_analyze_storage_cancellable(&valid_path, &whitelist, &cancel_worker, |cur, tot, name| {
            emit_progress(
                &app,
                "storage_map",
                "Mappastruktúra és fájlméretek elemzése",
                "Analyzing folder sizes and file types",
                Some(name.to_string()),
                Some(cur),
                Some(tot.max(1)),
            );
        })
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()));
    state.end_cancel_token("storage_map", &cancel);
    match res {
        Ok(Ok(data)) => {
            logger.info("storage", &format!("map ok files={} bytes={}", data.file_count, data.total_bytes));
            Ok(data)
        }
        Ok(Err(e)) => {
            let safe = sanitize_ipc_error(e);
            if safe.starts_with("WS_CANCELLED") {
                logger.info("storage", "map cancelled");
            } else {
                logger.warn("storage", &format!("map failed: {safe}"));
            }
            Err(safe)
        }
        Err(e) => {
            logger.error("storage", &format!("map task error: {e}"));
            Err(e)
        }
    }
}

#[tauri::command]
pub async fn find_duplicates(
    app: AppHandle,
    state: State<'_, AppState>,
    root_path: String,
    min_size_bytes: u64,
) -> Result<DuplicateScanResult, String> {
    let valid_path = validate_local_dir_path(&root_path)?;
    let clamped_min = min_size_bytes.max(1024);
    let whitelist = state.rollback.load_settings().whitelist_paths;
    let logger = state.logger.clone();
    let cancel = state.begin_cancel_token("storage_dup");
    let cancel_worker = cancel.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        run_find_duplicates_cancellable(
            &valid_path,
            clamped_min,
            &whitelist,
            &cancel_worker,
            |cur, tot, hu, en, detail| {
                emit_progress(&app, "storage_dup", hu, en, detail, Some(cur), Some(tot));
            },
        )
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()));
    state.end_cancel_token("storage_dup", &cancel);
    match res {
        Ok(Ok(data)) => {
            logger.info("storage", &format!("duplicates ok groups={} files={}", data.groups.len(), data.total_duplicate_files));
            Ok(data)
        }
        Ok(Err(e)) => {
            let safe = sanitize_ipc_error(e);
            if safe.starts_with("WS_CANCELLED") {
                logger.info("storage", "duplicates cancelled");
            } else {
                logger.warn("storage", &format!("duplicates failed: {safe}"));
            }
            Err(safe)
        }
        Err(e) => {
            logger.error("storage", &format!("duplicates task error: {e}"));
            Err(e)
        }
    }
}

#[tauri::command]
pub async fn delete_files(
    state: State<'_, AppState>,
    paths: Vec<String>,
) -> Result<CleanExecutionResult, String> {
    validate_batch_len(&paths, 500)?;
    let mut validated = Vec::with_capacity(paths.len());
    for raw in &paths {
        let _ = validate_local_file_path(raw)?;
        validated.push(raw.clone());
    }
    let provider = state.provider.clone();
    let rollback = state.rollback.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let whitelist = rollback.load_settings().whitelist_paths;
        let result = delete_specific_files(&validated, &whitelist);
        if result.deleted_files > 0 {
            let size_str = format_mb(result.freed_bytes);
            let _ = rollback.append_history(
                "delete_files",
                format!("{} kijelölt fájl törölve ({})", result.deleted_files, size_str),
                format!("Deleted {} selected files ({})", result.deleted_files, size_str),
                result.deleted_files,
                result.freed_bytes,
                provider.is_mock_mode(),
            );
        }
        result
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()))
}

#[tauri::command]
pub async fn get_default_scan_roots(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    Ok(state.provider.default_scan_roots())
}

#[tauri::command]
pub async fn get_history(state: State<'_, AppState>) -> Result<Vec<HistoryEntry>, String> {
    Ok(state.rollback.load_history())
}

#[tauri::command]
pub async fn clear_history(state: State<'_, AppState>) -> Result<(), String> {
    state.rollback.clear_history()
}

#[tauri::command]
pub async fn list_restore_points(
    state: State<'_, AppState>,
    force_elevated: Option<bool>,
) -> Result<Vec<RestorePointInfo>, String> {
    let provider = state.provider.clone();
    let force = force_elevated.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        if provider.is_mock_mode() || provider.is_elevated() {
            return provider.list_restore_points();
        }
        if force && use_elevated_helper(provider.as_ref()) {
            let val = ws_helper::invoke_elevated(&HelperRequest::ListRestorePoints)?;
            return decode_helper_value::<Vec<RestorePointInfo>>(val);
        }
        if let Ok(pts) = provider.list_restore_points() {
            return Ok(pts);
        }
        Ok(ws_platform::load_restore_points_cache().unwrap_or_default())
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()))?
    .map_err(sanitize_ipc_error)
}

#[tauri::command]
pub async fn create_restore_point(
    state: State<'_, AppState>,
    description: String,
) -> Result<RestorePointInfo, String> {
    let desc = if description.trim().is_empty() {
        format!("WINSpeedster {}", Utc::now().format("%Y-%m-%d %H:%M"))
    } else {
        validate_text_label(&description, 128)?
    };
    let provider = state.provider.clone();
    let rollback = state.rollback.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let point: RestorePointInfo = if use_elevated_helper(provider.as_ref()) {
            let val = ws_helper::invoke_elevated(&HelperRequest::CreateRestorePoint {
                description: desc.clone(),
            })?;
            decode_helper_value(val)?
        } else {
            provider.create_restore_point(&desc)?
        };
        let _ = rollback.append_history(
            "restore_point",
            format!("Visszaállítási pont létrehozva: {}", point.description),
            format!("Created restore point: {}", point.description),
            1,
            0,
            provider.is_mock_mode(),
        );
        Ok(point)
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()))?
    .map_err(sanitize_ipc_error)
}

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    Ok(state.rollback.load_settings())
}

#[tauri::command]
pub async fn save_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<(), String> {
    validate_settings(&settings)?;
    state.rollback.save_settings(&settings).map_err(sanitize_ipc_error)
}

#[tauri::command]
pub async fn set_virustotal_api_key(
    state: State<'_, AppState>,
    api_key: String,
) -> Result<(), String> {
    state
        .rollback
        .set_virustotal_api_key(&api_key)
        .map_err(sanitize_ipc_error)
}

#[tauri::command]
pub async fn clear_virustotal_api_key(state: State<'_, AppState>) -> Result<(), String> {
    state
        .rollback
        .clear_virustotal_api_key()
        .map_err(sanitize_ipc_error)
}

// --- Phase 2: Optimizer, Debloater, App Updater & Undo ---

#[tauri::command]
pub async fn get_startup_items(state: State<'_, AppState>) -> Result<Vec<StartupItem>, String> {
    let provider = state.provider.clone();
    tauri::async_runtime::spawn_blocking(move || ws_optimizer::list_startup_items(provider.as_ref()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn toggle_startup_item(
    state: State<'_, AppState>,
    item_id: String,
    enabled: bool,
) -> Result<(), String> {
    if !ws_optimizer::safety::is_valid_startup_id(&item_id) {
        return Err("Invalid startup item identifier.".to_string());
    }
    let provider = state.provider.clone();
    let rollback = state.rollback.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let items = ws_optimizer::list_startup_items(provider.as_ref())?;
        let found = items
            .iter()
            .find(|i| i.id == item_id)
            .ok_or_else(|| "Startup item not found.".to_string())?;
        let label = found.name.clone();
        let undo: UndoPayload = if found.requires_admin && use_elevated_helper(provider.as_ref()) {
            let val = ws_helper::invoke_elevated(&HelperRequest::SetStartupEnabled {
                item_id: found.id.clone(),
                enabled,
            })?;
            decode_helper_value(val)?
        } else {
            ws_optimizer::set_startup_enabled(provider.as_ref(), &found.id, enabled)?
        };
        let (sum_hu, sum_en) = if enabled {
            (
                format!("Indítópult engedélyezve: {label}"),
                format!("Enabled startup item: {label}"),
            )
        } else {
            (
                format!("Indítópult letiltva: {label}"),
                format!("Disabled startup item: {label}"),
            )
        };
        let _ = rollback.append_reversible_history(
            "startup_toggle",
            sum_hu,
            sum_en,
            1,
            0,
            provider.is_mock_mode(),
            undo,
        );
        Ok(())
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()))?
    .map_err(sanitize_ipc_error)
}

#[tauri::command]
pub async fn get_tweaks(state: State<'_, AppState>) -> Result<Vec<TweakItem>, String> {
    let provider = state.provider.clone();
    tauri::async_runtime::spawn_blocking(move || ws_optimizer::list_tweaks(provider.as_ref()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn toggle_tweak(
    state: State<'_, AppState>,
    tweak_id: String,
    applied: bool,
) -> Result<(), String> {
    let provider = state.provider.clone();
    let rollback = state.rollback.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let def = ws_optimizer::catalog::find_tweak(&tweak_id)
            .ok_or_else(|| format!("Unknown tweak id: {tweak_id}"))?;
        let undo: UndoPayload = if def.requires_admin && use_elevated_helper(provider.as_ref()) {
            let val = ws_helper::invoke_elevated(&HelperRequest::SetTweakState {
                tweak_id: tweak_id.clone(),
                applied,
            })?;
            decode_helper_value(val)?
        } else {
            ws_optimizer::set_tweak_applied(provider.as_ref(), &tweak_id, applied)?
        };
        let (sum_hu, sum_en) = if applied {
            (
                format!("Tweak bekapcsolva: {}", def.name_hu),
                format!("Enabled tweak: {}", def.name_en),
            )
        } else {
            (
                format!("Tweak kikapcsolva: {}", def.name_hu),
                format!("Disabled tweak: {}", def.name_en),
            )
        };
        let _ = rollback.append_reversible_history(
            "tweak_toggle",
            sum_hu,
            sum_en,
            1,
            0,
            provider.is_mock_mode(),
            undo,
        );
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_services(state: State<'_, AppState>) -> Result<Vec<ServiceItem>, String> {
    let provider = state.provider.clone();
    tauri::async_runtime::spawn_blocking(move || ws_optimizer::list_services(provider.as_ref()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn set_service_start_type(
    state: State<'_, AppState>,
    service_name: String,
    start_type: ServiceStartType,
) -> Result<(), String> {
    let def = ws_optimizer::catalog::find_service(&service_name)
        .ok_or_else(|| "Service is not in the curated safe catalog.".to_string())?;
    let canonical_name = def.name.to_string();
    let provider = state.provider.clone();
    let rollback = state.rollback.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let undo: UndoPayload = if use_elevated_helper(provider.as_ref()) {
            let val = ws_helper::invoke_elevated(&HelperRequest::SetServiceStartType {
                service_name: canonical_name.clone(),
                start_type,
            })?;
            decode_helper_value(val)?
        } else {
            ws_optimizer::set_service_start_type(provider.as_ref(), &canonical_name, start_type)?
        };
        let _ = rollback.append_reversible_history(
            "service_change",
            format!("Szolgáltatás módosítva: {canonical_name} → {start_type:?}"),
            format!("Service updated: {canonical_name} → {start_type:?}"),
            1,
            0,
            provider.is_mock_mode(),
            undo,
        );
        Ok(())
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()))?
    .map_err(sanitize_ipc_error)
}

#[tauri::command]
pub async fn apply_service_profile(
    state: State<'_, AppState>,
    profile: ServiceProfile,
) -> Result<usize, String> {
    let provider = state.provider.clone();
    let rollback = state.rollback.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let undo: UndoPayload = if use_elevated_helper(provider.as_ref()) {
            let val = ws_helper::invoke_elevated(&HelperRequest::ApplyServiceProfile { profile })?;
            decode_helper_value(val)?
        } else {
            ws_optimizer::apply_service_profile(provider.as_ref(), profile)?
        };
        let changed = match &undo {
            UndoPayload::ServiceChanges { items } => items.len(),
            _ => 0,
        };
        if changed > 0 {
            let (hu_name, en_name) = match profile {
                ServiceProfile::Default => ("Alapértelmezett", "Default"),
                ServiceProfile::Recommended => ("Ajánlott", "Recommended"),
                ServiceProfile::Gaming => ("Gaming", "Gaming"),
            };
            let _ = rollback.append_reversible_history(
                "service_profile",
                format!("Szolgáltatásprofil alkalmazva: {hu_name} ({changed} módosítás)"),
                format!("Applied service profile: {en_name} ({changed} changed)"),
                changed as u64,
                0,
                provider.is_mock_mode(),
                undo,
            );
        }
        Ok(changed)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_dns_preset(state: State<'_, AppState>) -> Result<DnsPreset, String> {
    let provider = state.provider.clone();
    tauri::async_runtime::spawn_blocking(move || ws_optimizer::get_dns_preset(provider.as_ref()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn set_dns_preset(
    state: State<'_, AppState>,
    preset: DnsPreset,
) -> Result<(), String> {
    let provider = state.provider.clone();
    let rollback = state.rollback.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let undo: UndoPayload = if use_elevated_helper(provider.as_ref()) {
            let val = ws_helper::invoke_elevated(&HelperRequest::SetDnsPreset { preset })?;
            decode_helper_value(val)?
        } else {
            ws_optimizer::set_dns_preset(provider.as_ref(), preset)?
        };
        let label = match preset {
            DnsPreset::Dhcp => "DHCP (Auto)",
            DnsPreset::Cloudflare => "Cloudflare (1.1.1.1)",
            DnsPreset::Quad9 => "Quad9 (9.9.9.9)",
            DnsPreset::Google => "Google (8.8.8.8)",
        };
        let _ = rollback.append_reversible_history(
            "dns_change",
            format!("DNS profil váltva: {label}"),
            format!("DNS preset changed: {label}"),
            1,
            0,
            provider.is_mock_mode(),
            undo,
        );
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn flush_dns(state: State<'_, AppState>) -> Result<String, String> {
    let provider = state.provider.clone();
    let rollback = state.rollback.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let msg = ws_optimizer::flush_dns(provider.as_ref())?;
        let _ = rollback.append_history(
            "dns_flush",
            "DNS gyorsítótár ürítve".to_string(),
            "Flushed DNS resolver cache".to_string(),
            1,
            0,
            provider.is_mock_mode(),
        );
        Ok(msg)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_appx_packages(state: State<'_, AppState>) -> Result<Vec<AppxPackageItem>, String> {
    let provider = state.provider.clone();
    tauri::async_runtime::spawn_blocking(move || ws_optimizer::list_appx_packages(provider.as_ref()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn remove_appx_packages(
    state: State<'_, AppState>,
    package_names: Vec<String>,
) -> Result<Vec<String>, String> {
    validate_batch_len(&package_names, 50)?;
    for name in &package_names {
        if !ws_optimizer::safety::is_valid_appx_name(name) {
            return Err("Invalid AppX package name.".to_string());
        }
    }
    let provider = state.provider.clone();
    let rollback = state.rollback.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let removed = ws_optimizer::remove_appx_packages(provider.as_ref(), &package_names)?;
        if !removed.is_empty() {
            let _ = rollback.append_history(
                "appx_remove",
                format!("{} AppX csomag eltávolítva", removed.len()),
                format!("Removed {} AppX packages", removed.len()),
                removed.len() as u64,
                0,
                provider.is_mock_mode(),
            );
        }
        Ok(removed)
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()))?
    .map_err(sanitize_ipc_error)
}

#[tauri::command]
pub async fn list_winget_upgrades(
    state: State<'_, AppState>,
) -> Result<Vec<WingetUpgradeItem>, String> {
    let provider = state.provider.clone();
    tauri::async_runtime::spawn_blocking(move || ws_optimizer::list_winget_upgrades(provider.as_ref()))
        .await
        .map_err(|e| sanitize_ipc_error(e.to_string()))?
        .map_err(sanitize_ipc_error)
}

#[tauri::command]
pub async fn upgrade_winget_packages(
    state: State<'_, AppState>,
    package_ids: Vec<String>,
    interactive: Option<bool>,
) -> Result<WingetUpgradeResult, String> {
    validate_batch_len(&package_ids, 50)?;
    for id in &package_ids {
        if !ws_optimizer::safety::is_valid_winget_id(id) {
            return Err("Invalid winget package identifier.".to_string());
        }
    }
    let is_interactive = interactive.unwrap_or(false);
    let provider = state.provider.clone();
    let rollback = state.rollback.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let res: WingetUpgradeResult = if use_elevated_helper(provider.as_ref()) {
            let val = ws_helper::invoke_elevated(&HelperRequest::UpgradeWingetPackages {
                package_ids: package_ids.clone(),
                interactive: is_interactive,
            })?;
            decode_helper_value(val)?
        } else {
            ws_optimizer::upgrade_winget_packages(provider.as_ref(), &package_ids, is_interactive)?
        };
        if !res.updated_ids.is_empty() {
            let (hu, en) = if is_interactive {
                (
                    format!("{} alkalmazás frissítve (interaktív telepítő)", res.updated_ids.len()),
                    format!("Updated {} apps via interactive installer", res.updated_ids.len()),
                )
            } else {
                (
                    format!("{} alkalmazás frissítve (winget)", res.updated_ids.len()),
                    format!("Updated {} apps via winget", res.updated_ids.len()),
                )
            };
            let _ = rollback.append_history(
                "winget_upgrade",
                hu,
                en,
                res.updated_ids.len() as u64,
                0,
                provider.is_mock_mode(),
            );
        }
        Ok(res)
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()))?
    .map_err(sanitize_ipc_error)
}

#[tauri::command]
pub async fn undo_history_entry(
    state: State<'_, AppState>,
    entry_id: String,
) -> Result<(), String> {
    let provider = state.provider.clone();
    let rollback = state.rollback.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let entry = rollback
            .get_history_entry(&entry_id)
            .ok_or_else(|| format!("History entry not found: {entry_id}"))?;
        if entry.reverted {
            return Err("This change has already been reverted.".to_string());
        }
        let payload = entry
            .undo_payload
            .ok_or_else(|| "This history entry is not reversible.".to_string())?;
        if use_elevated_helper(provider.as_ref()) {
            match &payload {
                UndoPayload::ServiceChanges { items } => {
                    for snap in items {
                        let def = ws_optimizer::catalog::find_service(&snap.name)
                            .ok_or_else(|| "Service is not in the allowlisted catalog.".to_string())?;
                        if ws_optimizer::safety::is_protected_service(def.name) {
                            return Err("Refusing to modify protected service.".to_string());
                        }
                        ws_helper::invoke_elevated(&HelperRequest::SetServiceStartType {
                            service_name: def.name.to_string(),
                            start_type: snap.previous_start,
                        })?;
                    }
                }
                UndoPayload::DnsChange { previous_preset } => {
                    ws_helper::invoke_elevated(&HelperRequest::SetDnsPreset {
                        preset: *previous_preset,
                    })?;
                }
                UndoPayload::TweakToggle {
                    tweak_id,
                    previous_applied,
                } => {
                    let def = ws_optimizer::catalog::find_tweak(tweak_id)
                        .ok_or_else(|| "Unknown tweak id.".to_string())?;
                    if def.requires_admin {
                        ws_helper::invoke_elevated(&HelperRequest::SetTweakState {
                            tweak_id: tweak_id.clone(),
                            applied: *previous_applied,
                        })?;
                    } else {
                        ws_optimizer::apply_undo(provider.as_ref(), &payload)?;
                    }
                }
                UndoPayload::StartupToggle {
                    item_id,
                    previous_enabled,
                } => {
                    if item_id.starts_with("hklm:") || item_id.starts_with("task:") {
                        ws_helper::invoke_elevated(&HelperRequest::SetStartupEnabled {
                            item_id: item_id.clone(),
                            enabled: *previous_enabled,
                        })?;
                    } else {
                        ws_optimizer::apply_undo(provider.as_ref(), &payload)?;
                    }
                }
            }
        } else {
            ws_optimizer::apply_undo(provider.as_ref(), &payload)?;
        }
        rollback.mark_history_reverted(&entry_id)?;
        let _ = rollback.append_history(
            "undo",
            format!("Visszavonva: {}", entry.summary_hu),
            format!("Reverted: {}", entry.summary_en),
            entry.items_count,
            0,
            provider.is_mock_mode(),
        );
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

// --- Phase 3: Driver Manager ---

#[tauri::command]
pub async fn get_driver_inventory(
    state: State<'_, AppState>,
) -> Result<DriverInventorySummary, String> {
    let provider = state.provider.clone();
    tauri::async_runtime::spawn_blocking(move || ws_drivers::scan_driver_inventory(provider.as_ref()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn check_driver_updates(
    state: State<'_, AppState>,
) -> Result<Vec<DriverUpdateItem>, String> {
    let provider = state.provider.clone();
    tauri::async_runtime::spawn_blocking(move || ws_drivers::check_driver_updates(provider.as_ref()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn install_driver_updates(
    app: AppHandle,
    state: State<'_, AppState>,
    update_ids: Vec<String>,
    auto_backup: bool,
) -> Result<DriverInstallResult, String> {
    validate_batch_len(&update_ids, 50)?;
    for id in &update_ids {
        if !is_valid_driver_update_id(id) {
            return Err("Invalid driver update identifier.".to_string());
        }
    }
    let provider = state.provider.clone();
    let rollback = state.rollback.clone();
    tauri::async_runtime::spawn_blocking(move || {
        emit_progress_localized(
            &app,
            "driver_install",
            if auto_backup {
                "Előzetes driver-mentés és Windows Update telepítés"
            } else {
                "WHQL illesztőprogramok letöltése és telepítése"
            },
            if auto_backup {
                "Backing up drivers and installing Windows Update packages"
            } else {
                "Downloading and installing WHQL driver updates"
            },
            Some(format!("{} csomag", update_ids.len())),
            Some(format!("{} package(s)", update_ids.len())),
            Some(1),
            Some(2),
        );
        let res: DriverInstallResult = if use_elevated_helper(provider.as_ref()) {
            let val = ws_helper::invoke_elevated(&HelperRequest::InstallDriverUpdates {
                update_ids: update_ids.clone(),
                auto_backup,
            })?;
            decode_helper_value(val)?
        } else {
            let root = ws_drivers::default_backup_root();
            ws_platform::ensure_admin_only_dir(&root)?;
            ws_drivers::install_driver_updates(provider.as_ref(), &root, &update_ids, auto_backup)?
        };
        emit_progress(
            &app,
            "driver_install",
            "Driver-telepítés befejezve",
            "Driver installation finished",
            None,
            Some(2),
            Some(2),
        );
        if !res.installed_ids.is_empty() {
            let _ = rollback.append_history(
                "driver_install",
                format!("{} illesztőprogram frissítve (WHQL)", res.installed_ids.len()),
                format!("Installed {} WHQL driver update(s)", res.installed_ids.len()),
                res.installed_ids.len() as u64,
                0,
                provider.is_mock_mode(),
            );
        }
        Ok(res)
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()))?
    .map_err(sanitize_ipc_error)
}

#[tauri::command]
pub async fn list_driver_backups() -> Result<Vec<DriverBackupInfo>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let root = ws_drivers::default_backup_root();
        ws_drivers::list_driver_backups(&root)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn create_driver_backup(
    state: State<'_, AppState>,
    label: Option<String>,
) -> Result<DriverBackupInfo, String> {
    let clean_label = match label {
        Some(raw) if !raw.trim().is_empty() => Some(validate_text_label(&raw, 128)?),
        _ => None,
    };
    let provider = state.provider.clone();
    let rollback = state.rollback.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let info: DriverBackupInfo = if use_elevated_helper(provider.as_ref()) {
            let val = ws_helper::invoke_elevated(&HelperRequest::CreateDriverBackup {
                label: clean_label.clone(),
            })?;
            decode_helper_value(val)?
        } else {
            let root = ws_drivers::default_backup_root();
            ws_platform::ensure_admin_only_dir(&root)?;
            ws_drivers::backup_drivers(provider.as_ref(), &root, clean_label.as_deref())?
        };
        let _ = rollback.append_history(
            "driver_backup",
            format!("Driver biztonsági mentés: {} ({} csomag)", info.label, info.driver_count),
            format!("Created driver backup: {} ({} packages)", info.label, info.driver_count),
            info.driver_count as u64,
            info.total_bytes,
            provider.is_mock_mode(),
        );
        Ok(info)
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()))?
    .map_err(sanitize_ipc_error)
}

#[tauri::command]
pub async fn restore_driver_backup(
    state: State<'_, AppState>,
    backup_id: String,
) -> Result<String, String> {
    let provider = state.provider.clone();
    let rollback = state.rollback.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let msg: String = if use_elevated_helper(provider.as_ref()) {
            let val = ws_helper::invoke_elevated(&HelperRequest::RestoreDriverBackup {
                backup_id: backup_id.clone(),
            })?;
            decode_helper_value(val)?
        } else {
            let root = ws_drivers::default_backup_root();
            ws_platform::ensure_admin_only_dir(&root)?;
            ws_drivers::restore_driver_backup(provider.as_ref(), &root, &backup_id)?
        };
        let _ = rollback.append_history(
            "driver_restore",
            format!("Driver mentés visszaállítva: {backup_id}"),
            format!("Restored driver backup: {backup_id}"),
            1,
            0,
            provider.is_mock_mode(),
        );
        Ok(msg)
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()))?
    .map_err(sanitize_ipc_error)
}

#[tauri::command]
pub async fn delete_driver_backup(
    state: State<'_, AppState>,
    backup_id: String,
) -> Result<(), String> {
    let provider = state.provider.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if use_elevated_helper(provider.as_ref()) {
            ws_helper::invoke_elevated(&HelperRequest::DeleteDriverBackup { backup_id })?;
            Ok(())
        } else {
            let root = ws_drivers::default_backup_root();
            ws_drivers::delete_driver_backup(&root, &backup_id)
        }
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()))?
    .map_err(sanitize_ipc_error)
}

#[tauri::command]
pub async fn scan_pnp_devices(state: State<'_, AppState>) -> Result<String, String> {
    let provider = state.provider.clone();
    let rollback = state.rollback.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let msg: String = if use_elevated_helper(provider.as_ref()) {
            let val = ws_helper::invoke_elevated(&HelperRequest::ScanPnpDevices)?;
            decode_helper_value(val)?
        } else {
            ws_drivers::scan_pnp_devices(provider.as_ref())?
        };
        let _ = rollback.append_history(
            "driver_scan_pnp",
            "Plug & Play hardverkeresés futtatva".to_string(),
            "Ran Plug & Play hardware rescan".to_string(),
            1,
            0,
            provider.is_mock_mode(),
        );
        Ok::<String, String>(msg)
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()))?
    .map_err(sanitize_ipc_error)
}

#[tauri::command]
pub async fn repair_driver_device(
    state: State<'_, AppState>,
    device_id: String,
    action: DriverRepairAction,
) -> Result<String, String> {
    if !ws_drivers::is_valid_device_id(&device_id) {
        return Err("Invalid device instance identifier.".to_string());
    }
    let provider = state.provider.clone();
    let rollback = state.rollback.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let msg: String = if use_elevated_helper(provider.as_ref()) {
            let val = ws_helper::invoke_elevated(&HelperRequest::RepairDriverDevice {
                device_id: device_id.clone(),
                action,
            })?;
            decode_helper_value(val)?
        } else {
            ws_drivers::repair_driver_device(provider.as_ref(), &device_id, action)?
        };
        let (hu, en) = match action {
            DriverRepairAction::Enable => (
                "Illesztett eszköz engedélyezve (pnputil)".to_string(),
                "Enabled hardware device (pnputil)".to_string(),
            ),
            DriverRepairAction::Restart => (
                "Illesztett eszköz újraindítva (pnputil)".to_string(),
                "Restarted hardware device (pnputil)".to_string(),
            ),
        };
        let _ = rollback.append_history(
            "driver_repair",
            hu,
            en,
            1,
            0,
            provider.is_mock_mode(),
        );
        Ok::<String, String>(msg)
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()))?
    .map_err(sanitize_ipc_error)
}

// --- Phase 4: Security, Malware Finder & Quarantine ---

#[tauri::command]
pub async fn get_defender_status(state: State<'_, AppState>) -> Result<DefenderStatus, String> {
    let provider = state.provider.clone();
    tauri::async_runtime::spawn_blocking(move || provider.get_defender_status())
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn run_security_scan(
    app: AppHandle,
    state: State<'_, AppState>,
    mode: SecurityScanMode,
    custom_path: Option<String>,
) -> Result<SecurityScanResult, String> {
    let validated_custom = match mode {
        SecurityScanMode::Quick => None,
        SecurityScanMode::CustomFolder => {
            let target = custom_path
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "Custom scan folder path is required.".to_string())?;
            Some(validate_local_dir_path(target)?)
        }
        SecurityScanMode::DefenderQuick => match custom_path.as_deref().map(str::trim) {
            Some(s) if !s.is_empty() => Some(validate_local_existing_path(s)?),
            _ => None,
        },
    };
    let provider = state.provider.clone();
    let rollback = state.rollback.clone();
    let logger = state.logger.clone();
    let cancel = state.begin_cancel_token("security_scan");
    let cancel_worker = cancel.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let whitelist = rollback.load_settings().whitelist_paths;
        let result = match mode {
            SecurityScanMode::Quick => ws_security::run_quick_scan_cancellable(
                provider.as_ref(),
                &whitelist,
                &cancel_worker,
                |cur, tot| {
                    emit_progress(
                        &app,
                        "security_scan",
                        "Gyors kártevő- és heurisztikus vizsgálat",
                        "Running quick malware and heuristic scan",
                        None,
                        Some(cur),
                        Some(tot.max(1)),
                    );
                },
            )?,
            SecurityScanMode::CustomFolder => {
                let target = validated_custom
                    .as_deref()
                    .ok_or_else(|| "Custom scan folder path is required.".to_string())?;
                ws_security::scan_directory_cancellable(target, &whitelist, &cancel_worker, |cur, tot| {
                    emit_progress(
                        &app,
                        "security_scan",
                        "Egyéni mappa vizsgálata",
                        "Scanning selected folder",
                        None,
                        Some(cur),
                        Some(tot.max(1)),
                    );
                })?
            }
            SecurityScanMode::DefenderQuick => {
                ws_security::run_defender_scan(provider.as_ref(), validated_custom.as_deref())?
            }
        };
        let count = result.findings.len() as u64;
        let _ = rollback.append_history(
            "security_scan",
            format!("Biztonsági vizsgálat kész ({count} találat)"),
            format!("Security scan completed ({count} finding(s))"),
            count,
            0,
            provider.is_mock_mode(),
        );
        Ok(result)
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()));
    state.end_cancel_token("security_scan", &cancel);
    match res {
        Ok(Ok(data)) => {
            logger.info("security", &format!("scan ok mode={mode:?} files={} findings={}", data.scanned_files, data.findings.len()));
            Ok(data)
        }
        Ok(Err(e)) => {
            let safe = sanitize_ipc_error(e);
            if safe.starts_with("WS_CANCELLED") {
                logger.info("security", "scan cancelled");
            } else {
                logger.warn("security", &format!("scan failed: {safe}"));
            }
            Err(safe)
        }
        Err(e) => {
            logger.error("security", &format!("scan task error: {e}"));
            Err(e)
        }
    }
}

#[tauri::command]
pub async fn run_persistence_audit(
    state: State<'_, AppState>,
) -> Result<PersistenceAuditResult, String> {
    let provider = state.provider.clone();
    tauri::async_runtime::spawn_blocking(move || provider.run_persistence_audit())
        .await
        .map_err(|e| sanitize_ipc_error(e.to_string()))?
        .map_err(sanitize_ipc_error)
}

#[tauri::command]
pub async fn lookup_file_hash(
    state: State<'_, AppState>,
    sha256: String,
) -> Result<HashLookupResult, String> {
    let valid_sha = ws_security::validate_sha256(&sha256)?;
    let is_eicar =
        valid_sha == "275a021bbfb6489e54d471899f7db9d1663fc695ec2fe2a2c4538aabf651fd0f";
    if !is_eicar {
        let mut last = state
            .last_hash_lookup
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        if let Some(prev) = *last {
            if now.duration_since(prev) < Duration::from_millis(500) {
                return Err("Please wait briefly before running another hash lookup.".to_string());
            }
        }
        *last = Some(now);
    }
    let key_opt = state.rollback.load_virustotal_api_key();
    tauri::async_runtime::spawn_blocking(move || {
        ws_security::lookup_sha256(&valid_sha, key_opt.as_deref())
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()))?
    .map_err(sanitize_ipc_error)
}

#[tauri::command]
pub async fn quarantine_threat(
    state: State<'_, AppState>,
    file_path: String,
    reason: String,
) -> Result<QuarantineEntry, String> {
    let valid_path = validate_local_file_path(&file_path)?;
    let clean_reason = validate_text_label(&reason, 200)?;
    let provider = state.provider.clone();
    let rollback = state.rollback.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let whitelist = rollback.load_settings().whitelist_paths;
        let entry: QuarantineEntry = if use_elevated_helper(provider.as_ref()) {
            let val = ws_helper::invoke_elevated(&HelperRequest::QuarantineFile {
                file_path: valid_path.to_string_lossy().to_string(),
                reason: clean_reason.clone(),
                whitelist,
            })?;
            decode_helper_value(val)?
        } else {
            let qroot = ws_security::default_quarantine_root();
            ws_platform::ensure_admin_only_dir(&qroot)?;
            ws_security::quarantine_file(&qroot, &valid_path, &clean_reason, &whitelist)?
        };
        let _ = rollback.append_history(
            "quarantine",
            format!("Fájl karanténba helyezve: {}", entry.file_name),
            format!("Quarantined file: {}", entry.file_name),
            1,
            entry.size_bytes,
            provider.is_mock_mode(),
        );
        Ok(entry)
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()))?
    .map_err(sanitize_ipc_error)
}

#[tauri::command]
pub async fn list_quarantine() -> Result<Vec<QuarantineEntry>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let qroot = ws_security::default_quarantine_root();
        ws_security::list_quarantine(&qroot)
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()))
}

#[tauri::command]
pub async fn restore_quarantine_entry(
    state: State<'_, AppState>,
    entry_id: String,
) -> Result<String, String> {
    let provider = state.provider.clone();
    let rollback = state.rollback.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let whitelist = rollback.load_settings().whitelist_paths;
        let path: String = if use_elevated_helper(provider.as_ref()) {
            let val = ws_helper::invoke_elevated(&HelperRequest::RestoreQuarantineEntry {
                entry_id: entry_id.clone(),
                whitelist,
            })?;
            decode_helper_value(val)?
        } else {
            let qroot = ws_security::default_quarantine_root();
            ws_platform::ensure_admin_only_dir(&qroot)?;
            ws_security::restore_quarantine_entry(&qroot, &entry_id, &whitelist)?
        };
        let _ = rollback.append_history(
            "quarantine_restore",
            format!("Karanténból visszaállítva: {path}"),
            format!("Restored from quarantine: {path}"),
            1,
            0,
            provider.is_mock_mode(),
        );
        Ok(path)
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()))?
    .map_err(sanitize_ipc_error)
}

#[tauri::command]
pub async fn delete_quarantine_entry(
    state: State<'_, AppState>,
    entry_id: String,
) -> Result<(), String> {
    let provider = state.provider.clone();
    let rollback = state.rollback.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if use_elevated_helper(provider.as_ref()) {
            ws_helper::invoke_elevated(&HelperRequest::DeleteQuarantineEntry { entry_id })?;
        } else {
            let qroot = ws_security::default_quarantine_root();
            ws_security::delete_quarantine_entry(&qroot, &entry_id)?;
        }
        let _ = rollback.append_history(
            "quarantine_delete",
            "Karantén elem véglegesen törölve".to_string(),
            "Permanently deleted quarantined item".to_string(),
            1,
            0,
            provider.is_mock_mode(),
        );
        Ok(())
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()))?
    .map_err(sanitize_ipc_error)
}

// --- Phase 5 (v0.4.0): Deep Uninstaller, System Repair & In-App Updater ---

#[tauri::command]
pub async fn list_installed_programs(
    state: State<'_, AppState>,
) -> Result<Vec<InstalledProgram>, String> {
    let provider = state.provider.clone();
    tauri::async_runtime::spawn_blocking(move || {
        ws_optimizer::list_installed_programs(provider.as_ref())
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()))?
    .map_err(sanitize_ipc_error)
}

#[tauri::command]
pub async fn uninstall_program(
    state: State<'_, AppState>,
    program_id: String,
    quiet: Option<bool>,
) -> Result<String, String> {
    if !ws_optimizer::safety::is_valid_program_id(&program_id) {
        return Err("Invalid program identifier.".to_string());
    }
    let is_quiet = quiet.unwrap_or(false);
    let provider = state.provider.clone();
    let rollback = state.rollback.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let needs_admin = provider
            .list_installed_programs()
            .ok()
            .and_then(|list| list.into_iter().find(|p| p.id == program_id))
            .map(|p| p.scope == ProgramScope::Machine || p.requires_admin)
            .unwrap_or(program_id.starts_with("hklm"));

        let msg: String = if needs_admin && use_elevated_helper(provider.as_ref()) {
            let val = ws_helper::invoke_elevated(&HelperRequest::UninstallProgram {
                program_id: program_id.clone(),
                quiet: is_quiet,
            })?;
            decode_helper_value(val)?
        } else {
            ws_optimizer::uninstall_program(provider.as_ref(), &program_id, is_quiet)?
        };
        let _ = rollback.append_history(
            "program_uninstall",
            format!("Program eltávolítva: {program_id}"),
            format!("Uninstalled program: {program_id}"),
            1,
            0,
            provider.is_mock_mode(),
        );
        Ok(msg)
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()))?
    .map_err(sanitize_ipc_error)
}

#[tauri::command]
pub async fn scan_program_leftovers(
    state: State<'_, AppState>,
    display_name: String,
    publisher: String,
    install_location: Option<String>,
) -> Result<Vec<LeftoverItem>, String> {
    let name = validate_text_label(&display_name, 200)?;
    let pub_clean = if publisher.trim().is_empty() {
        String::new()
    } else {
        publisher.trim().chars().take(200).collect()
    };
    let provider = state.provider.clone();
    let whitelist = state.rollback.load_settings().whitelist_paths;
    tauri::async_runtime::spawn_blocking(move || {
        ws_optimizer::scan_program_leftovers(
            provider.as_ref(),
            &name,
            &pub_clean,
            install_location.as_deref(),
            &whitelist,
        )
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()))
}

#[tauri::command]
pub async fn remove_program_leftovers(
    state: State<'_, AppState>,
    paths: Vec<String>,
) -> Result<CleanExecutionResult, String> {
    validate_batch_len(&paths, 50)?;
    let mut canonical_paths = Vec::with_capacity(paths.len());
    for raw in &paths {
        let canon = validate_local_existing_path(raw)?;
        canonical_paths.push(canon.to_string_lossy().to_string());
    }
    let provider = state.provider.clone();
    let rollback = state.rollback.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let whitelist = rollback.load_settings().whitelist_paths;
        let program_data = provider
            .expand_env_path("%PROGRAMDATA%")
            .map(|p| std::fs::canonicalize(&p).unwrap_or(p));
        let mut machine_paths = Vec::new();
        let mut user_paths = Vec::new();
        for cp in canonical_paths {
            let p = std::path::PathBuf::from(&cp);
            let is_machine = program_data
                .as_ref()
                .map(|pd| p.starts_with(pd))
                .unwrap_or(false);
            if is_machine {
                machine_paths.push(cp);
            } else {
                user_paths.push(cp);
            }
        }

        let mut total_deleted = 0u64;
        let mut total_freed = 0u64;
        let mut total_skipped = 0u64;
        let mut errors = Vec::new();
        let mut duration_ms = 0u64;

        if !user_paths.is_empty() {
            let user_res = delete_leftover_paths(&user_paths, &whitelist);
            total_deleted += user_res.deleted_files;
            total_freed += user_res.freed_bytes;
            total_skipped += user_res.skipped_files;
            errors.extend(user_res.errors);
            duration_ms += user_res.duration_ms;
        }
        if !machine_paths.is_empty() {
            let m_res: CleanExecutionResult = if use_elevated_helper(provider.as_ref()) {
                let val = ws_helper::invoke_elevated(&HelperRequest::DeleteLeftoverPaths {
                    paths: machine_paths,
                    whitelist: whitelist.clone(),
                })?;
                decode_helper_value(val)?
            } else {
                delete_leftover_paths(&machine_paths, &whitelist)
            };
            total_deleted += m_res.deleted_files;
            total_freed += m_res.freed_bytes;
            total_skipped += m_res.skipped_files;
            errors.extend(m_res.errors);
            duration_ms += m_res.duration_ms;
        }

        let result = CleanExecutionResult {
            deleted_files: total_deleted,
            freed_bytes: total_freed,
            skipped_files: total_skipped,
            errors,
            outcomes: Vec::new(),
            duration_ms,
            completed_at: Utc::now().to_rfc3339(),
        };
        if result.deleted_files > 0 {
            let size_str = format_mb(result.freed_bytes);
            let _ = rollback.append_history(
                "leftover_clean",
                format!(
                    "Program-maradékok törölve: {} fájl ({})",
                    result.deleted_files, size_str
                ),
                format!(
                    "Removed program leftovers: {} files ({})",
                    result.deleted_files, size_str
                ),
                result.deleted_files,
                result.freed_bytes,
                provider.is_mock_mode(),
            );
        }
        Ok(result)
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()))?
    .map_err(sanitize_ipc_error)
}

#[tauri::command]
pub async fn run_system_repair(
    state: State<'_, AppState>,
    action: SystemRepairAction,
) -> Result<SystemRepairResult, String> {
    let provider = state.provider.clone();
    let rollback = state.rollback.clone();
    let logger = state.logger.clone();
    let cancel = state
        .try_begin_exclusive_op("system_repair")
        .ok_or_else(|| "A system repair operation is already running.".to_string())?;
    let cancel_worker = cancel.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let res: SystemRepairResult = if use_elevated_helper(provider.as_ref()) {
            let val = ws_helper::invoke_elevated_cancellable(
                &HelperRequest::RunSystemRepair { action },
                &cancel_worker,
            )?;
            decode_helper_value(val)?
        } else {
            ws_optimizer::run_system_repair_cancellable(provider.as_ref(), action, &cancel_worker)?
        };
        let (hu, en) = match action {
            SystemRepairAction::SfcScannow => (
                "Rendszerfájl-ellenőrzés futtatva (sfc /scannow)",
                "Ran System File Checker (sfc /scannow)",
            ),
            SystemRepairAction::DismRestoreHealth => (
                "Windows rendszerkép javítás futtatva (DISM)",
                "Ran Windows image repair (DISM /RestoreHealth)",
            ),
            SystemRepairAction::NetworkReset => (
                "Hálózati verem alaphelyzetbe állítva (Winsock + IP + DNS)",
                "Reset network stack (Winsock + IP + DNS)",
            ),
            SystemRepairAction::SsdTrim => (
                "SSD optimalizálás (TRIM) futtatva",
                "Ran SSD optimization (ReTrim)",
            ),
        };
        let _ = rollback.append_history(
            "system_repair",
            hu.to_string(),
            en.to_string(),
            1,
            0,
            provider.is_mock_mode(),
        );
        Ok(res)
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()));
    state.end_cancel_token("system_repair", &cancel);
    match res {
        Ok(Ok(data)) => {
            logger.info("repair", &format!("action={action:?} success={} duration_ms={}", data.success, data.duration_ms));
            Ok(data)
        }
        Ok(Err(e)) => {
            let safe = sanitize_ipc_error(e);
            if safe.starts_with("WS_CANCELLED") {
                logger.info("repair", &format!("action={action:?} cancelled"));
            } else {
                logger.warn("repair", &format!("action={action:?} failed: {safe}"));
            }
            Err(safe)
        }
        Err(e) => {
            logger.error("repair", &format!("task error: {e}"));
            Err(e)
        }
    }
}

#[tauri::command]
pub async fn check_app_update(state: State<'_, AppState>) -> Result<AppUpdateInfo, String> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let is_mock = state.provider.is_mock_mode();
    let logger = state.logger.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        if is_mock {
            return Ok(AppUpdateInfo {
                current_version: current.clone(),
                latest_version: current,
                update_available: false,
                release_url: "https://github.com/agenttigo/WINSpeedsterbyTigo/releases".to_string(),
                installer_name: None,
                installer_url: None,
                checksums_url: None,
                signature_url: None,
                release_notes: "Mock dev mode: GitHub release check skipped.".to_string(),
                published_at: None,
                is_mock: true,
            });
        }
        crate::updater::check_for_update(&current)
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()))?
    .map_err(sanitize_ipc_error);
    match &res {
        Ok(info) => logger.info("updater", &format!("checked latest={} available={}", info.latest_version, info.update_available)),
        Err(e) => logger.warn("updater", &format!("check failed: {e}")),
    }
    res
}

#[tauri::command]
pub async fn download_and_launch_update(
    state: State<'_, AppState>,
    expected_version: String,
    launch: Option<bool>,
) -> Result<DownloadedUpdateInfo, String> {
    if state.provider.is_mock_mode() {
        return Err("Update downloads are disabled in mock dev mode.".to_string());
    }
    let current = env!("CARGO_PKG_VERSION").to_string();
    let should_launch = launch.unwrap_or(true);
    let logger = state.logger.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        crate::updater::download_and_verify_update(&current, &expected_version, should_launch)
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()))?
    .map_err(sanitize_ipc_error);
    match &res {
        Ok(info) => logger.info("updater", &format!("verified version={} launched={}", info.version, info.launched)),
        Err(e) => logger.warn("updater", &format!("download failed: {e}")),
    }
    res
}

// --- Phase 6 (v0.5.0): Cooperative Cancellation & Diagnostic Logging ---

#[tauri::command]
pub async fn cancel_operation(state: State<'_, AppState>, op: String) -> Result<bool, String> {
    if !CANCELLABLE_OPS.contains(&op.as_str()) {
        return Err("Unsupported cancellable operation.".to_string());
    }
    let cancelled = state.cancel_op(&op);
    if cancelled {
        state.logger.info("cancel", &format!("requested op={op}"));
    }
    Ok(cancelled)
}

#[tauri::command]
pub async fn log_frontend_error(
    state: State<'_, AppState>,
    scope: String,
    message: String,
) -> Result<(), String> {
    let clean_scope = if scope.trim().is_empty() {
        "ui".to_string()
    } else {
        scope.trim().chars().take(48).collect()
    };
    let clean_msg: String = message.chars().take(1024).collect();
    let dedupe_key = format!("{clean_scope}:{clean_msg}");
    {
        let mut lim = state
            .frontend_log_limiter
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        if now.duration_since(lim.0) >= Duration::from_secs(1) {
            lim.0 = now;
            lim.1 = 0;
        }
        if lim.1 >= 10 {
            return Ok(());
        }
        if lim.2 == dedupe_key && now.duration_since(lim.3) < Duration::from_secs(2) {
            return Ok(());
        }
        lim.1 += 1;
        lim.2 = dedupe_key;
        lim.3 = now;
    }
    state.logger.error(&clean_scope, &clean_msg);
    Ok(())
}

#[tauri::command]
pub async fn export_diagnostic_log(
    state: State<'_, AppState>,
    dest_path: String,
) -> Result<DiagnosticExportResult, String> {
    let trimmed = dest_path.trim();
    if trimmed.is_empty() || trimmed.len() > 4096 || trimmed.contains('\0') {
        return Err("Invalid diagnostic export path.".to_string());
    }
    let dest = PathBuf::from(trimmed);
    let provider = state.provider.clone();
    let logger = state.logger.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut overview = provider.get_system_overview();
        overview.helper_available = ws_helper::is_helper_available();
        let res = logger.export_report(&overview, &dest)?;
        logger.info("diagnostics", &format!("exported bytes={}", res.bytes_written));
        Ok(res)
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()))?
    .map_err(sanitize_ipc_error)
}
