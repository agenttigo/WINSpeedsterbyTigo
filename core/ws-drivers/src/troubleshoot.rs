use crate::vendor::{detect_vendor_url, microsoft_catalog_url};
use ws_types::{DriverClass, DriverHealthStatus, DriverItem, DriverRecommendedAction, DriverTroubleshootingGuide};

pub fn build_troubleshooting_guide(item: &DriverItem) -> Option<DriverTroubleshootingGuide> {
    if item.status == DriverHealthStatus::Healthy && item.problem_code == 0 && item.is_signed {
        return None;
    }

    let vendor = detect_vendor_url(&item.hardware_id, &item.manufacturer, &item.device_name);
    let vendor_name = vendor.map(|(n, _)| n.to_string());
    let vendor_url = vendor.map(|(_, u)| u.to_string());
    let catalog_url = microsoft_catalog_url(&item.hardware_id);

    let (
        headline_hu,
        headline_en,
        cause_hu,
        cause_en,
        steps_hu,
        steps_en,
        recommended_action,
        can_enable_device,
        can_restart_device,
    ) = match item.problem_code {
        1 => (
            "Hibásan konfigurált eszköz (kód 1)".to_string(),
            "Device is not configured correctly (Code 1)".to_string(),
            "Hiányzó vagy sérült illesztőprogram-konfiguráció a Windowsban.".to_string(),
            "Missing or incomplete driver configuration in Windows.".to_string(),
            vec![
                "Készíts driver biztonsági mentést a Mentések fülön.".to_string(),
                "Futtasd a Windows Update frissítéskeresést a Frissítések fülön.".to_string(),
                "Ha nem található frissítés, töltsd le a hivatalos gyártói vagy Catalog drivert.".to_string(),
            ],
            vec![
                "Create a driver backup under the Backups tab first.".to_string(),
                "Run Windows Update detection under the Updates tab.".to_string(),
                "If none is listed, install the official vendor or Microsoft Update Catalog package.".to_string(),
            ],
            DriverRecommendedAction::CheckWindowsUpdate,
            false,
            true,
        ),
        10 => (
            "Az eszköz nem indítható el (kód 10)".to_string(),
            "This device cannot start (Code 10)".to_string(),
            "Az illesztőprogram sikertelenül inicializálta a hardvert (elavult driver, tápellátás vagy függőség).".to_string(),
            "The driver failed to initialize the hardware due to a stale driver, power issue, or dependency failure.".to_string(),
            vec![
                "Próbáld meg újraindítani az eszközt az alábbi gombbal.".to_string(),
                "Ellenőrizd a Windows Update driverfrissítéseket vagy a gyártó hivatalos oldalát.".to_string(),
                "Külső USB eszköz esetén csatlakoztasd másik portra, majd indítsd újra a gépet.".to_string(),
            ],
            vec![
                "Try restarting the device using the button below.".to_string(),
                "Check Windows Update for a newer WHQL driver or install the vendor package.".to_string(),
                "For external USB hardware, move it to another port and reboot Windows.".to_string(),
            ],
            DriverRecommendedAction::RestartDevice,
            false,
            true,
        ),
        12 => (
            "Erőforrás-ütközés (kód 12)".to_string(),
            "Not enough free resources (Code 12)".to_string(),
            "Két hardver ugyanazt a PCIe/IRQ vagy memóriatartományt próbálja használni.".to_string(),
            "Two devices are competing for the same PCIe, IRQ, or memory address range.".to_string(),
            vec![
                "Frissítsd az alaplap chipset driverét és ellenőrizd a BIOS frissítéseket.".to_string(),
                "Ideiglenesen válaszd le a nem használt USB/PCIe eszközöket.".to_string(),
                "Állítsd vissza az alapértelmezett BIOS/UEFI beállításokat, ha a hiba fennáll.".to_string(),
            ],
            vec![
                "Update your motherboard chipset driver and check for BIOS updates.".to_string(),
                "Temporarily disconnect unused USB or PCIe expansion devices.".to_string(),
                "Load UEFI/BIOS defaults if the conflict persists after reboot.".to_string(),
            ],
            DriverRecommendedAction::CheckHardware,
            false,
            false,
        ),
        14 | 21 => (
            format!("Újraindítás szükséges (kód {})", item.problem_code),
            format!("Restart required (Code {})", item.problem_code),
            "A driver telepítése vagy módosítása csak rendszer-újraindítás után lép életbe.".to_string(),
            "Windows needs a reboot before the pending driver change takes effect.".to_string(),
            vec![
                "Mentsd el a nyitott munkáidat és indítsd újra a Windowst.".to_string(),
                "Újraindítás után olvasd újra a hardverlistát a Leltár fülön.".to_string(),
            ],
            vec![
                "Save your work and restart Windows.".to_string(),
                "Refresh the driver inventory after rebooting.".to_string(),
            ],
            DriverRecommendedAction::RebootRequired,
            false,
            false,
        ),
        18 | 31 | 32 | 37 | 39 => (
            format!(
                "Sérült vagy hibásan induló illesztőprogram (kód {})",
                item.problem_code
            ),
            format!(
                "Driver failed to load or needs reinstall (Code {})",
                item.problem_code
            ),
            "A driver szolgáltatás vagy `.sys` fájl nem töltődött be hibátlanul.".to_string(),
            "The driver service or binary failed to load cleanly.".to_string(),
            vec![
                "Próbáld újraindítani az eszközt az alábbi gombbal.".to_string(),
                "Készíts driver-mentést, majd telepíts friss WHQL drivert a Windows Update-ből.".to_string(),
                "Ha a hiba megmarad, futtasd a gyártó hivatalos telepítőjét tiszta telepítésként.".to_string(),
            ],
            vec![
                "Try restarting the device with the button below.".to_string(),
                "Back up drivers, then install the latest WHQL package from Windows Update.".to_string(),
                "If the error returns, run a clean install using the official vendor installer.".to_string(),
            ],
            DriverRecommendedAction::ReinstallFromVendor,
            false,
            true,
        ),
        19 => (
            "Sérült registry konfiguráció (kód 19)".to_string(),
            "Corrupt registry configuration (Code 19)".to_string(),
            "Az eszköz UpperFilters/LowerFilters vagy driver beállításjegyzék-bejegyzése hiányos.".to_string(),
            "The device registry entry (such as filter drivers) is incomplete or corrupted.".to_string(),
            vec![
                "Ellenőrizd, van-e friss rendszer-visszaállítási pont a Rollback fülön.".to_string(),
                "Telepítsd újra a hivatalos gyártói illesztőprogramot.".to_string(),
                "Indítsd újra a gépet, majd ellenőrizd újra a Leltár fülön.".to_string(),
            ],
            vec![
                "Check if a recent System Restore Point is available in the Rollback tab.".to_string(),
                "Reinstall the official vendor driver package.".to_string(),
                "Reboot Windows and refresh the inventory.".to_string(),
            ],
            DriverRecommendedAction::ReinstallFromVendor,
            false,
            false,
        ),
        22 => (
            "Az eszköz le van tiltva (kód 22)".to_string(),
            "Device is disabled (Code 22)".to_string(),
            "A hardvert egy felhasználó vagy szoftver letiltotta az Eszközkezelőben.".to_string(),
            "The device was manually disabled in Device Manager or by software.".to_string(),
            vec![
                "Kattints az Eszköz engedélyezése gombra a gyors visszaállításhoz.".to_string(),
                "Engedélyezés után olvasd újra a leltárt a státusz ellenőrzéséhez.".to_string(),
            ],
            vec![
                "Click Enable device below to turn the hardware back on.".to_string(),
                "Refresh the inventory to confirm the device reports healthy.".to_string(),
            ],
            DriverRecommendedAction::EnableDevice,
            true,
            false,
        ),
        24 | 45 => (
            format!("Az eszköz nincs csatlakoztatva (kód {})", item.problem_code),
            format!("Device is not currently connected (Code {})", item.problem_code),
            "A hardver fizikailag le lett választva vagy átmenetileg nem válaszol.".to_string(),
            "The hardware is unplugged or not responding on the bus.".to_string(),
            vec![
                "Ellenőrizd a kábelt, dokkolót vagy vezeték nélküli vevőt.".to_string(),
                "Kattints a Hardver újraolvasása gombra a Leltár eszköztárában.".to_string(),
            ],
            vec![
                "Check the cable, dock, or wireless receiver connection.".to_string(),
                "Click Rescan hardware in the Inventory toolbar.".to_string(),
            ],
            DriverRecommendedAction::CheckHardware,
            false,
            false,
        ),
        28 => (
            "Nincs telepítve illesztőprogram (kód 28)".to_string(),
            "Drivers are not installed (Code 28)".to_string(),
            "A Windows felismerte a hardvert, de nem talált hozzá kompatibilis `.inf` csomagot.".to_string(),
            "Windows detected the hardware but has no compatible driver package installed.".to_string(),
            vec![
                "Nyisd meg a Frissítések fület és keress WHQL drivert a Windows Update-ben.".to_string(),
                "Használd a Microsoft Update Catalog gombot a Hardware ID alapú kereséshez.".to_string(),
                "Töltsd le a hivatalos gyártói drivert, és telepítés után olvasd újra a leltárt.".to_string(),
            ],
            vec![
                "Open the Updates tab and check Windows Update for a WHQL package.".to_string(),
                "Use the Microsoft Update Catalog link below to search by exact Hardware ID.".to_string(),
                "Install the official vendor driver, then refresh the inventory.".to_string(),
            ],
            DriverRecommendedAction::CheckWindowsUpdate,
            false,
            false,
        ),
        29 => (
            "Az eszköz a BIOS/UEFI-ben le van tiltva (kód 29)".to_string(),
            "Device is disabled in firmware (Code 29)".to_string(),
            "A rendszer firmware nem adott erőforrást az eszköznek.".to_string(),
            "System firmware (BIOS/UEFI) did not grant resources to this device.".to_string(),
            vec![
                "Lépj be a BIOS/UEFI beállításokba indításkor.".to_string(),
                "Engedélyezd az adott integrált eszközt (pl. Bluetooth, Wi-Fi, Audio).".to_string(),
                "Mentsd el a beállításokat és indítsd újra a Windowst.".to_string(),
            ],
            vec![
                "Enter BIOS/UEFI setup during system startup.".to_string(),
                "Enable the integrated controller (for example Bluetooth, Wi-Fi, or Audio).".to_string(),
                "Save changes and boot back into Windows.".to_string(),
            ],
            DriverRecommendedAction::CheckHardware,
            false,
            false,
        ),
        43 => {
            let gpu_hint = item.class == DriverClass::Display;
            let (cause_hu, cause_en, step2_hu, step2_en) = if gpu_hint {
                (
                    "A videokártya hibát jelzett, ezért a Windows leállította (tápcsatlakozó, instabil driver vagy overclock).".to_string(),
                    "The GPU reported a failure and Windows stopped it (power cable, corrupt driver, or unstable overclock).".to_string(),
                    "Végezz tiszta driver-telepítést a hivatalos gyártói oldalról (NVIDIA / AMD / Intel).".to_string(),
                    "Perform a clean driver install from the official GPU vendor page.".to_string(),
                )
            } else {
                (
                    "Az eszköz hibát jelzett, ezért a Windows biztonsági okból leállította.".to_string(),
                    "The device reported a problem and Windows stopped it.".to_string(),
                    "Tölts le friss hivatalos drivert a gyártótól vagy a Windows Update-ből.".to_string(),
                    "Install the latest official driver from the vendor or Windows Update.".to_string(),
                )
            };
            (
                "A Windows leállította az eszközt (kód 43)".to_string(),
                "Windows stopped this device (Code 43)".to_string(),
                cause_hu,
                cause_en,
                vec![
                    "Próbáld újraindítani az eszközt az alábbi gombbal.".to_string(),
                    step2_hu,
                    "Ellenőrizd a kábeleket és a tápellátást; külső eszköznél próbálj másik portot.".to_string(),
                    "Ha a hiba továbbra is fennáll, kapcsold ki a GPU/CPU túlhajtást és indítsd újra.".to_string(),
                ],
                vec![
                    "Try restarting the device using the button below.".to_string(),
                    step2_en,
                    "Inspect power and data cables; try another port for external devices.".to_string(),
                    "Disable any overclock/undervolt profiles and reboot to test stability.".to_string(),
                ],
                DriverRecommendedAction::ReinstallFromVendor,
                false,
                true,
            )
        }
        47 => (
            "Biztonságos eltávolításra előkészítve (kód 47)".to_string(),
            "Prepared for safe removal (Code 47)".to_string(),
            "Az eszköz le lett csatlakoztatva szoftveresen, de még bedugva maradt.".to_string(),
            "The device was safely ejected in Windows while remaining physically attached.".to_string(),
            vec![
                "Húzd ki és csatlakoztasd vissza az eszközt, vagy indítsd újra az eszközt.".to_string(),
            ],
            vec![
                "Unplug and reconnect the device, or restart it using the button below.".to_string(),
            ],
            DriverRecommendedAction::RestartDevice,
            false,
            true,
        ),
        48 => (
            "A Windows letiltotta ezt a drivert (kód 48)".to_string(),
            "Driver blocked due to known issues (Code 48)".to_string(),
            "A telepített verzió ismert stabilitási vagy kompatibilitási hibával rendelkezik.".to_string(),
            "This driver version is blocked because of known stability or compatibility problems.".to_string(),
            vec![
                "Keresd meg a javított WHQL verziót a Windows Update-ben.".to_string(),
                "Ha ott nincs, töltsd le a legfrissebb verziót a gyártó hivatalos oldaláról.".to_string(),
            ],
            vec![
                "Check Windows Update for an updated WHQL release.".to_string(),
                "Otherwise download the latest release directly from the vendor.".to_string(),
            ],
            DriverRecommendedAction::CheckWindowsUpdate,
            false,
            false,
        ),
        52 => (
            "Az aláírás nem ellenőrizhető (kód 52)".to_string(),
            "Driver signature cannot be verified (Code 52)".to_string(),
            "A fájl digitális aláírása hiányzik, lejárt vagy módosult.".to_string(),
            "The driver signature is missing, expired, or invalid.".to_string(),
            vec![
                "Készíts mentést, majd telepíts hivatalos WHQL-aláírt drivert a Windows Update-ből.".to_string(),
                "Ne tölts le drivert nem hivatalos oldalakról.".to_string(),
                "Ha a probléma friss driverrel is marad, futtass `sfc /scannow` ellenőrzést.".to_string(),
            ],
            vec![
                "Back up drivers, then install an official WHQL-signed driver from Windows Update.".to_string(),
                "Avoid third-party driver download sites.".to_string(),
                "If an official driver still fails verification, run `sfc /scannow`.".to_string(),
            ],
            DriverRecommendedAction::CheckWindowsUpdate,
            false,
            false,
        ),
        code if code != 0 => (
            format!("Eszközhiba észlelve (kód {code})"),
            format!("Device reported an error (Code {code})"),
            "Az eszköz vagy annak illesztőprogramja hibakóddal fut a Windows Eszközkezelőben.".to_string(),
            "The device or driver reported a non-zero status code in Device Manager.".to_string(),
            vec![
                "Próbáld újraindítani az eszközt az alábbi gombbal.".to_string(),
                "Ellenőrizd a Windows Update és a hivatalos gyártói driverfrissítéseket.".to_string(),
                "Használd a Microsoft Update Catalog linket a pontos Hardware ID alapján.".to_string(),
            ],
            vec![
                "Try restarting the device using the button below.".to_string(),
                "Check Windows Update and the official vendor page for a newer driver.".to_string(),
                "Use the Microsoft Update Catalog link to look up the exact Hardware ID.".to_string(),
            ],
            DriverRecommendedAction::RestartDevice,
            false,
            true,
        ),
        _ if !item.is_signed => (
            "Aláíratlan illesztőprogram".to_string(),
            "Unsigned driver detected".to_string(),
            "A driver nem rendelkezik ellenőrzött Microsoft WHQL digitális aláírással.".to_string(),
            "This driver lacks a verified Microsoft WHQL digital signature.".to_string(),
            vec![
                "Ha létezik hivatalos WHQL verzió, frissítsd a Windows Update vagy a gyártó oldaláról.".to_string(),
                "Régi USB/soros adapterek esetén előfordulhat, hogy csak gyártói driver érhető el.".to_string(),
            ],
            vec![
                "If a WHQL-signed release exists, update via Windows Update or the vendor page.".to_string(),
                "Older USB/serial adapters may only ship vendor-signed legacy packages.".to_string(),
            ],
            DriverRecommendedAction::CheckWindowsUpdate,
            false,
            false,
        ),
        _ => (
            "Több mint 2 éves illesztőprogram".to_string(),
            "Driver is over 2 years old".to_string(),
            "A régebbi videó-, hálózati vagy hangdriverekből hiányozhatnak új hibajavítások.".to_string(),
            "Older display, network, or audio drivers may lack recent stability and security fixes.".to_string(),
            vec![
                "Ha minden stabil, nem kötelező frissíteni; hiba vagy akadás esetén érdemes.".to_string(),
                "Frissítés előtt készíts biztonsági mentést a Mentések fülön.".to_string(),
                "Először a Windows Update-et, majd a gyártó hivatalos oldalát ellenőrizd.".to_string(),
            ],
            vec![
                "If everything is stable, updating is optional; update if you see crashes or missing features.".to_string(),
                "Create a driver backup under the Backups tab before installing updates.".to_string(),
                "Check Windows Update first, then the official vendor page.".to_string(),
            ],
            DriverRecommendedAction::CheckWindowsUpdate,
            false,
            false,
        ),
    };

    Some(DriverTroubleshootingGuide {
        headline_hu,
        headline_en,
        cause_hu,
        cause_en,
        steps_hu,
        steps_en,
        recommended_action,
        vendor_name,
        vendor_url,
        catalog_url,
        can_enable_device,
        can_restart_device,
    })
}
