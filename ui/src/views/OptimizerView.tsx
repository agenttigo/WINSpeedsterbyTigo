import { useCallback, useEffect, useMemo, useState } from "react";
import {
  ArrowRight,
  ArrowSquareOut,
  ArrowsClockwise,
  CaretDown,
  CaretRight,
  DownloadSimple,
  Globe,
  Lock,
  Package,
  Rocket,
  Shield,
  SlidersHorizontal,
  Trash,
} from "@phosphor-icons/react";
import { ConfirmModal } from "../components/ConfirmModal";
import { SearchInput } from "../components/ui/Controls";
import { GlassSwitch } from "../components/ui/GlassSwitch";
import { InlineBanner } from "../components/ui/InlineBanner";
import {
  EmptyState,
  LoadingActivityBar,
  PageHeader,
  SkeletonList,
} from "../components/ui/Primitives";
import { SegmentedControl } from "../components/ui/SegmentedControl";
import { useToast } from "../components/ui/ToastProvider";
import { api } from "../lib/api";
import { formatBytes } from "../lib/format";
import { formatUninstallerError } from "../lib/uninstallerError";
import type { Dict } from "../lib/i18n";
import type {
  AppxCategory,
  AppxPackageItem,
  DnsPreset,
  InstalledProgram,
  Lang,
  LeftoverItem,
  ProgramScope,
  ServiceItem,
  ServiceProfile,
  ServiceStartType,
  StartupItem,
  TweakCategory,
  TweakItem,
  WingetUpgradeItem,
} from "../lib/types";

interface OptimizerViewProps {
  isElevated: boolean;
  isDirectElevated: boolean;
  onChanged: () => Promise<void>;
  lang: Lang;
  dict: Dict;
}

type OptSubTab = "startup" | "tweaks" | "debloat" | "uninstall" | "winget";
type AppxFilter = "all" | AppxCategory;
type ScopeFilter = "all" | ProgramScope;

