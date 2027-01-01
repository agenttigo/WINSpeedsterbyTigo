pub mod diagnostics;
mod secrets;

pub use diagnostics::{redact_log_message, validate_export_path, DiagnosticLogger};

use chrono::Utc;
use directories::ProjectDirs;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use uuid::Uuid;
use ws_types::{AppSettings, HistoryEntry, UndoPayload};

const MAX_HISTORY_ENTRIES: usize = 250;
const MAX_STATE_FILE_BYTES: u64 = 10 * 1024 * 1024;

pub struct RollbackStore {
    data_dir: PathBuf,
    lock: Mutex<()>,
}

fn ensure_private_dir(dir: &Path) {
    let _ = fs::create_dir_all(dir);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
    }
}

fn read_bounded_string(path: &Path) -> Option<String> {
    let meta = fs::symlink_metadata(path).ok()?;
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > MAX_STATE_FILE_BYTES {
        return None;
    }
    let file = File::open(path).ok()?;
    let mut raw = String::new();
    file.take(MAX_STATE_FILE_BYTES)
        .read_to_string(&mut raw)
        .ok()?;
    Some(raw)
}

fn write_atomic(dir: &Path, target: &Path, content: &str) -> Result<(), String> {
    ensure_private_dir(dir);
    let tmp = dir.join(format!(".tmp.{}", Uuid::new_v4()));
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    {
        let mut f = opts.open(&tmp).map_err(|e| e.to_string())?;
        f.write_all(content.as_bytes()).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
    }
    if let Err(e) = fs::rename(&tmp, target) {
        let _ = fs::remove_file(target);
        if let Err(e2) = fs::rename(&tmp, target) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("Failed to persist state file: {e}; {e2}"));
        }
    }
    Ok(())
}

impl RollbackStore {
    pub fn new_default() -> Self {
        let data_dir = if let Some(proj) = ProjectDirs::from("io", "tigo", "WINSpeedster") {
            proj.data_local_dir().to_path_buf()
        } else {
            let suffix = std::env::var("USER")
                .or_else(|_| std::env::var("USERNAME"))
                .unwrap_or_else(|_| "user".to_string())
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                .collect::<String>();
            std::env::temp_dir().join(format!("WINSpeedsterData_{suffix}"))
        };
        Self::with_dir(data_dir)
    }

    pub fn with_dir(data_dir: PathBuf) -> Self {
        ensure_private_dir(&data_dir);
        Self {
            data_dir,
            lock: Mutex::new(()),
        }
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    fn settings_path(&self) -> PathBuf {
        self.data_dir.join("settings.json")
    }

    fn history_path(&self) -> PathBuf {
        self.data_dir.join("history.json")
    }

    pub fn load_settings(&self) -> AppSettings {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let path = self.settings_path();
        let mut migrated = false;

        let mut settings = if let Some(raw) = read_bounded_string(&path) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(legacy_key) = val
                    .get("virustotalApiKey")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                {
                    if !legacy_key.is_empty() && secrets::validate_vt_api_key(legacy_key).is_ok() {
                        let _ = secrets::save_vt_key(&self.data_dir, legacy_key);
                    }
                    migrated = true;
                }
                serde_json::from_value::<AppSettings>(val).unwrap_or_default()
            } else {
                AppSettings::default()
            }
        } else {
            AppSettings::default()
        };

        settings.has_virustotal_api_key = secrets::has_vt_key(&self.data_dir);

        if migrated {
            let mut clean = settings.clone();
            clean.has_virustotal_api_key = false;
            if let Ok(json) = serde_json::to_string_pretty(&clean) {
                let _ = write_atomic(&self.data_dir, &path, &json);
            }
        }

