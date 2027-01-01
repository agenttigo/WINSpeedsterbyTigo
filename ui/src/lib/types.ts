export type Lang = "hu" | "en";
export type Theme = "system" | "light" | "dark";

export type NavTab =
  | "dashboard"
  | "cleaner"
  | "storage"
  | "rollback"
  | "repair"
  | "settings"
  | "optimizer"
  | "apps"
  | "drivers"
  | "security";

export interface DiskInfo {
  name: string;
  mountPoint: string;
  fileSystem: string;
  totalBytes: number;
  availableBytes: number;
  usedBytes: number;
  usedPercent: number;
  isRemovable: boolean;
}

export interface SystemOverview {
  hostName: string;
  osName: string;
  osVersion: string;
  kernelVersion: string;
  cpuBrand: string;
  cpuCores: number;
  cpuUsagePercent: number;
  totalMemoryBytes: number;
  usedMemoryBytes: number;
  memoryUsagePercent: number;
  uptimeSeconds: number;
  disks: DiskInfo[];
  isElevated: boolean;
  helperAvailable?: boolean;
  isPortable?: boolean;
  isMockMode: boolean;
  platformLabel: string;
  appVersion: string;
}

export type CleanerCategory = "windowsSystem" | "browsers" | "devAndGaming";
export type CleanerRisk = "safe" | "moderate";
export type ScanItemStatus = "ready" | "skippedAdmin" | "notFound" | "error";

export interface FileEntry {
  path: string;
  name: string;
  sizeBytes: number;
  modifiedTs: number;
  extension: string;
}

export interface CleanerRule {
  id: string;
  category: CleanerCategory;
  nameHu: string;
  nameEn: string;
  descriptionHu: string;
  descriptionEn: string;
  paths: string[];
  patterns: string[];
  risk: CleanerRisk;
  requiresAdmin: boolean;
  defaultEnabled: boolean;
  isRecycleBin: boolean;
}

export interface CleanerScanItem {
  ruleId: string;
  category: CleanerCategory;
  nameHu: string;
  nameEn: string;
  descriptionHu: string;
  descriptionEn: string;
  risk: CleanerRisk;
  requiresAdmin: boolean;
  defaultEnabled: boolean;
  isRecycleBin: boolean;
  fileCount: number;
  totalBytes: number;
  sampleFiles: FileEntry[];
  resolvedPaths: string[];
  status: ScanItemStatus;
  message?: string | null;
}

export interface CleanerScanResult {
  items: CleanerScanItem[];
  totalBytes: number;
  totalFiles: number;
  durationMs: number;
  scannedAt: string;
}

export interface CleanRuleOutcome {
  ruleId: string;
  nameHu: string;
  nameEn: string;
  deletedFiles: number;
  freedBytes: number;
  skippedFiles: number;
}

export interface CleanExecutionResult {
  deletedFiles: number;
  freedBytes: number;
  skippedFiles: number;
  errors: string[];
  outcomes: CleanRuleOutcome[];
  durationMs: number;
  completedAt: string;
}

export interface FolderStat {
  name: string;
  path: string;
  sizeBytes: number;
  fileCount: number;
  sharePercent: number;
}

export interface ExtensionStat {
  extension: string;
  sizeBytes: number;
  fileCount: number;
  sharePercent: number;
}

export interface StorageAnalysisResult {
  rootPath: string;
  totalBytes: number;
  fileCount: number;
  dirCount: number;
  skippedEntries: number;
  folders: FolderStat[];
  largestFiles: FileEntry[];
  extensions: ExtensionStat[];
  durationMs: number;
  analyzedAt: string;
}

export interface DuplicateGroup {
  hash: string;
  sizeBytes: number;
  wastedBytes: number;
  files: FileEntry[];
}

export interface DuplicateScanResult {
  rootPath: string;
  groups: DuplicateGroup[];
  totalDuplicateFiles: number;
  totalWastedBytes: number;
  scannedFiles: number;
  durationMs: number;
  scannedAt: string;
}

export interface HistoryEntry {
  id: string;
  timestamp: string;
  action: string;
  summaryHu: string;
  summaryEn: string;
  itemsCount: number;
  bytesAffected: number;
  isMock: boolean;
  reversible?: boolean;
  reverted?: boolean;
  undoPayload?: UndoPayload | null;
}

export interface RestorePointInfo {
  sequenceNumber: number;
  description: string;
  createdAt: string;
  restorePointType: string;
  isMock: boolean;
}

export interface AppSettings {
  language: Lang;
  theme: Theme;
  autoRestorePoint: boolean;
  whitelistPaths: string[];
  hasVirustotalApiKey: boolean;
  autoCheckUpdates: boolean;
}