export function OptimizerView({
  isElevated,
  isDirectElevated,
  onChanged,
  lang,
  dict,
}: OptimizerViewProps) {
  const [subTab, setSubTab] = useState<OptSubTab>("startup");
  const [error, setError] = useState<string | null>(null);

  // Startup
  const [startups, setStartups] = useState<StartupItem[]>([]);
  const [startupLoaded, setStartupLoaded] = useState(false);
  const [startupSearch, setStartupSearch] = useState("");

  // Tweaks, Services & DNS
  const [tweaks, setTweaks] = useState<TweakItem[]>([]);
  const [services, setServices] = useState<ServiceItem[]>([]);
  const [tweaksLoaded, setTweaksLoaded] = useState(false);
  const [servicesExpanded, setServicesExpanded] = useState(false);
  const [dnsPreset, setDnsPreset] = useState<DnsPreset>("dhcp");

  // Debloater
  const [appx, setAppx] = useState<AppxPackageItem[]>([]);
  const [appxLoaded, setAppxLoaded] = useState(false);
  const [appxFilter, setAppxFilter] = useState<AppxFilter>("all");
  const [appxSearch, setAppxSearch] = useState("");
  const [selectedAppx, setSelectedAppx] = useState<Set<string>>(new Set());
  const [confirmDebloat, setConfirmDebloat] = useState(false);

  // Winget
  const [upgrades, setUpgrades] = useState<WingetUpgradeItem[]>([]);
  const [wingetLoaded, setWingetLoaded] = useState(false);

  // Deep Uninstaller & Leftover Scanner
  const [programs, setPrograms] = useState<InstalledProgram[]>([]);
  const [programsLoaded, setProgramsLoaded] = useState(false);
  const [programSearch, setProgramSearch] = useState("");
  const [scopeFilter, setScopeFilter] = useState<ScopeFilter>("all");
  const [uninstallTarget, setUninstallTarget] = useState<InstalledProgram | null>(null);
  const [leftoverTarget, setLeftoverTarget] = useState<InstalledProgram | null>(null);
  const [leftovers, setLeftovers] = useState<LeftoverItem[]>([]);
  const [selectedLeftovers, setSelectedLeftovers] = useState<Set<string>>(new Set());
  const [confirmLeftoversOpen, setConfirmLeftoversOpen] = useState(false);
  const [failedWingetIds, setFailedWingetIds] = useState<Set<string>>(new Set());
  const [wingetProgress, setWingetProgress] = useState<{
    title: string;
    detail?: string;
    current?: number;
    total?: number;
  } | null>(null);
  const [debloatProgress, setDebloatProgress] = useState<{
    current: number;
    total: number;
    detail?: string;
  } | null>(null);

  const [busyKey, setBusyKey] = useState<string | null>(null);
  const { pushToast } = useToast();

  // Toast with 1-click Undo referencing the newest reversible history entry
  const notifyUndoable = useCallback(
    async (title: string, reload: () => Promise<void>) => {
      try {
        const hist = await api.getHistory();
        const latest = hist[0];
        if (latest && latest.reversible && !latest.reverted) {
          pushToast({
            title,
            tone: "success",
            action: {
              label: dict.undoBtn,
              onClick: async () => {
                await api.undoHistoryEntry(latest.id);
                await Promise.all([reload(), onChanged()]);
                pushToast({ title: dict.undoneToast, tone: "info" });
              },
            },
          });
          return;
        }
      } catch {
        // Fallback to plain toast
      }
      pushToast({ title, tone: "success" });
    },
    [dict.undoBtn, dict.undoneToast, onChanged, pushToast]
  );

  const loadStartup = useCallback(async () => {
    setBusyKey("startup_load");
    try {
      setStartups(await api.getStartupItems());
      setStartupLoaded(true);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusyKey(null);
    }
  }, []);

  const loadTweaksAndServices = useCallback(async () => {
    setBusyKey("tweaks_load");
    try {
      const [tw, sv, dns] = await Promise.all([
        api.getTweaks(),
        api.getServices(),
        api.getDnsPreset(),
      ]);
      setTweaks(tw);
      setServices(sv);
      setDnsPreset(dns);
      setTweaksLoaded(true);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusyKey(null);
    }
  }, []);

  const loadAppx = useCallback(async () => {
    setBusyKey("debloat_load");
    try {
      setAppx(await api.getAppxPackages());
      setAppxLoaded(true);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusyKey(null);
    }
  }, []);

  const loadWinget = useCallback(async () => {
    setBusyKey("winget_scan");
    setError(null);
    try {
      setUpgrades(await api.listWingetUpgrades());
      setWingetLoaded(true);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusyKey(null);
    }
  }, []);

  const loadPrograms = useCallback(async () => {
    setBusyKey("programs_load");
    setError(null);
    try {
      setPrograms(await api.listInstalledPrograms());
      setProgramsLoaded(true);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusyKey(null);
    }
  }, []);

  useEffect(() => {
    if (subTab === "startup" && !startupLoaded) loadStartup();
    else if (subTab === "tweaks" && !tweaksLoaded) loadTweaksAndServices();
    else if (subTab === "debloat" && !appxLoaded) loadAppx();
    else if (subTab === "uninstall" && !programsLoaded) loadPrograms();
    else if (subTab === "winget" && !wingetLoaded) loadWinget();
  }, [
    subTab,
    startupLoaded,
    tweaksLoaded,
    appxLoaded,
    programsLoaded,
    wingetLoaded,
    loadStartup,
    loadTweaksAndServices,
    loadAppx,
    loadPrograms,
    loadWinget,
  ]);

  const handleToggleStartup = async (item: StartupItem, next: boolean) => {
    setBusyKey(item.id);
    setError(null);
    try {
      await api.toggleStartupItem(item.id, next);
      await Promise.all([loadStartup(), onChanged()]);
      await notifyUndoable(`${item.name}: ${next ? dict.optEnabledLabel : dict.optSvcDisabled}`, loadStartup);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusyKey(null);
    }
  };

  const handleToggleTweak = async (tweak: TweakItem, next: boolean) => {
    setBusyKey(tweak.id);
    setError(null);
    try {
      await api.toggleTweak(tweak.id, next);
      await Promise.all([loadTweaksAndServices(), onChanged()]);
      const name = lang === "hu" ? tweak.nameHu : tweak.nameEn;
      await notifyUndoable(name, loadTweaksAndServices);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusyKey(null);
    }
  };

  const handleApplyProfile = async (profile: ServiceProfile) => {
    setBusyKey(`profile:${profile}`);
    setError(null);
    try {
      const changed = await api.applyServiceProfile(profile);
      await Promise.all([loadTweaksAndServices(), onChanged()]);
      if (changed > 0) {
        const label =
          profile === "default"
            ? dict.optProfileDefault
            : profile === "recommended"
            ? dict.optProfileRecommended
            : dict.optProfileGaming;
        await notifyUndoable(
          `${dict.optProfileAppliedMsg} ${label} (${changed})`,
          loadTweaksAndServices
        );
      } else {
        pushToast({ title: dict.optProfileNoChanges, tone: "info" });
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setBusyKey(null);
    }
  };

  const handleServiceChange = async (name: string, startType: ServiceStartType) => {
    setBusyKey(`svc:${name}`);
    setError(null);
    try {
      await api.setServiceStartType(name, startType);
      await Promise.all([loadTweaksAndServices(), onChanged()]);
      await notifyUndoable(`${name} (${startType})`, loadTweaksAndServices);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusyKey(null);
    }
  };

  const handleSetDns = async (preset: DnsPreset) => {
    setBusyKey(`dns:${preset}`);
    setError(null);
    try {
      await api.setDnsPreset(preset);
      setDnsPreset(preset);
      await onChanged();
      await notifyUndoable(`DNS: ${preset.toUpperCase()}`, loadTweaksAndServices);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusyKey(null);
    }
  };

  const handleFlushDns = async () => {
    setBusyKey("dns:flush");
    setError(null);
    try {
      await api.flushDns();
      await onChanged();
      pushToast({ title: dict.optDnsFlushedMsg, tone: "success" });
    } catch (e) {
      setError(String(e));
    } finally {
      setBusyKey(null);
    }
  };

  const handleRemoveAppx = async () => {
    const names = Array.from(selectedAppx);
    if (names.length === 0) return;
    setBusyKey("debloat_exec");
    setError(null);
    let removedCount = 0;
    const failures: string[] = [];
    try {
      for (let i = 0; i < names.length; i++) {
        const pkgName = names[i];
        setDebloatProgress({
          current: i + 1,
          total: names.length,
          detail: pkgName,
        });
        try {
          const removed = await api.removeAppxPackages([pkgName]);
          removedCount += removed.length;
        } catch (e) {
          failures.push(`${pkgName}: ${String(e)}`);
        }
      }
      setSelectedAppx(new Set());
      setConfirmDebloat(false);
      if (failures.length > 0) setError(failures.join(" · "));
      await Promise.all([loadAppx(), onChanged()]);
      if (removedCount > 0) {
        pushToast({
          title: `${dict.optDebloatDone} ${removedCount}`,
          tone: "success",
        });
      }
    } catch (e) {
      setError(String(e));
      setConfirmDebloat(false);
    } finally {
      setDebloatProgress(null);
      setBusyKey(null);
    }
  };

  const handleUpgradeWinget = async (ids: string[], interactive = false) => {
    if (ids.length === 0) return;
    setBusyKey(
      interactive
        ? `wgi:${ids[0]}`
        : ids.length === 1
        ? `wg:${ids[0]}`
        : "wg:all"
    );
    setError(null);

    const nameFor = (id: string) =>
      upgrades.find((u) => u.id === id)?.name ?? id;

    const extractFailedIds = (failedList: string[]) => {
      const next = new Set<string>();
      for (const entry of failedList) {
        const id = entry.split(":")[0]?.trim();
        if (id) next.add(id);
      }
      return next;
    };

    try {
      if (interactive) {
        setWingetProgress({
          title: dict.progressWingetInteractive,
          detail: nameFor(ids[0]),
        });
        const res = await api.upgradeWingetPackages(ids, true);
        if (res.failed.length > 0) {
          setFailedWingetIds((prev) => {
            const next = new Set(prev);
            extractFailedIds(res.failed).forEach((id) => next.add(id));
            return next;
          });
          setError(res.failed.join(" · "));
        }
        if (res.updatedIds.length > 0) {
          setFailedWingetIds((prev) => {
            const next = new Set(prev);
            res.updatedIds.forEach((id) => next.delete(id));
            return next;
          });
          pushToast({
            title: `${dict.optWingetInteractiveToast} ${res.updatedIds.length}`,
            tone: "success",
          });
        }
      } else if (ids.length > 1 && isDirectElevated) {
        // Already elevated or mock mode: loop item-by-item for genuine determinate progress
        const allUpdated: string[] = [];
        const allFailed: string[] = [];
        for (let i = 0; i < ids.length; i++) {
          const id = ids[i];
          const appName = nameFor(id);
          setWingetProgress({
            title: dict.progressWingetItem(i + 1, ids.length, appName),
            detail: id,
            current: i + 1,
            total: ids.length,
          });
          try {
            const res = await api.upgradeWingetPackages([id], false);
            allUpdated.push(...res.updatedIds);
            allFailed.push(...res.failed);
          } catch (e) {
            allFailed.push(`${id}: ${String(e)}`);
          }
        }
        if (allFailed.length > 0) {
          setFailedWingetIds(extractFailedIds(allFailed));
          setError(`${allFailed.join(" · ")} | ${dict.optWingetFailedHint}`);
        } else {
          setFailedWingetIds(new Set());
        }
        if (allUpdated.length > 0) {
          pushToast({
            title: `${dict.optWingetUpdatedMsg} ${allUpdated.length}`,
            tone: "success",
          });
        }
      } else {
        // Non-elevated GUI: send ONE elevated batch to ws-helper (single UAC prompt!)
        setWingetProgress({
          title: dict.progressWingetUpgrade,
          detail: ids.length === 1 ? nameFor(ids[0]) : `${ids.length}`,
        });
        const res = await api.upgradeWingetPackages(ids, false);
        if (res.failed.length > 0) {
          setFailedWingetIds((prev) => {
            const next = new Set(prev);
            extractFailedIds(res.failed).forEach((id) => next.add(id));
            return next;
          });
          setError(`${res.failed.join(" · ")} | ${dict.optWingetFailedHint}`);
        }
        if (res.updatedIds.length > 0) {
          setFailedWingetIds((prev) => {
            const next = new Set(prev);
            res.updatedIds.forEach((id) => next.delete(id));
            return next;
          });
          pushToast({
            title: `${dict.optWingetUpdatedMsg} ${res.updatedIds.length}`,
            tone: "success",
          });
        }
      }
      setUpgrades(await api.listWingetUpgrades());
      await onChanged();
    } catch (e) {
      setError(String(e));
    } finally {
      setWingetProgress(null);
      setBusyKey(null);
    }
  };

  const handleScanLeftovers = useCallback(
    async (prog: InstalledProgram) => {
      setLeftoverTarget(prog);
      setLeftovers([]);
      setSelectedLeftovers(new Set());
      setBusyKey("leftover_scan");
      setError(null);
      try {
        const items = await api.scanProgramLeftovers(
          prog.displayName,
          prog.publisher,
          prog.installLocation
        );
        setLeftovers(items);
        setSelectedLeftovers(new Set(items.map((i) => i.path)));
      } catch (e) {
        setLeftoverTarget(null);
        setError(String(e));
      } finally {
        setBusyKey(null);
      }
    },
    []
  );

  const handleUninstallProgram = async () => {
    if (!uninstallTarget) return;
    const target = uninstallTarget;
    setBusyKey("program_uninstall");
    setError(null);
    try {
      const msg = await api.uninstallProgram(target.id, false);
      setUninstallTarget(null);
      const rebootNeeded = msg.includes("WS_UNINST_REBOOT_REQUIRED");
      pushToast({
        title: `${rebootNeeded ? dict.optUninstRebootToast : dict.optUninstDoneToast}: ${target.displayName}`,
        tone: rebootNeeded ? "info" : "success",
      });
      await Promise.all([loadPrograms(), onChanged()]);
      await handleScanLeftovers(target);
    } catch (e) {
      setError(formatUninstallerError(e, dict));
      setUninstallTarget(null);
    } finally {
      setBusyKey(null);
    }
  };

  const handleRemoveLeftovers = async () => {
    const paths = Array.from(selectedLeftovers);
    if (paths.length === 0) return;
    setBusyKey("leftover_clean");
    setError(null);
    try {
      const res = await api.removeProgramLeftovers(paths);
      setConfirmLeftoversOpen(false);
      setLeftovers([]);
      setSelectedLeftovers(new Set());
      setLeftoverTarget(null);
      pushToast({
        title: `${dict.optLeftoverCleanedToast}: ${formatBytes(res.freedBytes)}`,
        tone: "success",
      });
      await onChanged();
    } catch (e) {
      setError(String(e));
      setConfirmLeftoversOpen(false);
    } finally {
      setBusyKey(null);
    }
  };

  const filteredPrograms = useMemo(() => {
    const q = programSearch.trim().toLowerCase();
    return programs.filter((p) => {
      if (scopeFilter !== "all" && p.scope !== scopeFilter) return false;
      if (!q) return true;
      return (
        p.displayName.toLowerCase().includes(q) ||
        p.publisher.toLowerCase().includes(q)
      );
    });
  }, [programs, scopeFilter, programSearch]);

  const filteredStartups = useMemo(() => {
    const q = startupSearch.trim().toLowerCase();
    return startups.filter(
      (i) =>
        !q ||
        i.name.toLowerCase().includes(q) ||
        i.command.toLowerCase().includes(q)
    );
  }, [startups, startupSearch]);

  const startupStats = useMemo(
    () => ({
      total: startups.length,
      enabled: startups.filter((i) => i.enabled).length,
      high: startups.filter((i) => i.enabled && i.impact === "high").length,
    }),
    [startups]
  );

  const groupedTweaks = useMemo(() => {
    const groups: Record<TweakCategory, TweakItem[]> = {
      privacy: [],
      performance: [],
      uiAndShell: [],
    };
    for (const tw of tweaks) {
      groups[tw.category].push(tw);
    }
    return groups;
  }, [tweaks]);

  const filteredAppx = useMemo(() => {
    const q = appxSearch.trim().toLowerCase();
    return appx.filter((p) => {
      if (appxFilter !== "all" && p.category !== appxFilter) return false;
      if (!q) return true;
      return (
        p.displayName.toLowerCase().includes(q) ||
        p.packageName.toLowerCase().includes(q)
      );
    });
  }, [appx, appxFilter, appxSearch]);

  return (
    <div className="mx-auto max-w-[1080px] space-y-5 pb-6">
      <PageHeader title={dict.optTitle} subtitle={dict.optSubtitle} />

      <div className="flex items-center">
        <SegmentedControl<OptSubTab>
          mode="tablist"
          idPrefix="opt"
          floating
          ariaLabel={dict.optTitle}
          value={subTab}
          onChange={(next) => {
            setSubTab(next);
            setError(null);
          }}
          options={[
            {
              id: "startup",
              label: dict.optTabStartup,
              icon: Rocket,
              count: startupLoaded ? startupStats.enabled : undefined,
            },
            { id: "tweaks", label: dict.optTabTweaks, icon: SlidersHorizontal },
            {
              id: "debloat",
              label: dict.optTabDebloat,
              icon: Package,
              count: appxLoaded
                ? appx.filter((p) => !p.protected).length
                : undefined,
            },
            {
              id: "uninstall",
              label: dict.optTabUninstall,
              icon: Trash,
              count: programsLoaded ? programs.length : undefined,
            },
            {
              id: "winget",
              label: dict.optTabWinget,
              icon: DownloadSimple,
              count: wingetLoaded ? upgrades.length : undefined,
            },
          ]}
        />
      </div>

      {!isElevated && (
        <InlineBanner
          tone="warning"
          title={dict.uacNoticeTitle}
          body={dict.uacNoticeBody}
        />
      )}

      {error && (
        <InlineBanner
          tone="error"
          body={error}
          onDismiss={() => setError(null)}
          dismissLabel={dict.close}
        />
      )}

      {/* STARTUP TAB */}
      {subTab === "startup" && (
        <div
          role="tabpanel"
          id="opt-panel-startup"
          aria-labelledby="opt-tab-startup"
          className="space-y-4"
        >
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
            <div className="glass-panel rounded-[var(--ws-radius-card)] px-4 py-3.5">
              <div className="text-[12px] font-medium text-[var(--ws-ink-muted)]">
                {dict.optTotalLabel}
              </div>
              <div className="tabular-nums mt-1 text-[22px] font-bold text-[var(--ws-ink)]">
                {startupLoaded ? startupStats.total : "--"}
              </div>
            </div>
            <div className="glass-panel rounded-[var(--ws-radius-card)] px-4 py-3.5">
              <div className="text-[12px] font-medium text-[var(--ws-ink-muted)]">
                {dict.optEnabledLabel}
              </div>
              <div className="tabular-nums mt-1 text-[22px] font-bold text-[var(--ws-ink)]">
                {startupLoaded ? startupStats.enabled : "--"}
              </div>
            </div>
            <div className="glass-panel rounded-[var(--ws-radius-card)] px-4 py-3.5">
              <div className="text-[12px] font-medium text-[var(--ws-ink-muted)]">
                {dict.optHighImpactLabel}
              </div>
              <div
                className={`tabular-nums mt-1 text-[22px] font-bold ${
                  startupStats.high >= 3
                    ? "text-[var(--ws-red-text)]"
                    : "text-[var(--ws-ink)]"
                }`}
              >
                {startupLoaded ? startupStats.high : "--"}
              </div>
            </div>
          </div>

          <div className="flex items-center gap-2.5">
            <SearchInput
              value={startupSearch}
              onChange={setStartupSearch}
              placeholder={dict.optSearchPlaceholder}
              ariaLabel={`${dict.optTabStartup}: ${dict.optSearchPlaceholder}`}
              clearLabel={dict.clearLabel}
              className="flex-1"
            />
            <button
              type="button"
              onClick={loadStartup}
              disabled={busyKey === "startup_load"}
              className="btn-ghost inline-flex items-center gap-1.5 px-3.5 py-2 text-[12.5px] font-semibold"
            >
              <ArrowsClockwise
                size={14}
                aria-hidden="true"
                className={busyKey === "startup_load" ? "motion-safe:animate-spin" : ""}
              />
              {dict.optRefreshBtn}
            </button>
          </div>

          {startupLoaded && busyKey === "startup_load" && (
            <LoadingActivityBar
              variant="panel"
              tone="obsidian"
              title={dict.progressStartupLoad}
            />
          )}

          {!startupLoaded && busyKey === "startup_load" ? (
            <SkeletonList
              count={5}
              activity={{ title: dict.progressStartupLoad, tone: "obsidian" }}
            />
          ) : filteredStartups.length === 0 ? (
            <EmptyState icon={Rocket} title={dict.optNoStartup} />
          ) : (
            <div className="glass-panel overflow-hidden rounded-[var(--ws-radius-card)] divide-y divide-[var(--ws-glass-border)]">
              {filteredStartups.map((item) => (
                <div
                  key={item.id}
                  className="flex items-center justify-between gap-4 px-5 py-3.5 transition-colors hover:bg-[var(--ws-row-hover)]"
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="truncate text-[13.5px] font-semibold text-[var(--ws-ink)]">
                        {item.name}
                      </span>
                      <span
                        className={`rounded-[6px] px-1.5 py-0.5 text-[10.5px] font-semibold ${
                          item.impact === "high"
                            ? "bg-[var(--ws-red-soft)] text-[var(--ws-red-text)]"
                            : "bg-[var(--ws-pill-bg)] text-[var(--ws-ink-secondary)]"
                        }`}
                      >
                        {item.impact === "high"
                          ? dict.optImpactHigh
                          : item.impact === "medium"
                          ? dict.optImpactMedium
                          : dict.optImpactLow}
                      </span>
                      <span className="rounded-[6px] bg-[var(--ws-pill-bg)] px-1.5 py-0.5 font-mono text-[10.5px] text-[var(--ws-ink-muted)]">
                        {item.location}
                      </span>
                      {item.requiresAdmin && (
                        <span className="inline-flex items-center gap-1 rounded-[6px] bg-[var(--ws-pill-bg)] px-1.5 py-0.5 text-[10.5px] font-semibold text-[var(--ws-ink-muted)]">
                          <Lock size={11} aria-hidden="true" />
                          {dict.adminRequired}
                        </span>
                      )}
                    </div>
                    <div className="mt-0.5 truncate font-mono text-[11px] text-[var(--ws-ink-muted)]">
                      {item.command}
                    </div>
                  </div>
                  <GlassSwitch
                    checked={item.enabled}
                    label={item.name}
                    disabled={busyKey === item.id || (item.requiresAdmin && !isElevated)}
                    onChange={(next) => handleToggleStartup(item, next)}
                  />
                </div>
              ))}
            </div>
          )}
        </div>
      )}

      {/* TWEAKS & SERVICES TAB */}
      {subTab === "tweaks" && (
        <div
          role="tabpanel"
          id="opt-panel-tweaks"
          aria-labelledby="opt-tab-tweaks"
        >
        {!tweaksLoaded && busyKey === "tweaks_load" ? (
          <SkeletonList
            count={6}
            activity={{ title: dict.progressTweaksLoad, tone: "obsidian" }}
          />
        ) : (
          <div className="space-y-4">
            {busyKey?.startsWith("profile:") && (
              <LoadingActivityBar
                variant="panel"
                tone="crimson"
                title={dict.progressProfileApply}
              />
            )}
            {busyKey?.startsWith("dns:") && (
              <LoadingActivityBar
                variant="panel"
                tone="crimson"
                title={dict.progressDnsApply}
              />
            )}
            <section className="glass-panel space-y-4 rounded-[var(--ws-radius-card)] p-5">
              <div>
                <h2 className="text-[15px] font-semibold text-[var(--ws-ink)]">
                  {dict.optServiceProfilesTitle}
                </h2>
                <p className="mt-0.5 text-[12.5px] text-[var(--ws-ink-muted)]">
                  {dict.optServiceProfilesDesc}
                </p>
              </div>

              <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
                {(
                  [
                    {
                      id: "default" as ServiceProfile,
                      title: dict.optProfileDefault,
                      desc: dict.optProfileDefaultDesc,
                    },
                    {
                      id: "recommended" as ServiceProfile,
                      title: dict.optProfileRecommended,
                      desc: dict.optProfileRecommendedDesc,
                    },
                    {
                      id: "gaming" as ServiceProfile,
                      title: dict.optProfileGaming,
                      desc: dict.optProfileGamingDesc,
                    },
                  ]
                ).map((p) => (
                  <button
                    key={p.id}
                    type="button"
                    disabled={!isElevated || busyKey !== null}
                    aria-busy={busyKey === `profile:${p.id}`}
                    onClick={() => handleApplyProfile(p.id)}
                    className={`glass-subtle flex flex-col items-start rounded-[14px] p-4 text-left transition hover:border-[var(--ws-input-border)] disabled:opacity-50 ${
                      p.id === "recommended"
                        ? "border-[var(--ws-input-border)]"
                        : ""
                    }`}
                  >
                    <div className="flex w-full items-center justify-between gap-2">
                      <span className="text-[13.5px] font-semibold text-[var(--ws-ink)]">
                        {p.title}
                      </span>
                      {p.id === "recommended" && (
                        <span className="rounded-[6px] bg-[var(--ws-active-bg)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--ws-active-ink)]">
                          {dict.selectRecommended}
                        </span>
                      )}
                    </div>
                    <span className="mt-1.5 text-[12px] leading-snug text-[var(--ws-ink-muted)]">
                      {p.desc}
                    </span>
                  </button>
                ))}
              </div>

              <div>
                <button
                  type="button"
                  aria-expanded={servicesExpanded}
                  onClick={() => setServicesExpanded((v) => !v)}
                  className="inline-flex items-center gap-1.5 rounded-[8px] text-[12.5px] font-semibold text-[var(--ws-ink-secondary)] hover:text-[var(--ws-ink)]"
                >
                  {servicesExpanded ? (
                    <CaretDown size={14} aria-hidden="true" />
                  ) : (
                    <CaretRight size={14} aria-hidden="true" />
                  )}
                  {dict.optServicesListToggle} ({services.length})
                </button>

                {servicesExpanded && (
                  <div className="mt-3 overflow-hidden rounded-[14px] border border-[var(--ws-glass-border)] divide-y divide-[var(--ws-glass-border)]">
                    {services.map((svc) => (
                      <div
                        key={svc.name}
                        className="flex flex-wrap items-center justify-between gap-3 bg-[var(--ws-subtle-bg)] px-4 py-3"
                      >
                        <div className="min-w-0 flex-1">
                          <div className="flex flex-wrap items-center gap-2">
                            <span className="font-mono text-[12.5px] font-bold text-[var(--ws-ink)]">
                              {svc.name}
                            </span>
                            <span className="rounded-[6px] bg-[var(--ws-pill-bg)] px-1.5 py-0.5 text-[10.5px] font-semibold text-[var(--ws-ink-muted)]">
                              {svc.running ? dict.optSvcRunning : dict.optSvcStopped}
                            </span>
                          </div>
                          <div className="mt-0.5 text-[12px] text-[var(--ws-ink-muted)]">
                            {lang === "hu" ? svc.descriptionHu : svc.descriptionEn}
                          </div>
                          {(lang === "hu" ? svc.noteHu : svc.noteEn) && (
                            <div className="mt-0.5 text-[11.5px] font-medium text-[var(--ws-red-text)]">
                              {lang === "hu" ? svc.noteHu : svc.noteEn}
                            </div>
                          )}
                        </div>
                        <select
                          value={svc.startType}
                          aria-label={`${svc.name} ${dict.optSvcStartupLabel}`}
                          disabled={!isElevated || busyKey === `svc:${svc.name}`}
                          onChange={(e) =>
                            handleServiceChange(
                              svc.name,
                              e.target.value as ServiceStartType
                            )
                          }
                          className="ws-input px-2.5 py-1.5 text-[12px] font-semibold"
                        >
                          <option value="automatic">{dict.optSvcAuto}</option>
                          <option value="manual">{dict.optSvcManual}</option>
                          <option value="disabled">{dict.optSvcDisabled}</option>
                        </select>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </section>

            {/* Network & DNS */}
            <section className="glass-panel flex flex-wrap items-center justify-between gap-4 rounded-[var(--ws-radius-card)] p-5">
              <div className="min-w-0">
                <h2 className="flex items-center gap-2 text-[14.5px] font-semibold text-[var(--ws-ink)]">
                  <Globe size={17} weight="duotone" aria-hidden="true" />
                  {dict.optDnsTitle}
                </h2>
                <p className="mt-0.5 text-[12.5px] text-[var(--ws-ink-muted)]">
                  {dict.optDnsDesc}
                </p>
              </div>
              <div className="flex flex-wrap items-center gap-2">
                <SegmentedControl<DnsPreset>
                  mode="radiogroup"
                  ariaLabel={dict.optDnsTitle}
                  value={dnsPreset}
                  disabled={!isElevated || busyKey !== null}
                  onChange={handleSetDns}
                  options={[
                    { id: "dhcp", label: dict.optDnsDhcp },
                    { id: "cloudflare", label: "Cloudflare" },
                    { id: "quad9", label: "Quad9" },
                    { id: "google", label: "Google" },
                  ]}
                />
                <button
                  type="button"
                  onClick={handleFlushDns}
                  disabled={busyKey === "dns:flush"}
                  className="btn-ghost px-3 py-2 text-[12px] font-semibold"
                >
                  {dict.optDnsFlushBtn}
                </button>
              </div>
            </section>

            {/* Tweaks */}
            {(
              [
                { cat: "privacy" as TweakCategory, label: dict.optCatPrivacy },
                { cat: "performance" as TweakCategory, label: dict.optCatPerformance },
                { cat: "uiAndShell" as TweakCategory, label: dict.optCatUi },
              ]
            ).map(({ cat, label }) => {
              const list = groupedTweaks[cat];
              if (!list.length) return null;
              return (
                <section
                  key={cat}
                  className="glass-panel overflow-hidden rounded-[var(--ws-radius-card)]"
                >
                  <h2 className="border-b border-[var(--ws-glass-border)] px-5 py-3 text-[13px] font-semibold text-[var(--ws-ink)]">
                    {label}
                  </h2>
                  <div className="divide-y divide-[var(--ws-glass-border)]">
                    {list.map((tw) => {
                      const title = lang === "hu" ? tw.nameHu : tw.nameEn;
                      return (
                        <div
                          key={tw.id}
                          className="flex items-center justify-between gap-4 px-5 py-3.5"
                        >
                          <div className="min-w-0 flex-1">
                            <div className="flex flex-wrap items-center gap-2">
                              <span className="text-[13.5px] font-semibold text-[var(--ws-ink)]">
                                {title}
                              </span>
                              <span
                                className={`rounded-[6px] px-1.5 py-0.5 text-[10.5px] font-semibold ${
                                  tw.risk === "moderate"
                                    ? "bg-[var(--ws-red-soft)] text-[var(--ws-red-text)]"
                                    : "bg-[var(--ws-pill-bg)] text-[var(--ws-ink-secondary)]"
                                }`}
                              >
                                {tw.risk === "moderate"
                                  ? dict.riskModerate
                                  : dict.riskSafe}
                              </span>
                              {tw.requiresAdmin && (
                                <span className="inline-flex items-center gap-1 rounded-[6px] bg-[var(--ws-pill-bg)] px-1.5 py-0.5 text-[10.5px] font-semibold text-[var(--ws-ink-muted)]">
                                  <Lock size={11} aria-hidden="true" />
                                  {dict.adminRequired}
                                </span>
                              )}
                            </div>
                            <div className="mt-0.5 text-[12px] text-[var(--ws-ink-muted)]">
                              {lang === "hu" ? tw.descriptionHu : tw.descriptionEn}
                            </div>
                          </div>
                          <GlassSwitch
                            checked={tw.applied}
                            label={title}
                            disabled={
                              busyKey === tw.id || (tw.requiresAdmin && !isElevated)
                            }
                            onChange={(next) => handleToggleTweak(tw, next)}
                          />
                        </div>
                      );
                    })}
                  </div>
                </section>
              );
            })}
          </div>
        )}
        </div>
      )}

      {/* DEBLOATER TAB */}
      {subTab === "debloat" && (
        <div
          role="tabpanel"
          id="opt-panel-debloat"
          aria-labelledby="opt-tab-debloat"
          className="space-y-4"
        >
          <div className="flex flex-wrap items-center justify-between gap-3">
            <SegmentedControl<AppxFilter>
              mode="radiogroup"
              ariaLabel={dict.optTabDebloat}
              value={appxFilter}
              onChange={setAppxFilter}
              options={[
                { id: "all", label: dict.optFilterAll },
                { id: "bloatware", label: dict.optFilterBloat },
                { id: "optional", label: dict.optFilterOptional },
                { id: "protected", label: dict.optFilterProtected },
              ]}
            />

            <div className="flex items-center gap-2">
              <SearchInput
                value={appxSearch}
                onChange={setAppxSearch}
                placeholder={dict.optSearchPlaceholder}
                ariaLabel={`${dict.optTabDebloat}: ${dict.optSearchPlaceholder}`}
                clearLabel={dict.clearLabel}
                className="w-48"
              />
              <button
                type="button"
                disabled={selectedAppx.size === 0 || busyKey === "debloat_exec"}
                aria-busy={busyKey === "debloat_exec"}
                onClick={() => setConfirmDebloat(true)}
                className="btn-red inline-flex items-center gap-1.5 px-3.5 py-2 text-[12.5px] font-semibold"
              >
                <Trash size={14} aria-hidden="true" />
                {dict.optRemoveSelectedBtn} ({selectedAppx.size})
              </button>
            </div>
          </div>

          {!appxLoaded && busyKey === "debloat_load" ? (
            <SkeletonList
              count={6}
              activity={{
                title: dict.progressAppxLoad,
                longWaitHint: dict.progressAppxLoadHint,
                tone: "obsidian",
              }}
            />
          ) : filteredAppx.length === 0 ? (
            <EmptyState icon={Package} title={dict.optNoDebloatMatches} />
          ) : (
            <div className="glass-panel overflow-hidden rounded-[var(--ws-radius-card)] divide-y divide-[var(--ws-glass-border)]">
              {filteredAppx.map((pkg) => {
                const checked = selectedAppx.has(pkg.packageName);
                return (
                  <label
                    key={pkg.packageName}
                    className={`flex items-center justify-between gap-4 px-5 py-3.5 ${
                      pkg.protected
                        ? "opacity-75"
                        : "cursor-pointer transition-colors hover:bg-[var(--ws-row-hover)]"
                    }`}
                  >
                    <div className="flex min-w-0 items-center gap-3.5">
                      <input
                        type="checkbox"
                        className="ws-check"
                        checked={checked && !pkg.protected}
                        disabled={pkg.protected}
                        onChange={() => {
                          setSelectedAppx((prev) => {
                            const next = new Set(prev);
                            if (next.has(pkg.packageName))
                              next.delete(pkg.packageName);
                            else next.add(pkg.packageName);
                            return next;
                          });
                        }}
                      />
                      <div className="min-w-0">
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="text-[13.5px] font-semibold text-[var(--ws-ink)]">
                            {pkg.displayName}
                          </span>
                          {pkg.protected ? (
                            <span className="inline-flex items-center gap-1 rounded-[6px] bg-[var(--ws-active-bg)] px-1.5 py-0.5 text-[10.5px] font-semibold text-[var(--ws-active-ink)]">
                              <Shield size={11} aria-hidden="true" />
                              {dict.optProtectedBadge}
                            </span>
                          ) : pkg.category === "bloatware" ? (
                            <span className="rounded-[6px] bg-[var(--ws-red-soft)] px-1.5 py-0.5 text-[10.5px] font-semibold text-[var(--ws-red-text)]">
                              {dict.optFilterBloat}
                            </span>
                          ) : (
                            <span className="rounded-[6px] bg-[var(--ws-pill-bg)] px-1.5 py-0.5 text-[10.5px] font-semibold text-[var(--ws-ink-secondary)]">
                              {dict.optFilterOptional}
                            </span>
                          )}
                        </div>
                        <div className="mt-0.5 truncate text-[12px] text-[var(--ws-ink-muted)]">
                          {lang === "hu" ? pkg.descriptionHu : pkg.descriptionEn} ·{" "}
                          <span className="font-mono text-[11px]">
                            {pkg.packageName}
                          </span>
                        </div>
                      </div>
                    </div>
                    <span className="tabular-nums shrink-0 font-mono text-[11px] text-[var(--ws-ink-muted)]">
                      {pkg.version}
                    </span>
                  </label>
                );
              })}
            </div>
          )}
        </div>
      )}

      {/* DEEP UNINSTALLER TAB */}
      {subTab === "uninstall" && (
        <div
          role="tabpanel"
          id="opt-panel-uninstall"
          aria-labelledby="opt-tab-uninstall"
          className="space-y-4"
        >
          <div className="flex flex-wrap items-center justify-between gap-3">
            <SegmentedControl<ScopeFilter>
              mode="radiogroup"
              ariaLabel={dict.optTabUninstall}
              value={scopeFilter}
              onChange={setScopeFilter}
              options={[
                { id: "all", label: dict.optFilterAll },
                { id: "machine", label: dict.optScopeMachine },
                { id: "user", label: dict.optScopeUser },
              ]}
            />
            <div className="flex items-center gap-2">
              <SearchInput
                value={programSearch}
                onChange={setProgramSearch}
                placeholder={dict.optSearchPlaceholder}
                ariaLabel={`${dict.optTabUninstall}: ${dict.optSearchPlaceholder}`}
                clearLabel={dict.clearLabel}
                className="w-52"
              />
              <button
                type="button"
                onClick={loadPrograms}
                disabled={busyKey === "programs_load"}
                aria-busy={busyKey === "programs_load"}
                aria-label={dict.optRefreshBtn}
                title={dict.optRefreshBtn}
                className="btn-ghost flex h-9 w-9 items-center justify-center p-0"
              >
                <ArrowsClockwise
                  size={15}
                  aria-hidden="true"
                  className={busyKey === "programs_load" ? "motion-safe:animate-spin" : ""}
                />
              </button>
            </div>
          </div>

          {busyKey === "leftover_scan" && (
            <LoadingActivityBar
              variant="panel"
              tone="obsidian"
              title={dict.optLeftoverScanningLabel}
              detail={leftoverTarget?.displayName}
            />
          )}

          {leftoverTarget && busyKey !== "leftover_scan" && (
            <section className="glass-panel space-y-3 rounded-[var(--ws-radius-card)] p-5">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                  <h2 className="text-[14px] font-semibold text-[var(--ws-ink)]">
                    {dict.optLeftoverTitle}: {leftoverTarget.displayName}
                  </h2>
                  <p className="mt-0.5 text-[12px] text-[var(--ws-ink-muted)]">
                    {leftovers.length === 0
                      ? dict.optLeftoverNone
                      : dict.optLeftoverHint}
                  </p>
                </div>
                <div className="flex items-center gap-2">
                  {leftovers.length > 0 && (
                    <button
                      type="button"
                      disabled={selectedLeftovers.size === 0 || busyKey !== null}
                      onClick={() => setConfirmLeftoversOpen(true)}
                      className="btn-red inline-flex items-center gap-1.5 px-3.5 py-1.5 text-[12px] font-semibold"
                    >
                      <Trash size={13} aria-hidden="true" />
                      {dict.optRemoveSelectedBtn} ({selectedLeftovers.size})
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={() => {
                      setLeftoverTarget(null);
                      setLeftovers([]);
                      setSelectedLeftovers(new Set());
                    }}
                    className="btn-ghost px-3 py-1.5 text-[12px] font-semibold"
                  >
                    {dict.close}
                  </button>
                </div>
              </div>

              {leftovers.length > 0 && (
                <div className="max-h-72 overflow-y-auto divide-y divide-[var(--ws-glass-border)] rounded-[12px] border border-[var(--ws-glass-border)] bg-[var(--ws-subtle-bg)]">
                  {leftovers.map((item) => (
                    <label
                      key={item.path}
                      className="flex cursor-pointer items-center justify-between gap-3 px-4 py-2.5 text-[12.5px] transition hover:bg-[var(--ws-row-hover)]"
                    >
                      <div className="flex min-w-0 items-center gap-3">
                        <input
                          type="checkbox"
                          className="ws-check"
                          checked={selectedLeftovers.has(item.path)}
                          onChange={() =>
                            setSelectedLeftovers((prev) => {
                              const next = new Set(prev);
                              if (next.has(item.path)) next.delete(item.path);
                              else next.add(item.path);
                              return next;
                            })
                          }
                        />
                        <div className="min-w-0">
                          <div className="flex items-center gap-2">
                            <span className="truncate font-semibold text-[var(--ws-ink)]">
                              {item.name}
                            </span>
                            <span className="rounded-[6px] bg-[var(--ws-pill-bg)] px-1.5 py-0.5 text-[10px] font-semibold text-[var(--ws-ink-muted)]">
                              {item.locationKind}
                            </span>
                          </div>
                          <div className="truncate font-mono text-[11px] text-[var(--ws-ink-muted)]">
                            {item.path}
                          </div>
                        </div>
                      </div>
                      <span className="tabular-nums shrink-0 font-semibold text-[var(--ws-ink)]">
                        {formatBytes(item.sizeBytes)}
                      </span>
                    </label>
                  ))}
                </div>
              )}
            </section>
          )}

          {!programsLoaded || busyKey === "programs_load" ? (
            <SkeletonList
              count={6}
              activity={{ title: dict.optProgramsLoadingLabel, tone: "obsidian" }}
            />
          ) : filteredPrograms.length === 0 ? (
            <EmptyState icon={Package} title={dict.optNoPrograms} />
          ) : (
            <div className="glass-panel overflow-hidden rounded-[var(--ws-radius-card)] divide-y divide-[var(--ws-glass-border)]">
              {filteredPrograms.map((prog) => (
                <div
                  key={prog.id}
                  className="flex flex-wrap items-center justify-between gap-4 px-5 py-3.5"
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="truncate text-[13.5px] font-semibold text-[var(--ws-ink)]">
                        {prog.displayName}
                      </span>
                      {prog.version && (
                        <span className="tabular-nums rounded-[6px] bg-[var(--ws-pill-bg)] px-1.5 py-0.5 font-mono text-[10.5px] text-[var(--ws-ink-muted)]">
                          {prog.version}
                        </span>
                      )}
                      <span className="rounded-[6px] bg-[var(--ws-pill-bg)] px-1.5 py-0.5 text-[10.5px] font-semibold text-[var(--ws-ink-secondary)]">
                        {prog.scope === "machine"
                          ? dict.optScopeMachine
                          : dict.optScopeUser}
                      </span>
                    </div>
                    <div className="mt-0.5 text-[12px] text-[var(--ws-ink-muted)]">
                      {prog.publisher || "--"}
                      {prog.estimatedSizeKb > 0
                        ? ` · ${formatBytes(prog.estimatedSizeKb * 1024)}`
                        : ""}
                    </div>
                  </div>
                  <div className="flex shrink-0 items-center gap-2">
                    <button
                      type="button"
                      disabled={busyKey !== null}
                      onClick={() => handleScanLeftovers(prog)}
                      className="btn-ghost px-3 py-1.5 text-[12px] font-semibold"
                    >
                      {dict.optScanLeftoversBtn}
                    </button>
                    <button
                      type="button"
                      disabled={
                        busyKey !== null || (prog.requiresAdmin && !isElevated)
                      }
                      onClick={() => setUninstallTarget(prog)}
                      className="btn-dark px-3.5 py-1.5 text-[12px] font-semibold"
                    >
                      {dict.optUninstallBtn}
                    </button>
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      )}

      {/* WINGET APP UPDATER TAB */}
      {subTab === "winget" && (
        <div
          role="tabpanel"
          id="opt-panel-winget"
          aria-labelledby="opt-tab-winget"
          className="space-y-4"
        >
          <div className="flex flex-wrap items-center justify-end gap-2.5">
            <button
              type="button"
              onClick={loadWinget}
              disabled={busyKey !== null}
              aria-busy={busyKey === "winget_scan"}
              className="btn-ghost inline-flex items-center gap-1.5 px-4 py-2 text-[13px] font-semibold"
            >
              <ArrowsClockwise
                size={14}
                aria-hidden="true"
                className={busyKey === "winget_scan" ? "motion-safe:animate-spin" : ""}
              />
              {dict.optWingetCheckBtn}
            </button>
            <button
              type="button"
              disabled={upgrades.length === 0 || busyKey !== null}
              aria-busy={busyKey === "wg:all"}
              onClick={() =>
                handleUpgradeWinget(
                  upgrades.map((u) => u.id),
                  false
                )
              }
              className="btn-red inline-flex items-center gap-1.5 px-4 py-2 text-[13px] font-semibold"
            >
              <DownloadSimple size={14} aria-hidden="true" />
              {dict.optWingetUpdateAllBtn} ({upgrades.length})
            </button>
          </div>

          {wingetProgress && (
            <LoadingActivityBar
              variant="panel"
              tone="crimson"
              title={wingetProgress.title}
              detail={wingetProgress.detail}
              longWaitHint={dict.progressWingetUpgradeHint}
              current={wingetProgress.current}
              total={wingetProgress.total}
            />
          )}

          {!wingetLoaded || busyKey === "winget_scan" ? (
            <SkeletonList
              count={5}
              activity={{
                title: dict.progressWingetScan,
                longWaitHint: dict.progressWingetScanHint,
                tone: "obsidian",
              }}
            />
          ) : upgrades.length === 0 ? (
            <EmptyState icon={DownloadSimple} title={dict.optWingetUpToDate} />
          ) : (
            <div className="glass-panel overflow-hidden rounded-[var(--ws-radius-card)] divide-y divide-[var(--ws-glass-border)]">
              {upgrades.map((u) => {
                const failedOnce = failedWingetIds.has(u.id);
                return (
                  <div
                    key={u.id}
                    className="flex flex-wrap items-center justify-between gap-4 px-5 py-3.5"
                  >
                    <div className="min-w-0">
                      <div className="text-[13.5px] font-semibold text-[var(--ws-ink)]">
                        {u.name}
                      </div>
                      <div className="mt-0.5 flex flex-wrap items-center gap-2 font-mono text-[11px] text-[var(--ws-ink-muted)]">
                        <span>{u.id}</span>
                        <span>·</span>
                        <span className="tabular-nums">{u.installedVersion}</span>
                        <ArrowRight
                          size={11}
                          aria-hidden="true"
                          className="text-[var(--ws-red)]"
                        />
                        <span className="tabular-nums font-bold text-[var(--ws-ink)]">
                          {u.availableVersion}
                        </span>
                      </div>
                    </div>
                    <div className="flex shrink-0 items-center gap-2">
                      <button
                        type="button"
                        disabled={busyKey !== null}
                        aria-busy={busyKey === `wgi:${u.id}`}
                        aria-label={`${dict.optWingetInstallerBtn}: ${u.name}`}
                        onClick={() => handleUpgradeWinget([u.id], true)}
                        className={`inline-flex items-center gap-1.5 rounded-[10px] px-3 py-1.5 text-[12px] font-semibold transition ${
                          failedOnce
                            ? "border border-[var(--ws-red)] bg-[var(--ws-red-soft)] text-[var(--ws-red-text)] hover:opacity-90"
                            : "btn-ghost"
                        }`}
                      >
                        <ArrowSquareOut size={13} aria-hidden="true" />
                        {dict.optWingetInstallerBtn}
                      </button>
                      <button
                        type="button"
                        disabled={busyKey !== null}
                        aria-busy={busyKey === `wg:${u.id}`}
                        aria-label={`${dict.optWingetUpdateOneBtn}: ${u.name}`}
                        onClick={() => handleUpgradeWinget([u.id], false)}
                        className="btn-dark px-3.5 py-1.5 text-[12px] font-semibold"
                      >
                        {dict.optWingetUpdateOneBtn}
                      </button>
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}

      <ConfirmModal
        open={confirmDebloat}
        title={dict.optDebloatConfirmTitle}
        body={dict.optDebloatConfirmBody}
        highlights={Array.from(selectedAppx)}
        moreLabel={dict.moreItems}
        confirmLabel={dict.optRemoveSelectedBtn}
        cancelLabel={dict.cancel}
        onConfirm={handleRemoveAppx}
        onCancel={() => setConfirmDebloat(false)}
        busy={busyKey === "debloat_exec"}
        busyLabel={dict.progressAppxRemove}
        busyDetail={debloatProgress?.detail}
        busyCurrent={debloatProgress?.current}
        busyTotal={debloatProgress?.total}
      />

      <ConfirmModal
        open={uninstallTarget !== null}
        title={dict.optUninstConfirmTitle}
        body={dict.optUninstConfirmBody}
        highlights={uninstallTarget ? [uninstallTarget.displayName] : []}
        confirmLabel={dict.optUninstallBtn}
        cancelLabel={dict.cancel}
        onConfirm={handleUninstallProgram}
        onCancel={() => setUninstallTarget(null)}
        busy={busyKey === "program_uninstall"}
        busyLabel={dict.optUninstallingLabel}
      />

      <ConfirmModal
        open={confirmLeftoversOpen}
        title={dict.optLeftoverConfirmTitle}
        body={dict.optLeftoverConfirmBody}
        highlights={Array.from(selectedLeftovers)}
        moreLabel={dict.moreItems}
        confirmLabel={dict.confirmDelete}
        cancelLabel={dict.cancel}
        onConfirm={handleRemoveLeftovers}
        onCancel={() => setConfirmLeftoversOpen(false)}
        busy={busyKey === "leftover_clean"}
        busyLabel={dict.optLeftoverDeletingLabel}
      />
    </div>
  );
}
