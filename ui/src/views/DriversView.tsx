import { useCallback, useEffect, useMemo, useState } from "react";
import {
  Archive,
  ArrowCounterClockwise,
  ArrowSquareOut,
  ArrowsClockwise,
  CaretDown,
  CaretRight,
  CheckCircle,
  Cpu,
  DownloadSimple,
  ShieldCheck,
  ShieldWarning,
  Trash,
  Warning,
} from "@phosphor-icons/react";
import { ConfirmModal } from "../components/ConfirmModal";
import { CopyButton, SearchInput } from "../components/ui/Controls";
import { GlassSwitch } from "../components/ui/GlassSwitch";
import { InlineBanner } from "../components/ui/InlineBanner";
import { EmptyState, PageHeader, SkeletonList } from "../components/ui/Primitives";
import { SegmentedControl } from "../components/ui/SegmentedControl";
import { useToast } from "../components/ui/ToastProvider";
import { api } from "../lib/api";
import { formatBytes, formatDateTime, safeHttpsUrl } from "../lib/format";
import type { Dict } from "../lib/i18n";
import type {
  DriverBackupInfo,
  DriverClass,
  DriverInventorySummary,
  DriverUpdateItem,
  Lang,
} from "../lib/types";

interface DriversViewProps {
  isElevated: boolean;
  onChanged: () => Promise<void>;
  lang: Lang;
  dict: Dict;
}

type DrvSubTab = "inventory" | "updates" | "backups";
type ClassFilter = "all" | DriverClass;

