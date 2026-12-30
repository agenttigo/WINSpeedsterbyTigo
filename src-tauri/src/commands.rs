use crate::validation::{
    is_valid_driver_update_id, sanitize_ipc_error, validate_batch_len, validate_local_dir_path,
    validate_local_existing_path, validate_local_file_path, validate_settings, validate_text_label,
};
use chrono::Utc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::State;
use ws_cleaner::{
    analyze_storage as run_analyze_storage, clean_rules, delete_specific_files,
    find_duplicates as run_find_duplicates, scan_rules,
};
use ws_helper::HelperRequest;
use ws_platform::SystemProvider;
use ws_rollback::RollbackStore;
use ws_types::{
    AppSettings, AppxPackageItem, CleanExecutionResult, CleanerRule, CleanerScanResult,
    DefenderStatus, DnsPreset, DriverBackupInfo, DriverInstallResult, DriverInventorySummary,
    DriverRepairAction, DriverUpdateItem, DuplicateScanResult, HashLookupResult, HistoryEntry,
    PersistenceAuditResult,
    QuarantineEntry, Recommendation, RecommendationSeverity, RestorePointInfo, SecurityScanMode,
    SecurityScanResult, ServiceItem, ServiceProfile, ServiceStartType, SmartScanSummary,
    StartupImpact, StartupItem, StorageAnalysisResult, SystemOverview, ThreatSeverity, TweakItem,
    UndoPayload, WingetUpgradeItem, WingetUpgradeResult,
};

pub struct AppState {
    pub provider: Arc<dyn SystemProvider>,
    pub rollback: Arc<RollbackStore>,
    pub rules: Vec<CleanerRule>,
    pub last_hash_lookup: Mutex<Option<Instant>>,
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
pub async fn scan_cleaner(state: State<'_, AppState>) -> Result<CleanerScanResult, String> {
    let provider = state.provider.clone();
    let rules = state.rules.clone();
    let whitelist = state.rollback.load_settings().whitelist_paths;
    tauri::async_runtime::spawn_blocking(move || scan_rules(provider.as_ref(), &rules, &whitelist))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn execute_clean(
    state: State<'_, AppState>,
    selected_ids: Vec<String>,
) -> Result<CleanExecutionResult, String> {
    let provider = state.provider.clone();
    let rollback = state.rollback.clone();
    let rules = state.rules.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let settings = rollback.load_settings();
        if settings.auto_restore_point {
            let desc = format!("WINSpeedster clean {}", Utc::now().format("%Y-%m-%d %H:%M"));
            if use_elevated_helper(provider.as_ref()) {
                let _ = ws_helper::invoke_elevated(&HelperRequest::CreateRestorePoint {
                    description: desc,
                });
            } else if provider.is_elevated() {
                let _ = provider.create_restore_point(&desc);
            }
        }
        let result = clean_rules(provider.as_ref(), &rules, &selected_ids, &settings.whitelist_paths);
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
pub async fn run_smart_scan(state: State<'_, AppState>) -> Result<SmartScanSummary, String> {
    let provider = state.provider.clone();
    let rollback = state.rollback.clone();
    let rules = state.rules.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let overview = provider.get_system_overview();
        let whitelist = rollback.load_settings().whitelist_paths;
        let cleaner_scan = scan_rules(provider.as_ref(), &rules, &whitelist);
        let restore_points = provider
            .list_restore_points()
            .ok()
            .or_else(ws_platform::load_restore_points_cache)
            .unwrap_or_default();
        let startup_items = ws_optimizer::list_startup_items(provider.as_ref()).unwrap_or_default();
        let high_impact_startup_count = startup_items
            .iter()
            .filter(|i| i.enabled && i.impact == StartupImpact::High)
            .count();
        let driver_problem_count = ws_drivers::scan_driver_inventory(provider.as_ref())
            .map(|inv| inv.problem_count)
            .unwrap_or(0);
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
    state: State<'_, AppState>,
    root_path: String,
) -> Result<StorageAnalysisResult, String> {
    let valid_path = validate_local_dir_path(&root_path)?;
    let whitelist = state.rollback.load_settings().whitelist_paths;
    tauri::async_runtime::spawn_blocking(move || run_analyze_storage(&valid_path, &whitelist))
        .await
        .map_err(|e| sanitize_ipc_error(e.to_string()))?
        .map_err(sanitize_ipc_error)
}

#[tauri::command]
pub async fn find_duplicates(
    state: State<'_, AppState>,
    root_path: String,
    min_size_bytes: u64,
) -> Result<DuplicateScanResult, String> {
    let valid_path = validate_local_dir_path(&root_path)?;
    let clamped_min = min_size_bytes.max(1024);
    let whitelist = state.rollback.load_settings().whitelist_paths;
    tauri::async_runtime::spawn_blocking(move || {
        run_find_duplicates(&valid_path, clamped_min, &whitelist)
    })
    .await
    .map_err(|e| sanitize_ipc_error(e.to_string()))?
    .map_err(sanitize_ipc_error)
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
    tauri::async_runtime::spawn_blocking(move || {
        let whitelist = rollback.load_settings().whitelist_paths;
        let result = match mode {
            SecurityScanMode::Quick => ws_security::run_quick_scan(provider.as_ref(), &whitelist)?,
            SecurityScanMode::CustomFolder => {
                let target = validated_custom
                    .as_deref()
                    .ok_or_else(|| "Custom scan folder path is required.".to_string())?;
                ws_security::scan_directory(target, &whitelist)?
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
    .map_err(|e| sanitize_ipc_error(e.to_string()))?
    .map_err(sanitize_ipc_error)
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
