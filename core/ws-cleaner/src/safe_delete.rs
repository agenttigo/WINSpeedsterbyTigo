use crate::safety::is_protected_path;
use std::path::Path;

#[cfg(not(windows))]
use crate::engine::has_reparse_ancestor_from;
#[cfg(not(windows))]
use std::fs;

#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::OsStr;
    use std::mem::size_of;
    use std::os::windows::ffi::OsStrExt;
    use std::path::PathBuf;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, BOOLEAN, HANDLE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FileDispositionInfo, GetFileInformationByHandle, GetFinalPathNameByHandleW,
        SetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, DELETE,
        FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_DISPOSITION_INFO,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_NAME_NORMALIZED,
        FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_MODE, FILE_SHARE_READ,
        FILE_SHARE_WRITE, GETFINALPATHNAMEBYHANDLE_FLAGS, OPEN_EXISTING, VOLUME_NAME_DOS,
    };

    const MAX_FINAL_PATH_U16: usize = 32_768;

    struct HandleGuard(HANDLE);

    impl Drop for HandleGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }

    fn to_wide_null(path: &Path) -> Vec<u16> {
        OsStr::new(path)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn has_ads_colon(raw: &str) -> bool {
        let stripped = raw.strip_prefix(r"\\?\").unwrap_or(raw);
        let bytes = stripped.as_bytes();
        let after_drive = if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
            &stripped[2..]
        } else {
            stripped
        };
        after_drive.contains(':')
    }

    fn normalize_final_dos_path(raw: &str) -> Result<PathBuf, String> {
        let lower = raw.to_ascii_lowercase();
        if lower.starts_with(r"\\?\unc\") || lower.starts_with(r"\\.\") {
            return Err("Blocked UNC or device path during deletion.".to_string());
        }
        let stripped = raw.strip_prefix(r"\\?\").unwrap_or(raw);
        let b = stripped.as_bytes();
        if b.len() < 3 || !b[0].is_ascii_alphabetic() || b[1] != b':' || b[2] != b'\\' {
            return Err("Resolved path was not a standard DOS drive path.".to_string());
        }
        if has_ads_colon(stripped) {
            return Err("Blocked alternate data stream path.".to_string());
        }
        Ok(PathBuf::from(stripped))
    }

    fn get_final_path_by_handle(handle: HANDLE) -> Result<PathBuf, String> {
        let flags = GETFINALPATHNAMEBYHANDLE_FLAGS(FILE_NAME_NORMALIZED.0 | VOLUME_NAME_DOS.0);
        let mut buf = vec![0u16; 512];
        loop {
            let len = unsafe { GetFinalPathNameByHandleW(handle, &mut buf, flags) } as usize;
            if len == 0 {
                return Err("Failed to resolve final path for open handle.".to_string());
            }
            if len < buf.len() {
                let text = String::from_utf16(&buf[..len])
                    .map_err(|_| "Final path contained invalid UTF-16.".to_string())?;
                return normalize_final_dos_path(&text);
            }
            if len >= MAX_FINAL_PATH_U16 {
                return Err("Final path exceeded maximum supported length.".to_string());
            }
            buf.resize(len + 1, 0);
        }
    }

    fn normalized_segments_ci(p: &Path) -> Option<Vec<String>> {
        let mut out = Vec::new();
        for seg in p.to_string_lossy().replace('\\', "/").split('/') {
            let clean = seg.trim_end_matches(['.', ' ']).to_lowercase();
            if seg == ".." {
                return None;
            }
            if seg.is_empty() || seg == "." || clean.is_empty() {
                continue;
            }
            out.push(clean);
        }
        Some(out)
    }

    fn path_is_strictly_inside_ci(child: &Path, root: &Path) -> bool {
        let (Some(child_segs), Some(root_segs)) =
            (normalized_segments_ci(child), normalized_segments_ci(root))
        else {
            return false;
        };
        !root_segs.is_empty()
            && child_segs.len() > root_segs.len()
            && child_segs.starts_with(&root_segs)
    }

    fn resolve_real_root(root: &Path) -> Result<PathBuf, String> {
        let wroot = to_wide_null(root);
        let handle = unsafe {
            CreateFileW(
                PCWSTR(wroot.as_ptr()),
                FILE_READ_ATTRIBUTES.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
                None,
            )
        }
        .map_err(|_| "Failed to open root directory for handle verification.".to_string())?;
        let guard = HandleGuard(handle);

        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        unsafe { GetFileInformationByHandle(guard.0, &mut info) }
            .map_err(|_| "Failed to inspect root directory handle.".to_string())?;
        if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
            return Err("Blocked root directory that is a reparse point.".to_string());
        }
        if info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 == 0 {
            return Err("Root path is not a directory.".to_string());
        }
        get_final_path_by_handle(guard.0)
    }

    pub fn delete_via_handle(
        root: Option<&Path>,
        path: &Path,
        expect_dir: bool,
        whitelist: &[String],
    ) -> Result<(), String> {
        if has_ads_colon(&path.to_string_lossy()) {
            return Err("Blocked alternate data stream path.".to_string());
        }
        let wpath = to_wide_null(path);
        let handle = unsafe {
            CreateFileW(
                PCWSTR(wpath.as_ptr()),
                (DELETE | FILE_READ_ATTRIBUTES).0,
                FILE_SHARE_MODE(0),
                None,
                OPEN_EXISTING,
                FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
                None,
            )
        }
        .map_err(|e| format!("Failed to open path exclusively for safe deletion: {e}"))?;
        let guard = HandleGuard(handle);

        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        unsafe { GetFileInformationByHandle(guard.0, &mut info) }
            .map_err(|e| format!("Failed to inspect open file handle: {e}"))?;

        if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
            return Err("Blocked reparse point (symlink or junction).".to_string());
        }
        let is_dir = info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
        if is_dir != expect_dir {
            return Err("Target file type did not match expected type.".to_string());
        }
        if !expect_dir && info.nNumberOfLinks > 1 {
            return Err("Blocked hardlinked file.".to_string());
        }

        let final_path = get_final_path_by_handle(guard.0)?;
        if is_protected_path(&final_path, whitelist) {
            return Err(format!("Blocked protected path: {}", final_path.display()));
        }
        if let Some(r) = root {
            let final_root = resolve_real_root(r)?;
            if !path_is_strictly_inside_ci(&final_path, &final_root) {
                return Err("Blocked path escaping its verified root directory.".to_string());
            }
        }

        let disp = FILE_DISPOSITION_INFO {
            DeleteFile: BOOLEAN(1),
        };
        unsafe {
            SetFileInformationByHandle(
                guard.0,
                FileDispositionInfo,
                (&disp as *const FILE_DISPOSITION_INFO).cast(),
                size_of::<FILE_DISPOSITION_INFO>() as u32,
            )
        }
        .map_err(|e| format!("Failed to mark verified handle for deletion: {e}"))?;

        // Closing the handle commits deletion on the exact verified filesystem object.
        Ok(())
    }
}

