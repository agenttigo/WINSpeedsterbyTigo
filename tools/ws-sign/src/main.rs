use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use rand::rngs::OsRng;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;

const MAX_KEY_FILE_BYTES: u64 = 1024;
const MAX_SIG_FILE_BYTES: u64 = 1024;

fn to_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

fn parse_hex<const N: usize>(raw: &str) -> Result<[u8; N], String> {
    let trimmed = raw.trim();
    if trimmed.len() != N * 2 || !trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("Expected exactly {} hex characters.", N * 2));
    }
    let mut out = [0u8; N];
    let bytes = trimmed.as_bytes();
    for i in 0..N {
        let pair = std::str::from_utf8(&bytes[i * 2..i * 2 + 2])
            .map_err(|_| "Invalid UTF-8 in hex input.".to_string())?;
        out[i] = u8::from_str_radix(pair, 16)
            .map_err(|_| "Invalid hex digit.".to_string())?;
    }
    Ok(out)
}

fn format_rust_array(bytes: &[u8; 32]) -> String {
    let mut parts = Vec::with_capacity(32);
    for b in bytes {
        parts.push(format!("0x{b:02x}"));
    }
    format!("[{}]", parts.join(", "))
}

fn cmd_keygen(out_path: &Path) -> Result<(), String> {
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            let mut builder = fs::DirBuilder::new();
            builder.recursive(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            builder
                .create(parent)
                .map_err(|e| format!("Failed to create key dir: {e}"))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(parent, fs::Permissions::from_mode(0o700))
                    .map_err(|e| format!("Failed to lock down key dir permissions: {e}"))?;
            }
        }
    }

    let signing_key = SigningKey::generate(&mut OsRng);
    let seed_hex = to_hex(&signing_key.to_bytes());
    let pub_bytes = signing_key.verifying_key().to_bytes();

    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts
        .open(out_path)
        .map_err(|e| format!("Refusing to overwrite or create key file: {e}"))?;
    f.write_all(format!("{seed_hex}\n").as_bytes())
        .map_err(|e| format!("Failed to write key file: {e}"))?;
    f.sync_all()
        .map_err(|e| format!("Failed to sync key file: {e}"))?;

    // Never print the private key; emit only the public key.
    println!("PUBLIC_KEY_HEX={}", to_hex(&pub_bytes));
    println!("PUBLIC_KEY_RUST={}", format_rust_array(&pub_bytes));
    Ok(())
}

fn read_signing_key(key_path: &Path) -> Result<SigningKey, String> {
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // O_NOFOLLOW prevents symlink swaps between metadata check and open.
        #[cfg(target_os = "macos")]
        const O_NOFOLLOW: i32 = 0x0100;
        #[cfg(target_os = "linux")]
        const O_NOFOLLOW: i32 = 0x0002_0000;
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        opts.custom_flags(O_NOFOLLOW);
    }
    let file = opts
        .open(key_path)
        .map_err(|e| format!("Cannot open private key file: {e}"))?;
    let meta = file
        .metadata()
        .map_err(|e| format!("Cannot inspect private key file: {e}"))?;
    if !meta.is_file() || meta.len() > MAX_KEY_FILE_BYTES {
        return Err("Private key path must be a small regular non-symlink file.".to_string());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o077 != 0 {
            return Err("Private key file permissions are too open (require 0600).".to_string());
        }
    }
    let mut raw = String::new();
    file.take(MAX_KEY_FILE_BYTES + 1)
        .read_to_string(&mut raw)
        .map_err(|e| format!("Failed to read private key file: {e}"))?;
    let seed = parse_hex::<32>(&raw)?;
    Ok(SigningKey::from_bytes(&seed))
}

fn cmd_sign(key_path: &Path, input_path: &Path, out_path: &Path) -> Result<(), String> {
    let signing_key = read_signing_key(key_path)?;
    let data = fs::read(input_path).map_err(|e| format!("Failed to read input file: {e}"))?;
    let sig = signing_key.sign(&data);
    signing_key
        .verifying_key()
        .verify_strict(&data, &sig)
        .map_err(|_| "Self-verification failed after signing.".to_string())?;
    let sig_hex = format!("{}\n", to_hex(&sig.to_bytes()));
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(out_path)
        .map_err(|e| format!("Refusing to overwrite or create signature file: {e}"))?;
    f.write_all(sig_hex.as_bytes())
        .map_err(|e| format!("Failed to write signature contents: {e}"))?;
    f.sync_all()
        .map_err(|e| format!("Failed to sync signature file: {e}"))?;
    Ok(())
}

fn cmd_verify(pubkey_hex: &str, input_path: &Path, sig_path: &Path) -> Result<(), String> {
    let pub_bytes = parse_hex::<32>(pubkey_hex)?;
    let verifying_key = VerifyingKey::from_bytes(&pub_bytes)
        .map_err(|_| "Invalid Ed25519 public key.".to_string())?;
    let data = fs::read(input_path).map_err(|e| format!("Failed to read input file: {e}"))?;
    let sig_file = fs::File::open(sig_path)
        .map_err(|e| format!("Failed to open signature file: {e}"))?;
    let mut sig_raw = String::new();
    sig_file
        .take(MAX_SIG_FILE_BYTES + 1)
        .read_to_string(&mut sig_raw)
        .map_err(|e| format!("Failed to read signature file: {e}"))?;
    if sig_raw.len() as u64 > MAX_SIG_FILE_BYTES {
        return Err("Signature file exceeds maximum allowed size.".to_string());
    }
    let sig_bytes = parse_hex::<64>(&sig_raw)?;
    let sig = Signature::from_bytes(&sig_bytes);
    verifying_key
        .verify_strict(&data, &sig)
        .map_err(|_| "Ed25519 signature verification failed.".to_string())
}

