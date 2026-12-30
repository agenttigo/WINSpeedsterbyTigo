# Security Policy

## Supported Versions

| Version | Supported |
| --- | --- |
| 0.3.x | Yes |
| 0.2.x | Upgrade to 0.3.x |
| 0.1.x | Upgrade to 0.3.x |

## Reporting a Vulnerability

Do not open public issues for security vulnerabilities. Report them privately through GitHub Security Advisories:

https://github.com/agenttigo/WINSpeedsterbyTigo/security/advisories/new

Include reproduction steps, the affected version, and whether the issue requires administrator privileges (UAC).

## Security Controls

- **Privilege Separation (`CWE-250`):** The Tauri GUI runs unprivileged (`asInvoker`) and delegates admin actions on demand to a narrow, offline helper binary (`ws-helper.exe`) launched via UAC (`ShellExecuteExW` `"runas"`). The helper compiles without the HTTP/TLS stack (`ws-security` with `default-features = false`), resolves strictly as a sibling of the main executable, re-validates every request argument inside its own trust boundary, and exits immediately after executing one command.
- **Protected Machine Vaults:** On Windows, installers use `perMachine` mode (`Program Files`) instead of user-writable `currentUser` directories. Quarantine and driver-backup vaults live under `%PROGRAMDATA%\WINSpeedster\` with Admin-only write ACLs (`icacls.exe`: SYSTEM and Administrators full control, Authenticated Users read-only).
- **Content Security Policy and Navigation Guard:** Tauri enforces a strict CSP (`default-src 'self'`, `script-src 'self'`, `object-src 'none'`, `frame-ancestors 'none'`) and blocks navigation outside the local app origin.
- **IPC Validation:** Privileged Tauri commands validate batch sizes, path syntax, symlinks, service names, AppX identifiers, winget IDs, and driver backup IDs before executing system operations. PowerShell commands pass dynamic values through environment variables (`$env:WS_*`) instead of script string interpolation, and system binaries resolve from absolute `System32` or `WindowsApps` paths.
- **Protected Paths and Undo Safety:** File deletion, duplicate cleanup, and quarantine reject symlinks, UNC/device paths, parent-directory traversal, and OS directories (`Windows` except `Windows\Temp\` and `Windows\SoftwareDistribution\Download\`, `Program Files`, and POSIX system roots). Service undo operations only allow services in the allowlisted safe catalog.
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