export interface DiagnosticExportResult {
  path: string;
  bytesWritten: number;
  lineCount: number;
}

export type RecommendationSeverity = "good" | "info" | "warning";

export interface Recommendation {
  id: string;
  severity: RecommendationSeverity;
  titleHu: string;
  titleEn: string;
  detailHu: string;
  detailEn: string;
  actionTab: string;
  deductionPoints: number;
}

export interface SmartScanSummary {
  healthScore: number;
  reclaimableBytes: number;
  reclaimableFiles: number;
  primaryDiskUsedPercent: number;
  memoryUsedPercent: number;
  restorePointCount: number;
  highImpactStartupCount?: number;
  driverProblemCount?: number;
  securityAlertCount?: number;
  recommendations: Recommendation[];
  cleanerScan: CleanerScanResult;
  scannedAt: string;
}

// --- Phase 2: Optimizer, Debloater, App Updater & Undo ---

export type StartupSource =
  | "registryHkcu"
  | "registryHklm"
  | "startupFolder"
  | "scheduledTask";
export type StartupImpact = "low" | "medium" | "high";

export interface StartupItem {
  id: string;
  name: string;
  command: string;
  location: string;
  source: StartupSource;
  enabled: boolean;
  impact: StartupImpact;
  publisher?: string | null;
  requiresAdmin: boolean;
}

export type TweakCategory = "privacy" | "performance" | "uiAndShell";
export type TweakRisk = "safe" | "moderate";

export interface TweakItem {
  id: string;
  category: TweakCategory;
  nameHu: string;
  nameEn: string;
  descriptionHu: string;
  descriptionEn: string;
  risk: TweakRisk;
  requiresAdmin: boolean;
  applied: boolean;
}

export type ServiceStartType = "automatic" | "manual" | "disabled";
export type ServiceProfile = "default" | "recommended" | "gaming";

export interface ServiceItem {
  name: string;
  displayName: string;
  descriptionHu: string;
  descriptionEn: string;
  startType: ServiceStartType;
  running: boolean;
  defaultStart: ServiceStartType;
  recommendedStart: ServiceStartType;
  gamingStart: ServiceStartType;
  noteHu?: string | null;
  noteEn?: string | null;
}

export interface ServiceSnapshot {
  name: string;
  previousStart: ServiceStartType;
}

export type DnsPreset = "dhcp" | "cloudflare" | "quad9" | "google";
export type AppxCategory = "bloatware" | "optional" | "protected";

export interface AppxPackageItem {
  packageName: string;
  packageFullName: string;
  displayName: string;
  publisher: string;
  version: string;
  category: AppxCategory;
  protected: boolean;
  descriptionHu: string;
  descriptionEn: string;
}

export interface WingetUpgradeItem {
  id: string;
  name: string;
  installedVersion: string;
  availableVersion: string;
  source: string;
}

export interface WingetUpgradeResult {
  updatedIds: string[];
  failed: string[];
  output: string;
  durationMs: number;
}

export type UndoPayload =
  | { kind: "startupToggle"; itemId: string; previousEnabled: boolean }
  | { kind: "tweakToggle"; tweakId: string; previousApplied: boolean }
  | { kind: "serviceChanges"; items: ServiceSnapshot[] }
  | { kind: "dnsChange"; previousPreset: DnsPreset };

// --- Phase 3: Driver Manager ---

export type DriverClass =
  | "display"
  | "network"
  | "audio"
  | "storage"
  | "chipset"
  | "usb"
  | "bluetooth"
  | "input"
  | "other";

export type DriverHealthStatus = "healthy" | "warning" | "error";

export type DriverRecommendedAction =
  | "checkWindowsUpdate"
  | "restartDevice"
  | "enableDevice"
  | "reinstallFromVendor"
  | "rebootRequired"
  | "checkHardware";

export type DriverRepairAction = "enable" | "restart";

export interface DriverTroubleshootingGuide {
  headlineHu: string;
  headlineEn: string;
  causeHu: string;
  causeEn: string;
  stepsHu: string[];
  stepsEn: string[];
  recommendedAction: DriverRecommendedAction;
  vendorName?: string | null;
  vendorUrl?: string | null;
  catalogUrl?: string | null;
  canEnableDevice: boolean;
  canRestartDevice: boolean;
}

export interface DriverItem {
  id: string;
  deviceName: string;
  class: DriverClass;
  manufacturer: string;
  driverVersion: string;
  driverDate: string;
  infName: string;
  hardwareId: string;
  isSigned: boolean;
  signer?: string | null;
  status: DriverHealthStatus;
  problemCode: number;
  ageDays: number;
  troubleshooting?: DriverTroubleshootingGuide | null;
}