/// Deletes a regular non-reparse, non-hardlinked file strictly through a verified open handle on Windows.
pub fn safe_delete_file_under(
    root: Option<&Path>,
    path: &Path,
    whitelist: &[String],
) -> Result<(), String> {
    #[cfg(windows)]
    {
        win::delete_via_handle(root, path, false, whitelist)
    }
    #[cfg(not(windows))]
    {
        let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err("Blocked symlink or non-regular file.".to_string());
        }
        if is_protected_path(path, whitelist) {
            return Err(format!("Blocked protected path: {}", path.display()));
        }
        if let Some(r) = root {
            let cr = fs::canonicalize(r).map_err(|e| e.to_string())?;
            let cp = fs::canonicalize(path).map_err(|e| e.to_string())?;
            if cp == cr || !cp.starts_with(&cr) || has_reparse_ancestor_from(r, path) {
                return Err("Blocked path escaping its verified root directory.".to_string());
            }
        }
        fs::remove_file(path).map_err(|e| e.to_string())
    }
}

/// Deletes an empty non-reparse directory strictly through a verified open handle on Windows.
pub fn safe_delete_empty_dir_under(
    root: Option<&Path>,
    path: &Path,
    whitelist: &[String],
) -> Result<(), String> {
    #[cfg(windows)]
    {
        win::delete_via_handle(root, path, true, whitelist)
    }
    #[cfg(not(windows))]
    {
        let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err("Blocked symlink or non-directory path.".to_string());
        }
        if is_protected_path(path, whitelist) {
            return Err(format!("Blocked protected path: {}", path.display()));
        }
        if let Some(r) = root {
            let cr = fs::canonicalize(r).map_err(|e| e.to_string())?;
            let cp = fs::canonicalize(path).map_err(|e| e.to_string())?;
            if cp == cr || !cp.starts_with(&cr) || has_reparse_ancestor_from(r, path) {
                return Err("Blocked path escaping its verified root directory.".to_string());
            }
        }
        fs::remove_dir(path).map_err(|e| e.to_string())
    }
}