        settings
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<(), String> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut persisted = settings.clone();
        // Never persist secret material or stale secret flag inside settings.json
        persisted.has_virustotal_api_key = false;
        let json = serde_json::to_string_pretty(&persisted).map_err(|e| e.to_string())?;
        write_atomic(&self.data_dir, &self.settings_path(), &json)
    }

    pub fn has_virustotal_api_key(&self) -> bool {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        secrets::has_vt_key(&self.data_dir)
    }

    pub fn load_virustotal_api_key(&self) -> Option<String> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        secrets::load_vt_key(&self.data_dir)
    }

    pub fn set_virustotal_api_key(&self, key: &str) -> Result<(), String> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        secrets::save_vt_key(&self.data_dir, key)
    }

    pub fn clear_virustotal_api_key(&self) -> Result<(), String> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        secrets::clear_vt_key(&self.data_dir)
    }

    fn load_history_unlocked(&self) -> Vec<HistoryEntry> {
        read_bounded_string(&self.history_path())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn save_history_unlocked(&self, entries: &[HistoryEntry]) -> Result<(), String> {
        let json = serde_json::to_string_pretty(entries).map_err(|e| e.to_string())?;
        write_atomic(&self.data_dir, &self.history_path(), &json)
    }

    pub fn load_history(&self) -> Vec<HistoryEntry> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        self.load_history_unlocked()
    }

    pub fn append_history(
        &self,
        action: &str,
        summary_hu: String,
        summary_en: String,
        items_count: u64,
        bytes_affected: u64,
        is_mock: bool,
    ) -> Result<HistoryEntry, String> {
        self.append_entry_internal(
            action,
            summary_hu,
            summary_en,
            items_count,
            bytes_affected,
            is_mock,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn append_reversible_history(
        &self,
        action: &str,
        summary_hu: String,
        summary_en: String,
        items_count: u64,
        bytes_affected: u64,
        is_mock: bool,
        undo_payload: UndoPayload,
    ) -> Result<HistoryEntry, String> {
        self.append_entry_internal(
            action,
            summary_hu,
            summary_en,
            items_count,
            bytes_affected,
            is_mock,
            Some(undo_payload),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn append_entry_internal(
        &self,
        action: &str,
        summary_hu: String,
        summary_en: String,
        items_count: u64,
        bytes_affected: u64,
        is_mock: bool,
        undo_payload: Option<UndoPayload>,
    ) -> Result<HistoryEntry, String> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut entries = self.load_history_unlocked();
        let reversible = undo_payload.is_some();
        let entry = HistoryEntry {
            id: Uuid::new_v4().to_string(),
            timestamp: Utc::now().to_rfc3339(),
            action: action.to_string(),
            summary_hu,
            summary_en,
            items_count,
            bytes_affected,
            is_mock,
            reversible,
            reverted: false,
            undo_payload,
        };
        entries.insert(0, entry.clone());
        if entries.len() > MAX_HISTORY_ENTRIES {
            entries.truncate(MAX_HISTORY_ENTRIES);
        }
        self.save_history_unlocked(&entries)?;
        Ok(entry)
    }

    pub fn get_history_entry(&self, id: &str) -> Option<HistoryEntry> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        self.load_history_unlocked().into_iter().find(|e| e.id == id)
    }

    pub fn mark_history_reverted(&self, id: &str) -> Result<(), String> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut entries = self.load_history_unlocked();
        if let Some(entry) = entries.iter_mut().find(|e| e.id == id) {
            entry.reverted = true;
            self.save_history_unlocked(&entries)
        } else {
            Err(format!("History entry not found: {id}"))
        }
    }

    pub fn clear_history(&self) -> Result<(), String> {
        let _guard = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let empty: Vec<HistoryEntry> = Vec::new();
        self.save_history_unlocked(&empty)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store(label: &str) -> (RollbackStore, PathBuf) {
        let dir = std::env::temp_dir().join(format!("ws_rollback_test_{label}_{}", Uuid::new_v4()));
        let store = RollbackStore::with_dir(dir.clone());
        (store, dir)
    }

    #[test]
    fn settings_round_trip() {
        let (store, dir) = temp_store("settings");
        let defaults = store.load_settings();
        assert_eq!(defaults.language, "hu");
        assert_eq!(defaults.theme, "system");
        assert!(!defaults.auto_restore_point);
        assert!(!defaults.has_virustotal_api_key);

        let updated = AppSettings {
            language: "en".to_string(),
            theme: "dark".to_string(),
            auto_restore_point: true,
            whitelist_paths: vec!["C:\\Keep".to_string()],
            has_virustotal_api_key: true,
            auto_check_updates: false,
        };
        store.save_settings(&updated).unwrap();
        let reloaded = store.load_settings();
        assert_eq!(reloaded.language, "en");
        assert_eq!(reloaded.theme, "dark");
        assert!(reloaded.auto_restore_point);
        assert_eq!(reloaded.whitelist_paths, vec!["C:\\Keep"]);
        assert!(!reloaded.has_virustotal_api_key);

        let back_to_system = AppSettings {
            theme: "system".to_string(),
            ..reloaded
        };
        store.save_settings(&back_to_system).unwrap();
        assert_eq!(store.load_settings().theme, "system");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn secret_store_and_legacy_migration() {
        let (store, dir) = temp_store("secrets");
        assert!(!store.has_virustotal_api_key());
        assert!(store.set_virustotal_api_key("short").is_err());

        let valid_key = "vt_test_key_0123456789abcdef";
        store.set_virustotal_api_key(valid_key).unwrap();
        assert!(store.has_virustotal_api_key());
        assert_eq!(store.load_virustotal_api_key().as_deref(), Some(valid_key));
        assert!(store.load_settings().has_virustotal_api_key);

        store.clear_virustotal_api_key().unwrap();
        assert!(!store.has_virustotal_api_key());
        assert!(store.load_virustotal_api_key().is_none());

        // Legacy plaintext migration removes virustotalApiKey from settings.json
        let legacy_json = r#"{
  "language": "en",
  "theme": "dark",
  "autoRestorePoint": false,
  "whitelistPaths": [],
  "virustotalApiKey": "legacy_vt_key_0123456789abcdef"
}"#;
        fs::write(store.settings_path(), legacy_json).unwrap();
        let migrated = store.load_settings();
        assert!(migrated.has_virustotal_api_key);
        assert_eq!(
            store.load_virustotal_api_key().as_deref(),
            Some("legacy_vt_key_0123456789abcdef")
        );
        let raw_after = fs::read_to_string(store.settings_path()).unwrap();
        assert!(!raw_after.contains("legacy_vt_key_0123456789abcdef"));
        assert!(!raw_after.contains("virustotalApiKey"));

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn history_append_order_and_clear() {
        let (store, dir) = temp_store("history");
        store
            .append_history("clean", "Első".into(), "First".into(), 5, 1024, true)
            .unwrap();
        store
            .append_history("clean", "Második".into(), "Second".into(), 8, 2048, true)
            .unwrap();

        let list = store.load_history();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].summary_en, "Second");
        assert_eq!(list[1].summary_en, "First");

        store.clear_history().unwrap();
        assert!(store.load_history().is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn reversible_history_lookup_and_mark_reverted() {
        let (store, dir) = temp_store("undo");
        let entry = store
            .append_reversible_history(
                "startup_toggle",
                "Discord kikapcsolva".into(),
                "Disabled Discord".into(),
                1,
                0,
                true,
                UndoPayload::StartupToggle {
                    item_id: "discord".into(),
                    previous_enabled: true,
                },
            )
            .unwrap();

        assert!(entry.reversible);
        assert!(!entry.reverted);

        let found = store.get_history_entry(&entry.id).unwrap();
        assert!(matches!(
            found.undo_payload,
            Some(UndoPayload::StartupToggle {
                previous_enabled: true,
                ..
            })
        ));

        store.mark_history_reverted(&entry.id).unwrap();
        let updated = store.get_history_entry(&entry.id).unwrap();
        assert!(updated.reverted);
        let _ = fs::remove_dir_all(dir);
    }
}
