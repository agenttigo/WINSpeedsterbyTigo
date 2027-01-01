# Changelog

All notable changes to WINSpeedster by Tigo are listed here, grouped consistently by what changed compared to the previous release.

## [1.2.0] - 2027-01-01

### New Features

- Added offline Ed25519 release signing tool (`tools/ws-sign`) and helper script (`scripts/sign-release.sh`) to generate keys outside the repo, sign `SHA256SUMS.txt`, and upload detached `SHA256SUMS.txt.sig` signatures.
- Added native Windows integration tests covering real NTFS junctions (`mklink /J`) and handle-based deletion (`core/ws-cleaner`), DPAPI encryption and tamper rejection (`core/ws-rollback`), and `ws-helper` dispatch boundary rejections (`core/ws-helper`).

### Quality of Life

- Expanded `README.md` with System Requirements (Windows 10 1809+ / 11 x64, WebView2 Runtime, privilege notes, optional `winget` and VirusTotal key), Ed25519 verification instructions, and a dedicated MIT License section.
- Updated `SettingsView` to show a clear notice and keep the one-click update button hidden when a release lacks `SHA256SUMS.txt.sig`.

### Changes

- Added `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo audit` gates to `.github/workflows/build-windows.yml`.
- Updated `SECURITY.md` for `v1.2.0` handle-based deletion, offline Ed25519 verification, and CI gates, and updated in-app `changelogItems`.
- Gated Windows-only helpers in `installer/src/engine.rs` with `#[cfg(any(windows, test))]` to remove non-Windows dead-code warnings.

### Security

