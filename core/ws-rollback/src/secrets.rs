use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[cfg(windows)]
const SECRET_FILE_NAME: &str = "vt_key.dpapi";
#[cfg(not(windows))]
const SECRET_FILE_NAME: &str = "vt_key.secret";

const MAX_SECRET_FILE_BYTES: u64 = 16 * 1024;

pub fn validate_vt_api_key(key: &str) -> Result<String, String> {
    let clean = key.trim();
    if clean.len() < 16
        || clean.len() > 128
        || !clean
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err("Invalid VirusTotal API key format.".to_string());
    }
    Ok(clean.to_string())
}

fn secret_path(data_dir: &Path) -> PathBuf {
    data_dir.join(SECRET_FILE_NAME)
}

fn set_owner_only_dir(_dir: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(_dir, fs::Permissions::from_mode(0o700));
    }
}

fn write_secret_atomic(data_dir: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    set_owner_only_dir(data_dir);

    let tmp = data_dir.join(format!(".vt_key.{}.tmp", Uuid::new_v4()));
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    {
        let mut f = opts.open(&tmp).map_err(|e| e.to_string())?;
        f.write_all(bytes).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
    }
    let target = secret_path(data_dir);
    if let Err(e) = fs::rename(&tmp, &target) {
        let _ = fs::remove_file(&target);
        if let Err(e2) = fs::rename(&tmp, &target) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("Failed to persist protected API key: {e}; {e2}"));
        }
    }
    Ok(())
}

fn read_secret_bytes(data_dir: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let path = secret_path(data_dir);
    let meta = fs::symlink_metadata(&path).ok()?;
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > MAX_SECRET_FILE_BYTES {
        return None;
    }
    let file = fs::File::open(&path).ok()?;
    let mut buf = Vec::new();
    file.take(MAX_SECRET_FILE_BYTES).read_to_end(&mut buf).ok()?;
    Some(buf)
}

#[cfg(windows)]
fn dpapi_protect(plaintext: &[u8]) -> Result<Vec<u8>, String> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(plaintext.len()).map_err(|_| "Secret too large.".to_string())?,
        pbData: plaintext.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptProtectData(
            &input,
            windows::core::PCWSTR::null(),
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .map_err(|_| "Windows DPAPI encryption failed.".to_string())?;
        let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
        let encrypted = slice.to_vec();
        let _ = LocalFree(HLOCAL(output.pbData as *mut _));
        Ok(encrypted)
    }
}

#[cfg(windows)]
fn dpapi_unprotect(ciphertext: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(ciphertext.len()).ok()?,
        pbData: ciphertext.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if CryptUnprotectData(
            &input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .is_err()
        {
            return None;
        }
        let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
        let decrypted = slice.to_vec();
        let _ = LocalFree(HLOCAL(output.pbData as *mut _));
        Some(decrypted)
    }
}

pub fn has_vt_key(data_dir: &Path) -> bool {
    let path = secret_path(data_dir);
    fs::symlink_metadata(path)
        .map(|m| m.is_file() && !m.file_type().is_symlink() && m.len() > 0)
        .unwrap_or(false)
}

pub fn save_vt_key(data_dir: &Path, key: &str) -> Result<(), String> {
    let clean = validate_vt_api_key(key)?;
    #[cfg(windows)]
    {
        let enc = dpapi_protect(clean.as_bytes())?;
        write_secret_atomic(data_dir, &enc)
    }
    #[cfg(not(windows))]
    {
        write_secret_atomic(data_dir, clean.as_bytes())
    }
}

pub fn load_vt_key(data_dir: &Path) -> Option<String> {
    let raw = read_secret_bytes(data_dir)?;
    #[cfg(windows)]
    let bytes = dpapi_unprotect(&raw)?;
    #[cfg(not(windows))]
    let bytes = raw;

    let text = String::from_utf8(bytes).ok()?;
    validate_vt_api_key(&text).ok()
}

pub fn clear_vt_key(data_dir: &Path) -> Result<(), String> {
    let path = secret_path(data_dir);
    if path.exists() {
        fs::remove_file(path).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("ws_secrets_test_{label}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn validates_vt_api_key_format() {
        assert!(validate_vt_api_key("abcd1234_EFGH-5678").is_ok());
        assert!(validate_vt_api_key("short").is_err());
        assert!(validate_vt_api_key("bad key with spaces 123456").is_err());
        assert!(validate_vt_api_key(&"a".repeat(129)).is_err());
    }

    #[test]
    fn secret_store_roundtrip_and_clear() {
        let dir = temp_dir("roundtrip");
        let sample = "vt_test_key_0123456789abcdef";
        assert!(!has_vt_key(&dir));
        save_vt_key(&dir, sample).unwrap();
        assert!(has_vt_key(&dir));
        assert_eq!(load_vt_key(&dir).as_deref(), Some(sample));

        #[cfg(windows)]
        {
            let raw = fs::read(secret_path(&dir)).unwrap();
            assert!(
                !raw.windows(sample.len()).any(|w| w == sample.as_bytes()),
                "DPAPI file must not store plaintext API key"
            );
            let mut corrupted = raw;
            corrupted[0] ^= 0xFF;
            fs::write(secret_path(&dir), corrupted).unwrap();
            assert!(
                load_vt_key(&dir).is_none(),
                "Corrupted DPAPI ciphertext must fail decryption"
            );
        }

        clear_vt_key(&dir).unwrap();
        assert!(!has_vt_key(&dir));
        let _ = fs::remove_dir_all(dir);
    }
}