fn parse_flags<'a>(args: &'a [String], required: &[&str]) -> Result<Vec<(&'a str, &'a str)>, String> {
    if !args.len().is_multiple_of(2) {
        return Err(usage().to_string());
    }
    let mut pairs: Vec<(&str, &str)> = Vec::new();
    for pair in args.as_chunks::<2>().0 {
        let flag = pair[0].as_str();
        let val = pair[1].as_str();
        if !required.contains(&flag) || pairs.iter().any(|(f, _)| *f == flag) {
            return Err(usage().to_string());
        }
        pairs.push((flag, val));
    }
    if pairs.len() != required.len() {
        return Err(usage().to_string());
    }
    Ok(pairs)
}

fn find_flag<'a>(pairs: &[(&'a str, &'a str)], flag: &str) -> Result<&'a str, String> {
    pairs
        .iter()
        .find(|(f, _)| *f == flag)
        .map(|(_, v)| *v)
        .ok_or_else(|| usage().to_string())
}

fn usage() -> &'static str {
    "Usage:\n  ws-sign keygen --out <private_key_path>\n  ws-sign sign --key <private_key_path> --in <file> --out <sig_path>\n  ws-sign verify --pubkey <64_hex> --in <file> --sig <sig_path>"
}

fn run(args: &[String]) -> Result<(), String> {
    let Some(cmd) = args.get(1).map(String::as_str) else {
        return Err(usage().to_string());
    };
    let rest = &args[2..];
    match cmd {
        "keygen" => {
            let pairs = parse_flags(rest, &["--out"])?;
            let out = find_flag(&pairs, "--out")?;
            cmd_keygen(Path::new(out))
        }
        "sign" => {
            let pairs = parse_flags(rest, &["--key", "--in", "--out"])?;
            let key = find_flag(&pairs, "--key")?;
            let inp = find_flag(&pairs, "--in")?;
            let out = find_flag(&pairs, "--out")?;
            cmd_sign(Path::new(key), Path::new(inp), Path::new(out))
        }
        "verify" => {
            let pairs = parse_flags(rest, &["--pubkey", "--in", "--sig"])?;
            let pubkey = find_flag(&pairs, "--pubkey")?;
            let inp = find_flag(&pairs, "--in")?;
            let sig = find_flag(&pairs, "--sig")?;
            cmd_verify(pubkey, Path::new(inp), Path::new(sig))
        }
        _ => Err(usage().to_string()),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match run(&args) {
        Ok(()) => {}
        Err(msg) => {
            eprintln!("{msg}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("ws_sign_test_{label}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn keygen_sign_verify_roundtrip_and_tamper_rejection() {
        let dir = temp_dir("roundtrip");
        let key_path = dir.join("release.key");
        let manifest_path = dir.join("SHA256SUMS.txt");
        let sig_path = dir.join("SHA256SUMS.txt.sig");

        cmd_keygen(&key_path).expect("keygen failed");
        // Refusing to overwrite an existing key file.
        assert!(cmd_keygen(&key_path).is_err());

        let sk = read_signing_key(&key_path).expect("read key failed");
        let pub_hex = to_hex(&sk.verifying_key().to_bytes());

        fs::write(&manifest_path, b"abc  winspeedster.exe\r\n").unwrap();
        cmd_sign(&key_path, &manifest_path, &sig_path).expect("sign failed");
        cmd_verify(&pub_hex, &manifest_path, &sig_path).expect("verify failed");

        // Tampered manifest must fail verification.
        let tampered_manifest = dir.join("SHA256SUMS.tampered.txt");
        fs::write(&tampered_manifest, b"abd  winspeedster.exe\r\n").unwrap();
        assert!(cmd_verify(&pub_hex, &tampered_manifest, &sig_path).is_err());

        // Tampered signature must fail verification.
        let mut sig_raw = fs::read_to_string(&sig_path).unwrap();
        let flipped = if sig_raw.starts_with('0') { '1' } else { '0' };
        sig_raw.replace_range(0..1, &flipped.to_string());
        let bad_sig = dir.join("bad.sig");
        fs::write(&bad_sig, sig_raw).unwrap();
        assert!(cmd_verify(&pub_hex, &manifest_path, &bad_sig).is_err());

        // Wrong public key must fail verification.
        let other = SigningKey::generate(&mut OsRng);
        let other_hex = to_hex(&other.verifying_key().to_bytes());
        assert!(cmd_verify(&other_hex, &manifest_path, &sig_path).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn sign_rejects_world_readable_key() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp_dir("perms");
        let key_path = dir.join("open.key");
        let manifest_path = dir.join("SHA256SUMS.txt");
        let sig_path = dir.join("SHA256SUMS.txt.sig");
        cmd_keygen(&key_path).unwrap();
        fs::set_permissions(&key_path, fs::Permissions::from_mode(0o644)).unwrap();
        fs::write(&manifest_path, b"test\n").unwrap();
        assert!(cmd_sign(&key_path, &manifest_path, &sig_path).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
