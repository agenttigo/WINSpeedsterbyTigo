# Security Policy

## Supported Versions

| Version | Supported |
| --- | --- |
| 1.2.x | Yes |
| 1.1.x | Upgrade to 1.2.x |
| 1.0.x | Upgrade to 1.2.x |
| 0.5.x | Upgrade to 1.2.x |
| 0.4.x | Upgrade to 1.2.x |
| 0.3.x | Upgrade to 1.2.x |
| 0.2.x | Upgrade to 1.2.x |
| 0.1.x | Upgrade to 1.2.x |

## Reporting a Vulnerability

Do not open public issues for security vulnerabilities. Report them privately through GitHub Security Advisories:

https://github.com/agenttigo/WINSpeedsterbyTigo/security/advisories/new

Include reproduction steps, the affected version, and whether the issue requires administrator privileges (UAC).

## Security Controls

- **Custom Setup Wrapper (`ws-installer`, `v1.0.0`):** The Windows `-setup.exe` wraps the NSIS installer inside an unprivileged (`asInvoker`) Liquid Glass Tauri shell built with minimal event capabilities (`core:event:allow-listen`, `core:event:allow-unlisten`), strict CSP (`img-src 'self' data:`), and `SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32)`. On launch, it prefers `HKLM` uninstall keys, validates `DisplayName` (and `Publisher` when set), requires an explicit `InstallLocation`, and rejects `Temp`/`Downloads` directories. During install/upgrade/repair/downgrade, it sweeps stale staging folders, verifies all ancestor components against reparse points, stages the embedded NSIS payload inside a DACL-protected per-run directory with `create_new(true)` and `FILE_FLAG_OPEN_REPARSE_POINT`, verifies SHA-256 in constant time from the locked `FILE_SHARE_READ` handle, and launches with `lpDirectory` pinned to `System32` (`SEE_MASK_NOASYNC`). Silent mode rejects downgrades unless `--allow-downgrade` is provided, and an `AtomicBool` guard prevents overlapping runs. GitHub Build Provenance Attestations are enforced on public releases in CI; Windows Authenticode signing remains a separate certificate requirement.
- **Single-Instance, Cancellation & Diagnostics (`v0.5.0`):** `tauri-plugin-single-instance` prevents concurrent app instances from racing on local state files or helper IPC. Long-running scans and admin repairs support cooperative cancellation (`cancel_operation`, allowlisted ops, `ws-helper` symlink-safe `cancel.flag` watcher, Windows Job Object process tree termination, bounded 1 MB pipe draining, and non-overlapping repair locking). Local diagnostic logs (`ws.log` and `ws.log.1`, up to 2 MB) redact secret values and user profile paths, neutralize control/bidi characters, rate-limit UI error reports, and validate export paths against ADS, trailing dots/spaces, symlink ancestors, and protected directories.
- **Privilege Separation (`CWE-250`):** The Tauri GUI runs unprivileged (`asInvoker`) and delegates admin actions on demand to a narrow, offline helper binary (`ws-helper.exe`) launched via UAC (`ShellExecuteExW` `"runas"`). The helper compiles without any HTTP/TLS stack (`ws-security` with `default-features = false`), resolves strictly as a sibling of the main executable, stores IPC files inside the user's private local cache directory with `FILE_SHARE_READ` request locking across the UAC prompt, validates that `request.json` and `response.json` share one real non-symlink parent folder, re-validates every request argument (rejecting `hkcu:` in `UninstallProgram` and `SetStartupEnabled`, non-admin tweaks, protected services, empty batches, invalid driver/quarantine IDs, and out-of-root leftover paths), and exits immediately after executing one command.
- **Protected Machine Vaults & Binary Resolution:** On Windows, installers use `perMachine` mode (`Program Files`) instead of user-writable `currentUser` directories, and interactive uninstall checks `FILE_ATTRIBUTE_REPARSE_POINT` before prompting to remove `%PROGRAMDATA%\WINSpeedster\`. Quarantine, driver backup, and restore point cache vaults live under `%PROGRAMDATA%\WINSpeedster\` with admin-only write ACLs (`icacls.exe`: SYSTEM and Administrators full control, Authenticated Users read-only). System executables (`icacls.exe`, `powershell.exe`, `pnputil.exe`, `sfc.exe`, `DISM.exe`, `netsh.exe`, `ipconfig.exe`, `msiexec.exe`) resolve via OS-kernel `GetSystemDirectoryW` rather than trusting `SystemRoot`.
- **Content Security Policy and Navigation Guard:** Tauri enforces a strict CSP (`default-src 'self'`, `script-src 'self'`, `object-src 'none'`, `frame-ancestors 'none'`) and blocks navigation outside the local app origin.
- **IPC Validation:** Privileged Tauri commands validate batch sizes, path syntax, symlinks, service names, AppX identifiers, winget IDs, registry program IDs, and driver backup IDs before executing system operations. PowerShell commands pass dynamic values through environment variables (`$env:WS_*`) instead of script string interpolation.
- **Protected Paths, Leftover Removal & Undo Safety (`v1.2.0`):** On Windows, file and empty-directory deletion (`safe_delete.rs`) opens targets exclusively with `CreateFileW` (`DELETE | FILE_READ_ATTRIBUTES`, `FILE_SHARE_MODE(0)`, `FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS`), verifies `GetFileInformationByHandle` (rejecting reparse points, type mismatches, and hardlinked files where `nNumberOfLinks > 1`), checks `GetFinalPathNameByHandleW` against protected paths and the resolved root handle, and deletes through that exact handle via `SetFileInformationByHandle(FileDispositionInfo)`. This closes the check-then-delete TOCTOU window under `Windows\Temp\` and `%PROGRAMDATA%`. Protected paths reject UNC/device paths, traversal, trailing dots/spaces, `Windows` (except `Windows\Temp\` and `Windows\SoftwareDistribution\Download\`), `Program Files`, `%PROGRAMDATA%\WINSpeedster\`, `Microsoft\Crypto`, `Package Cache`, DPAPI `Protect`/`Credentials`, and POSIX system roots. Admin leftover deletion in `ws-helper` stays strictly confined to `%PROGRAMDATA%`, while user-scoped leftovers run unprivileged. Service undo operations only allow services in the allowlisted safe catalog.
- **Deep Uninstaller Safety:** Registry `UninstallString` / `QuietUninstallString` values are read directly from the registry by the backend (never accepted from the WebView), executed without a shell interpreter (`cmd.exe` / `powershell.exe`), checked against an expanded LOLBin blocklist after canonicalization (blocking 8.3 short-name bypasses), pinned to the executable's directory, blocked from UNC/relative/Temp/Downloads paths on HKLM entries, and launched with detached `Stdio::null()` handles.
- **Updater Security (`v1.2.0`):** Release checks query `api.github.com` over HTTPS with redirects disabled and strict allowlisting on every hop (`github.com/agenttigo/WINSpeedsterbyTigo/releases/`, `objects.githubusercontent.com`, `release-assets.githubusercontent.com`), enforcing ASCII URLs, blocking dot segments, `%25` double encoding, encoded separators in the path segment, custom ports, and userinfo while allowing signed SAS MIME query strings. Downloads fail closed unless `SHA256SUMS.txt.sig` is present and passes strict Ed25519 signature verification (`verify_strict` via `ed25519-dalek`) over the raw manifest bytes against the embedded offline public key (`0a204fc2df0841d220d0d1c0ecdff5fd7c178bee6acf43646c5b9afc061f341f`) before any UTF-8 decode or hash parsing. The versioned installer filename (`WINSpeedster_{version}_x64-setup.exe`) inside the signed manifest binds the update to the requested version. Downloads trim redirected URLs, reject non-newer versions, drafts, prereleases, and tag mismatches, stage inside a UUIDv4 directory under `ProjectDirs::cache_dir()` with ancestor reparse checks, `create_new(true)`, and `FILE_FLAG_OPEN_REPARSE_POINT`, close the write handle before reopening read-only (`FILE_SHARE_READ`) for constant-time SHA-256 verification (BOM-safe, exact filename match, rejecting conflicting duplicates), enforce a 150 MB size cap and 180-second deadline, and pin Windows `current_dir` to `System32`. Offline signing protects update integrity even if a GitHub account or CI token is compromised; Windows Authenticode code-signing remains a separate SmartScreen certificate requirement.
- **CI Verification Gates (`v1.2.0`):** GitHub Actions (`windows-latest`) runs `pnpm --dir ui test`, `cargo test --workspace --locked` (including native Windows DPAPI roundtrip/tamper tests, NTFS junction `mklink /J` tests, and `ws-helper` dispatch rejection tests), `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo audit`, and `ws-helper.exe --selftest`. Tagged runs create a **draft** release first; `scripts/sign-release.sh` verifies checksums and Build Provenance Attestations, signs `SHA256SUMS.txt` offline, uploads `SHA256SUMS.txt.sig`, and publishes the release so unsigned releases never go public.
- **Secret Storage:** Optional VirusTotal API keys are write-only from the UI, never returned by `get_settings`, and never stored in `settings.json`. Windows builds encrypt them with DPAPI (`CryptProtectData`); non-Windows development builds store them in a separate `0600` file inside a `0700` directory.
- **Quarantine Integrity:** Quarantine streams files in 64 KB chunks with a 256 MB size cap. Restoring verifies SHA-256 against the quarantine index, re-checks protected paths, and opens the destination with `create_new` so existing files and symlinks are never overwritten.
- **Cloud Hash Lookups:** Requests enforce HTTPS with redirects disabled and a 2 MB JSON response limit. Only SHA-256 hashes are transmitted; files are never uploaded automatically.

## Verifying Release Binaries

Release artifacts published by GitHub Actions are signed with GitHub Build Provenance Attestations (`actions/attest-build-provenance`). Verify any downloaded binary with the GitHub CLI:

```bash
gh attestation verify winspeedster.exe --repo agenttigo/WINSpeedsterbyTigo
```

Check file integrity against the published `SHA256SUMS.txt` manifest:

```powershell
Get-FileHash .\winspeedster.exe -Algorithm SHA256
```

Note that GitHub Artifact Attestations require a public repository (or GitHub Enterprise Cloud) and verify build origin. Avoiding Windows SmartScreen warnings additionally requires a Windows Authenticode code-signing certificate.