- Required detached Ed25519 signature verification (`ed25519-dalek` `verify_strict`) over raw `SHA256SUMS.txt` bytes using the embedded offline public key before decoding UTF-8 or parsing hashes in `updater.rs`. Unsigned releases fail closed.
- Replaced path-based deletion under `Windows\Temp\` and `%PROGRAMDATA%` with handle-based Win32 deletion (`core/ws-cleaner/src/safe_delete.rs`): exclusive `CreateFileW` with `FILE_FLAG_OPEN_REPARSE_POINT`, `GetFileInformationByHandle` (rejecting reparse points and hardlinks), `GetFinalPathNameByHandleW` containment check against the verified root handle, and `SetFileInformationByHandle(FileDispositionInfo)` on the same handle.

## [1.1.0] - 2027-01-01

### New Features

- Moved Win32 Deep Uninstaller, leftover cleanup, and `winget` App Updater out of Optimizer into a dedicated **Uninstall & Update Apps** menu (`Programok eltávolítása és frissítése`, `AppsView.tsx`), slimming Optimizer to Startup, Tweaks & Services, and Debloater.
- Added a clear update callout card in the sidebar (expanded and collapsed modes) plus a quiet, version-persisted dismissible top status banner that scrolls and focuses straight to Settings -> App Updates.

### Quality of Life

- Updated `ws-installer` to close automatically once WINSpeedster launches successfully, keeping the result screen open only if launch itself fails (separate error handling from window close).
- Improved `AppsView` accessibility and reliability: program-specific `aria-label` values on row buttons, retry states when initial fetches fail, reduced-motion-safe scroll and focus on leftover results, admin lock badges on disabled Uninstall buttons, and unchecked defaults for leftover deletion checkboxes so fuzzy matches are never removed by accident.
- Freed `Ctrl+0` / `Cmd+0` for WebView2 zoom reset (Settings uses `Ctrl+,` / `Cmd+,`), ignored shortcuts while dialogs or text inputs are active, aligned EN `Apps & Updates` accessible name (WCAG 2.5.3), added `aria-labelledby` and `scroll-mt-4` on the App Updates section, and updated in-app `changelogItems` copy.

### Changes

- Updated `DashboardView` Quick Actions to show **Apps & Updates** in the 3x2 grid alongside Deep Cleaner, Storage Map, Optimizer, Driver Manager, and Malware Finder.
- Updated `SECURITY.md` and `README.md` for `v1.1.0` and the dedicated Uninstall & Update Apps module.

### Security

- Hardened the in-app updater (`updater.rs`): verified live E2E download and SHA-256 checking against published GitHub release `v1.0.3`, added UTF-8 BOM stripping, rejected conflicting duplicate manifest hashes and subdir prefixes, enforced ASCII and no `%25` double-encoding in URL paths, applied full checks to `is_api_url`, trimmed redirected URLs, switched staging to `ProjectDirs::cache_dir()` with CSPRNG UUIDv4 + ancestor reparse checks + `FILE_FLAG_OPEN_REPARSE_POINT`, pinned Windows `current_dir` to `System32`, and added constant-time SHA-256 verification.
- Blocked `ws-installer` from falling back to user-writable `%LOCALAPPDATA%` when running as admin.
- Anchored the uninstaller exit-code parser regex in `uninstallerError.ts` and validated `Number.isSafeInteger(code)`.

## [1.0.3] - 2027-01-01

### Fixes

- Fixed the in-app updater failing with `"Installer hash not found in SHA256SUMS.txt"`: `get_with_strict_redirects` now explicitly follows `301`/`302`/`303`/`307`/`308` responses returned as `Ok(r)` when `ureq` redirects are disabled, and `has_disallowed_url_path_chars` validates traversal/encoded separators only on the URL path segment so signed GitHub Azure Blob SAS query parameters containing `%2F` (such as `application%2Foctet-stream`) succeed safely.
- Treated MSI and `.exe` uninstaller exit codes `3010` and `1641` as success with a restart notice, and checked whether the uninstall registry entry was removed when Chromium/Edge/Copilot-style `.exe` uninstallers exit with code `19` or `20`.

### Quality of Life

- Added readable Hungarian and English explanations for uninstaller exit codes (`19`/`20`, `11111`, `1602`/`1223`, `1603`, `1605`, `1618`, `1619`/`1620`, and fallback codes) in `OptimizerView`.

## [1.0.2] - 2027-01-01

### Fixes

- Set `bundle.publisher` to `agenttigo` and wrote `InstallLocation` from `NSIS_HOOK_POSTINSTALL` so Windows uninstall entries match the setup wrapper's checks cleanly.
- Fixed post-install auto-launch in `ws-installer`: accepted unset or `"N/A"` publisher values when upgrading from `1.0.1` or earlier, resolved `install_dir` from `DisplayIcon` (and `UninstallString` on `HKLM` only) when `InstallLocation` is absent, searched standard install locations (`Program Files` and `%LOCALAPPDATA%`), and added short retries for transient Windows Defender locks on freshly written binaries.
- Hid silent NSIS runs (`SW_HIDE` for `/S`) and updated `close_installer` to hide and close the window gracefully so Windows 11 DWM does not leave a lingering ghost window shadow frame.

## [1.0.1] - 2027-01-01

### Fixes

- Fixed a Windows file-locking bug (`ERROR_SHARING_VIOLATION`, "file is in use by another process") in both `ws-installer` and the in-app updater by closing the staging write handle before reopening the executable read-only for SHA-256 verification and launch.
- Updated `ws-installer` uninstall locking to include `FILE_SHARE_DELETE` so NSIS can cleanly remove `uninstall.exe` while concurrent writes remain blocked.
- Added short retries (3 attempts, 150 ms apart) when reopening staged executables read-only to tolerate transient antivirus scans on Windows.

## [1.0.0] - 2027-01-01

### New Features

- Added live OS theme support (`system`, `light`, `dark`) as the default mode across the app and the setup wrapper, updating instantly when Windows switches themes (`useResolvedTheme`).
- Added a custom Liquid Glass setup wrapper (`installer/`, `ws-installer`) built with Tauri v2 and React 19. It detects clean installs, upgrades, repairs, downgrades, or uninstall runs, shows an active `ws-helper.exe` warning with recheck, exposes a collapsible MIT License (`agenttigo`), asks for confirmation before downgrading or uninstalling, and optionally triggers the interactive vault-delete prompt.
- Updated GitHub Actions (`build-windows.yml`) to build `ui/dist-installer/index.html`, embed the built NSIS `-setup.exe` and its lowercase SHA-256 digest (`--features embed-payload`), and verify `SHA256SUMS.txt` in the `release` job before publishing.

### Quality of Life

- Added a CSP-safe `@media (prefers-color-scheme: dark)` fallback in `index.css` so dark-mode desktops do not see a light flash before JavaScript mounts.
- Updated `Sidebar` and `SettingsView` with `Monitor`/`Sun`/`Moon` icons, shared `getNextTheme` cycling, explicit next-state labels on theme and language buttons, and serialized settings saves.
- Updated `LoadingActivityBar` with `valueFormat="percent"` for the setup wrapper, gated UAC hints to actual admin stages, kept `Launch WINSpeedster` as the primary action after install/upgrade success, and styled cancelled UAC prompts neutrally.
- Fixed `ConfirmModal` focus handling so toggling controls inside modal children keeps focus stable and traps `Tab` when busy.
- Decoupled `BaseErrorBoundary` from main-app IPC commands so `ws-installer` shows a clean crash card without broken log export controls.
- Raised light-mode `--ws-input-border` contrast (`rgba(13, 13, 16, 0.48)`) to meet WCAG 1.4.11 non-text contrast and added keyboard-scrollable `role="region"` semantics for the MIT license text.
- Added Vitest coverage for `useResolvedTheme` and `InstallerApp`, plus en-dash checks across both HU and EN dictionaries.

### Changes

- Changed default `AppSettings.theme` from `"light"` to `"system"` (`core/ws-types`, `ui/src/App.tsx`, `ui/src/lib/api.ts`).
- Replaced broad `core:default` capabilities in `ws-installer` with `core:event:allow-listen` and `core:event:allow-unlisten`.
- Updated `README.md` and `SECURITY.md` to document `system` theme support and the `ws-installer` security model.

### Security

- Hardened `ws-installer` DLL and process safety with `SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32)`, explicit `System32` `lpDirectory` on `ShellExecuteExW`, `SEE_MASK_NOASYNC`, `current_dir` pinning on app launch, and image-path checks when detecting `ws-helper.exe`.
- Hardened payload staging in `ws-installer` with full ancestor symlink/junction checks, protected directory DACLs (`D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FA;;;OW)`), `FILE_FLAG_OPEN_REPARSE_POINT`, `FILE_SHARE_READ` handle locking across execution, stale staging dir cleanup, and branchless constant-time SHA-256 verification before launching.
- Hardened uninstall detection to verify `DisplayName` (and `Publisher` when present), prefer `HKLM` over `HKCU`, require an explicit `InstallLocation`, reject `Temp`/`Downloads` directories, hold an open `FILE_SHARE_READ` handle on `uninstall.exe`, and display the resolved `uninstall.exe` path in the confirmation modal.
- Added a backend `AtomicBool` concurrency guard in `ws-installer`, rejected silent downgrades unless `--allow-downgrade` is passed, used non-panicking `args_os()` parsing with distinct exit codes, tightened `nav-guard` (`about:blank` and no port on `tauri.localhost`), and dropped `blob:` from installer CSP `img-src`.
- Hardened the CI wrapper build step to remove stale `ws-installer.exe`, assert payload bounds (`<= 150 MB`), check `$LASTEXITCODE`, and verify `sha256sum -c SHA256SUMS.txt` before uploading release assets.
- Enforced GitHub Build Provenance Attestations (`actions/attest-build-provenance@v4`) on public releases by removing `continue-on-error`.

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