export interface DriverInventorySummary {
  drivers: DriverItem[];
  totalCount: number;
  problemCount: number;
  unsignedCount: number;
  outdatedHintCount: number;
  scannedAt: string;
}

export type DriverUpdateSource = "windowsUpdate" | "vendorAdvisory";

export interface DriverUpdateItem {
  updateId: string;
  title: string;
  deviceName: string;
  class: DriverClass;
  currentVersion?: string | null;
  availableVersion: string;
  releaseDate?: string | null;
  sizeBytes: number;
  source: DriverUpdateSource;
  isWhql: boolean;
  canAutoInstall: boolean;
  vendorUrl?: string | null;
}

export interface DriverInstallResult {
  installedIds: string[];
  failed: string[];
  rebootRequired: boolean;
  backupPath?: string | null;
  output: string;
}

export interface DriverBackupInfo {
  id: string;
  label: string;
  path: string;
  createdAt: string;
  driverCount: number;
  totalBytes: number;
  isMock: boolean;
}

// --- Phase 4: Malware Finder, Security Audit & Quarantine ---

export type ThreatSeverity = "low" | "medium" | "high" | "critical";
export type ThreatSource =
  | "defender"
  | "signatureEngine"
  | "heuristic"
  | "persistenceAudit"
  | "cloudHash";

export interface DefenderStatus {
  enabled: boolean;
  realtimeProtection: boolean;
  signatureVersion: string;
  signatureUpdatedAt: string;
  exclusionsPaths: string[];
  exclusionsProcesses: string[];
  exclusionsExtensions: string[];
  isMock: boolean;
}

export interface ThreatFinding {
  id: string;
  title: string;
  descriptionHu: string;
  descriptionEn: string;
  severity: ThreatSeverity;
  source: ThreatSource;
  filePath?: string | null;
  sha256?: string | null;
  ruleName: string;
  canQuarantine: boolean;
}

export type SecurityScanMode = "quick" | "customFolder" | "defenderQuick";

export interface SecurityScanResult {
  mode: SecurityScanMode;
  scannedFiles: number;
  durationMs: number;
  findings: ThreatFinding[];
  defenderSummary?: string | null;
  scannedAt: string;
}

export interface PersistenceAuditItem {
  id: string;
  category: string;
  severity: ThreatSeverity;
  titleHu: string;
  titleEn: string;
  detail: string;
  location: string;
}

export interface PersistenceAuditResult {
  items: PersistenceAuditItem[];
  checkedAreas: number;
  auditedAt: string;
}

export type HashLookupVerdict = "clean" | "suspicious" | "malicious" | "unknown";

export interface HashLookupResult {
  sha256: string;
  provider: string;
  verdict: HashLookupVerdict;
  positives: number;
  totalEngines: number;
  detail: string;
  referenceUrl?: string | null;
}

export interface QuarantineEntry {
  id: string;
  originalPath: string;
  fileName: string;
  sha256: string;
  sizeBytes: number;
  reason: string;
  quarantinedAt: string;
}

// --- Phase 5 (v0.4.0): Real-Time Progress, In-App Updater, Deep Uninstaller & System Repair ---

export interface ProgressEvent {
  op: string;
  stageHu: string;
  stageEn: string;
  detail?: string | null;
  detailHu?: string | null;
  detailEn?: string | null;
  current?: number | null;
  total?: number | null;
}

export interface AppUpdateInfo {
  currentVersion: string;
  latestVersion: string;
  updateAvailable: boolean;
  releaseUrl: string;
  installerName?: string | null;
  installerUrl?: string | null;
  checksumsUrl?: string | null;
  signatureUrl?: string | null;
  releaseNotes: string;
  publishedAt?: string | null;
  isMock: boolean;
}

export interface DownloadedUpdateInfo {
  version: string;
  installerPath: string;
  sha256: string;
  verifiedChecksum: boolean;
  verifiedSignature?: boolean;
  launched: boolean;
}

export type ProgramScope = "machine" | "user";

export interface InstalledProgram {
  id: string;
  displayName: string;
  publisher: string;
  version: string;
  installDate: string;
  estimatedSizeKb: number;
  installLocation?: string | null;
  scope: ProgramScope;
  hasQuietUninstall: boolean;
  requiresAdmin: boolean;
}

export interface LeftoverItem {
  path: string;
  name: string;
  sizeBytes: number;
  fileCount: number;
  locationKind: string;
}

export type SystemRepairAction =
  | "sfcScannow"
  | "dismRestoreHealth"
  | "networkReset"
  | "ssdTrim";

export interface SystemRepairResult {
  action: SystemRepairAction;
  success: boolean;
  rebootRequired: boolean;
  output: string;
  durationMs: number;
  completedAt: string;
}
