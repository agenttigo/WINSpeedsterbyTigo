import { useCallback, useEffect, useId, useMemo, useRef, useState } from "react";
import {
  ArrowRight,
  ArrowSquareOut,
  ArrowsClockwise,
  DownloadSimple,
  Lock,
  Package,
  Trash,
} from "@phosphor-icons/react";
import { ConfirmModal } from "../components/ConfirmModal";
import { SearchInput } from "../components/ui/Controls";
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
import type { Dict } from "../lib/i18n";
import { formatUninstallerError } from "../lib/uninstallerError";
import type {
  InstalledProgram,
  LeftoverItem,
  ProgramScope,
  WingetUpgradeItem,
} from "../lib/types";

interface AppsViewProps {
  isElevated: boolean;
  isDirectElevated: boolean;
  onChanged: () => Promise<void>;
  dict: Dict;
}

type AppsSubTab = "uninstall" | "winget";
type ScopeFilter = "all" | ProgramScope;

export function AppsView({
  isElevated,
  isDirectElevated,
  onChanged,
  dict,
}: AppsViewProps) {
  const [subTab, setSubTab] = useState<AppsSubTab>("uninstall");
  const [error, setError] = useState<string | null>(null);
  const [busyKey, setBusyKey] = useState<string | null>(null);
  const { pushToast } = useToast();

  // Deep Uninstaller & Leftover Scanner
  const [programs, setPrograms] = useState<InstalledProgram[]>([]);
  const [programsLoaded, setProgramsLoaded] = useState(false);
  const [programsFailed, setProgramsFailed] = useState(false);
  const [programSearch, setProgramSearch] = useState("");
  const [scopeFilter, setScopeFilter] = useState<ScopeFilter>("all");
  const [uninstallTarget, setUninstallTarget] = useState<InstalledProgram | null>(
    null
  );
  const [leftoverTarget, setLeftoverTarget] = useState<InstalledProgram | null>(
    null
  );
  const [leftovers, setLeftovers] = useState<LeftoverItem[]>([]);
  const [selectedLeftovers, setSelectedLeftovers] = useState<Set<string>>(
    new Set()
  );
  const [confirmLeftoversOpen, setConfirmLeftoversOpen] = useState(false);
  const leftoverHeadingRef = useRef<HTMLHeadingElement>(null);
  const leftoverHeadingId = useId();

  // Winget App Updater
  const [upgrades, setUpgrades] = useState<WingetUpgradeItem[]>([]);
  const [wingetLoaded, setWingetLoaded] = useState(false);
  const [wingetFailed, setWingetFailed] = useState(false);
  const [failedWingetIds, setFailedWingetIds] = useState<Set<string>>(
    new Set()
  );
  const [wingetProgress, setWingetProgress] = useState<{
    title: string;
    detail?: string;
    current?: number;
    total?: number;
  } | null>(null);

  const loadPrograms = useCallback(async (manageBusy = true) => {
    if (manageBusy) setBusyKey("programs_load");
    setError(null);
    setProgramsFailed(false);
    try {
      setPrograms(await api.listInstalledPrograms());
      setProgramsLoaded(true);
    } catch (e) {
      setProgramsFailed(true);
      setError(String(e));
    } finally {
      if (manageBusy) setBusyKey(null);
    }
  }, []);

  const loadWinget = useCallback(async () => {
    setBusyKey("winget_scan");
    setError(null);
    setWingetFailed(false);
    try {
      setUpgrades(await api.listWingetUpgrades());
      setWingetLoaded(true);
    } catch (e) {
      setWingetFailed(true);
      setError(String(e));
    } finally {
      setBusyKey(null);
    }
  }, []);

  useEffect(() => {
    if (subTab === "uninstall" && !programsLoaded && !programsFailed) {
      void loadPrograms();
    } else if (subTab === "winget" && !wingetLoaded && !wingetFailed) {
      void loadWinget();
    }
  }, [
    subTab,
    programsLoaded,
    programsFailed,
    wingetLoaded,
    wingetFailed,
    loadPrograms,
    loadWinget,
  ]);

  const handleScanLeftovers = useCallback(
    async (prog: InstalledProgram, clearError = true) => {
      setLeftoverTarget(prog);
      setLeftovers([]);
      setSelectedLeftovers(new Set());
      setBusyKey("leftover_scan");
      if (clearError) setError(null);
      try {
        const items = await api.scanProgramLeftovers(
          prog.displayName,
          prog.publisher,
          prog.installLocation
        );
        setLeftovers(items);
        // Keep leftover checkboxes unchecked by default to prevent accidental deletion of fuzzy matches.
        setSelectedLeftovers(new Set());
        window.setTimeout(() => {
          const el = leftoverHeadingRef.current;
          if (!el) return;
          const reduced =
            typeof window !== "undefined" &&
            typeof window.matchMedia === "function" &&
            window.matchMedia("(prefers-reduced-motion: reduce)").matches;
          if (typeof el.scrollIntoView === "function") {
            el.scrollIntoView({
              behavior: reduced ? "auto" : "smooth",
              block: "nearest",
            });
          }
          el.focus({ preventScroll: true });
        }, 0);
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
      await Promise.all([loadPrograms(false), onChanged()]);
      await handleScanLeftovers(target, false);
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

  return (
    <div className="mx-auto max-w-[1080px] space-y-5 pb-6">
      <PageHeader title={dict.appsTitle} subtitle={dict.appsSubtitle} />

      <div className="flex items-center">
        <SegmentedControl<AppsSubTab>
          mode="tablist"
          idPrefix="apps"
          floating
          ariaLabel={dict.appsTitle}
          value={subTab}
          disabled={
            busyKey === "program_uninstall" ||
            busyKey === "leftover_clean" ||
            busyKey?.startsWith("wg")
          }
          onChange={(next) => {
            setSubTab(next);
            setError(null);
          }}
          options={[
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

      {/* DEEP UNINSTALLER TAB */}
      {subTab === "uninstall" && (
        <div
          role="tabpanel"
          id="apps-panel-uninstall"
          aria-labelledby="apps-tab-uninstall"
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
                onClick={() => void loadPrograms()}
                disabled={busyKey === "programs_load"}
                aria-busy={busyKey === "programs_load"}
                aria-label={dict.optRefreshBtn}
                title={dict.optRefreshBtn}
                className="btn-ghost flex h-9 w-9 items-center justify-center p-0"
              >
                <ArrowsClockwise
                  size={15}
                  aria-hidden="true"
                  className={
                    busyKey === "programs_load" ? "motion-safe:animate-spin" : ""
                  }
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
            <section
              role="region"
              aria-labelledby={leftoverHeadingId}
              className="glass-panel scroll-mt-4 space-y-3 rounded-[var(--ws-radius-card)] p-5"
            >
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                  <h2
                    id={leftoverHeadingId}
                    ref={leftoverHeadingRef}
                    tabIndex={-1}
                    className="text-[14px] font-semibold text-[var(--ws-ink)] focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ws-red)]"
                  >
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

          {busyKey === "programs_load" || (!programsLoaded && !programsFailed) ? (
            <SkeletonList
              count={6}
              activity={{ title: dict.optProgramsLoadingLabel, tone: "obsidian" }}
            />
          ) : programsFailed && !programsLoaded ? (
            <EmptyState
              icon={Package}
              title={dict.optNoPrograms}
              action={
                <button
                  type="button"
                  onClick={() => void loadPrograms()}
                  className="btn-ghost px-4 py-2 text-[13px] font-semibold"
                >
                  {dict.optRefreshBtn}
                </button>
              }
            />
          ) : filteredPrograms.length === 0 ? (
            <EmptyState icon={Package} title={dict.optNoPrograms} />
          ) : (
            <div className="glass-panel overflow-hidden rounded-[var(--ws-radius-card)] divide-y divide-[var(--ws-glass-border)]">
              {filteredPrograms.map((prog) => (
                <div
                  key={prog.id}
                  className="flex flex-wrap items-center justify-between gap-4 px-5 py-3.5 transition hover:bg-[var(--ws-row-hover)]"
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
                      {prog.requiresAdmin && !isElevated && (
                        <span className="inline-flex items-center gap-1 rounded-[6px] bg-[var(--ws-red-soft)] px-1.5 py-0.5 text-[10.5px] font-semibold text-[var(--ws-red-text)]">
                          <Lock size={11} aria-hidden="true" />
                          {dict.adminRequired}
                        </span>
                      )}
                    </div>
                    <div className="mt-0.5 text-[12px] text-[var(--ws-ink-muted)]">
                      {prog.publisher ? (
                        prog.publisher
                      ) : (
                        <span aria-hidden="true">--</span>
                      )}
                      {prog.estimatedSizeKb > 0
                        ? ` · ${formatBytes(prog.estimatedSizeKb * 1024)}`
                        : ""}
                    </div>
                  </div>
                  <div className="flex shrink-0 items-center gap-2">
                    <button
                      type="button"
                      disabled={busyKey !== null}
                      aria-label={`${dict.optScanLeftoversBtn}: ${prog.displayName}`}
                      onClick={() => void handleScanLeftovers(prog)}
                      className="btn-ghost px-3 py-1.5 text-[12px] font-semibold"
                    >
                      {dict.optScanLeftoversBtn}
                    </button>
                    <button
                      type="button"
                      disabled={
                        busyKey !== null || (prog.requiresAdmin && !isElevated)
                      }
                      aria-label={`${dict.optUninstallBtn}: ${prog.displayName}`}
                      title={
                        prog.requiresAdmin && !isElevated
                          ? dict.adminRequired
                          : undefined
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
          id="apps-panel-winget"
          aria-labelledby="apps-tab-winget"
          className="space-y-4"
        >
          <div className="flex flex-wrap items-center justify-end gap-2.5">
            <button
              type="button"
              onClick={() => void loadWinget()}
              disabled={busyKey !== null}
              aria-busy={busyKey === "winget_scan"}
              className="btn-ghost inline-flex items-center gap-1.5 px-4 py-2 text-[13px] font-semibold"
            >
              <ArrowsClockwise
                size={14}
                aria-hidden="true"
                className={
                  busyKey === "winget_scan" ? "motion-safe:animate-spin" : ""
                }
              />
              {dict.optWingetCheckBtn}
            </button>
            <button
              type="button"
              disabled={upgrades.length === 0 || busyKey !== null}
              aria-busy={busyKey === "wg:all"}
              onClick={() =>
                void handleUpgradeWinget(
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

          {busyKey === "winget_scan" || (!wingetLoaded && !wingetFailed) ? (
            <SkeletonList
              count={5}
              activity={{
                title: dict.progressWingetScan,
                longWaitHint: dict.progressWingetScanHint,
                tone: "obsidian",
              }}
            />
          ) : wingetFailed && !wingetLoaded ? (
            <EmptyState
              icon={DownloadSimple}
              title={dict.optWingetCheckBtn}
              action={
                <button
                  type="button"
                  onClick={() => void loadWinget()}
                  className="btn-ghost px-4 py-2 text-[13px] font-semibold"
                >
                  {dict.optRefreshBtn}
                </button>
              }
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
                    className="flex flex-wrap items-center justify-between gap-4 px-5 py-3.5 transition hover:bg-[var(--ws-row-hover)]"
                  >
                    <div className="min-w-0">
                      <div className="text-[13.5px] font-semibold text-[var(--ws-ink)]">
                        {u.name}
                      </div>
                      <div className="mt-0.5 flex flex-wrap items-center gap-2 font-mono text-[11px] text-[var(--ws-ink-muted)]">
                        <span>{u.id}</span>
                        <span aria-hidden="true">·</span>
                        <span className="tabular-nums">{u.installedVersion}</span>
                        <span className="sr-only"> → </span>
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
                        onClick={() => void handleUpgradeWinget([u.id], true)}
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
                        onClick={() => void handleUpgradeWinget([u.id], false)}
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
        open={uninstallTarget !== null}
        title={dict.optUninstConfirmTitle}
        body={dict.optUninstConfirmBody}
        highlights={uninstallTarget ? [uninstallTarget.displayName] : []}
        confirmLabel={dict.optUninstallBtn}
        cancelLabel={dict.cancel}
        onConfirm={() => void handleUninstallProgram()}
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
        onConfirm={() => void handleRemoveLeftovers()}
        onCancel={() => setConfirmLeftoversOpen(false)}
        busy={busyKey === "leftover_clean"}
        busyLabel={dict.optLeftoverDeletingLabel}
      />
    </div>
  );
}
