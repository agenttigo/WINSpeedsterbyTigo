# Changelog

All notable changes to WINSpeedster by Tigo are listed here.

## [0.4.0] - 2026-12-30

### Added

- Added real-time Rust-to-UI progress events (`ws://progress`) for Smart Scan (6 stages), Deep Cleaner scan/execution (per rule), Storage Map (per subfolder), Duplicate Finder (3 stages), and Driver updates.
- Added an in-app GitHub Releases update checker in Settings with strict HTTPS host filtering, redirect validation, `SHA256SUMS.txt` verification before launch, and an explicit confirmation dialog.
- Added a Deep Uninstaller tab inside Optimizer to list Win32 installed programs (HKLM64, HKLM32, HKCU), launch official uninstallers safely without invoking a shell, and scan/clean matching leftover folders in `%APPDATA%`, `%LOCALAPPDATA%`, `%PROGRAMDATA%`, and the install directory.
- Added a Windows System Repair view running `sfc /scannow`, `DISM /Online /Cleanup-Image /RestoreHealth`, network stack reset (`netsh winsock` + `int ip reset` + `ipconfig /flushdns`), and SSD `Optimize-Volume -ReTrim` through `ws-helper.exe` with UTF-16LE console decoding and a 20-minute helper timeout.

### Security & Accessibility

- Resolved System32 paths via OS-kernel `GetSystemDirectoryW` instead of trusting the `SystemRoot` environment variable.
- Hardened `ws-helper.exe` IPC (private per-user cache directory, `FILE_SHARE_READ` request lock during the UAC prompt, parent/filename validation) and added boundary checks for driver/quarantine IDs, `hkcu:` rejection in `UninstallProgram` and `SetStartupEnabled`, non-admin tweak rejection, and `%PROGRAMDATA%` confinement with ancestor junction checks for leftover deletion.
- Protected `%PROGRAMDATA%\WINSpeedster\`, `Microsoft\Crypto`, `Package Cache`, and DPAPI `Protect`/`Credentials` folders, and normalized Win32 trailing dots/spaces.
- Hardened the in-app updater with downgrade/draft/prerelease/tag checks, dot-segment URL rejection, `FILE_SHARE_READ` staging lock, and a 180-second download deadline.
- Hardened the Deep Uninstaller with canonicalized LOLBin/8.3/UNC/relative path blocking, detached `Stdio::null()` execution, and nested vendor-subfolder leftover detection.
- Added `tablist`/`tabpanel` ARIA linkage, `aria-busy` attributes on Optimizer action buttons, `CopyButton` fallback for release links, localized toast close labels, `RepairView` status-only `aria-live` announcements, and `5`-tab single-row layout in Optimizer.

### Changed

- Updated `LICENSE` copyright attribution to `agenttigo`.

## [0.3.0] - 2026-12-30

### Fixed

- Fixed System Restore Points disappearing after creation when the GUI runs unprivileged (`asInvoker`). Added an Admin-ACL shared cache (`%PROGRAMDATA%\WINSpeedster\restore_points_cache.json`), converted WMI `CreationTime` values to ISO-8601, captured Windows 24-hour throttle warnings from `Checkpoint-Computer`, switched rollback refresh to `Promise.allSettled`, and added an explicit UAC refresh button (`ListRestorePoints`).
- Fixed third-party app updates (`winget`) failing with exit code 1 by routing `upgrade_winget_packages` through the admin `ws-helper.exe` broker, checking App Execution Alias reparse points with `symlink_metadata` and sorting `DesktopAppInstaller` folders newest first, and stripping progress spinners and boilerplate lines from `winget` output.
- Fixed `HealthRing` announcing a stale score during a Smart Scan re-run by switching to `role="status"` while scanning.

### Added

- Added an interactive `Installer` button alongside `Update` in the App Updater tab so installers that refuse silent mode can launch visibly with administrator privileges via `winget --interactive`.
- Added `LoadingActivityBar` (`panel`, `embedded`, and `compact` variants) with an indeterminate/determinate GPU-composited progress bar, elapsed timer kept outside `aria-live`, delayed long-wait hint, `prefers-reduced-motion` static fallback, and Windows `forced-colors` support.
- Kept existing `SkeletonList` loaders and paired them (plus previously silent actions and `ConfirmModal` operations) with live status feedback across all seven views.

## [0.2.0] - 2026-12-30

### Fixed

- Fixed PowerShell 5.1 single-element `ConvertTo-Json` array parsing across WUA driver updates, restore points, startup entries, AppX packages, driver inventory, and persistence audits.
- Stopped the Drivers view from keeping skeleton placeholders visible after an API error; added a Retry button instead.

### Added

- Added the Driver Troubleshooting Assistant with bilingual (HU/EN) causes and fix steps for Device Manager error codes `1, 10, 12, 14, 18, 19, 21, 22, 24, 28, 29, 31, 32, 37, 39, 43, 45, 47, 48, 52`, plus unsigned and 2+ year old driver warnings.
- Expanded vendor detection (Qualcomm, MediaTek, Broadcom, Logitech, Corsair, ASUS, Dell, Lenovo, HP, ASRock, MSI) and added Hardware ID links to the Microsoft Update Catalog.
- Added safe `pnputil` device enable, restart, and PnP hardware rescan actions routed through `ws-helper.exe`.
- Added an upgrade-aware Hungarian/English NSIS installer hook (`src-tauri/windows/hooks.nsh`) that detects clean installs, version upgrades, and same-version repairs, stops any locked `ws-helper.exe`, and keeps settings, history, driver backups, and quarantine intact.
- Added a short What's New summary inside Settings.

## [0.1.0] - 2026-12-29

### Added

- Implemented Phases 1 to 4: Overview and Smart Scan, Deep Cleaner, Storage Map and Duplicate Finder, Optimizer and Debloater, Driver Manager, Malware Finder and Quarantine, and Rollback History.
- Built the Apple Liquid Glass bilingual (HU/EN) interface with light and dark modes.
- Added security hardening: strict Tauri CSP, navigation guard, IPC boundary validation, environment-passed PowerShell inputs, absolute `System32` / `WindowsApps` binary paths, DPAPI VirusTotal key storage, and SHA-256 verified quarantine restore.
- Split privileged Windows operations into the offline `ws-helper.exe` UAC broker with `perMachine` installation and Admin-ACL `%PROGRAMDATA%\WINSpeedster\` vaults.
