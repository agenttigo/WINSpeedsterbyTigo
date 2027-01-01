use crate::protocol::HelperRequest;
use std::path::Path;
use ws_platform::{ensure_admin_only_dir, SystemProvider};

fn validate_label(raw: &str, max_len: usize) -> Result<String, String> {
    let clean = raw.trim();
    if clean.is_empty() || clean.chars().count() > max_len || clean.chars().any(|c| c.is_control())
    {
        return Err("Invalid text argument.".to_string());
    }
    Ok(clean.to_string())
}

fn validate_whitelist(list: &[String]) -> Result<(), String> {
    if list.len() > 100 {
        return Err("Whitelist exceeds maximum of 100 entries.".to_string());
    }
    for entry in list {
        let trimmed = entry.trim();
        if trimmed.is_empty() || trimmed.len() > 4096 || trimmed.chars().any(|c| c.is_control()) {
            return Err("Invalid whitelist entry.".to_string());
        }
        if trimmed.starts_with(r"\\") || trimmed.starts_with("//") {
            return Err("UNC and device paths cannot be added to the whitelist.".to_string());
        }
        let p = Path::new(trimmed);
        if !p.is_absolute()
            || p.components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err("Whitelist entries must be absolute without parent traversal.".to_string());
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
            joined
                .strip_prefix(&format!("/{}", segs[0]))
                .unwrap_or(&joined)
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
            return Err(
                "Overly broad system or user-profile directories cannot be added to the whitelist."
                    .to_string(),
            );
        }
    }
    Ok(())
}

pub fn dispatch_request(
    provider: &dyn SystemProvider,
    req: HelperRequest,
) -> Result<serde_json::Value, String> {
    let cancel = std::sync::atomic::AtomicBool::new(false);
    dispatch_request_cancellable(provider, req, &cancel)
}

