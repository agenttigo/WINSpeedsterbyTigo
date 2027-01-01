import { useCallback, useEffect, useRef, useState } from "react";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { Sidebar } from "./components/Sidebar";
import { InlineBanner } from "./components/ui/InlineBanner";
import { ToastProvider, useToast } from "./components/ui/ToastProvider";
import { api } from "./lib/api";
import { getDict } from "./lib/i18n";
import { getNextTheme, useResolvedTheme } from "./lib/useResolvedTheme";
import type {
  AppSettings,
  AppUpdateInfo,
  CleanerScanResult,
  HistoryEntry,
  NavTab,
  RestorePointInfo,
  SmartScanSummary,
  SystemOverview,
} from "./lib/types";
import { AppsView } from "./views/AppsView";
import { CleanerView } from "./views/CleanerView";
import { DashboardView } from "./views/DashboardView";
import { DriversView } from "./views/DriversView";
import { OptimizerView } from "./views/OptimizerView";
import { RepairView } from "./views/RepairView";
import { RollbackView } from "./views/RollbackView";
import { SecurityView } from "./views/SecurityView";
import { SettingsView } from "./views/SettingsView";
import { StorageView } from "./views/StorageView";

const TAB_ORDER: NavTab[] = [
  "dashboard",
  "cleaner",
  "storage",
  "optimizer",
  "apps",
  "drivers",
  "security",
  "repair",
  "rollback",
];
const APP_VERSION_FALLBACK = "1.2.0";
const DISMISSED_UPDATE_KEY = "ws.dismissedUpdateVersion";

function readDismissedUpdateVersion(): string | null {
  try {
    return window.localStorage.getItem(DISMISSED_UPDATE_KEY);
  } catch {
    return null;
  }
}

function writeDismissedUpdateVersion(version: string) {
  try {
    window.localStorage.setItem(DISMISSED_UPDATE_KEY, version);
  } catch {
    // Ignore storage quota/privacy restrictions
  }
}

