# WINSpeedster by Tigo

WINSpeedster is a lightweight Windows maintenance utility built with Rust, Tauri v2, React 19, TypeScript, and Tailwind CSS. Closing the app leaves zero background processes running.

## Implemented (v0.5.0)

- **Overview & Smart Scan:** Live CPU, memory, and drive usage alongside a transparent health score tied to disk pressure, cache size, memory usage, restore points, high-impact startup apps, driver error codes, and security audit warnings, with real-time `ws://progress` stage updates.
- **Deep Cleaner:** 15 JSON-defined rules covering Windows temporary files, thumbnails, DirectX shaders, crash dumps, error reports, Recycle Bin, browser caches (cache only, never passwords or cookies), and dev/gaming caches. Includes OS protection guards and a custom whitelist.
- **Storage Map & Duplicates:** Parallel folder analysis (top folders, extensions, top 50 largest files) and a 3-stage duplicate finder (size -> partial SHA-256 -> full SHA-256).
- **Optimizer & Debloater:**
  - Startup & Autoruns manager (HKCU/HKLM `StartupApproved\Run`, Startup Folder, Scheduled Tasks).
  - 10 reversible tweaks covering privacy settings, power/gaming behavior, and File Explorer options.
  - Default / Recommended / Gaming profiles for 8 non-critical Windows services. Core security and networking services (such as Defender, DHCP, DNS, and AudioSrv) stay locked.
  - DNS preset switcher (DHCP, Cloudflare, Quad9, Google) with DNS cache flush.
  - UWP/AppX Debloater blocking removal of protected OS packages.
  - Deep Uninstaller for Win32 programs (`HKLM64`, `HKLM32`, `HKCU`) with shell-free official uninstaller execution and safe leftover folder scanning (`%APPDATA%`, `%LOCALAPPDATA%`, `%PROGRAMDATA%`, nested vendor subfolders, and install directory).
  - Built-in `winget` app updater (single app, Update All, and interactive Installer fallback).
- **Driver Manager:**
  - PnP hardware inventory with Hardware IDs, INF names, version age, WHQL signing status, and Device Manager error codes.
  - Microsoft Windows Update Agent (WUA) COM API lookup and installation for WHQL drivers, plus official vendor links (NVIDIA, AMD, Intel, Realtek).
  - `pnputil` driver export backups, restore rollback, and path-validated deletion.
- **Malware Finder & Security Audit:**
  - On-demand signature engine (10 JSON rules) and double-extension heuristic scanner, plus native Windows Defender `MpCmdRun.exe` integration.
  - Defender status and exclusions audit, plus checks for modified `hosts` entries, active WinINET proxies, Defender exclusions, and Temp-based startup entries.
  - Opt-in SHA-256 hash lookup using VirusTotal v3 (with optional API key) or public MalwareBazaar. Files are never uploaded automatically.
  - Reversible XOR-neutralized quarantine (`.qbin`) with streaming 64 KB I/O, SHA-256 restore verification, and OS/whitelist protection guards.
- **Windows System Repair:** Built-in `sfc /scannow` (UTF-16LE console decoding), `DISM /Online /Cleanup-Image /RestoreHealth`, network stack reset (`netsh winsock` + `int ip reset` + `flushdns`), and SSD-filtered `Optimize-Volume -ReTrim` routed through `ws-helper.exe` with a 20-minute timeout.
- **Safety, Rollback, Diagnostics & In-App Updater:** Single-instance window locking, React `ErrorBoundary`, action history log with 1-click Undo, System Restore Point management (Admin-ACL read cache plus explicit UAC refresh), rotated local diagnostic logs (`ws.log`) with export in Settings, cooperative Cancel on long-running scans and repairs, and an in-app GitHub Releases updater with optional silent startup badge, portable mode notice, strict HTTPS checks, and mandatory `SHA256SUMS.txt` verification.
- **Bilingual UI:** Hungarian (`HU`) and English (`EN`) with a light Liquid Glass theme (white/black/red) and dark mode toggle.

## Security Hardening

- Privilege-separated architecture (`CWE-250`): the Tauri GUI runs unprivileged (`asInvoker`) and invokes a narrow offline `ws-helper.exe` broker via UAC (`ShellExecuteExW` `"runas"`) only when an admin action runs.
- Machine-wide `perMachine` NSIS installer and Admin-ACL `%PROGRAMDATA%\WINSpeedster\` vaults for quarantine and driver backups (SYSTEM and Administrators full control; Authenticated Users read-only).
- Strict Tauri CSP and navigation guard blocking external origins inside the WebView.
- IPC boundary validation for file paths, symlinks, batch sizes, AppX names, winget IDs, service names, and driver backup IDs.
- Zero PowerShell string interpolation for user or system data (`$env:WS_*` environment variables only) and absolute `System32` / `WindowsApps` binary resolution.
- Write-only VirusTotal API key stored outside `settings.json` using Windows DPAPI (`CryptProtectData`) on Windows and `0600` file permissions on non-Windows dev hosts.
- See [SECURITY.md](SECURITY.md) for the full policy and reporting link.

## Architecture

```text
core/
  ws-types/      Shared serializable data models
  ws-platform/   SystemProvider trait (Windows native + macOS Dev Mock)
  ws-cleaner/    JSON rule engine, safety guard, storage analyzer, duplicate finder
  ws-optimizer/  Startup, tweaks, service profiles, DNS, AppX debloater, winget & undo
  ws-drivers/    PnP inventory, WHQL checks, WUA updates, vendor advisories, pnputil backup
  ws-security/   Signature/heuristic scanner, Defender audit, hash lookup, quarantine
  ws-rollback/   Local settings, OS-protected secret store, reversible action history
  ws-helper/     Offline elevated UAC helper broker (no HTTP/TLS stack)
src-tauri/       Tauri v2 desktop shell, CSP/nav guard, validated async IPC commands
ui/              React 19 + TypeScript + Tailwind CSS v4 frontend
```

On non-Windows hosts (macOS/Linux), `MockWindowsProvider` reports real host CPU/RAM/disk telemetry and maps Windows paths (`%TEMP%`, `%LOCALAPPDATA%`, `%APPDATA%`, `%WINDIR%`, `%PROGRAMDATA%`) to an isolated cache sandbox seeded with dummy files.

## Local Development

```bash
git clone https://github.com/agenttigo/WINSpeedsterbyTigo.git
cd WINSpeedsterbyTigo

# Install frontend dependencies
pnpm --dir ui install --frozen-lockfile

# Run frontend tests
pnpm --dir ui test

# Run Rust tests
cargo test --workspace --locked

# Run desktop app in dev mode
cargo tauri dev

# Build frontend only
pnpm --dir ui build
```

## Windows Release & Verification

Push to `main`, push a `v*` tag, or trigger `.github/workflows/build-windows.yml` manually to compile the Windows x64 portable executable (`winspeedster.exe`), NSIS installer, and MSI package on `windows-latest`. Both installers detect existing versions for in-place upgrades or repairs while keeping settings, history, driver backups, and quarantine intact. The NSIS installer (`-setup.exe`) supports Hungarian and English prompts. See [CHANGELOG.md](CHANGELOG.md) for release notes.

Non-PR builds generate `SHA256SUMS.txt` and sign all outputs with GitHub Build Provenance Attestations (`actions/attest-build-provenance@v4`). Tag pushes (`v*`) publish a GitHub Release automatically with notes extracted from `CHANGELOG.md`.

Verify a downloaded Windows binary with the GitHub CLI:

```bash
gh attestation verify winspeedster.exe --repo agenttigo/WINSpeedsterbyTigo
```
