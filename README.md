# WINSpeedster by Tigo

WINSpeedster by Tigo is a lightweight Windows maintenance utility built with Rust, Tauri v2, React 19, TypeScript, and Tailwind CSS. It combines system cleanup, storage mapping, startup control, app updates, driver backups, malware checks, and Windows repair tools in one desktop app with no ads, no telemetry, and zero background processes when closed.

> **100% vibe coded:** This project was built entirely with AI assistance from planning through implementation and review. Before trusting any system action, review the code or run automated tests, and always keep a System Restore Point or driver backup before major changes.

## System Requirements

- **OS:** Windows 10 (version 1809 or newer) or Windows 11, x64 (`x86_64-pc-windows-msvc`).
- **Runtime:** Microsoft Edge WebView2 Runtime (preinstalled on Windows 11 and most updated Windows 10 systems; the standard installer checks and prompts if missing).
- **Privileges:** Standard user account for browsing, scanning, and `HKCU` actions. Administrator approval (UAC) is requested only when an action needs system rights (`Windows\Temp`, `%PROGRAMDATA%`, `HKLM` uninstallers, WHQL driver updates, or SFC/DISM).
- **Optional:** Windows Package Manager (`winget`, preinstalled on Windows 11 via App Installer) for third-party app updates, and an optional VirusTotal API key for cloud hash lookups (defaults to MalwareBazaar when blank).

## Why Use WINSpeedster

Most Windows maintenance tools either push subscriptions, sit in your system tray eating RAM, or run risky "registry cleaner" tweaks that do not speed up modern Windows. WINSpeedster takes a narrower approach:

- **Zero background footprint:** Closing the window exits the app completely. No tray daemons, no auto-updaters running as Windows services.
- **No ads, no upsells, no registry snake oil:** Skips placebo registry cleaners and resident antivirus clones that fight Windows Defender.
- **Reversible by design:** Startup entries, tweaks, service profiles, and DNS presets support 1-click Undo. Drivers can be exported before updates, files sent to quarantine keep SHA-256 integrity checks, and System Restore Points live in one place.
- **Privilege separated (`CWE-250`):** The interface runs unprivileged (`asInvoker`). Only actions that genuinely require administrator rights call the narrow, offline `ws-helper.exe` broker through a standard Windows UAC prompt.
- **Bilingual UI and live theme sync:** Switch cleanly between Hungarian (`HU`) and English (`EN`), and between `System` (follows Windows light/dark live), `Light`, and `Dark` modes.
- **Matching Liquid Glass installer:** The Windows `-setup.exe` wrapper shares the app's visual design, language toggle, and theme switcher, detects clean installs, upgrades, repairs, downgrades, or uninstall runs, and verifies the embedded NSIS payload with SHA-256 before running.

## Tools It Can Replace

Instead of installing six or seven small utilities, one WINSpeedster binary covers the routine tasks below:

| Common tool | WINSpeedster module | What you get |
| --- | --- | --- |
| CCleaner / BleachBit | **Deep Cleaner** | 15 rule-based cleanup targets for Windows temp files, shader caches, dumps, Recycle Bin, browser caches (never passwords or cookies), and dev/gaming caches. |
| WizTree / TreeSize + duplicate finders | **Storage Map & Duplicates** | Parallel folder size breakdown, extension stats, top 50 largest files, and a 3-stage duplicate finder (size -> partial SHA-256 -> full SHA-256). |
| Autoruns (basics) / O&O ShutUp10 / Win11Debloat | **Optimizer & Debloater** | Startup entry toggles, 10 reversible Windows tweaks, safe profiles for 8 non-critical services (Defender and networking stay locked), DNS switcher, and AppX debloater. |
| Revo Uninstaller / Patch My PC / UniGetUI | **Uninstall & Update Apps** | Dedicated menu combining Win32 uninstaller (`HKLM64`, `HKLM32`, `HKCU`, safe leftover cleanup) and `winget` app updates individually, in batch, or via interactive installer fallback. |
| Snappy Driver Installer / Driver Store Explorer | **Driver Manager** | Hardware inventory, WHQL driver checks via the official Windows Update Agent API, Device Manager error troubleshooting (HU/EN), vendor links, and `pnputil` backup/restore. |
| On-demand IOC scanners / manual hash lookup | **Malware Finder** | Signature rules, double-extension heuristics, native Windows Defender `MpCmdRun.exe` scan, exclusions/hosts/proxy persistence audit, hash-only VirusTotal or MalwareBazaar lookups, and reversible `.qbin` quarantine. |
| Manual Admin CMD/PowerShell repair commands | **System Repair** | One-click `sfc /scannow`, `DISM /Online /Cleanup-Image /RestoreHealth`, network stack reset, and SSD-filtered `Optimize-Volume -ReTrim`. |

## How to Use It Well

A practical routine keeps Windows clean without breaking anything:

