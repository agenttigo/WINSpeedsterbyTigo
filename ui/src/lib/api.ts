import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import type {
  AppSettings,
  AppUpdateInfo,
  AppxPackageItem,
  CleanExecutionResult,
  CleanerRule,
  CleanerScanResult,
  DefenderStatus,
  DiagnosticExportResult,
  DnsPreset,
  DownloadedUpdateInfo,
  DriverBackupInfo,
  DriverInstallResult,
  DriverInventorySummary,
  DriverRepairAction,
  DriverUpdateItem,
  DuplicateScanResult,
  HashLookupResult,
  HistoryEntry,
  InstalledProgram,
  LeftoverItem,
  PersistenceAuditResult,
  QuarantineEntry,
  RestorePointInfo,
  SecurityScanMode,
  SecurityScanResult,
  ServiceItem,
  ServiceProfile,
  ServiceStartType,
  SmartScanSummary,
  StartupItem,
  StorageAnalysisResult,
  SystemOverview,
  SystemRepairAction,
  SystemRepairResult,
  TweakItem,
  WingetUpgradeItem,
  WingetUpgradeResult,
} from "./types";

const isTauri =
  typeof window !== "undefined" &&
  ("__TAURI_INTERNALS__" in window || "__TAURI__" in window);

// Lightweight browser fallback so `vite preview` renders cleanly outside Tauri
const mockOverview: SystemOverview = {
  hostName: "PREVIEW-PC",
  osName: "Windows 11 Pro (Preview)",
  osVersion: "24H2",
  kernelVersion: "10.0.26100",
  cpuBrand: "Apple M-Series / x64 Preview",
  cpuCores: 10,
  cpuUsagePercent: 18.4,
  totalMemoryBytes: 16 * 1024 ** 3,
  usedMemoryBytes: 7.4 * 1024 ** 3,
  memoryUsagePercent: 46.2,
  uptimeSeconds: 14_820,
  disks: [
    {
      name: "System SSD",
      mountPoint: "C:\\",
      fileSystem: "NTFS",
      totalBytes: 512 * 1024 ** 3,
      availableBytes: 214 * 1024 ** 3,
      usedBytes: 298 * 1024 ** 3,
      usedPercent: 58.2,
      isRemovable: false,
    },
  ],
  isElevated: true,
  helperAvailable: true,
  isPortable: false,
  isMockMode: true,
  platformLabel: "Browser UI Preview",
  appVersion: "1.2.0",
};

const mockCleanerScan: CleanerScanResult = {
  items: [
    {
      ruleId: "win_user_temp",
      category: "windowsSystem",
      nameHu: "Felhasználói ideiglenes fájlok",
      nameEn: "User Temporary Files",
      descriptionHu: "Alkalmazások által a %TEMP% mappában hagyott ideiglenes fájlok.",
      descriptionEn: "Leftover temporary files inside %TEMP%.",
      risk: "safe",
      requiresAdmin: false,
      defaultEnabled: true,
      isRecycleBin: false,
      fileCount: 14,
      totalBytes: 3_970_000,
      sampleFiles: [
        { path: "C:\\Temp\\win_setup_a81f.tmp", name: "win_setup_a81f.tmp", sizeBytes: 1_450_000, modifiedTs: 0, extension: "tmp" },
      ],
      resolvedPaths: ["mock/Temp"],
      status: "ready",
    },
    {
      ruleId: "browser_chrome_cache",
      category: "browsers",
      nameHu: "Google Chrome gyorsítótár",
      nameEn: "Google Chrome Cache",
      descriptionHu: "Csak webes gyorsítótár. A jelszavak és sütik érintetlenek.",
      descriptionEn: "Web cache only. Passwords and cookies remain untouched.",
      risk: "safe",
      requiresAdmin: false,
      defaultEnabled: true,
      isRecycleBin: false,
      fileCount: 28,
      totalBytes: 2_760_000,
      sampleFiles: [],
      resolvedPaths: ["mock/Chrome/Cache"],
      status: "ready",
    },
  ],
  totalBytes: 6_730_000,
  totalFiles: 42,
  durationMs: 12,
  scannedAt: new Date().toISOString(),
};

