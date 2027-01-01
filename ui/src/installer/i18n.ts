import type { Lang } from "../lib/types";

export const MIT_LICENSE_TEXT = `MIT License

Copyright (c) 2026 agenttigo

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.`;

const hu = {
  setupTitle: "Telepítő",
  loadingState: "Telepített verzió és rendszerállapot ellenőrzése...",
  modeClean: "Új telepítés",
  modeUpgrade: "Frissítés",
  modeRepair: "Javítás / Újratelepítés",
  modeDowngrade: "Régebbre állítás",
  descClean:
    "A WINSpeedster települ a gépre. Alapértelmezés szerint 0 MB háttérfolyamattal fut.",
  descUpgrade:
    "A beállítások, az előzmények, a driver-mentések és a karantén megmaradnak.",
  descRepair:
    "A jelenlegi verzió fájljai frissülnek. A beállítások és mentések érintetlenek maradnak.",
  descDowngrade:
    "Újabb verzió van telepítve. A folytatás visszaállítja a csomagban lévő kiadást.",
  targetDirLabel: "Telepítési mappa",
  installedLabel: "Jelenlegi verzió",
  targetLabel: "Csomag verziója",
  versionArrowLabel: "frissítés erre:",
  launchAfterLabel: "Indítás a telepítés után",
  launchAfterDesc: "A telepítés végeztével automatikusan megnyitja a WINSpeedstert.",
  launchAfterElevatedNote:
    "A telepítő már rendszergazdaként fut, ezért az indítás is emelt joggal történik.",
  elevationNote: "A telepítés Windows UAC rendszergazdai jóváhagyást kér.",
  previewNoticeTitle: "Előnézeti mód",
  previewNoticeBody:
    "A telepítő jelenleg nem Windows rendszeren fut; a folyamat szimulált.",
  devNoPayloadTitle: "Fejlesztői csomag",
  devNoPayloadBody:
    "Ez a Windows build nem tartalmaz beágyazott NSIS csomagot.",
  helperTitle: "A segédfolyamat még fut",
  helperBody:
    "A ws-helper.exe aktív. Várd meg a folyamat végét, majd ellenőrizd újra.",
  recheckBtn: "Újraellenőrzés",
  licenseToggle: "MIT licenc megtekintése",
  licenseTitle: "MIT Licenc (agenttigo)",
  installBtn: "Telepítés",
  upgradeBtn: "Frissítés indítása",
  repairBtn: "Javítás indítása",
  downgradeBtn: "Visszaállítás",
  downgradeModalTitle: "Régebbre állítás megerősítése",
  downgradeModalBody:
    "Egy régebbi verziót készülsz telepíteni a jelenlegi helyett. Biztosan folytatod?",
  downgradeConfirm: "Igen, visszaállítom",
  uninstallBtn: "Eltávolítás",
  uninstallModalTitle: "WINSpeedster eltávolítása",
  uninstallModalBody:
    "Eltávolítja az alkalmazást a gépről. A mentések és a karantén alapértelmezetten megmaradnak.",
  uninstallVaultLabel: "Rákérdezés a mentések és karantén törlésére",
  uninstallVaultDesc:
    "Bekapcsolva az interaktív eltávolító megkérdezi, törölje-e a %PROGRAMDATA%\\WINSpeedster mappát.",
  uninstallConfirm: "Eltávolítás indítása",
  cancel: "Mégse",
  close: "Bezárás",
  retry: "Újrapróbálás",
  launchNow: "WINSpeedster indítása",
  workingTitle: "Telepítés folyamatban",
  workingUninstallTitle: "Eltávolítás folyamatban",
  stageExtract: "Csomag",
  stageVerify: "SHA-256",
  stageInstall: "Telepítés",
  stageDone: "Kész",
  doneTitle: "Kész",
  errorTitle: "Telepítés sikertelen",
  uninstallErrorTitle: "Eltávolítás sikertelen",
  cancelledTitle: "Megszakítva",
  uacHint: "Folytatáshoz hagyd jóvá a Windows UAC ablakot (ha nem látod, ellenőrizd a tálcát).",
  themeSystem: "Rendszer",
  themeLight: "Világos",
  themeDark: "Sötét",
  themeCycleLabel: (current: string, next: string) =>
    `Téma: ${current} (váltás: ${next})`,
  langSwitchLabel: (current: string, next: string) =>
    `Nyelv: ${current} (váltás: ${next})`,
  languageLabel: "Nyelv",
  loadError: "Nem sikerült beolvasni a telepítő állapotát.",
  launchError: "Nem sikerült elindítani a WINSpeedstert.",
  uninstallStarting: "Eltávolító indítása...",
  installStarting: "Előkészítés...",
  actionFailedGeneric: "A művelet váratlan hibával leállt.",
};

