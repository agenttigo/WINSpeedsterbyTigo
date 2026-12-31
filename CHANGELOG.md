# Changelog

All notable changes to WINSpeedster by Tigo are listed here, grouped consistently by what changed compared to the previous release.

## [0.5.0] - 2026-12-31

### New Features

- Single-instance protection (`tauri-plugin-single-instance`): relaunching the app focuses the existing window instead of spawning conflicting processes.
- Rotated local diagnostic logger (`ws.log` and `ws.log.1`, up to 2 MB total) with an Export Log action in Settings (`dialog:allow-save`).
- Cooperative cancellation (`cancel_operation`) for Deep Cleaner scan, Storage Map, Duplicate Finder, Malware Finder (quick and custom folder), and Windows System Repair (`sfc`, `DISM`, network reset, SSD TRIM). Admin repair commands cancel via a validated `cancel.flag` watcher in `ws-helper.exe` and Windows Job Object process tree termination.
- Automated Vitest frontend tests (i18n parity, format helpers, `ErrorBoundary`, `Sidebar`, `SecurityView`, `SettingsView`) and a `ws-helper` CLI integration test suite, both wired into GitHub Actions CI.

### Quality of Life

- Optional silent startup update check (`autoCheckUpdates`, enabled by default) with a sidebar update badge (expanded version pill and high-contrast collapsed dot).
- Portable mode notice in Settings and the update confirmation modal so standalone `.exe` users know automatic downloads launch the standard installer (`x64-setup.exe`).
- Quick Whitelist action directly on Malware Finder findings, keeping the row visible with a focusable `Whitelisted` badge and per-finding `aria-label` values.
- Interactive Cancel controls in `LoadingActivityBar` across Deep Cleaner, Storage Map, Duplicate Finder, Malware Finder (now with live `security_scan` progress), and System Repair (dismisses the `networkReset` modal before running so Cancel stays reachable).
- React `ErrorBoundary` fallback card with buttons to reload the window or export diagnostic details (plus a copy button and scoped `role="alert"`).
- Improved focus management and screen reader announcements (`aria-disabled` during cancellation, automatic focus return to triggering buttons, `aria-describedby` on the startup update switch, tab locking during active Storage and Security scans, and higher-contrast `InlineBanner` info styling).

### Changes

- Updated `src-tauri/windows/hooks.nsh` compared to `v0.4.0`: closes only `winspeedster.exe` instances running from `$INSTDIR`, shows an interactive wait/retry prompt when `ws-helper.exe` is still busy instead of force-killing mid-operation, and asks interactively before deleting `%PROGRAMDATA%\WINSpeedster` vaults on uninstall (silent uninstalls always keep vaults).
- Serialized settings persistence in `App.tsx` so whitelist updates wait for backend confirmation before changing React state, avoiding race conditions on rapid clicks.
- Updated `CHANGELOG.md` and `README.md` structure: separated release deltas into consistent categories and rewrote `README.md` as a product guide rather than a changelog.

### Security

- Hardened diagnostic log redaction against JSON/colon-separated secrets, Unicode line separators and bidi controls, user profile paths (`C:\Users\<name>` scrubbed to `%USERPROFILE%`), and UTF-8 boundary truncation panics.
- Hardened diagnostic export path validation with full ancestor symlink/junction checks, Win32 trailing dot/space normalization, ADS rejection, atomic `MoveFileExW` replacement on Windows, and the full protected system and user path list.
- Added bounded 1 MB pipe draining, hard command deadlines, and Windows Job Object process tree cleanup inside `run_cmd_cancellable`.
- Hardened `ws-helper` termination on cancel/timeout (`TerminateProcess` before IPC cleanup), symlink-safe `cancel.flag` checks, non-overlapping `run_system_repair` locking, `log_frontend_error` rate limiting, `scan_cleaner` error sanitization, and broad-path whitelist blocking.
- Verified `NSIS_HOOK_PREUNINSTALL` checks `FILE_ATTRIBUTE_REPARSE_POINT` before deleting `%PROGRAMDATA%\WINSpeedster` and skips nested reparse points recursively.

## [0.4.0] - 2026-12-30

### New Features

- Real-time Rust-to-UI progress events (`ws://progress`) for Smart Scan (6 stages), Deep Cleaner scan/execution (per rule), Storage Map (per subfolder), Duplicate Finder (3 stages), and Driver updates.
- In-app GitHub Releases update checker in Settings with strict HTTPS host filtering, redirect validation, `SHA256SUMS.txt` verification before launch, and an explicit confirmation dialog.
- Deep Uninstaller tab inside Optimizer to list Win32 installed programs (`HKLM64`, `HKLM32`, `HKCU`), launch official uninstallers safely without invoking a shell, and scan/clean matching leftover folders in `%APPDATA%`, `%LOCALAPPDATA%`, `%PROGRAMDATA%`, and the install directory.
- Windows System Repair view running `sfc /scannow`, `DISM /Online /Cleanup-Image /RestoreHealth`, network stack reset (`netsh winsock` + `int ip reset` + `ipconfig /flushdns`), and SSD `Optimize-Volume -ReTrim` through `ws-helper.exe` with UTF-16LE console decoding and a 20-minute helper timeout.

