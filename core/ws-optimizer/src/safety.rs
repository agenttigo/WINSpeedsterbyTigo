const PROTECTED_APPX_PREFIXES: &[&str] = &[
    "microsoft.windowsstore",
    "microsoft.windowsterminal",
    "microsoft.desktopappinstaller",
    "microsoft.sechealthui",
    "microsoft.windowscalculator",
    "microsoft.windowsnotepad",
    "microsoft.vclibs",
    "microsoft.ui.xaml",
    "microsoft.net",
    "microsoft.windows.shellexperiencehost",
    "microsoft.windows.startmenuexperiencehost",
    "microsoft.aad.brokerplugin",
    "microsoft.windows.cloudexperiencehost",
    "windows.cbspreview",
    "microsoft.services.store.engagement",
];

const PROTECTED_SERVICES: &[&str] = &[
    "windefend",
    "mpssvc",
    "rpcss",
    "dhcp",
    "dnscache",
    "eventlog",
    "plugplay",
    "wuauserv",
    "trustedinstaller",
    "bfe",
    "lanmanworkstation",
    "audiosrv",
    "securityhealthservice",
    "wdnissvc",
    "sense",
    "wscsvc",
    "schedule",
    "samss",
];

pub fn is_valid_appx_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

pub fn is_valid_winget_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 128
        && bytes[0].is_ascii_alphanumeric()
        && bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'+' | b'-'))
}

pub fn is_valid_startup_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 256
        && !id
            .chars()
            .any(|c| c.is_control() || matches!(c, '*' | '?' | '[' | ']'))
}

pub fn is_valid_program_id(id: &str) -> bool {
    let Some((prefix, key)) = id.split_once(':') else {
        return false;
    };
    if !matches!(prefix, "hklm64" | "hklm32" | "hkcu") {
        return false;
    }
    !key.is_empty()
        && key.trim() == key
        && key != "."
        && key.len() <= 256
        && !key.contains('\\')
        && !key.contains('/')
        && !key.contains("..")
        && !key.chars().any(|c| c.is_control())
}

pub fn is_protected_appx(package_name: &str) -> bool {
    let lower = package_name.trim().to_lowercase();
    PROTECTED_APPX_PREFIXES
        .iter()
        .any(|prefix| lower == *prefix || lower.starts_with(&format!("{prefix}.")))
}

pub fn is_protected_service(service_name: &str) -> bool {
    let lower = service_name.trim().to_lowercase();
    PROTECTED_SERVICES.contains(&lower.as_str())
}