const en: typeof hu = {
  setupTitle: "Setup",
  loadingState: "Checking installed version and system state...",
  modeClean: "Clean install",
  modeUpgrade: "Upgrade",
  modeRepair: "Repair / Reinstall",
  modeDowngrade: "Downgrade",
  descClean:
    "Installs WINSpeedster on this PC with a 0 MB background footprint.",
  descUpgrade:
    "Your settings, history, driver backups, and quarantine stay preserved.",
  descRepair:
    "Refreshes files for the installed version without touching settings or backups.",
  descDowngrade:
    "A newer version is installed. Continuing installs the older packaged release.",
  targetDirLabel: "Install directory",
  installedLabel: "Installed version",
  targetLabel: "Package version",
  versionArrowLabel: "to",
  launchAfterLabel: "Launch after setup",
  launchAfterDesc: "Opens WINSpeedster automatically once setup finishes.",
  launchAfterElevatedNote:
    "Setup is running as administrator, so launching from here keeps admin rights.",
  elevationNote: "Setup requests Windows UAC administrator approval.",
  previewNoticeTitle: "Preview mode",
  previewNoticeBody:
    "Running outside Windows. Setup actions are simulated for preview.",
  devNoPayloadTitle: "Dev build without payload",
  devNoPayloadBody:
    "This Windows build does not include an embedded NSIS payload.",
  helperTitle: "Helper process is active",
  helperBody:
    "ws-helper.exe is currently running. Wait for it to finish, then check again.",
  recheckBtn: "Check again",
  licenseToggle: "View MIT License",
  licenseTitle: "MIT License (agenttigo)",
  installBtn: "Install",
  upgradeBtn: "Upgrade now",
  repairBtn: "Repair now",
  downgradeBtn: "Downgrade",
  downgradeModalTitle: "Confirm downgrade",
  downgradeModalBody:
    "You are about to replace the installed release with an older version. Continue?",
  downgradeConfirm: "Yes, downgrade",
  uninstallBtn: "Uninstall",
  uninstallModalTitle: "Uninstall WINSpeedster",
  uninstallModalBody:
    "Removes the application from this PC. Backups and quarantine are kept by default.",
  uninstallVaultLabel: "Prompt to delete backups and quarantine",
  uninstallVaultDesc:
    "When enabled, the interactive uninstaller asks before removing %PROGRAMDATA%\\WINSpeedster.",
  uninstallConfirm: "Start uninstall",
  cancel: "Cancel",
  close: "Close",
  retry: "Try again",
  launchNow: "Launch WINSpeedster",
  workingTitle: "Installing",
  workingUninstallTitle: "Uninstalling",
  stageExtract: "Package",
  stageVerify: "SHA-256",
  stageInstall: "Setup",
  stageDone: "Done",
  doneTitle: "Complete",
  errorTitle: "Setup failed",
  uninstallErrorTitle: "Uninstall failed",
  cancelledTitle: "Cancelled",
  uacHint: "Approve the Windows UAC prompt to continue (check the taskbar if hidden).",
  themeSystem: "System",
  themeLight: "Light",
  themeDark: "Dark",
  themeCycleLabel: (current: string, next: string) =>
    `Theme: ${current} (switch to ${next})`,
  langSwitchLabel: (current: string, next: string) =>
    `Language: ${current} (switch to ${next})`,
  languageLabel: "Language",
  loadError: "Could not read installer state.",
  launchError: "Could not launch WINSpeedster.",
  uninstallStarting: "Launching uninstaller...",
  installStarting: "Preparing setup...",
  actionFailedGeneric: "The operation stopped with an unexpected error.",
};

export type InstallerDict = typeof hu;

export function getInstallerDict(lang: Lang): InstallerDict {
  return lang === "en" ? en : hu;
}

export function detectDefaultLang(): Lang {
  if (typeof navigator !== "undefined" && navigator.language) {
    return navigator.language.toLowerCase().startsWith("hu") ? "hu" : "en";
  }
  return "en";
}