export function DriversView({
  isElevated,
  onChanged,
  lang,
  dict,
}: DriversViewProps) {
  const [subTab, setSubTab] = useState<DrvSubTab>("inventory");
  const [inventory, setInventory] = useState<DriverInventorySummary | null>(null);
  const [updates, setUpdates] = useState<DriverUpdateItem[]>([]);
  const [updatesLoaded, setUpdatesLoaded] = useState(false);
  const [backups, setBackups] = useState<DriverBackupInfo[]>([]);
  const [backupsLoaded, setBackupsLoaded] = useState(false);

  const [classFilter, setClassFilter] = useState<ClassFilter>("all");
  const [issuesOnly, setIssuesOnly] = useState(false);
  const [search, setSearch] = useState("");
  const [expanded, setExpanded] = useState<Set<string>>(new Set());

  const [selectedUpdates, setSelectedUpdates] = useState<Set<string>>(new Set());
  const [autoBackup, setAutoBackup] = useState(true);
  const [rebootNotice, setRebootNotice] = useState(false);

  const [backupLabel, setBackupLabel] = useState("");
  const [restoreTarget, setRestoreTarget] = useState<DriverBackupInfo | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<DriverBackupInfo | null>(null);

  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const { pushToast } = useToast();

  const loadInventory = useCallback(async () => {
    setBusy("inventory");
    setError(null);
    try {
      setInventory(await api.getDriverInventory());
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  }, []);

  const loadUpdates = useCallback(async () => {
    setBusy("updates");
    setError(null);
    try {
      const list = await api.checkDriverUpdates();
      setUpdates(list);
      setUpdatesLoaded(true);
      const selectable = new Set<string>();
      for (const u of list) {
        if (u.canAutoInstall) selectable.add(u.updateId);
      }
      setSelectedUpdates(selectable);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  }, []);

  const loadBackups = useCallback(async () => {
    try {
      setBackups(await api.listDriverBackups());
      setBackupsLoaded(true);
    } catch (e) {
      setError(String(e));
    }
  }, []);

  useEffect(() => {
    if (subTab === "inventory" && !inventory) loadInventory();
    else if (subTab === "updates" && !updatesLoaded) loadUpdates();
    else if (subTab === "backups" && !backupsLoaded) loadBackups();
  }, [
    subTab,
    inventory,
    updatesLoaded,
    backupsLoaded,
    loadInventory,
    loadUpdates,
    loadBackups,
  ]);

  const filteredDrivers = useMemo(() => {
    if (!inventory) return [];
    const q = search.trim().toLowerCase();
    return inventory.drivers.filter((d) => {
      if (classFilter !== "all" && d.class !== classFilter) return false;
      if (issuesOnly && d.status === "healthy") return false;
      if (!q) return true;
      return (
        d.deviceName.toLowerCase().includes(q) ||
        d.manufacturer.toLowerCase().includes(q) ||
        d.hardwareId.toLowerCase().includes(q) ||
        d.infName.toLowerCase().includes(q)
      );
    });
  }, [inventory, classFilter, issuesOnly, search]);

  const wuaUpdates = useMemo(
    () => updates.filter((u) => u.source === "windowsUpdate"),
    [updates]
  );

  const vendorAdvisories = useMemo(
    () => updates.filter((u) => u.source === "vendorAdvisory"),
    [updates]
  );

  const handleInstallUpdates = async () => {
    const ids = Array.from(selectedUpdates);
    if (ids.length === 0) return;
    setBusy("install");
    setError(null);
    try {
      const res = await api.installDriverUpdates(ids, autoBackup);
      if (res.failed.length > 0) setError(res.failed.join(" · "));
      if (res.rebootRequired) setRebootNotice(true);
      if (res.installedIds.length > 0) {
        pushToast({
          title: `${dict.drvInstallDone} ${res.installedIds.length}`,
          tone: "success",
        });
      }
      await Promise.all([loadInventory(), loadUpdates(), loadBackups(), onChanged()]);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  };

  const handleCreateBackup = async () => {
    setBusy("backup_create");
    setError(null);
    try {
      await api.createDriverBackup(backupLabel.trim() || undefined);
      setBackupLabel("");
      await Promise.all([loadBackups(), onChanged()]);
      pushToast({ title: dict.drvBackupCreatedToast, tone: "success" });
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  };

  const handleRestoreBackup = async () => {
    if (!restoreTarget) return;
    setBusy("backup_restore");
    setError(null);
    try {
      await api.restoreDriverBackup(restoreTarget.id);
      setRestoreTarget(null);
      pushToast({ title: dict.drvRestoreDone, tone: "success" });
      await onChanged();
    } catch (e) {
      setError(String(e));
      setRestoreTarget(null);
    } finally {
      setBusy(null);
    }
  };

  const handleDeleteBackup = async () => {
    if (!deleteTarget) return;
    setBusy("backup_delete");
    setError(null);
    try {
      await api.deleteDriverBackup(deleteTarget.id);
      setDeleteTarget(null);
      await loadBackups();
      pushToast({ title: dict.drvDeletedToast, tone: "info" });
    } catch (e) {
      setError(String(e));
      setDeleteTarget(null);
    } finally {
      setBusy(null);
    }
  };

  const classOptions: ClassFilter[] = [
    "all",
    "display",
    "network",
    "audio",
    "storage",
    "chipset",
    "usb",
    "bluetooth",
  ];

  return (
    <div className="mx-auto max-w-[1080px] space-y-5 pb-6">
      <PageHeader
        title={dict.drvTitle}
        subtitle={dict.drvSubtitle}
        actions={
          <SegmentedControl<DrvSubTab>
            mode="tablist"
            floating
            ariaLabel={dict.drvTitle}
            value={subTab}
            onChange={(next) => {
              setSubTab(next);
              setError(null);
            }}
            options={[
              {
                id: "inventory",
                label: dict.drvTabInventory,
                icon: Cpu,
                count: inventory?.totalCount,
              },
              {
                id: "updates",
                label: dict.drvTabUpdates,
                icon: DownloadSimple,
                count: updatesLoaded ? wuaUpdates.length : undefined,
              },
              {
                id: "backups",
                label: dict.drvTabBackups,
                icon: Archive,
                count: backupsLoaded ? backups.length : undefined,
              },
            ]}
          />
        }
      />

      {!isElevated && (
        <InlineBanner
          tone="warning"
          title={dict.uacNoticeTitle}
          body={dict.uacNoticeBody}
        />
      )}

      {rebootNotice && (
        <InlineBanner
          tone="warning"
          body={dict.drvRebootNotice}
          onDismiss={() => setRebootNotice(false)}
          dismissLabel={dict.close}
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

      {/* INVENTORY TAB */}
      {subTab === "inventory" && (
        <div className="space-y-4">
          <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
            <div className="glass-panel rounded-[var(--ws-radius-card)] px-4 py-3.5">
              <div className="text-[12px] font-medium text-[var(--ws-ink-muted)]">
                {dict.drvTotalLabel}
              </div>
              <div className="tabular-nums mt-1 text-[22px] font-bold text-[var(--ws-ink)]">
                {inventory ? inventory.totalCount : "--"}
              </div>
            </div>
            <div className="glass-panel rounded-[var(--ws-radius-card)] px-4 py-3.5">
              <div className="text-[12px] font-medium text-[var(--ws-ink-muted)]">
                {dict.drvProblemLabel}
              </div>
              <div
                className={`tabular-nums mt-1 text-[22px] font-bold ${
                  (inventory?.problemCount ?? 0) > 0
                    ? "text-[var(--ws-red-text)]"
                    : "text-[var(--ws-ink)]"
                }`}
              >
                {inventory ? inventory.problemCount : "--"}
              </div>
            </div>
            <div className="glass-panel rounded-[var(--ws-radius-card)] px-4 py-3.5">
              <div className="text-[12px] font-medium text-[var(--ws-ink-muted)]">
                {dict.drvUnsignedLabel}
              </div>
              <div
                className={`tabular-nums mt-1 text-[22px] font-bold ${
                  (inventory?.unsignedCount ?? 0) > 0
                    ? "text-[var(--ws-red-text)]"
                    : "text-[var(--ws-ink)]"
                }`}
              >
                {inventory ? inventory.unsignedCount : "--"}
              </div>
            </div>
            <div className="glass-panel rounded-[var(--ws-radius-card)] px-4 py-3.5">
              <div className="text-[12px] font-medium text-[var(--ws-ink-muted)]">
                {dict.drvAgedLabel}
              </div>
              <div className="tabular-nums mt-1 text-[22px] font-bold text-[var(--ws-ink)]">
                {inventory ? inventory.outdatedHintCount : "--"}
              </div>
            </div>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-2.5">
            <div
              className="flex flex-wrap gap-1.5"
              role="radiogroup"
              aria-label={dict.drvTabInventory}
            >
              {classOptions.map((c) => (
                <button
                  key={c}
                  type="button"
                  role="radio"
                  aria-checked={classFilter === c}
                  onClick={() => setClassFilter(c)}
                  className={`rounded-[10px] px-3 py-1 text-[12px] font-semibold transition ${
                    classFilter === c
                      ? "bg-[var(--ws-active-bg)] text-[var(--ws-active-ink)]"
                      : "bg-[var(--ws-pill-bg)] text-[var(--ws-ink-secondary)] hover:bg-[var(--ws-pill-hover)]"
                  }`}
                >
                  {c === "all" ? dict.drvClassAll : dict.drvClasses[c]}
                </button>
              ))}
            </div>

            <div className="flex flex-wrap items-center gap-2.5">
              <div className="glass-subtle inline-flex items-center gap-2 rounded-[12px] px-3 py-1.5 text-[12px] font-medium text-[var(--ws-ink)]">
                <span>{dict.drvIssuesOnly}</span>
                <GlassSwitch
                  checked={issuesOnly}
                  label={dict.drvIssuesOnly}
                  onChange={setIssuesOnly}
                />
              </div>

              <SearchInput
                value={search}
                onChange={setSearch}
                placeholder={dict.optSearchPlaceholder}
                ariaLabel={`${dict.drvTabInventory}: ${dict.optSearchPlaceholder}`}
                clearLabel={dict.clearLabel}
                className="w-44"
              />

              <button
                type="button"
                onClick={loadInventory}
                disabled={busy === "inventory"}
                aria-label={dict.optRefreshBtn}
                title={dict.optRefreshBtn}
                className="btn-ghost flex h-9 w-9 items-center justify-center p-0"
              >
                <ArrowsClockwise
                  size={15}
                  aria-hidden="true"
                  className={busy === "inventory" ? "motion-safe:animate-spin" : ""}
                />
              </button>
            </div>
          </div>

          {!inventory || busy === "inventory" ? (
            <SkeletonList count={6} />
          ) : filteredDrivers.length === 0 ? (
            <EmptyState icon={Cpu} title={dict.drvNoMatches} />
          ) : (
            <div className="glass-panel overflow-hidden rounded-[var(--ws-radius-card)] divide-y divide-[var(--ws-glass-border)]">
              {filteredDrivers.map((d) => {
                const isOpen = expanded.has(d.id);
                const StatusIcon =
                  d.status === "error"
                    ? ShieldWarning
                    : d.status === "warning"
                    ? Warning
                    : ShieldCheck;
                return (
                  <div key={d.id}>
                    <button
                      type="button"
                      aria-expanded={isOpen}
                      onClick={() =>
                        setExpanded((prev) => {
                          const next = new Set(prev);
                          if (next.has(d.id)) next.delete(d.id);
                          else next.add(d.id);
                          return next;
                        })
                      }
                      className="ws-focus-inset flex w-full items-center justify-between gap-4 px-5 py-3.5 text-left transition hover:bg-[var(--ws-row-hover)]"
                    >
                      <div className="flex min-w-0 flex-1 items-center gap-3">
                        {isOpen ? (
                          <CaretDown
                            size={14}
                            aria-hidden="true"
                            className="shrink-0 text-[var(--ws-ink-muted)]"
                          />
                        ) : (
                          <CaretRight
                            size={14}
                            aria-hidden="true"
                            className="shrink-0 text-[var(--ws-ink-muted)]"
                          />
                        )}
                        <StatusIcon
                          size={18}
                          weight="duotone"
                          aria-hidden="true"
                          className={
                            d.status === "error" || d.status === "warning"
                              ? "shrink-0 text-[var(--ws-red)]"
                              : "shrink-0 text-[var(--ws-ink)]"
                          }
                        />
                        <div className="min-w-0 flex-1">
                          <div className="flex flex-wrap items-center gap-2">
                            <span className="truncate text-[13.5px] font-semibold text-[var(--ws-ink)]">
                              {d.deviceName}
                            </span>
                            <span className="rounded-[6px] bg-[var(--ws-pill-bg)] px-1.5 py-0.5 text-[10.5px] font-semibold text-[var(--ws-ink-muted)]">
                              {dict.drvClasses[d.class]}
                            </span>
                            {!d.isSigned && (
                              <span className="rounded-[6px] bg-[var(--ws-red-soft)] px-1.5 py-0.5 text-[10.5px] font-semibold text-[var(--ws-red-text)]">
                                {dict.drvUnsignedBadge}
                              </span>
                            )}
                            {d.problemCode !== 0 && (
                              <span className="rounded-[6px] bg-[var(--ws-red-soft)] px-1.5 py-0.5 text-[10.5px] font-bold text-[var(--ws-red-text)]">
                                {dict.drvErrorCode} {d.problemCode}
                              </span>
                            )}
                          </div>
                          <div className="mt-0.5 truncate text-[12px] text-[var(--ws-ink-muted)]">
                            {d.manufacturer} · {d.infName}
                          </div>
                        </div>
                      </div>

                      <div className="shrink-0 text-right">
                        <div className="tabular-nums font-mono text-[12.5px] font-bold text-[var(--ws-ink)]">
                          {d.driverVersion}
                        </div>
                        <div className="tabular-nums text-[11px] text-[var(--ws-ink-muted)]">
                          {d.driverDate} ({d.ageDays} {dict.drvAgeDays})
                        </div>
                      </div>
                    </button>

                    {isOpen && (
                      <div className="grid grid-cols-1 gap-2 border-t border-[var(--ws-glass-border)] bg-[var(--ws-pill-bg)] px-12 py-3 text-[12px] sm:grid-cols-2">
                        <div className="flex flex-wrap items-center gap-2 sm:col-span-2">
                          <span className="font-semibold text-[var(--ws-ink-secondary)]">
                            {dict.hardwareIdLabel}:
                          </span>
                          <span className="font-mono text-[11.5px] text-[var(--ws-ink)]">
                            {d.hardwareId}
                          </span>
                          <CopyButton
                            text={d.hardwareId}
                            ariaLabel={`${dict.drvCopyUrlBtn}: ${dict.hardwareIdLabel}`}
                            copiedLabel={dict.drvCopiedMsg}
                          />
                        </div>
                        <div>
                          <span className="font-semibold text-[var(--ws-ink-secondary)]">
                            INF:{" "}
                          </span>
                          <span className="font-mono text-[11.5px] text-[var(--ws-ink)]">
                            {d.infName}
                          </span>
                        </div>
                        <div>
                          <span className="font-semibold text-[var(--ws-ink-secondary)]">
                            {d.isSigned ? dict.drvSignedBadge : dict.drvUnsignedBadge}:{" "}
                          </span>
                          <span className="text-[var(--ws-ink)]">
                            {d.signer || "--"}
                          </span>
                        </div>
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}

      {/* UPDATES TAB */}
      {subTab === "updates" && (
        <div className="space-y-4">
          <div className="glass-panel flex flex-wrap items-center justify-between gap-3 rounded-[var(--ws-radius-card)] p-4">
            <div className="inline-flex items-center gap-2.5 text-[13px] font-semibold text-[var(--ws-ink)]">
              <GlassSwitch
                checked={autoBackup}
                label={dict.drvAutoBackupLabel}
                onChange={setAutoBackup}
              />
              <span>{dict.drvAutoBackupLabel}</span>
            </div>

            <div className="flex flex-wrap items-center gap-2.5">
              <button
                type="button"
                onClick={loadUpdates}
                disabled={busy !== null}
                className="btn-ghost inline-flex items-center gap-1.5 px-4 py-2 text-[13px] font-semibold"
              >
                <ArrowsClockwise
                  size={14}
                  aria-hidden="true"
                  className={busy === "updates" ? "motion-safe:animate-spin" : ""}
                />
                {dict.drvCheckUpdatesBtn}
              </button>
              <button
                type="button"
                onClick={handleInstallUpdates}
                disabled={selectedUpdates.size === 0 || !isElevated || busy !== null}
                className="btn-red inline-flex items-center gap-1.5 px-4 py-2 text-[13px] font-semibold"
              >
                <DownloadSimple size={14} aria-hidden="true" />
                {dict.drvInstallSelectedBtn} ({selectedUpdates.size})
              </button>
            </div>
          </div>

          {!updatesLoaded || busy === "updates" ? (
            <SkeletonList count={4} />
          ) : (
            <>
              <section className="glass-panel overflow-hidden rounded-[var(--ws-radius-card)]">
                <h2 className="flex items-center gap-2 border-b border-[var(--ws-glass-border)] px-5 py-3 text-[13px] font-semibold text-[var(--ws-ink)]">
                  <CheckCircle size={15} weight="duotone" aria-hidden="true" />
                  {dict.drvWuaSection}
                </h2>
                {wuaUpdates.length === 0 ? (
                  <p className="px-5 py-10 text-center text-[13.5px] text-[var(--ws-ink-secondary)]">
                    {dict.drvNoUpdates}
                  </p>
                ) : (
                  <div className="divide-y divide-[var(--ws-glass-border)]">
                    {wuaUpdates.map((u) => {
                      const checked = selectedUpdates.has(u.updateId);
                      return (
                        <label
                          key={u.updateId}
                          className="flex cursor-pointer items-center justify-between gap-4 px-5 py-3.5 transition hover:bg-[var(--ws-row-hover)]"
                        >
                          <div className="flex min-w-0 items-center gap-3.5">
                            <input
                              type="checkbox"
                              className="ws-check"
                              checked={checked}
                              onChange={() =>
                                setSelectedUpdates((prev) => {
                                  const next = new Set(prev);
                                  if (next.has(u.updateId)) next.delete(u.updateId);
                                  else next.add(u.updateId);
                                  return next;
                                })
                              }
                            />
                            <div className="min-w-0">
                              <div className="flex flex-wrap items-center gap-2">
                                <span className="truncate text-[13.5px] font-semibold text-[var(--ws-ink)]">
                                  {u.title}
                                </span>
                                <span className="rounded-[6px] bg-[var(--ws-active-bg)] px-1.5 py-0.5 text-[10px] font-bold text-[var(--ws-active-ink)]">
                                  WHQL
                                </span>
                              </div>
                              <div className="mt-0.5 font-mono text-[11px] text-[var(--ws-ink-muted)]">
                                {u.currentVersion
                                  ? `${u.currentVersion} → ${u.availableVersion}`
                                  : u.availableVersion}
                                {u.releaseDate ? ` · ${u.releaseDate}` : ""}
                              </div>
                            </div>
                          </div>
                          <span className="tabular-nums shrink-0 text-[12.5px] font-semibold text-[var(--ws-ink)]">
                            {formatBytes(u.sizeBytes)}
                          </span>
                        </label>
                      );
                    })}
                  </div>
                )}
              </section>

              {vendorAdvisories.length > 0 && (
                <section className="glass-panel overflow-hidden rounded-[var(--ws-radius-card)]">
                  <h2 className="flex items-center gap-2 border-b border-[var(--ws-glass-border)] px-5 py-3 text-[13px] font-semibold text-[var(--ws-ink)]">
                    <ArrowSquareOut size={15} weight="duotone" aria-hidden="true" />
                    {dict.drvVendorSection}
                  </h2>
                  <div className="divide-y divide-[var(--ws-glass-border)]">
                    {vendorAdvisories.map((v) => {
                      const safeVendorUrl = safeHttpsUrl(v.vendorUrl);
                      return (
                      <div
                        key={v.updateId}
                        className="flex flex-wrap items-center justify-between gap-4 px-5 py-3.5"
                      >
                        <div className="min-w-0">
                          <div className="text-[13.5px] font-semibold text-[var(--ws-ink)]">
                            {v.deviceName}
                          </div>
                          <div className="mt-0.5 font-mono text-[11px] text-[var(--ws-ink-muted)]">
                            {v.currentVersion} · {v.releaseDate} ·{" "}
                            {safeVendorUrl ? (
                              <a
                                href={safeVendorUrl}
                                target="_blank"
                                rel="noopener noreferrer"
                                className="underline hover:text-[var(--ws-ink)]"
                              >
                                {safeVendorUrl}
                              </a>
                            ) : (
                              "--"
                            )}
                          </div>
                        </div>
                        {safeVendorUrl && (
                          <CopyButton
                            text={safeVendorUrl}
                            label={dict.drvCopyUrlBtn}
                            copiedLabel={dict.drvCopiedMsg}
                            ariaLabel={`${dict.drvCopyUrlBtn}: ${v.deviceName}`}
                          />
                        )}
                      </div>
                      );
                    })}
                  </div>
                </section>
              )}
            </>
          )}
        </div>
      )}

      {/* BACKUPS TAB */}
      {subTab === "backups" && (
        <div className="space-y-4">
          <div className="glass-panel flex flex-wrap items-center justify-between gap-3 rounded-[var(--ws-radius-card)] p-4">
            <input
              type="text"
              value={backupLabel}
              onChange={(e) => setBackupLabel(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && isElevated && busy === null) {
                  handleCreateBackup();
                }
              }}
              aria-label={dict.drvBackupPlaceholder}
              placeholder={dict.drvBackupPlaceholder}
              className="ws-input min-w-[240px] flex-1 px-3.5 py-2 text-[13px]"
            />
            <button
              type="button"
              onClick={handleCreateBackup}
              disabled={!isElevated || busy !== null}
              className="btn-dark inline-flex items-center gap-1.5 px-4 py-2 text-[13px] font-semibold"
            >
              <Archive size={15} aria-hidden="true" />
              {dict.drvCreateBackupBtn}
            </button>
          </div>

          {!backupsLoaded ? (
            <SkeletonList count={3} />
          ) : backups.length === 0 ? (
            <EmptyState icon={Archive} title={dict.drvNoBackups} />
          ) : (
            <div className="glass-panel overflow-hidden rounded-[var(--ws-radius-card)] divide-y divide-[var(--ws-glass-border)]">
              {backups.map((b) => (
                <div
                  key={b.id}
                  className="flex flex-wrap items-center justify-between gap-4 px-5 py-3.5"
                >
                  <div className="min-w-0">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="text-[13.5px] font-semibold text-[var(--ws-ink)]">
                        {b.label}
                      </span>
                      {b.isMock && (
                        <span className="rounded-[6px] bg-[var(--ws-red-soft)] px-1.5 py-0.5 text-[10px] font-bold text-[var(--ws-red-text)]">
                          {dict.mockTag}
                        </span>
                      )}
                    </div>
                    <div className="tabular-nums mt-0.5 text-[12px] text-[var(--ws-ink-muted)]">
                      {b.driverCount} {dict.drvPackagesLabel} ·{" "}
                      {formatBytes(b.totalBytes)} ·{" "}
                      {formatDateTime(b.createdAt, lang)}
                    </div>
                  </div>
                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      disabled={!isElevated || busy !== null}
                      onClick={() => setRestoreTarget(b)}
                      className="btn-dark inline-flex items-center gap-1.5 px-3 py-1.5 text-[12px] font-semibold"
                    >
                      <ArrowCounterClockwise size={13} aria-hidden="true" />
                      {dict.drvRestoreBtn}
                    </button>
                    <button
                      type="button"
                      disabled={busy !== null}
                      aria-label={`${dict.deleteLabel}: ${b.label}`}
                      title={dict.deleteLabel}
                      onClick={() => setDeleteTarget(b)}
                      className="btn-ghost p-2 text-[var(--ws-red-text)]"
                    >
                      <Trash size={14} aria-hidden="true" />
                    </button>
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      )}

      <ConfirmModal
        open={restoreTarget !== null}
        title={dict.drvRestoreConfirmTitle}
        body={dict.drvRestoreConfirmBody}
        highlights={
          restoreTarget
            ? [
                `${restoreTarget.label} (${restoreTarget.driverCount} ${dict.drvPackagesLabel}, ${formatBytes(restoreTarget.totalBytes)})`,
              ]
            : []
        }
        confirmLabel={dict.drvRestoreBtn}
        cancelLabel={dict.cancel}
        onConfirm={handleRestoreBackup}
        onCancel={() => setRestoreTarget(null)}
        busy={busy === "backup_restore"}
      />

      <ConfirmModal
        open={deleteTarget !== null}
        title={dict.drvDeleteConfirmTitle}
        body={dict.drvDeleteConfirmBody}
        highlights={deleteTarget ? [deleteTarget.label] : []}
        confirmLabel={dict.deleteLabel}
        cancelLabel={dict.cancel}
        onConfirm={handleDeleteBackup}
        onCancel={() => setDeleteTarget(null)}
        busy={busy === "backup_delete"}
      />
    </div>
  );
}
