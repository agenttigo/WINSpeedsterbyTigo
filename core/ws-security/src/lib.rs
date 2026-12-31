#[cfg(feature = "cloud")]
pub mod cloud;
pub mod quarantine;
pub mod scanner;

#[cfg(feature = "cloud")]
pub use cloud::{lookup_sha256, validate_sha256, validate_vt_api_key};
pub use quarantine::{
    default_quarantine_root, delete_quarantine_entry, list_quarantine, quarantine_file,
    restore_quarantine_entry,
};
pub use scanner::{
    compute_sha256, run_defender_scan, run_quick_scan, run_quick_scan_cancellable, scan_directory,
    scan_directory_cancellable,
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::{Path, PathBuf};
    use ws_types::ThreatSource;

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("ws_security_test_{label}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn scanner_detects_double_extension_and_signatures() {
        let dir = temp_dir("scan");
        let dbl = dir.join("invoice.pdf.exe");
        let sig = dir.join("demo.ps1");
        let clean = dir.join("notes.txt");

        fs::write(&dbl, b"harmless stub").unwrap();
        fs::write(&sig, b"# test\nWINSPEEDSTER-SAFE-TEST-SIGNATURE-V1\n").unwrap();
        fs::write(&clean, b"hello world").unwrap();

        let res = scan_directory(&dir, &[]).unwrap();
        assert_eq!(res.scanned_files, 3);
        assert!(res
            .findings
            .iter()
            .any(|f| f.source == ThreatSource::Heuristic && f.rule_name == "WS_Heuristic_DoubleExtension"));
        assert!(res
            .findings
            .iter()
            .any(|f| f.source == ThreatSource::SignatureEngine && f.rule_name == "WS_Demo_Marker"));
        assert!(res.findings.iter().all(|f| f.sha256.as_ref().map(|h| h.len()) == Some(64)));

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn quarantine_neutralize_restore_delete_and_safety_guard() {
        let dir = temp_dir("quarantine");
        let qroot = dir.join("vault");
        let target = dir.join("suspect.ps1");
        let original = b"neutralize me";
        fs::write(&target, original).unwrap();

        // Guard blocks protected OS paths
        assert!(quarantine_file(&qroot, Path::new("C:\\Windows\\System32\\cmd.exe"), "test", &[]).is_err());

        // Quarantine neutralizes and removes original
        let entry = quarantine_file(&qroot, &target, "WS_Demo_Marker", &[]).unwrap();
        assert!(!target.exists());
        assert_eq!(list_quarantine(&qroot).len(), 1);

        let raw_qbin = fs::read(qroot.join(format!("{}.qbin", entry.id))).unwrap();
        assert_ne!(raw_qbin, original);

        // Traversal guard & strict UUID validation
        assert!(restore_quarantine_entry(&qroot, "../evil", &[]).is_err());
        assert!(restore_quarantine_entry(&qroot, "D:evil", &[]).is_err());
        assert!(delete_quarantine_entry(&qroot, "..\\evil").is_err());

        // Restore brings back exact bytes
        let restored_path = restore_quarantine_entry(&qroot, &entry.id, &[]).unwrap();
        assert_eq!(restored_path, target.to_string_lossy());
        assert_eq!(fs::read(&target).unwrap(), original);
        assert!(list_quarantine(&qroot).is_empty());

        // Quarantine again, verify tampered blob fails SHA-256 check
        let entry2 = quarantine_file(&qroot, &target, "second", &[]).unwrap();
        let qbin2 = qroot.join(format!("{}.qbin", entry2.id));
        let mut tampered = fs::read(&qbin2).unwrap();
        tampered[0] ^= 0xFF;
        fs::write(&qbin2, &tampered).unwrap();
        assert!(restore_quarantine_entry(&qroot, &entry2.id, &[]).is_err());
        assert!(!target.exists());

        // Restore refuses to overwrite an existing file
        fs::write(&qbin2, &raw_qbin).unwrap();
        fs::write(&target, b"existing user file").unwrap();
        assert!(restore_quarantine_entry(&qroot, &entry2.id, &[]).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"existing user file");

        delete_quarantine_entry(&qroot, &entry2.id).unwrap();
        assert!(list_quarantine(&qroot).is_empty());

        let _ = fs::remove_dir_all(dir);
    }

    #[cfg(feature = "cloud")]
    #[test]
    fn sha256_validation_and_eicar_recognition() {
        assert!(validate_sha256("not-a-hash").is_err());
        assert!(validate_vt_api_key("short").is_err());
        assert!(validate_vt_api_key("abcd1234\r\ninjected-header").is_err());
        assert!(validate_vt_api_key("valid_vt_api_key_1234567890").is_ok());
        let eicar = "275a021bbfb6489e54d471899f7db9d1663fc695ec2fe2a2c4538aabf651fd0f";
        let res = lookup_sha256(eicar, None).unwrap();
        assert_eq!(res.verdict, ws_types::HashLookupVerdict::Malicious);
        assert_eq!(res.positives, 1);
    }

    #[test]
    fn scanner_supports_cancellation_and_whitelist_exclusion() {
        use std::sync::atomic::AtomicBool;
        let dir = temp_dir("cancel_wl");
        let dbl = dir.join("invoice.pdf.exe");
        fs::write(&dbl, b"harmless stub").unwrap();

        let wl = vec![dbl.to_string_lossy().to_string()];
        let wl_res = scan_directory(&dir, &wl).unwrap();
        assert_eq!(wl_res.scanned_files, 0);
        assert!(wl_res.findings.is_empty());

        let cancel = AtomicBool::new(true);
        let err = scan_directory_cancellable(&dir, &[], &cancel, |_, _| {}).unwrap_err();
        assert!(err.starts_with("WS_CANCELLED"));

        let _ = fs::remove_dir_all(dir);
    }
}
