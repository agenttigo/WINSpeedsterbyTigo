use chrono::{NaiveDate, Utc};
use ws_types::{DriverClass, DriverHealthStatus, DriverItem, DriverUpdateItem, DriverUpdateSource};

pub fn detect_vendor_url(
    hardware_id: &str,
    manufacturer: &str,
    device_name: &str,
) -> Option<(&'static str, &'static str)> {
    let hw = hardware_id.to_uppercase();
    let mfg = manufacturer.to_lowercase();
    let dev = device_name.to_lowercase();

    if hw.contains("VEN_10DE")
        || mfg.contains("nvidia")
        || dev.contains("geforce")
        || dev.contains("rtx")
    {
        return Some(("NVIDIA", "https://www.nvidia.com/en-us/drivers/"));
    }
    if hw.contains("VEN_1002")
        || mfg.contains("amd")
        || mfg.contains("advanced micro devices")
        || dev.contains("radeon")
    {
        return Some(("AMD", "https://www.amd.com/en/support/download/drivers.html"));
    }
    if hw.contains("VEN_8086") || mfg.contains("intel") {
        return Some((
            "Intel",
            "https://www.intel.com/content/www/us/en/download-center/home.html",
        ));
    }
    if hw.contains("VEN_10EC") || mfg.contains("realtek") {
        return Some((
            "Realtek",
            "https://www.realtek.com/Download/List?cate_id=584",
        ));
    }
    if hw.contains("VEN_168C")
        || hw.contains("VEN_17CB")
        || mfg.contains("qualcomm")
        || dev.contains("atheros")
    {
        return Some((
            "Qualcomm",
            "https://www.qualcomm.com/support/product-support",
        ));
    }
    if hw.contains("VEN_14C3") || mfg.contains("mediatek") {
        return Some(("MediaTek", "https://www.mediatek.com/support"));
    }
    if hw.contains("VEN_14E4") || mfg.contains("broadcom") {
        return Some((
            "Broadcom",
            "https://www.broadcom.com/support/download-search",
        ));
    }
    if hw.contains("VID_046D") || mfg.contains("logitech") {
        return Some(("Logitech", "https://support.logi.com/hc/en-us"));
    }
    if hw.contains("VID_1B1C") || mfg.contains("corsair") {
        return Some(("Corsair", "https://www.corsair.com/us/en/s/downloads"));
    }
    if mfg.contains("asus") || dev.contains("asus") {
        return Some(("ASUS", "https://www.asus.com/support/download-center/"));
    }
    if mfg.contains("dell") {
        return Some(("Dell", "https://www.dell.com/support/home/en-us/drivers"));
    }
    if mfg.contains("lenovo") {
        return Some(("Lenovo", "https://pcsupport.lenovo.com/"));
    }
    if mfg.contains("hewlett") || mfg == "hp" || mfg.starts_with("hp ") {
        return Some(("HP", "https://support.hp.com/drivers"));
    }
    if mfg.contains("asrock") {
        return Some(("ASRock", "https://www.asrock.com/support/index.asp"));
    }
    if mfg.contains("micro-star") || mfg == "msi" {
        return Some(("MSI", "https://www.msi.com/support/download"));
    }
    None
}

pub fn microsoft_catalog_url(hardware_id: &str) -> Option<String> {
    let token = hardware_id
        .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .map(str::trim)
        .find(|s| !s.is_empty())?;
    let mut encoded = String::with_capacity(token.len() * 2);
    for b in token.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => encoded.push(b as char),
            _ => encoded.push_str(&format!("%{b:02X}")),
        }
    }
    Some(format!(
        "https://www.catalog.update.microsoft.com/Search.aspx?q={encoded}"
    ))
}

pub fn compute_age_days(driver_date: &str) -> u32 {
    let trimmed = driver_date.trim();
    if trimmed.is_empty() {
        return 0;
    }

    let parsed = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d").ok().or_else(|| {
        if trimmed.len() >= 8 && trimmed.bytes().take(8).all(|b| b.is_ascii_digit()) {
            NaiveDate::parse_from_str(&trimmed[..8], "%Y%m%d").ok()
        } else {
            None
        }
    });

    match parsed {
        Some(date) => {
            let today = Utc::now().date_naive();
            today.signed_duration_since(date).num_days().max(0) as u32
        }
        None => 0,
    }
}

pub fn classify_driver_health(item: &DriverItem) -> DriverHealthStatus {
    if item.problem_code != 0 {
        return DriverHealthStatus::Error;
    }
    let aged_key_class = matches!(
        item.class,
        DriverClass::Display | DriverClass::Network | DriverClass::Audio
    ) && item.age_days > 730;
    if !item.is_signed || aged_key_class {
        return DriverHealthStatus::Warning;
    }
    DriverHealthStatus::Healthy
}

pub fn build_vendor_advisories(
    drivers: &[DriverItem],
    wua_updates: &[DriverUpdateItem],
) -> Vec<DriverUpdateItem> {
    let mut advisories = Vec::new();
    for drv in drivers {
        if !matches!(
            drv.class,
            DriverClass::Display | DriverClass::Network | DriverClass::Chipset
        ) {
            continue;
        }
        if drv.age_days <= 365 {
            continue;
        }
        let dev_lower = drv.device_name.to_lowercase();
        let covered_by_wua = wua_updates.iter().any(|u| {
            let udev = u.device_name.to_lowercase();
            let utitle = u.title.to_lowercase();
            udev == dev_lower || utitle.contains(&dev_lower) || dev_lower.contains(&udev)
        });
        if covered_by_wua {
            continue;
        }
        if let Some((vendor, url)) =
            detect_vendor_url(&drv.hardware_id, &drv.manufacturer, &drv.device_name)
        {
            advisories.push(DriverUpdateItem {
                update_id: format!("vendor:{}:{}", vendor.to_lowercase(), drv.id),
                title: format!("{vendor} official download: {}", drv.device_name),
                device_name: drv.device_name.clone(),
                class: drv.class,
                current_version: Some(drv.driver_version.clone()),
                available_version: format!("Check {vendor}"),
                release_date: Some(drv.driver_date.clone()),
                size_bytes: 0,
                source: DriverUpdateSource::VendorAdvisory,
                is_whql: true,
                can_auto_install: false,
                vendor_url: Some(url.to_string()),
            });
        }
    }
    advisories
}
