use serde::{Deserialize, Serialize};

pub const CANCELLED_ERR: &str = "WS_CANCELLED: Operation cancelled by user.";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskInfo {
    pub name: String,
    pub mount_point: String,
    pub file_system: String,
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub used_bytes: u64,
    pub used_percent: f32,
    pub is_removable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemOverview {
    pub host_name: String,
    pub os_name: String,
    pub os_version: String,
    pub kernel_version: String,
    pub cpu_brand: String,
    pub cpu_cores: usize,
    pub cpu_usage_percent: f32,
    pub total_memory_bytes: u64,
    pub used_memory_bytes: u64,
    pub memory_usage_percent: f32,
    pub uptime_seconds: u64,
    pub disks: Vec<DiskInfo>,
    pub is_elevated: bool,
    #[serde(default)]
    pub helper_available: bool,
    #[serde(default)]
    pub is_portable: bool,
    pub is_mock_mode: bool,
    pub platform_label: String,
    pub app_version: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CleanerCategory {
    WindowsSystem,
    Browsers,
    DevAndGaming,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CleanerRisk {
    Safe,
    Moderate,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanerRule {
    pub id: String,
    pub category: CleanerCategory,
    pub name_hu: String,
    pub name_en: String,
    pub description_hu: String,
    pub description_en: String,
    pub paths: Vec<String>,
    pub patterns: Vec<String>,
    pub risk: CleanerRisk,
    pub requires_admin: bool,
    pub default_enabled: bool,
    #[serde(default)]
    pub is_recycle_bin: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScanItemStatus {
    Ready,
    SkippedAdmin,
    NotFound,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub path: String,
    pub name: String,
    pub size_bytes: u64,
    pub modified_ts: i64,
    pub extension: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanerScanItem {
    pub rule_id: String,
    pub category: CleanerCategory,
    pub name_hu: String,
    pub name_en: String,
    pub description_hu: String,
    pub description_en: String,
    pub risk: CleanerRisk,
    pub requires_admin: bool,
    pub default_enabled: bool,
    pub is_recycle_bin: bool,
    pub file_count: u64,
    pub total_bytes: u64,
    pub sample_files: Vec<FileEntry>,
    pub resolved_paths: Vec<String>,
    pub status: ScanItemStatus,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanerScanResult {
    pub items: Vec<CleanerScanItem>,
    pub total_bytes: u64,
    pub total_files: u64,
    pub duration_ms: u64,
    pub scanned_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanRuleOutcome {
    pub rule_id: String,
    pub name_hu: String,
    pub name_en: String,
    pub deleted_files: u64,
    pub freed_bytes: u64,
    pub skipped_files: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanExecutionResult {
    pub deleted_files: u64,
    pub freed_bytes: u64,
    pub skipped_files: u64,
    pub errors: Vec<String>,
    pub outcomes: Vec<CleanRuleOutcome>,
    pub duration_ms: u64,
    pub completed_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderStat {
    pub name: String,
    pub path: String,
    pub size_bytes: u64,
    pub file_count: u64,
    pub share_percent: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionStat {
    pub extension: String,
    pub size_bytes: u64,
    pub file_count: u64,
    pub share_percent: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageAnalysisResult {
    pub root_path: String,
    pub total_bytes: u64,
    pub file_count: u64,
    pub dir_count: u64,
    pub skipped_entries: u64,
    pub folders: Vec<FolderStat>,
    pub largest_files: Vec<FileEntry>,
    pub extensions: Vec<ExtensionStat>,
    pub duration_ms: u64,
    pub analyzed_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateGroup {
    pub hash: String,
    pub size_bytes: u64,
    pub wasted_bytes: u64,
    pub files: Vec<FileEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateScanResult {
    pub root_path: String,
    pub groups: Vec<DuplicateGroup>,
    pub total_duplicate_files: u64,
    pub total_wasted_bytes: u64,
    pub scanned_files: u64,
    pub duration_ms: u64,
    pub scanned_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: String,
    pub timestamp: String,
    pub action: String,
    pub summary_hu: String,
    pub summary_en: String,
    pub items_count: u64,
    pub bytes_affected: u64,
    pub is_mock: bool,
    #[serde(default)]
    pub reversible: bool,
    #[serde(default)]
    pub reverted: bool,
    #[serde(default)]
    pub undo_payload: Option<UndoPayload>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestorePointInfo {
    pub sequence_number: u64,
    pub description: String,
    pub created_at: String,
    pub restore_point_type: String,
    pub is_mock: bool,
}

fn default_auto_check_updates() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub language: String,
    pub theme: String,
    pub auto_restore_point: bool,
    pub whitelist_paths: Vec<String>,
    #[serde(default)]
    pub has_virustotal_api_key: bool,
    #[serde(default = "default_auto_check_updates")]
    pub auto_check_updates: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: "hu".to_string(),
            theme: "system".to_string(),
            auto_restore_point: false,
            whitelist_paths: Vec::new(),
            has_virustotal_api_key: false,
            auto_check_updates: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticExportResult {
    pub path: String,
    pub bytes_written: u64,
    pub line_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RecommendationSeverity {
    Good,
    Info,
    Warning,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recommendation {
    pub id: String,
    pub severity: RecommendationSeverity,
    pub title_hu: String,
    pub title_en: String,
    pub detail_hu: String,
    pub detail_en: String,
    pub action_tab: String,
    pub deduction_points: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmartScanSummary {
    pub health_score: u32,
    pub reclaimable_bytes: u64,
    pub reclaimable_files: u64,
    pub primary_disk_used_percent: f32,
    pub memory_used_percent: f32,
    pub restore_point_count: usize,
    #[serde(default)]
    pub high_impact_startup_count: usize,
    #[serde(default)]
    pub driver_problem_count: usize,
    #[serde(default)]
    pub security_alert_count: usize,
    pub recommendations: Vec<Recommendation>,
    pub cleaner_scan: CleanerScanResult,
    pub scanned_at: String,
}

// --- Phase 2: Optimizer, Debloater, App Updater & Undo ---

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StartupSource {
    RegistryHkcu,
    RegistryHklm,
    StartupFolder,
    ScheduledTask,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StartupImpact {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupItem {
    pub id: String,
    pub name: String,
    pub command: String,
    pub location: String,
    pub source: StartupSource,
    pub enabled: bool,
    pub impact: StartupImpact,
    pub publisher: Option<String>,
    pub requires_admin: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TweakCategory {
    Privacy,
    Performance,
    UiAndShell,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TweakRisk {
    Safe,
    Moderate,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TweakItem {
    pub id: String,
    pub category: TweakCategory,
    pub name_hu: String,
    pub name_en: String,
    pub description_hu: String,
    pub description_en: String,
    pub risk: TweakRisk,
    pub requires_admin: bool,
    pub applied: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ServiceStartType {
    Automatic,
    Manual,
    Disabled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ServiceProfile {
    Default,
    Recommended,
    Gaming,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceItem {
    pub name: String,
    pub display_name: String,
    pub description_hu: String,
    pub description_en: String,
    pub start_type: ServiceStartType,
    pub running: bool,
    pub default_start: ServiceStartType,
    pub recommended_start: ServiceStartType,
    pub gaming_start: ServiceStartType,
    pub note_hu: Option<String>,
    pub note_en: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceSnapshot {
    pub name: String,
    pub previous_start: ServiceStartType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DnsPreset {
    Dhcp,
    Cloudflare,
    Quad9,
    Google,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AppxCategory {
    Bloatware,
    Optional,
    Protected,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppxPackageItem {
    pub package_name: String,
    pub package_full_name: String,
    pub display_name: String,
    pub publisher: String,
    pub version: String,
    pub category: AppxCategory,
    pub protected: bool,
    pub description_hu: String,
    pub description_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WingetUpgradeItem {
    pub id: String,
    pub name: String,
    pub installed_version: String,
    pub available_version: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WingetUpgradeResult {
    pub updated_ids: Vec<String>,
    pub failed: Vec<String>,
    pub output: String,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum UndoPayload {
    StartupToggle {
        #[serde(rename = "itemId")]
        item_id: String,
        #[serde(rename = "previousEnabled")]
        previous_enabled: bool,
    },
    TweakToggle {
        #[serde(rename = "tweakId")]
        tweak_id: String,
        #[serde(rename = "previousApplied")]
        previous_applied: bool,
    },
    ServiceChanges {
        items: Vec<ServiceSnapshot>,
    },
    DnsChange {
        #[serde(rename = "previousPreset")]
        previous_preset: DnsPreset,
    },
}

// --- Phase 3: Driver Manager ---

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DriverClass {
    Display,
    Network,
    Audio,
    Storage,
    Chipset,
    Usb,
    Bluetooth,
    Input,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DriverHealthStatus {
    Healthy,
    Warning,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DriverRecommendedAction {
    CheckWindowsUpdate,
    RestartDevice,
    EnableDevice,
    ReinstallFromVendor,
    RebootRequired,
    CheckHardware,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DriverRepairAction {
    Enable,
    Restart,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriverTroubleshootingGuide {
    pub headline_hu: String,
    pub headline_en: String,
    pub cause_hu: String,
    pub cause_en: String,
    pub steps_hu: Vec<String>,
    pub steps_en: Vec<String>,
    pub recommended_action: DriverRecommendedAction,
    pub vendor_name: Option<String>,
    pub vendor_url: Option<String>,
    pub catalog_url: Option<String>,
    pub can_enable_device: bool,
    pub can_restart_device: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriverItem {
    pub id: String,
    pub device_name: String,
    pub class: DriverClass,
    pub manufacturer: String,
    pub driver_version: String,
    pub driver_date: String,
    pub inf_name: String,
    pub hardware_id: String,
    pub is_signed: bool,
    pub signer: Option<String>,
    pub status: DriverHealthStatus,
    pub problem_code: u32,
    pub age_days: u32,
    #[serde(default)]
    pub troubleshooting: Option<DriverTroubleshootingGuide>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriverInventorySummary {
    pub drivers: Vec<DriverItem>,
    pub total_count: usize,
    pub problem_count: usize,
    pub unsigned_count: usize,
    pub outdated_hint_count: usize,
    pub scanned_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DriverUpdateSource {
    WindowsUpdate,
    VendorAdvisory,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriverUpdateItem {
    pub update_id: String,
    pub title: String,
    pub device_name: String,
    pub class: DriverClass,
    pub current_version: Option<String>,
    pub available_version: String,
    pub release_date: Option<String>,
    pub size_bytes: u64,
    pub source: DriverUpdateSource,
    pub is_whql: bool,
    pub can_auto_install: bool,
    pub vendor_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriverInstallResult {
    pub installed_ids: Vec<String>,
    pub failed: Vec<String>,
    pub reboot_required: bool,
    pub backup_path: Option<String>,
    pub output: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriverBackupInfo {
    pub id: String,
    pub label: String,
    pub path: String,
    pub created_at: String,
    pub driver_count: usize,
    pub total_bytes: u64,
    pub is_mock: bool,
}

// --- Phase 4: Malware Finder, Security Audit & Quarantine ---

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ThreatSeverity {
    Low,
    Medium,
    High,
    Critical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ThreatSource {
    Defender,
    SignatureEngine,
    Heuristic,
    PersistenceAudit,
    CloudHash,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DefenderStatus {
    pub enabled: bool,
    pub realtime_protection: bool,
    pub signature_version: String,
    pub signature_updated_at: String,
    pub exclusions_paths: Vec<String>,
    pub exclusions_processes: Vec<String>,
    pub exclusions_extensions: Vec<String>,
    pub is_mock: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreatFinding {
    pub id: String,
    pub title: String,
    pub description_hu: String,
    pub description_en: String,
    pub severity: ThreatSeverity,
    pub source: ThreatSource,
    pub file_path: Option<String>,
    pub sha256: Option<String>,
    pub rule_name: String,
    pub can_quarantine: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SecurityScanMode {
    Quick,
    CustomFolder,
    DefenderQuick,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecurityScanResult {
    pub mode: SecurityScanMode,
    pub scanned_files: u64,
    pub duration_ms: u64,
    pub findings: Vec<ThreatFinding>,
    pub defender_summary: Option<String>,
    pub scanned_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistenceAuditItem {
    pub id: String,
    pub category: String,
    pub severity: ThreatSeverity,
    pub title_hu: String,
    pub title_en: String,
    pub detail: String,
    pub location: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistenceAuditResult {
    pub items: Vec<PersistenceAuditItem>,
    pub checked_areas: usize,
    pub audited_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HashLookupVerdict {
    Clean,
    Suspicious,
    Malicious,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HashLookupResult {
    pub sha256: String,
    pub provider: String,
    pub verdict: HashLookupVerdict,
    pub positives: u32,
    pub total_engines: u32,
    pub detail: String,
    pub reference_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuarantineEntry {
    pub id: String,
    pub original_path: String,
    pub file_name: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub reason: String,
    pub quarantined_at: String,
}

// --- Phase 5 (v0.4.0): Real-Time Progress, In-App Updater, Deep Uninstaller & System Repair ---

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressEvent {
    pub op: String,
    pub stage_hu: String,
    pub stage_en: String,
    pub detail: Option<String>,
    #[serde(default)]
    pub detail_hu: Option<String>,
    #[serde(default)]
    pub detail_en: Option<String>,
    pub current: Option<u64>,
    pub total: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_url: String,
    pub installer_name: Option<String>,
    pub installer_url: Option<String>,
    pub checksums_url: Option<String>,
    #[serde(default)]
    pub signature_url: Option<String>,
    pub release_notes: String,
    pub published_at: Option<String>,
    pub is_mock: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadedUpdateInfo {
    pub version: String,
    pub installer_path: String,
    pub sha256: String,
    pub verified_checksum: bool,
    #[serde(default)]
    pub verified_signature: bool,
    pub launched: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProgramScope {
    Machine,
    User,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledProgram {
    pub id: String,
    pub display_name: String,
    pub publisher: String,
    pub version: String,
    pub install_date: String,
    pub estimated_size_kb: u64,
    pub install_location: Option<String>,
    pub scope: ProgramScope,
    pub has_quiet_uninstall: bool,
    pub requires_admin: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftoverItem {
    pub path: String,
    pub name: String,
    pub size_bytes: u64,
    pub file_count: u64,
    pub location_kind: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SystemRepairAction {
    SfcScannow,
    DismRestoreHealth,
    NetworkReset,
    SsdTrim,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemRepairResult {
    pub action: SystemRepairAction,
    pub success: bool,
    pub reboot_required: bool,
    pub output: String,
    pub duration_ms: u64,
    pub completed_at: String,
}