let browserSettings: AppSettings = {
  language: "hu",
  theme: "system",
  autoRestorePoint: false,
  whitelistPaths: [],
  hasVirustotalApiKey: false,
  autoCheckUpdates: true,
};

export function isCancelledError(err: unknown): boolean {
  return String(err).includes("WS_CANCELLED");
}

export const api = {
  isTauri,

  async getSystemOverview(): Promise<SystemOverview> {
    if (!isTauri) return mockOverview;
    return invoke<SystemOverview>("get_system_overview");
  },

  async runSmartScan(): Promise<SmartScanSummary> {
    if (!isTauri) {
      return {
        healthScore: 94,
        reclaimableBytes: mockCleanerScan.totalBytes,
        reclaimableFiles: mockCleanerScan.totalFiles,
        primaryDiskUsedPercent: 58.2,
        memoryUsedPercent: 46.2,
        restorePointCount: 1,
        recommendations: [
          {
            id: "junk_tiny",
            severity: "good",
            titleHu: "Kevés ideiglenes fájl van jelen",
            titleEn: "Minimal temporary files detected",
            detailHu: "Csak 6.4 MB tisztítható (előnézeti adat).",
            detailEn: "Only 6.4 MB found (preview data).",
            actionTab: "cleaner",
            deductionPoints: 0,
          },
        ],
        cleanerScan: mockCleanerScan,
        scannedAt: new Date().toISOString(),
      };
    }
    return invoke<SmartScanSummary>("run_smart_scan");
  },

  async getCleanerRules(): Promise<CleanerRule[]> {
    if (!isTauri) return [];
    return invoke<CleanerRule[]>("get_cleaner_rules");
  },

  async scanCleaner(): Promise<CleanerScanResult> {
    if (!isTauri) return mockCleanerScan;
    return invoke<CleanerScanResult>("scan_cleaner");
  },

  async executeClean(selectedIds: string[]): Promise<CleanExecutionResult> {
    if (!isTauri) {
      return {
        deletedFiles: selectedIds.length * 10,
        freedBytes: 2_500_000,
        skippedFiles: 0,
        errors: [],
        outcomes: [],
        durationMs: 24,
        completedAt: new Date().toISOString(),
      };
    }
    return invoke<CleanExecutionResult>("execute_clean", { selectedIds });
  },

  async resetMockSandbox(): Promise<void> {
    if (!isTauri) return;
    return invoke<void>("reset_mock_sandbox");
  },

  async analyzeStorage(rootPath: string): Promise<StorageAnalysisResult> {
    if (!isTauri) {
      return {
        rootPath,
        totalBytes: 120_000_000,
        fileCount: 412,
        dirCount: 24,
        skippedEntries: 0,
        folders: [
          { name: "Downloads", path: `${rootPath}/Downloads`, sizeBytes: 72_000_000, fileCount: 40, sharePercent: 60 },
          { name: "Cache", path: `${rootPath}/Cache`, sizeBytes: 48_000_000, fileCount: 372, sharePercent: 40 },
        ],
        largestFiles: [
          { path: `${rootPath}/Downloads/archive.zip`, name: "archive.zip", sizeBytes: 42_000_000, modifiedTs: 0, extension: "zip" },
        ],
        extensions: [
          { extension: "zip", sizeBytes: 50_000_000, fileCount: 4, sharePercent: 41.6 },
          { extension: "bin", sizeBytes: 38_000_000, fileCount: 18, sharePercent: 31.6 },
        ],
        durationMs: 38,
        analyzedAt: new Date().toISOString(),
      };
    }
    return invoke<StorageAnalysisResult>("analyze_storage", { rootPath });
  },

  async findDuplicates(rootPath: string, minSizeBytes: number): Promise<DuplicateScanResult> {
    if (!isTauri) {
      return {
        rootPath,
        groups: [],
        totalDuplicateFiles: 0,
        totalWastedBytes: 0,
        scannedFiles: 412,
        durationMs: 18,
        scannedAt: new Date().toISOString(),
      };
    }
    return invoke<DuplicateScanResult>("find_duplicates", { rootPath, minSizeBytes });
  },

  async deleteFiles(paths: string[]): Promise<CleanExecutionResult> {
    if (!isTauri) {
      return {
        deletedFiles: paths.length,
        freedBytes: 0,
        skippedFiles: 0,
        errors: [],
        outcomes: [],
        durationMs: 10,
        completedAt: new Date().toISOString(),
      };
    }
    return invoke<CleanExecutionResult>("delete_files", { paths });
  },

  async getDefaultScanRoots(): Promise<string[]> {
    if (!isTauri) return ["C:\\Users\\Preview"];
    return invoke<string[]>("get_default_scan_roots");
  },

  async getHistory(): Promise<HistoryEntry[]> {
    if (!isTauri) return [];
    return invoke<HistoryEntry[]>("get_history");
  },

  async clearHistory(): Promise<void> {
    if (!isTauri) return;
    return invoke<void>("clear_history");
  },

  async listRestorePoints(forceElevated = false): Promise<RestorePointInfo[]> {
    if (!isTauri) {
      return [
        {
          sequenceNumber: 1,
          description: "WINSpeedster baseline (preview)",
          createdAt: new Date().toISOString(),
          restorePointType: "APPLICATION_INSTALL",
          isMock: true,
        },
      ];
    }
    return invoke<RestorePointInfo[]>("list_restore_points", { forceElevated });
  },

  async createRestorePoint(description: string): Promise<RestorePointInfo> {
    if (!isTauri) {
      return {
        sequenceNumber: 2,
        description,
        createdAt: new Date().toISOString(),
        restorePointType: "MODIFY_SETTINGS",
        isMock: true,
      };
    }
    return invoke<RestorePointInfo>("create_restore_point", { description });
  },

  async getSettings(): Promise<AppSettings> {
    if (!isTauri) return browserSettings;
    return invoke<AppSettings>("get_settings");
  },

  async saveSettings(settings: AppSettings): Promise<void> {
    if (!isTauri) {
      browserSettings = { ...settings, hasVirustotalApiKey: browserSettings.hasVirustotalApiKey };
      return;
    }
    return invoke<void>("save_settings", { settings });
  },

  async setVirustotalApiKey(apiKey: string): Promise<void> {
    if (!isTauri) {
      browserSettings = { ...browserSettings, hasVirustotalApiKey: apiKey.trim().length > 0 };
      return;
    }
    return invoke<void>("set_virustotal_api_key", { apiKey });
  },

  async clearVirustotalApiKey(): Promise<void> {
    if (!isTauri) {
      browserSettings = { ...browserSettings, hasVirustotalApiKey: false };
      return;
    }
    return invoke<void>("clear_virustotal_api_key");
  },

  async pickFolder(title?: string): Promise<string | null> {
    if (!isTauri) return null;
    const selected = await open({ directory: true, multiple: false, title });
    return typeof selected === "string" ? selected : null;
  },

  // --- Phase 2: Optimizer, Debloater, App Updater & Undo ---

  async getStartupItems(): Promise<StartupItem[]> {
    if (!isTauri) {
      return [
        {
          id: "hkcu:Discord",
          name: "Discord",
          command: "C:\\Users\\Preview\\Discord\\Update.exe",
          location: "HKCU\\...\\Run",
          source: "registryHkcu",
          enabled: true,
          impact: "high",
          publisher: "Discord Inc.",
          requiresAdmin: false,
        },
        {
          id: "hkcu:Spotify",
          name: "Spotify",
          command: "C:\\Users\\Preview\\Spotify.exe --autostart",
          location: "HKCU\\...\\Run",
          source: "registryHkcu",
          enabled: false,
          impact: "medium",
          publisher: "Spotify AB",
          requiresAdmin: false,
        },
      ];
    }
    return invoke<StartupItem[]>("get_startup_items");
  },

  async toggleStartupItem(itemId: string, enabled: boolean): Promise<void> {
    if (!isTauri) return;
    return invoke<void>("toggle_startup_item", { itemId, enabled });
  },

  async getTweaks(): Promise<TweakItem[]> {
    if (!isTauri) return [];
    return invoke<TweakItem[]>("get_tweaks");
  },

  async toggleTweak(tweakId: string, applied: boolean): Promise<void> {
    if (!isTauri) return;
    return invoke<void>("toggle_tweak", { tweakId, applied });
  },

  async getServices(): Promise<ServiceItem[]> {
    if (!isTauri) return [];
    return invoke<ServiceItem[]>("get_services");
  },

  async setServiceStartType(serviceName: string, startType: ServiceStartType): Promise<void> {
    if (!isTauri) return;
    return invoke<void>("set_service_start_type", { serviceName, startType });
  },

  async applyServiceProfile(profile: ServiceProfile): Promise<number> {
    if (!isTauri) return 0;
    return invoke<number>("apply_service_profile", { profile });
  },

  async getDnsPreset(): Promise<DnsPreset> {
    if (!isTauri) return "dhcp";
    return invoke<DnsPreset>("get_dns_preset");
  },

  async setDnsPreset(preset: DnsPreset): Promise<void> {
    if (!isTauri) return;
    return invoke<void>("set_dns_preset", { preset });
  },

  async flushDns(): Promise<string> {
    if (!isTauri) return "DNS cache flushed (preview).";
    return invoke<string>("flush_dns");
  },

  async getAppxPackages(): Promise<AppxPackageItem[]> {
    if (!isTauri) return [];
    return invoke<AppxPackageItem[]>("get_appx_packages");
  },

  async removeAppxPackages(packageNames: string[]): Promise<string[]> {
    if (!isTauri) return packageNames;
    return invoke<string[]>("remove_appx_packages", { packageNames });
  },

  async listWingetUpgrades(): Promise<WingetUpgradeItem[]> {
    if (!isTauri) return [];
    return invoke<WingetUpgradeItem[]>("list_winget_upgrades");
  },

  async upgradeWingetPackages(
    packageIds: string[],
    interactive = false
  ): Promise<WingetUpgradeResult> {
    if (!isTauri) {
      return {
        updatedIds: packageIds,
        failed: [],
        output: interactive ? "Preview interactive ok" : "Preview ok",
        durationMs: 12,
      };
    }
    return invoke<WingetUpgradeResult>("upgrade_winget_packages", {
      packageIds,
      interactive,
    });
  },

  async undoHistoryEntry(entryId: string): Promise<void> {
    if (!isTauri) return;
    return invoke<void>("undo_history_entry", { entryId });
  },

  // --- Phase 3: Driver Manager ---

  async getDriverInventory(): Promise<DriverInventorySummary> {
    if (!isTauri) {
      return {
        drivers: [],
        totalCount: 0,
        problemCount: 0,
        unsignedCount: 0,
        outdatedHintCount: 0,
        scannedAt: new Date().toISOString(),
      };
    }
    return invoke<DriverInventorySummary>("get_driver_inventory");
  },

  async checkDriverUpdates(): Promise<DriverUpdateItem[]> {
    if (!isTauri) return [];
    return invoke<DriverUpdateItem[]>("check_driver_updates");
  },

  async installDriverUpdates(
    updateIds: string[],
    autoBackup: boolean
  ): Promise<DriverInstallResult> {
    if (!isTauri) {
      return {
        installedIds: updateIds,
        failed: [],
        rebootRequired: false,
        backupPath: null,
        output: "Preview",
      };
    }
    return invoke<DriverInstallResult>("install_driver_updates", {
      updateIds,
      autoBackup,
    });
  },

  async listDriverBackups(): Promise<DriverBackupInfo[]> {
    if (!isTauri) return [];
    return invoke<DriverBackupInfo[]>("list_driver_backups");
  },

  async createDriverBackup(label?: string): Promise<DriverBackupInfo> {
    if (!isTauri) {
      return {
        id: "preview",
        label: label ?? "Preview backup",
        path: "preview",
        createdAt: new Date().toISOString(),
        driverCount: 0,
        totalBytes: 0,
        isMock: true,
      };
    }
    return invoke<DriverBackupInfo>("create_driver_backup", { label: label ?? null });
  },

  async restoreDriverBackup(backupId: string): Promise<string> {
    if (!isTauri) return "Preview ok";
    return invoke<string>("restore_driver_backup", { backupId });
  },

  async deleteDriverBackup(backupId: string): Promise<void> {
    if (!isTauri) return;
    return invoke<void>("delete_driver_backup", { backupId });
  },

  async scanPnpDevices(): Promise<string> {
    if (!isTauri) return "Preview PnP rescan completed.";
    return invoke<string>("scan_pnp_devices");
  },

  async repairDriverDevice(
    deviceId: string,
    action: DriverRepairAction
  ): Promise<string> {
    if (!isTauri) return `Preview ${action} completed for ${deviceId}.`;
    return invoke<string>("repair_driver_device", { deviceId, action });
  },

  // --- Phase 4: Security, Malware Finder & Quarantine ---

  async getDefenderStatus(): Promise<DefenderStatus> {
    if (!isTauri) {
      return {
        enabled: true,
        realtimeProtection: true,
        signatureVersion: "1.421.842.0",
        signatureUpdatedAt: new Date().toISOString(),
        exclusionsPaths: [],
        exclusionsProcesses: [],
        exclusionsExtensions: [],
        isMock: true,
      };
    }
    return invoke<DefenderStatus>("get_defender_status");
  },

  async runSecurityScan(
    mode: SecurityScanMode,
    customPath?: string
  ): Promise<SecurityScanResult> {
    if (!isTauri) {
      return {
        mode,
        scannedFiles: 0,
        durationMs: 12,
        findings: [],
        defenderSummary: "Preview mode",
        scannedAt: new Date().toISOString(),
      };
    }
    return invoke<SecurityScanResult>("run_security_scan", {
      mode,
      customPath: customPath ?? null,
    });
  },

  async runPersistenceAudit(): Promise<PersistenceAuditResult> {
    if (!isTauri) {
      return { items: [], checkedAreas: 4, auditedAt: new Date().toISOString() };
    }
    return invoke<PersistenceAuditResult>("run_persistence_audit");
  },

  async lookupFileHash(sha256: string): Promise<HashLookupResult> {
    if (!isTauri) {
      return {
        sha256,
        provider: "Preview",
        verdict: "unknown",
        positives: 0,
        totalEngines: 0,
        detail: "Preview mode",
      };
    }
    return invoke<HashLookupResult>("lookup_file_hash", { sha256 });
  },

  async quarantineThreat(filePath: string, reason: string): Promise<QuarantineEntry> {
    return invoke<QuarantineEntry>("quarantine_threat", { filePath, reason });
  },

  async listQuarantine(): Promise<QuarantineEntry[]> {
    if (!isTauri) return [];
    return invoke<QuarantineEntry[]>("list_quarantine");
  },

  async restoreQuarantineEntry(entryId: string): Promise<string> {
    return invoke<string>("restore_quarantine_entry", { entryId });
  },

  async deleteQuarantineEntry(entryId: string): Promise<void> {
    if (!isTauri) return;
    return invoke<void>("delete_quarantine_entry", { entryId });
  },

  // --- Phase 5 (v0.4.0): Deep Uninstaller, System Repair & In-App Updater ---

  async listInstalledPrograms(): Promise<InstalledProgram[]> {
    if (!isTauri) {
      return [
        {
          id: "hklm64:7-Zip",
          displayName: "7-Zip 24.09 (x64)",
          publisher: "Igor Pavlov",
          version: "24.09",
          installDate: "20261110",
          estimatedSizeKb: 5800,
          installLocation: null,
          scope: "machine",
          hasQuietUninstall: true,
          requiresAdmin: true,
        },
        {
          id: "hkcu:Discord",
          displayName: "Discord",
          publisher: "Discord Inc.",
          version: "1.0.9175",
          installDate: "20260918",
          estimatedSizeKb: 248000,
          installLocation: null,
          scope: "user",
          hasQuietUninstall: true,
          requiresAdmin: false,
        },
      ];
    }
    return invoke<InstalledProgram[]>("list_installed_programs");
  },

  async uninstallProgram(programId: string, quiet = false): Promise<string> {
    if (!isTauri) return `Preview uninstall for ${programId}`;
    return invoke<string>("uninstall_program", { programId, quiet });
  },

  async scanProgramLeftovers(
    displayName: string,
    publisher: string,
    installLocation?: string | null
  ): Promise<LeftoverItem[]> {
    if (!isTauri) return [];
    return invoke<LeftoverItem[]>("scan_program_leftovers", {
      displayName,
      publisher,
      installLocation: installLocation ?? null,
    });
  },

  async removeProgramLeftovers(paths: string[]): Promise<CleanExecutionResult> {
    if (!isTauri) {
      return {
        deletedFiles: paths.length,
        freedBytes: 0,
        skippedFiles: 0,
        errors: [],
        outcomes: [],
        durationMs: 10,
        completedAt: new Date().toISOString(),
      };
    }
    return invoke<CleanExecutionResult>("remove_program_leftovers", { paths });
  },

  async runSystemRepair(action: SystemRepairAction): Promise<SystemRepairResult> {
    if (!isTauri) {
      return {
        action,
        success: true,
        rebootRequired: action === "networkReset",
        output: `Preview mode: simulated ${action} completed.`,
        durationMs: 25,
        completedAt: new Date().toISOString(),
      };
    }
    return invoke<SystemRepairResult>("run_system_repair", { action });
  },

  async checkAppUpdate(): Promise<AppUpdateInfo> {
    if (!isTauri) {
      return {
        currentVersion: "1.2.0",
        latestVersion: "1.2.0",
        updateAvailable: false,
        releaseUrl: "https://github.com/agenttigo/WINSpeedsterbyTigo/releases",
        installerName: null,
        installerUrl: null,
        checksumsUrl: null,
        signatureUrl: null,
        releaseNotes: "Browser UI preview mode.",
        publishedAt: null,
        isMock: true,
      };
    }
    return invoke<AppUpdateInfo>("check_app_update");
  },

  async downloadAndLaunchUpdate(
    expectedVersion: string,
    launch = true
  ): Promise<DownloadedUpdateInfo> {
    return invoke<DownloadedUpdateInfo>("download_and_launch_update", {
      expectedVersion,
      launch,
    });
  },

  async cancelOperation(
    op: "cleaner_scan" | "storage_map" | "storage_dup" | "security_scan" | "system_repair"
  ): Promise<boolean> {
    if (!isTauri) return false;
    return invoke<boolean>("cancel_operation", { op });
  },

  async logFrontendError(scope: string, message: string): Promise<void> {
    if (!isTauri) return;
    try {
      await invoke<void>("log_frontend_error", { scope, message });
    } catch {
      // Never cascade error reporting failures
    }
  },

  async saveDiagnosticLog(
    title: string,
    defaultName = "winspeedster-diagnostics.log"
  ): Promise<DiagnosticExportResult | null> {
    if (!isTauri) {
      return {
        path: defaultName,
        bytesWritten: 0,
        lineCount: 0,
      };
    }
    const destPath = await save({
      title,
      defaultPath: defaultName,
      filters: [{ name: "Log files", extensions: ["log", "txt"] }],
    });
    if (!destPath) return null;
    return invoke<DiagnosticExportResult>("export_diagnostic_log", { destPath });
  },
};