### Quality of Life

- Added `tablist`/`tabpanel` ARIA linkage, `aria-busy` attributes on Optimizer action buttons, `CopyButton` fallback for release links, localized toast close labels, `RepairView` status-only `aria-live` announcements, and a single-row 5-tab layout in Optimizer.

### Changes

- Updated `LICENSE` copyright attribution to `agenttigo`.

### Security

- Resolved System32 paths via OS-kernel `GetSystemDirectoryW` instead of trusting the `SystemRoot` environment variable.
- Hardened `ws-helper.exe` IPC (private per-user cache directory, `FILE_SHARE_READ` request lock during the UAC prompt, parent/filename validation) and added boundary checks for driver/quarantine IDs, `hkcu:` rejection in `UninstallProgram` and `SetStartupEnabled`, non-admin tweak rejection, and `%PROGRAMDATA%` confinement with ancestor junction checks for leftover deletion.
- Protected `%PROGRAMDATA%\WINSpeedster\`, `Microsoft\Crypto`, `Package Cache`, and DPAPI `Protect`/`Credentials` folders, and normalized Win32 trailing dots/spaces.
- Hardened the in-app updater with downgrade/draft/prerelease/tag checks, dot-segment URL rejection, `FILE_SHARE_READ` staging lock, and a 180-second download deadline.
- Hardened the Deep Uninstaller with canonicalized LOLBin/8.3/UNC/relative path blocking, detached `Stdio::null()` execution, and nested vendor-subfolder leftover detection.

## [0.3.0] - 2026-12-30

### New Features

- Interactive `Installer` button alongside `Update` in the App Updater tab so installers that refuse silent mode can launch visibly with administrator privileges via `winget --interactive`.
- `LoadingActivityBar` (`panel`, `embedded`, and `compact` variants) with an indeterminate/determinate GPU-composited progress bar, elapsed timer kept outside `aria-live`, delayed long-wait hint, `prefers-reduced-motion` static fallback, and Windows `forced-colors` support.

### Quality of Life

- Paired existing `SkeletonList` loaders (plus previously silent actions and `ConfirmModal` operations) with live status feedback across all views.

### Fixes

- Fixed System Restore Points disappearing after creation when the GUI runs unprivileged (`asInvoker`). Added an Admin-ACL shared cache (`%PROGRAMDATA%\WINSpeedster\restore_points_cache.json`), converted WMI `CreationTime` values to ISO-8601, captured Windows 24-hour throttle warnings from `Checkpoint-Computer`, switched rollback refresh to `Promise.allSettled`, and added an explicit UAC refresh button (`ListRestorePoints`).
- Fixed third-party app updates (`winget`) failing with exit code 1 by routing `upgrade_winget_packages` through the admin `ws-helper.exe` broker, checking App Execution Alias reparse points with `symlink_metadata`, sorting `DesktopAppInstaller` folders newest first, and stripping progress spinners and boilerplate lines from `winget` output.
- Fixed `HealthRing` announcing a stale score during a Smart Scan re-run by switching to `role="status"` while scanning.

## [0.2.0] - 2026-12-30

### New Features

- Driver Troubleshooting Assistant with bilingual (HU/EN) causes and fix steps for Device Manager error codes `1, 10, 12, 14, 18, 19, 21, 22, 24, 28, 29, 31, 32, 37, 39, 43, 45, 47, 48, 52`, plus unsigned and 2+ year old driver warnings.
- Safe `pnputil` device enable, restart, and PnP hardware rescan actions routed through `ws-helper.exe`.
- Upgrade-aware Hungarian/English NSIS installer hook (`src-tauri/windows/hooks.nsh`) that detects clean installs, version upgrades, and same-version repairs, stops any locked `ws-helper.exe`, and keeps settings, history, driver backups, and quarantine intact.

### Quality of Life

- Expanded vendor detection (Qualcomm, MediaTek, Broadcom, Logitech, Corsair, ASUS, Dell, Lenovo, HP, ASRock, MSI) and added Hardware ID links to the Microsoft Update Catalog.
- Added a short What's New summary inside Settings.

### Fixes

- Fixed PowerShell 5.1 single-element `ConvertTo-Json` array parsing across WUA driver updates, restore points, startup entries, AppX packages, driver inventory, and persistence audits.
- Stopped the Drivers view from keeping skeleton placeholders visible after an API error; added a Retry button instead.

## [0.1.0] - 2026-12-29

### New Features

- Initial desktop utility covering Overview and Smart Scan, Deep Cleaner, Storage Map and Duplicate Finder, Optimizer and Debloater, Driver Manager, Malware Finder and Quarantine, and Rollback History.
- Bilingual (`HU`/`EN`) Apple Liquid Glass interface with light and dark modes.

### Security

- Strict Tauri CSP, navigation guard, IPC boundary validation, environment-passed PowerShell inputs, absolute `System32`/`WindowsApps` binary paths, DPAPI VirusTotal key storage, and SHA-256 verified quarantine restore.
- Privilege-separated offline `ws-helper.exe` UAC broker with `perMachine` installation and Admin-ACL `%PROGRAMDATA%\WINSpeedster\` vaults.