1. **Start with Smart Scan (Overview):** Get a single snapshot of disk pressure, reclaimable cache size, high-impact startup apps, driver error codes, restore points, and security warnings.
2. **Clean safely (Deep Cleaner & Storage Map):** Run the default safe rules first. Check large folders and duplicate files before deleting anything permanent, and add personal folders to the **Whitelist** in Settings.
3. **Cut bloat and manage apps (Optimizer & Uninstall & Update Apps):** Disable unneeded startup entries and apply safe service profiles in **Optimizer**, then remove Win32 programs (with safe leftover cleanup) or update outdated apps via `winget` inside **Uninstall & Update Apps**.
4. **Protect before updating drivers (Driver Manager & Rollback):** Keep automatic driver backup enabled before installing WHQL updates, and create a System Restore Point before major tweaks. If something behaves oddly after a change, open **Rollback** for 1-click Undo or driver restore.
5. **Run on-demand security checks (Malware Finder):** Use Quick Scan, a custom folder scan, or Defender Quick Scan. If a legitimate script triggers a false positive, click **Whitelist** directly on the finding row.
6. **Fix broken system files (System Repair):** Run `sfc /scannow` or `DISM /RestoreHealth` only when Windows throws errors or updates fail. Long scans and repair jobs include a **Cancel** button.

**Installer vs. Portable mode:** Use the `x64-setup.exe` or `.msi` installer for normal daily use; in-place upgrades preserve your settings, history, driver backups, and quarantine. The standalone portable `.exe` works without installing, and the in-app updater warns you when automatic download would launch the standard installer instead.

**Troubleshooting:** If you hit a bug, open **Settings -> Diagnostics & Logging** and click **Export log**. The rotated local log (`ws.log`, max 2 MB) strips secrets and scrubs local usernames before export.

## Security & Trust Model

- Unprivileged GUI (`asInvoker`) paired with an offline admin helper (`ws-helper.exe`, zero HTTP/TLS dependencies).
- Machine-wide `perMachine` install and Admin-ACL `%PROGRAMDATA%\WINSpeedster\` vaults for quarantine, driver backups, and restore point cache.
- Strict WebView CSP, navigation guard, IPC input validation, and environment-passed PowerShell parameters (`$env:WS_*`).
- Write-only VirusTotal API key storage (Windows DPAPI in production builds; `0600` file permissions on non-Windows dev hosts).
- Single-instance locking, handle-based Win32 deletion (`FILE_FLAG_OPEN_REPARSE_POINT`, `GetFinalPathNameByHandleW`, `SetFileInformationByHandle`, hardlink rejection) under `Windows\Temp\` and `%PROGRAMDATA%`, symlink/junction guards on diagnostic export, and offline Ed25519 + SHA-256 verification on downloaded updates.

For vulnerability reporting and full control details, see [SECURITY.md](SECURITY.md). For release history, see [CHANGELOG.md](CHANGELOG.md).

## Architecture

```text
core/
  ws-types/      Shared serializable data models
  ws-platform/   SystemProvider trait (Windows native + macOS/Linux dev mock)
  ws-cleaner/    Rule engine, path guards, storage analyzer, duplicate finder
  ws-optimizer/  Startup, tweaks, service profiles, DNS, AppX, winget, uninstaller, repair
  ws-drivers/    PnP inventory, WUA updates, troubleshooting, pnputil backup/restore
  ws-security/   Signatures, heuristics, Defender audit, hash lookup, quarantine
  ws-rollback/   Settings, secret store, action history, redacted diagnostic logger
  ws-helper/     Offline admin UAC helper broker
installer/       Liquid Glass setup wrapper (ws-installer, embed-payload)
src-tauri/       Tauri v2 desktop shell, single-instance guard, updater, IPC commands
ui/              React 19 + TypeScript + Tailwind CSS v4 frontend (app + setup UI, Vitest)
```

On macOS and Linux, `MockWindowsProvider` displays live host telemetry and maps Windows paths into an isolated sandbox folder so UI and core flows can be developed locally.

## Local Development

```bash
git clone https://github.com/agenttigo/WINSpeedsterbyTigo.git
cd WINSpeedsterbyTigo

# Install frontend dependencies
pnpm --dir ui install --frozen-lockfile

# Run frontend and Rust tests
pnpm --dir ui test
cargo test --workspace --locked

# Run desktop app in dev mode
cargo tauri dev

# Build main and installer frontends
pnpm --dir ui build
pnpm --dir ui build:installer
```

## Windows Releases & Verification

GitHub Actions (`.github/workflows/build-windows.yml`) builds the portable `winspeedster.exe`, NSIS `-setup.exe`, and `.msi` packages on `windows-latest`, runs `pnpm --dir ui test`, `cargo test --workspace --locked`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo audit`, and `ws-helper.exe --selftest`, and creates a **draft** GitHub Release with `SHA256SUMS.txt`. The maintainer then runs `scripts/sign-release.sh`, which verifies checksums and GitHub Build Provenance Attestations, signs `SHA256SUMS.txt` offline with an Ed25519 key, uploads `SHA256SUMS.txt.sig`, and publishes the release so users never see an unsigned public release.

Verify file integrity locally on Windows:

```powershell
Get-FileHash .\winspeedster.exe -Algorithm SHA256
```

Verify the detached Ed25519 manifest signature from a local clone with Rust installed (exits `0` silently when valid; Bash / Git Bash syntax):

```bash
cargo run -p ws-sign -- verify --pubkey 0a204fc2df0841d220d0d1c0ecdff5fd7c178bee6acf43646c5b9afc061f341f --in SHA256SUMS.txt --sig SHA256SUMS.txt.sig
```

Public repositories also attach GitHub Build Provenance Attestations verifiable via `gh attestation verify winspeedster.exe --repo agenttigo/WINSpeedsterbyTigo`.

## License

Licensed under the MIT License. See [LICENSE](LICENSE) for full terms (`agenttigo`).
