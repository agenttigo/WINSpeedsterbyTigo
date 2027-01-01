pub mod duplicates;
pub mod engine;
pub mod safe_delete;
pub mod safety;
pub mod storage;

pub use duplicates::{
    find_duplicates, find_duplicates_with_progress, find_duplicates_with_progress_cancellable,
};
pub use engine::{
    clean_rules, clean_rules_with_progress, delete_leftover_paths, delete_leftover_paths_confined,
    delete_specific_files, has_reparse_ancestor_from, load_default_rules, scan_rules,
    scan_rules_with_progress, scan_rules_with_progress_cancellable,
};
pub use safe_delete::{safe_delete_empty_dir_under, safe_delete_file_under};
pub use safety::is_protected_path;
pub use storage::{
    analyze_storage, analyze_storage_with_progress, analyze_storage_with_progress_cancellable,
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::{Path, PathBuf};
    use ws_platform::SystemProvider;
    use ws_types::{CleanerCategory, CleanerRisk, CleanerRule, RestorePointInfo, SystemOverview};

    struct TestProvider {
        base: PathBuf,
    }

    impl SystemProvider for TestProvider {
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
            Some(self.base.join(raw.replace("%TEST%", "").trim_start_matches(['/', '\\'])))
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
            vec![self.base.to_string_lossy().to_string()]
        }
        fn reset_mock_sandbox(&self) -> Result<(), String> {
            Ok(())
        }
    }

    fn make_temp_dir(label: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("ws_cleaner_test_{label}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn default_rules_load_cleanly() {
        let rules = load_default_rules();
        assert!(rules.len() >= 14);
        assert!(rules.iter().any(|r| r.is_recycle_bin));
        assert!(rules.iter().any(|r| r.category == CleanerCategory::Browsers));
    }

    #[test]
    fn safety_blocks_critical_and_whitelisted_paths() {
        let wl = vec!["C:\\Users\\Alice\\KeepMe".to_string()];
        assert!(is_protected_path(Path::new("C:\\Windows\\System32\\cmd.exe"), &wl));
        assert!(is_protected_path(Path::new("C:\\Windows\\WinSxS\\abc"), &wl));
        assert!(is_protected_path(Path::new("C:\\Program Files\\App\\a.dll"), &wl));
        assert!(is_protected_path(Path::new("/System/Library/CoreServices"), &wl));
        assert!(is_protected_path(Path::new("C:\\Users\\Alice\\KeepMe\\notes.txt"), &wl));
        assert!(is_protected_path(Path::new("C:\\"), &wl));
        assert!(!is_protected_path(Path::new("/tmp/ws_safe_cache/file.tmp"), &wl));
    }

    #[test]
    fn scan_and_clean_respects_whitelist() {
        let dir = make_temp_dir("roundtrip");
        let cache = dir.join("cache");
        let keep = cache.join("keep");
        fs::create_dir_all(&keep).unwrap();
        let f_del = cache.join("a.tmp");
        let f_keep = keep.join("b.tmp");
        fs::write(&f_del, vec![1u8; 4096]).unwrap();
        fs::write(&f_keep, vec![2u8; 2048]).unwrap();

        let provider = TestProvider { base: dir.clone() };
        let rule = CleanerRule {
            id: "test_rule".into(),
            category: CleanerCategory::WindowsSystem,
            name_hu: "Teszt".into(),
            name_en: "Test".into(),
            description_hu: "".into(),
            description_en: "".into(),
            paths: vec!["%TEST%/cache".into()],
            patterns: vec!["*.tmp".into()],
            risk: CleanerRisk::Safe,
            requires_admin: false,
            default_enabled: true,
            is_recycle_bin: false,
        };
        let wl = vec![keep.to_string_lossy().to_string()];

        let scan = scan_rules(&provider, std::slice::from_ref(&rule), &wl);
        assert_eq!(scan.total_files, 1);
        assert_eq!(scan.total_bytes, 4096);

        let cleaned = clean_rules(&provider, &[rule], &["test_rule".into()], &wl);
        assert_eq!(cleaned.deleted_files, 1);
        assert_eq!(cleaned.freed_bytes, 4096);
        assert!(!f_del.exists());
        assert!(f_keep.exists());

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn storage_analyzer_computes_totals() {
        let dir = make_temp_dir("storage");
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("root.bin"), vec![0u8; 1000]).unwrap();
        fs::write(dir.join("sub/big.mp4"), vec![0u8; 5000]).unwrap();

        let res = analyze_storage(&dir, &[]).unwrap();
        assert_eq!(res.total_bytes, 6000);
        assert_eq!(res.file_count, 2);
        assert_eq!(res.largest_files[0].name, "big.mp4");
        assert_eq!(res.folders[0].name, "sub");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn duplicate_finder_distinguishes_middle_bytes() {
        let dir = make_temp_dir("dups");
        let mut a = vec![42u8; 20_000];
        let b = a.clone();
        let mut c = a.clone();
        // Same head 4KB and tail 4KB, different middle byte
        c[10_000] = 99;
        a[10_000] = 42;

        fs::write(dir.join("a.bin"), &a).unwrap();
        fs::write(dir.join("b.bin"), &b).unwrap();
        fs::write(dir.join("c.bin"), &c).unwrap();

        let res = find_duplicates(&dir, 1024, &[]).unwrap();
        assert_eq!(res.groups.len(), 1);
        assert_eq!(res.groups[0].files.len(), 2);
        assert_eq!(res.total_duplicate_files, 1);
        assert_eq!(res.total_wasted_bytes, 20_000);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn safety_blocks_traversal_extended_unc_and_symlinks() {
        let wl = vec!["C:\\Users\\Alice\\KeepMe".to_string()];

        // Traversal bypasses
        assert!(is_protected_path(Path::new("C:\\Windows\\Temp\\..\\System32\\cmd.exe"), &wl));
        assert!(is_protected_path(Path::new("/tmp/../etc/passwd"), &wl));
        assert!(is_protected_path(Path::new("C:\\Users\\Alice\\Other\\..\\KeepMe\\secret.txt"), &wl));

        // Extended prefix, UNC, device, drive-relative, short names, root Windows files
        assert!(is_protected_path(Path::new("\\\\?\\C:\\Windows\\System32\\cmd.exe"), &wl));
        assert!(is_protected_path(Path::new("\\\\?\\C:\\"), &wl));
        assert!(is_protected_path(Path::new("\\\\server\\share\\a.tmp"), &wl));
        assert!(is_protected_path(Path::new("C:\\Windows\\explorer.exe"), &wl));
        assert!(is_protected_path(Path::new("C:\\PROGRA~1\\App\\a.dll"), &wl));
        assert!(is_protected_path(Path::new("C:Windows\\System32\\cmd.exe"), &wl));

        // Cleaner-allowed Windows temp subdirectories remain allowed
        assert!(!is_protected_path(Path::new("C:\\Windows\\Temp\\ok.tmp"), &wl));
        assert!(!is_protected_path(Path::new("C:\\Windows\\SoftwareDistribution\\Download\\ok.cab"), &wl));

        #[cfg(unix)]
        {
            let dir = make_temp_dir("symlink");
            let real_file = dir.join("victim.txt");
            let link_file = dir.join("link.txt");
            fs::write(&real_file, b"keep").unwrap();
            std::os::unix::fs::symlink(&real_file, &link_file).unwrap();

            assert!(is_protected_path(&link_file, &[]));
            let res = delete_specific_files(&[link_file.to_string_lossy().to_string()], &[]);
            assert_eq!(res.deleted_files, 0);
            assert_eq!(res.skipped_files, 1);
            assert!(real_file.exists());
            let _ = fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn delete_leftover_paths_removes_safe_dir_and_blocks_roots_and_symlinks() {
        let root = make_temp_dir("leftover");
        let app_dir = root.join("Vendor").join("SampleApp");
        fs::create_dir_all(app_dir.join("cache")).unwrap();
        fs::write(app_dir.join("cache").join("data.bin"), vec![7u8; 2048]).unwrap();

        // Shallow/root path must be rejected
        let root_res = delete_leftover_paths(&["/tmp".to_string(), "C:\\Users".to_string()], &[]);
        assert_eq!(root_res.deleted_files, 0);
        assert!(!root_res.errors.is_empty());

        // Safe nested app directory should be removed cleanly
        let ok_res = delete_leftover_paths(&[app_dir.to_string_lossy().to_string()], &[]);
        assert_eq!(ok_res.deleted_files, 1);
        assert_eq!(ok_res.freed_bytes, 2048);
        assert!(!app_dir.exists());

        #[cfg(unix)]
        {
            let real_dir = root.join("real_target");
            fs::create_dir_all(&real_dir).unwrap();
            let real_file = real_dir.join("keep.txt");
            fs::write(&real_file, b"important").unwrap();
            let link_dir = root.join("Vendor").join("LinkApp");
            fs::create_dir_all(link_dir.parent().unwrap()).unwrap();
            std::os::unix::fs::symlink(&real_dir, &link_dir).unwrap();

            let link_res = delete_leftover_paths(&[link_dir.to_string_lossy().to_string()], &[]);
            assert_eq!(link_res.deleted_files, 0);
            assert!(real_file.exists());
        }

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn cancellable_scans_return_cancelled_error() {
        use std::sync::atomic::AtomicBool;
        let dir = make_temp_dir("cancel");
        fs::write(dir.join("a.tmp"), vec![1u8; 2048]).unwrap();
        let cancel = AtomicBool::new(true);

        let provider = TestProvider { base: dir.clone() };
        let rule = CleanerRule {
            id: "cancel_rule".into(),
            category: CleanerCategory::WindowsSystem,
            name_hu: "Teszt".into(),
            name_en: "Test".into(),
            description_hu: "".into(),
            description_en: "".into(),
            paths: vec!["%TEST%".into()],
            patterns: vec!["*.tmp".into()],
            risk: CleanerRisk::Safe,
            requires_admin: false,
            default_enabled: true,
            is_recycle_bin: false,
        };

        let e1 = scan_rules_with_progress_cancellable(&provider, &[rule], &[], &cancel, |_, _, _, _| {})
            .unwrap_err();
        assert!(e1.starts_with("WS_CANCELLED"));
        let e2 = analyze_storage_with_progress_cancellable(&dir, &[], &cancel, |_, _, _| {})
            .unwrap_err();
        assert!(e2.starts_with("WS_CANCELLED"));
        let e3 = find_duplicates_with_progress_cancellable(&dir, 1, &[], &cancel, |_, _, _, _, _| {})
            .unwrap_err();
        assert!(e3.starts_with("WS_CANCELLED"));

        let _ = fs::remove_dir_all(dir);
    }

    #[cfg(windows)]
    #[test]
    fn windows_ntfs_junction_and_handle_deletion_guards() {
        use std::process::Command;

        let base = make_temp_dir("win_junction");
        let root = base.join("root");
        let vendor = root.join("Vendor");
        let real_app = vendor.join("RealApp");
        let outside_target = base.join("outside_target");
        fs::create_dir_all(&real_app).unwrap();
        fs::create_dir_all(&outside_target).unwrap();

        let real_file = real_app.join("junk.tmp");
        let victim_file = outside_target.join("keep.tmp");
        fs::write(&real_file, b"delete-me").unwrap();
        fs::write(&victim_file, b"must-stay").unwrap();

        let junction = vendor.join("JunctionApp");
        let status = Command::new("cmd")
            .args([
                "/C",
                "mklink",
                "/J",
                &junction.to_string_lossy(),
                &outside_target.to_string_lossy(),
            ])
            .status()
            .expect("failed to run mklink /J");
        assert!(status.success(), "mklink /J failed");

        let through_junction = junction.join("keep.tmp");
        assert!(has_reparse_ancestor_from(&root, &junction));
        assert!(has_reparse_ancestor_from(&root, &through_junction));

        // Leftover deletion must refuse the junction and leave victim untouched.
        let leftover_res = delete_leftover_paths_confined(
            &[junction.to_string_lossy().to_string()],
            Some(std::slice::from_ref(&root)),
            &[],
        );
        assert_eq!(leftover_res.deleted_files, 0);
        assert!(victim_file.exists());

        // Rule cleaner must skip victim through junction while deleting the real file.
        let provider = TestProvider { base: root.clone() };
        let rule = CleanerRule {
            id: "junc_rule".into(),
            category: CleanerCategory::WindowsSystem,
            name_hu: "Teszt".into(),
            name_en: "Test".into(),
            description_hu: "".into(),
            description_en: "".into(),
            paths: vec!["%TEST%".into()],
            patterns: vec!["*.tmp".into()],
            risk: CleanerRisk::Safe,
            requires_admin: false,
            default_enabled: true,
            is_recycle_bin: false,
        };
        let clean_res = clean_rules(&provider, &[rule], &["junc_rule".into()], &[]);
        assert_eq!(clean_res.deleted_files, 1);
        assert!(!real_file.exists());
        assert!(victim_file.exists());

        // Handle-based delete must reject the junction and files behind it, and delete real empty dirs.
        assert!(safe_delete_empty_dir_under(Some(&root), &junction, &[]).is_err());
        assert!(safe_delete_file_under(Some(&root), &through_junction, &[]).is_err());
        assert!(victim_file.exists());
        assert!(safe_delete_empty_dir_under(Some(&root), &real_app, &[]).is_ok());
        assert!(!real_app.exists());

        let _ = Command::new("cmd")
            .args(["/C", "rmdir", &junction.to_string_lossy()])
            .status();
        let _ = fs::remove_dir_all(base);
    }
}