/// Executes a single strictly validated request inside the elevated helper boundary with cooperative cancellation.
/// Every argument is re-validated here so the helper never trusts the unprivileged GUI.
pub fn dispatch_request_cancellable(
    provider: &dyn SystemProvider,
    req: HelperRequest,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<serde_json::Value, String> {
    match req {
        HelperRequest::ListRestorePoints => {
            let points = provider.list_restore_points()?;
            let _ = ws_platform::save_restore_points_cache(&points);
            serde_json::to_value(points).map_err(|e| e.to_string())
        }
        HelperRequest::CreateRestorePoint { description } => {
            let desc = validate_label(&description, 128)?;
            let point = provider.create_restore_point(&desc)?;
            if let Ok(points) = provider.list_restore_points() {
                let _ = ws_platform::save_restore_points_cache(&points);
            }
            serde_json::to_value(point).map_err(|e| e.to_string())
        }
        HelperRequest::SetStartupEnabled { item_id, enabled } => {
            if !ws_optimizer::safety::is_valid_startup_id(&item_id) {
                return Err("Invalid startup item identifier.".to_string());
            }
            if !item_id.starts_with("hklm:") && !item_id.starts_with("task:") {
                return Err("Elevated helper only modifies machine-wide (HKLM/Task) startup entries.".to_string());
            }
            let items = ws_optimizer::list_startup_items(provider)?;
            let found = items
                .iter()
                .find(|i| i.id == item_id)
                .ok_or_else(|| "Startup item not found.".to_string())?;
            let undo = ws_optimizer::set_startup_enabled(provider, &found.id, enabled)?;
            serde_json::to_value(undo).map_err(|e| e.to_string())
        }
        HelperRequest::SetTweakState { tweak_id, applied } => {
            let def = ws_optimizer::catalog::find_tweak(&tweak_id)
                .ok_or_else(|| "Unknown tweak id.".to_string())?;
            if !def.requires_admin {
                return Err("Elevated helper only applies admin-required tweaks.".to_string());
            }
            let undo = ws_optimizer::set_tweak_applied(provider, &tweak_id, applied)?;
            serde_json::to_value(undo).map_err(|e| e.to_string())
        }
        HelperRequest::SetServiceStartType {
            service_name,
            start_type,
        } => {
            let def = ws_optimizer::catalog::find_service(&service_name)
                .ok_or_else(|| "Service is not in the allowlisted catalog.".to_string())?;
            if ws_optimizer::safety::is_protected_service(def.name) {
                return Err("Refusing to modify protected service.".to_string());
            }
            let undo = ws_optimizer::set_service_start_type(provider, def.name, start_type)?;
            serde_json::to_value(undo).map_err(|e| e.to_string())
        }
        HelperRequest::ApplyServiceProfile { profile } => {
            let undo = ws_optimizer::apply_service_profile(provider, profile)?;
            serde_json::to_value(undo).map_err(|e| e.to_string())
        }
        HelperRequest::SetDnsPreset { preset } => {
            let undo = ws_optimizer::set_dns_preset(provider, preset)?;
            serde_json::to_value(undo).map_err(|e| e.to_string())
        }
        HelperRequest::UpgradeWingetPackages {
            package_ids,
            interactive,
        } => {
            if package_ids.is_empty() || package_ids.len() > 50 {
                return Err("Invalid package batch size.".to_string());
            }
            for id in &package_ids {
                if !ws_optimizer::safety::is_valid_winget_id(id) {
                    return Err("Invalid winget package identifier.".to_string());
                }
            }
            let res = ws_optimizer::upgrade_winget_packages(provider, &package_ids, interactive)?;
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
        HelperRequest::InstallDriverUpdates {
            update_ids,
            auto_backup,
        } => {
            if update_ids.is_empty() || update_ids.len() > 50 {
                return Err("Invalid driver update batch size.".to_string());
            }
            for id in &update_ids {
                let t = id.trim();
                if t.is_empty()
                    || t.len() > 64
                    || !t
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
                {
                    return Err("Invalid driver update identifier.".to_string());
                }
            }
            let root = ws_drivers::default_backup_root();
            ensure_admin_only_dir(&root)?;
            let res = ws_drivers::install_driver_updates(provider, &root, &update_ids, auto_backup)?;
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
        HelperRequest::CreateDriverBackup { label } => {
            let clean_label = match label {
                Some(raw) if !raw.trim().is_empty() => Some(validate_label(&raw, 128)?),
                _ => None,
            };
            let root = ws_drivers::default_backup_root();
            ensure_admin_only_dir(&root)?;
            let info = ws_drivers::backup_drivers(provider, &root, clean_label.as_deref())?;
            serde_json::to_value(info).map_err(|e| e.to_string())
        }
        HelperRequest::RestoreDriverBackup { backup_id } => {
            if backup_id.is_empty()
                || backup_id.len() > 128
                || backup_id.contains(['/', '\\', ':'])
                || backup_id.contains("..")
                || backup_id.chars().any(|c| c.is_control())
            {
                return Err("Invalid driver backup identifier.".to_string());
            }
            let root = ws_drivers::default_backup_root();
            ensure_admin_only_dir(&root)?;
            let msg = ws_drivers::restore_driver_backup(provider, &root, &backup_id)?;
            serde_json::to_value(msg).map_err(|e| e.to_string())
        }
        HelperRequest::DeleteDriverBackup { backup_id } => {
            if backup_id.is_empty()
                || backup_id.len() > 128
                || backup_id.contains(['/', '\\', ':'])
                || backup_id.contains("..")
                || backup_id.chars().any(|c| c.is_control())
            {
                return Err("Invalid driver backup identifier.".to_string());
            }
            let root = ws_drivers::default_backup_root();
            ensure_admin_only_dir(&root)?;
            ws_drivers::delete_driver_backup(&root, &backup_id)?;
            Ok(serde_json::Value::Null)
        }
        HelperRequest::ScanPnpDevices => {
            let msg = ws_drivers::scan_pnp_devices(provider)?;
            serde_json::to_value(msg).map_err(|e| e.to_string())
        }
        HelperRequest::RepairDriverDevice { device_id, action } => {
            if !ws_drivers::is_valid_device_id(&device_id) {
                return Err("Invalid device instance identifier.".to_string());
            }
            let msg = ws_drivers::repair_driver_device(provider, &device_id, action)?;
            serde_json::to_value(msg).map_err(|e| e.to_string())
        }
        HelperRequest::QuarantineFile {
            file_path,
            reason,
            whitelist,
        } => {
            if file_path.is_empty()
                || file_path.len() > 4096
                || file_path.contains('\0')
                || file_path.starts_with(r"\\")
                || file_path.starts_with("//")
                || !Path::new(&file_path).is_absolute()
                || Path::new(&file_path)
                    .components()
                    .any(|c| matches!(c, std::path::Component::ParentDir))
            {
                return Err("Invalid quarantine target path.".to_string());
            }
            let clean_reason = validate_label(&reason, 200)?;
            validate_whitelist(&whitelist)?;
            let qroot = ws_security::default_quarantine_root();
            ensure_admin_only_dir(&qroot)?;
            let entry = ws_security::quarantine_file(
                &qroot,
                Path::new(&file_path),
                &clean_reason,
                &whitelist,
            )?;
            serde_json::to_value(entry).map_err(|e| e.to_string())
        }
        HelperRequest::RestoreQuarantineEntry {
            entry_id,
            whitelist,
        } => {
            if entry_id.is_empty()
                || entry_id.len() > 128
                || entry_id.contains(['/', '\\', ':'])
                || entry_id.contains("..")
                || entry_id.chars().any(|c| c.is_control())
            {
                return Err("Invalid quarantine entry identifier.".to_string());
            }
            validate_whitelist(&whitelist)?;
            let qroot = ws_security::default_quarantine_root();
            ensure_admin_only_dir(&qroot)?;
            let restored = ws_security::restore_quarantine_entry(&qroot, &entry_id, &whitelist)?;
            serde_json::to_value(restored).map_err(|e| e.to_string())
        }
        HelperRequest::DeleteQuarantineEntry { entry_id } => {
            if entry_id.is_empty()
                || entry_id.len() > 128
                || entry_id.contains(['/', '\\', ':'])
                || entry_id.contains("..")
                || entry_id.chars().any(|c| c.is_control())
            {
                return Err("Invalid quarantine entry identifier.".to_string());
            }
            let qroot = ws_security::default_quarantine_root();
            ensure_admin_only_dir(&qroot)?;
            ws_security::delete_quarantine_entry(&qroot, &entry_id)?;
            Ok(serde_json::Value::Null)
        }
        HelperRequest::UninstallProgram { program_id, quiet } => {
            if !ws_optimizer::safety::is_valid_program_id(&program_id) {
                return Err("Invalid program identifier.".to_string());
            }
            if !program_id.starts_with("hklm64:") && !program_id.starts_with("hklm32:") {
                return Err("Elevated helper only handles machine-wide (HKLM) uninstallers.".to_string());
            }
            let msg = ws_optimizer::uninstall_program(provider, &program_id, quiet)?;
            serde_json::to_value(msg).map_err(|e| e.to_string())
        }
        HelperRequest::DeleteLeftoverPaths { paths, whitelist } => {
            if paths.is_empty() || paths.len() > 50 {
                return Err("Invalid leftover paths batch size.".to_string());
            }
            validate_whitelist(&whitelist)?;
            // Strict root confinement inside the elevated boundary: only %PROGRAMDATA% allowed directly
            let mut allowed_roots = Vec::new();
            let mut effective_whitelist = whitelist.clone();
            if let Some(pd) = provider.expand_env_path("%PROGRAMDATA%") {
                effective_whitelist.push(pd.join("WINSpeedster").to_string_lossy().to_string());
                allowed_roots.push(pd);
            }
            let res = ws_cleaner::delete_leftover_paths_confined(
                &paths,
                Some(&allowed_roots),
                &effective_whitelist,
            );
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
        HelperRequest::RunSystemRepair { action } => {
            let res = ws_optimizer::run_system_repair_cancellable(provider, action, cancel)?;
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use ws_types::RestorePointInfo;
    use ws_types::SystemOverview;

    struct MockProvider {
        program_data: PathBuf,
    }

    impl SystemProvider for MockProvider {
        fn get_system_overview(&self) -> SystemOverview {
            unreachable!()
        }
        fn is_elevated(&self) -> bool {
            true
        }
        fn is_mock_mode(&self) -> bool {
            true
        }
        fn expand_env_path(&self, raw: &str) -> Option<PathBuf> {
            if raw.eq_ignore_ascii_case("%PROGRAMDATA%") {
                Some(self.program_data.clone())
            } else {
                None
            }
        }
        fn query_recycle_bin(&self) -> Result<(u64, u64), String> {
            Ok((0, 0))
        }
        fn empty_recycle_bin(&self) -> Result<(u64, u64), String> {
            Ok((0, 0))
        }
        fn list_restore_points(&self) -> Result<Vec<RestorePointInfo>, String> {
            Ok(vec![])
        }
        fn create_restore_point(&self, _description: &str) -> Result<RestorePointInfo, String> {
            unreachable!()
        }
        fn default_scan_roots(&self) -> Vec<String> {
            vec![]
        }
        fn reset_mock_sandbox(&self) -> Result<(), String> {
            Ok(())
        }
    }

    #[test]
    fn dispatch_rejects_unprivileged_and_unsafe_requests() {
        let provider = MockProvider {
            program_data: std::env::temp_dir().join("ws_helper_pd_mock"),
        };

        assert!(dispatch_request(
            &provider,
            HelperRequest::UninstallProgram {
                program_id: "hkcu:SampleApp".to_string(),
                quiet: true,
            }
        )
        .is_err());

        assert!(dispatch_request(
            &provider,
            HelperRequest::SetStartupEnabled {
                item_id: "hkcu:SampleRun".to_string(),
                enabled: false,
            }
        )
        .is_err());

        assert!(dispatch_request(
            &provider,
            HelperRequest::DeleteLeftoverPaths {
                paths: vec![],
                whitelist: vec![],
            }
        )
        .is_err());

        assert!(dispatch_request(
            &provider,
            HelperRequest::DeleteLeftoverPaths {
                paths: (0..51).map(|i| format!("C:\\ProgramData\\App{i}")).collect(),
                whitelist: vec![],
            }
        )
        .is_err());

        for bad_q in [
            r"\\server\share\a.exe",
            "relative/a.exe",
            r"C:\Temp\..\Windows\cmd.exe",
            "C:\\Temp\\a\0b.exe",
        ] {
            assert!(dispatch_request(
                &provider,
                HelperRequest::QuarantineFile {
                    file_path: bad_q.to_string(),
                    reason: "test".to_string(),
                    whitelist: vec![],
                }
            )
            .is_err());
        }

        for bad_id in ["../evil", "dir/id", "dir\\id"] {
            assert!(dispatch_request(
                &provider,
                HelperRequest::RestoreQuarantineEntry {
                    entry_id: bad_id.to_string(),
                    whitelist: vec![],
                }
            )
            .is_err());
            assert!(dispatch_request(
                &provider,
                HelperRequest::DeleteQuarantineEntry {
                    entry_id: bad_id.to_string(),
                }
            )
            .is_err());
        }

        assert!(validate_whitelist(&[r"C:\Windows".to_string()]).is_err());
        assert!(validate_whitelist(&[r"C:\Users\Alice\AppData".to_string()]).is_err());
        assert!(validate_whitelist(&[r"\\server\share\folder".to_string()]).is_err());
    }

    #[test]
    fn leftover_deletion_blocks_outside_and_vault_paths() {
        let pd = std::env::temp_dir().join(format!("ws_helper_pd_test_{}", std::process::id()));
        let outside = std::env::temp_dir().join(format!("ws_helper_out_{}", std::process::id()));
        let vault = pd.join("WINSpeedster").join("vault");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::create_dir_all(&vault).unwrap();
        let outside_file = outside.join("keep.txt");
        let vault_file = vault.join("keep.qbin");
        std::fs::write(&outside_file, b"keep").unwrap();
        std::fs::write(&vault_file, b"keep").unwrap();

        let provider = MockProvider {
            program_data: pd.clone(),
        };
        let val = dispatch_request(
            &provider,
            HelperRequest::DeleteLeftoverPaths {
                paths: vec![
                    outside_file.to_string_lossy().to_string(),
                    vault_file.to_string_lossy().to_string(),
                    pd.to_string_lossy().to_string(),
                ],
                whitelist: vec![],
            },
        )
        .unwrap();
        assert_eq!(val["deletedFiles"].as_u64(), Some(0));
        assert!(outside_file.exists());
        assert!(vault_file.exists());

        let _ = std::fs::remove_dir_all(pd);
        let _ = std::fs::remove_dir_all(outside);
    }
}