function AppShell() {
  const [activeTab, setActiveTab] = useState<NavTab>("dashboard");
  const [visitedTabs, setVisitedTabs] = useState<Set<NavTab>>(
    () => new Set<NavTab>(["dashboard"])
  );
  const [settings, setSettings] = useState<AppSettings>({
    language: "hu",
    theme: "system",
    autoRestorePoint: false,
    whitelistPaths: [],
    hasVirustotalApiKey: false,
    autoCheckUpdates: true,
  });
  const [updateInfo, setUpdateInfo] = useState<AppUpdateInfo | null>(null);
  const [dismissedUpdateVer, setDismissedUpdateVer] = useState<string | null>(
    readDismissedUpdateVersion
  );
  const [focusUpdateSeq, setFocusUpdateSeq] = useState(0);
  const autoCheckedRef = useRef(false);
  const settingsRef = useRef<AppSettings>(settings);
  settingsRef.current = settings;
  const settingsSaveQueueRef = useRef<Promise<void>>(Promise.resolve());
  const [overview, setOverview] = useState<SystemOverview | null>(null);
  const [overviewLoaded, setOverviewLoaded] = useState(false);
  const [smartScan, setSmartScan] = useState<SmartScanSummary | null>(null);
  const [cleanerScan, setCleanerScan] = useState<CleanerScanResult | null>(null);
  const [history, setHistory] = useState<HistoryEntry[]>([]);
  const [restorePoints, setRestorePoints] = useState<RestorePointInfo[]>([]);
  const [rollbackLoading, setRollbackLoading] = useState(true);
  const [scanningSmart, setScanningSmart] = useState(false);
  const { pushToast, setCloseLabel } = useToast();

  const dict = getDict(settings.language);
  useResolvedTheme(settings.theme);

  useEffect(() => {
    document.documentElement.lang = settings.language;
    setCloseLabel(dict.close);
  }, [settings.language, dict.close, setCloseLabel]);

  const navigate = useCallback((tab: NavTab) => {
    setActiveTab(tab);
    setVisitedTabs((prev) => {
      if (prev.has(tab)) return prev;
      const next = new Set(prev);
      next.add(tab);
      return next;
    });
  }, []);

  const openUpdateSection = useCallback(() => {
    navigate("settings");
    setFocusUpdateSeq((n) => n + 1);
  }, [navigate]);

  // Keyboard shortcuts: Ctrl/Cmd + 1..9 switches main modules, Ctrl/Cmd + , opens Settings.
  // Never intercept Ctrl+0 (zoom reset), open dialogs, or active text inputs.
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey) return;
      if (document.querySelector('[role="dialog"]')) return;
      const target = e.target as HTMLElement | null;
      if (
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.tagName === "SELECT" ||
          target.isContentEditable)
      ) {
        return;
      }
      if (e.key === ",") {
        e.preventDefault();
        navigate("settings");
        return;
      }
      if (/^[1-9]$/.test(e.key)) {
        const idx = Number(e.key) - 1;
        if (idx >= 0 && idx < TAB_ORDER.length) {
          e.preventDefault();
          navigate(TAB_ORDER[idx]);
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [navigate]);

  const refreshRollback = useCallback(async () => {
    try {
      const [histRes, rpsRes] = await Promise.allSettled([
        api.getHistory(),
        api.listRestorePoints(false),
      ]);
      if (histRes.status === "fulfilled") setHistory(histRes.value);
      if (rpsRes.status === "fulfilled") setRestorePoints(rpsRes.value);
    } finally {
      setRollbackLoading(false);
    }
  }, []);

  const refreshOverview = useCallback(async () => {
    try {
      const ov = await api.getSystemOverview();
      setOverview(ov);
    } catch {
      // Ignore transient telemetry errors
    } finally {
      setOverviewLoaded(true);
    }
  }, []);

  useEffect(() => {
    api
      .getSettings()
      .then((s) => {
        setSettings(s);
        if (s.autoCheckUpdates && !autoCheckedRef.current) {
          autoCheckedRef.current = true;
          api
            .checkAppUpdate()
            .then((info) => setUpdateInfo(info))
            .catch(() => {
              // Silent background check: ignore offline/private-repo errors
            });
        }
      })
      .catch(() => {
        // Keep defaults on transient settings read error
      });
    refreshOverview();
    refreshRollback();
    const timer = window.setInterval(refreshOverview, 2500);
    return () => window.clearInterval(timer);
  }, [refreshOverview, refreshRollback]);

  const refreshSettings = useCallback(async () => {
    try {
      const s = await api.getSettings();
      setSettings(s);
    } catch {
      // Keep current settings state on transient errors
    }
  }, []);

  const handleSaveSettings = async (next: AppSettings) => {
    const run = settingsSaveQueueRef.current.then(async () => {
      await api.saveSettings(next);
      settingsRef.current = next;
      setSettings(next);
    });
    settingsSaveQueueRef.current = run.catch(() => {});
    return run;
  };

  const handleAddWhitelistPath = useCallback(
    async (rawPath: string) => {
      const value = rawPath.trim();
      if (!value) return;
      const run = settingsSaveQueueRef.current.then(async () => {
        const current = settingsRef.current;
        if (current.whitelistPaths.includes(value)) return;
        const next: AppSettings = {
          ...current,
          whitelistPaths: [...current.whitelistPaths, value],
        };
        await api.saveSettings(next);
        settingsRef.current = next;
        setSettings(next);
      });
      settingsSaveQueueRef.current = run.catch(() => {});
      return run;
    },
    []
  );

  const handleToggleLang = async () => {
    const current = settingsRef.current;
    const nextLang = current.language === "hu" ? "en" : "hu";
    await handleSaveSettings({ ...current, language: nextLang });
  };

  const handleToggleTheme = async () => {
    const current = settingsRef.current;
    await handleSaveSettings({ ...current, theme: getNextTheme(current.theme) });
  };

  const handleSmartScan = async () => {
    setScanningSmart(true);
    try {
      const summary = await api.runSmartScan();
      setSmartScan(summary);
      setCleanerScan(summary.cleanerScan);
      await refreshRollback();
      pushToast({
        title: `${dict.smartScanDone}: ${summary.healthScore}/100`,
        tone: summary.healthScore >= 65 ? "success" : "info",
      });
    } catch (e) {
      pushToast({
        title: String(e),
        tone: "error",
      });
    } finally {
      setScanningSmart(false);
    }
  };

  const paneClass = (tab: NavTab) =>
    activeTab === tab ? "ws-view-enter h-full" : "hidden";
  const canRunAdmin =
    (overview?.isElevated ?? false) || (overview?.helperAvailable ?? false);

  return (
    <div className="relative z-10 flex h-[100dvh] w-full gap-3.5 overflow-hidden p-3.5 lg:gap-4 lg:p-4">
      <a href="#main-content" className="skip-link">
        {dict.skipToContent}
      </a>

      <Sidebar
        activeTab={activeTab}
        onSelect={navigate}
        lang={settings.language}
        onToggleLang={handleToggleLang}
        theme={settings.theme}
        onToggleTheme={handleToggleTheme}
        isMockMode={overview?.isMockMode ?? false}
        appVersion={overview?.appVersion ?? APP_VERSION_FALLBACK}
        overviewLoaded={overviewLoaded}
        hasUpdate={Boolean(updateInfo?.updateAvailable)}
        latestVersion={updateInfo?.latestVersion}
        onOpenUpdate={openUpdateSection}
        dict={dict}
      />

      <main
        id="main-content"
        tabIndex={-1}
        className="h-full min-w-0 flex-1 overflow-y-auto px-2 py-2 pr-3 focus:outline-none"
      >
        {updateInfo?.updateAvailable &&
          dismissedUpdateVer !== updateInfo.latestVersion &&
          activeTab !== "settings" && (
            <div className="mx-auto mb-4 max-w-[1080px]">
              <InlineBanner
                tone="info"
                title={dict.updBannerTitle(updateInfo.latestVersion)}
                body={dict.updBannerBody(
                  updateInfo.currentVersion ||
                    overview?.appVersion ||
                    APP_VERSION_FALLBACK
                )}
                action={
                  <button
                    type="button"
                    onClick={openUpdateSection}
                    className="btn-dark px-3.5 py-1.5 text-[12.5px] font-semibold"
                  >
                    {dict.updBannerBtn}
                  </button>
                }
                onDismiss={() => {
                  writeDismissedUpdateVersion(updateInfo.latestVersion);
                  setDismissedUpdateVer(updateInfo.latestVersion);
                }}
                dismissLabel={dict.close}
              />
            </div>
          )}
        <div className={paneClass("dashboard")}>
          <DashboardView
            overview={overview}
            smartScan={smartScan}
            scanning={scanningSmart}
            onSmartScan={handleSmartScan}
            history={history}
            onNavigate={navigate}
            lang={settings.language}
            dict={dict}
          />
        </div>

        {visitedTabs.has("cleaner") && (
          <div className={paneClass("cleaner")}>
            <CleanerView
              scanResult={cleanerScan}
              onScanUpdate={setCleanerScan}
              onCleaned={refreshRollback}
              isMockMode={overview?.isMockMode ?? false}
              lang={settings.language}
              dict={dict}
            />
          </div>
        )}

        {visitedTabs.has("storage") && (
          <div className={paneClass("storage")}>
            <StorageView
              onFilesDeleted={refreshRollback}
              lang={settings.language}
              dict={dict}
            />
          </div>
        )}

        {visitedTabs.has("optimizer") && (
          <div className={paneClass("optimizer")}>
            <OptimizerView
              isElevated={canRunAdmin}
              onChanged={refreshRollback}
              lang={settings.language}
              dict={dict}
            />
          </div>
        )}

        {visitedTabs.has("apps") && (
          <div className={paneClass("apps")}>
            <AppsView
              isElevated={canRunAdmin}
              isDirectElevated={overview?.isElevated ?? false}
              onChanged={refreshRollback}
              dict={dict}
            />
          </div>
        )}

        {visitedTabs.has("drivers") && (
          <div className={paneClass("drivers")}>
            <DriversView
              isElevated={canRunAdmin}
              onChanged={refreshRollback}
              lang={settings.language}
              dict={dict}
            />
          </div>
        )}

        {visitedTabs.has("security") && (
          <div className={paneClass("security")}>
            <SecurityView
              onChanged={refreshRollback}
              whitelistPaths={settings.whitelistPaths}
              onAddWhitelistPath={handleAddWhitelistPath}
              lang={settings.language}
              dict={dict}
            />
          </div>
        )}

        {visitedTabs.has("repair") && (
          <div className={paneClass("repair")}>
            <RepairView
              isElevated={canRunAdmin}
              onChanged={refreshRollback}
              dict={dict}
            />
          </div>
        )}

        {visitedTabs.has("rollback") && (
          <div className={paneClass("rollback")}>
            <RollbackView
              restorePoints={restorePoints}
              history={history}
              loading={rollbackLoading}
              isElevated={canRunAdmin}
              isDirectElevated={overview?.isElevated ?? false}
              onRestorePointsChange={setRestorePoints}
              onRefresh={refreshRollback}
              lang={settings.language}
              dict={dict}
            />
          </div>
        )}

        {visitedTabs.has("settings") && (
          <div className={paneClass("settings")}>
            <SettingsView
              settings={settings}
              appVersion={overview?.appVersion ?? APP_VERSION_FALLBACK}
              isPortable={overview?.isPortable ?? false}
              updateInfo={updateInfo}
              onUpdateInfoChange={setUpdateInfo}
              focusUpdateSeq={focusUpdateSeq}
              onSave={handleSaveSettings}
              onRefreshSettings={refreshSettings}
              lang={settings.language}
              dict={dict}
            />
          </div>
        )}
      </main>
    </div>
  );
}

export function App() {
  return (
    <ErrorBoundary>
      <ToastProvider>
        <AppShell />
      </ToastProvider>
    </ErrorBoundary>
  );
}

export default App;
