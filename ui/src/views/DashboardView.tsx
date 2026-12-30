import {
  ArrowRight,
  ArrowsClockwise,
  Broom,
  CheckCircle,
  ClockCounterClockwise,
  Cpu,
  Gauge,
  HardDrive,
  Info,
  Memory,
  ShieldCheck,
  Warning,
} from "@phosphor-icons/react";
import { HealthRing } from "../components/HealthRing";
import { LoadingActivityBar, PageHeader } from "../components/ui/Primitives";
import { formatBytes, formatDateTime, formatDuration } from "../lib/format";
import { useProgressEvent } from "../lib/useProgressEvent";
import type { Dict } from "../lib/i18n";
import type {
  HistoryEntry,
  Lang,
  NavTab,
  SmartScanSummary,
  SystemOverview,
} from "../lib/types";

interface DashboardViewProps {
  overview: SystemOverview | null;
  smartScan: SmartScanSummary | null;
  scanning: boolean;
  onSmartScan: () => void;
  history: HistoryEntry[];
  onNavigate: (tab: NavTab) => void;
  lang: Lang;
  dict: Dict;
}

export function DashboardView({
  overview,
  smartScan,
  scanning,
  onSmartScan,
  history,
  onNavigate,
  lang,
  dict,
}: DashboardViewProps) {
  const cpuPct = overview ? Math.round(overview.cpuUsagePercent) : 0;
  const memPct = overview ? Math.round(overview.memoryUsagePercent) : 0;
  const scanProgress = useProgressEvent("smart_scan", scanning);

  const quickActions: { id: NavTab; title: string; sub: string; icon: typeof Broom }[] = [
    { id: "cleaner", title: dict.navCleaner, sub: dict.qaCleanerSub, icon: Broom },
    { id: "storage", title: dict.navStorage, sub: dict.qaStorageSub, icon: HardDrive },
    { id: "optimizer", title: dict.navOptimizer, sub: dict.qaOptimizerSub, icon: Gauge },
    { id: "drivers", title: dict.navDrivers, sub: dict.qaDriversSub, icon: Cpu },
    { id: "security", title: dict.navSecurity, sub: dict.qaSecuritySub, icon: ShieldCheck },
    { id: "rollback", title: dict.navRollback, sub: dict.qaRollbackSub, icon: ClockCounterClockwise },
  ];

  return (
    <div className="mx-auto max-w-[1080px] space-y-5 pb-6">
      <PageHeader
        title={dict.navDashboard}
        subtitle={
          overview
            ? `${overview.hostName} · ${overview.platformLabel}`
            : dict.dashSubtitle
        }
        actions={
          <button
            type="button"
            onClick={onSmartScan}
            disabled={scanning}
            aria-busy={scanning}
            className="btn-red inline-flex items-center gap-2 px-5 py-2.5 text-[13.5px] font-semibold"
          >
            <ArrowsClockwise
              size={16}
              aria-hidden="true"
              className={scanning ? "motion-safe:animate-spin" : ""}
            />
            <span>{scanning ? dict.scanningBtn : dict.smartScanBtn}</span>
          </button>
        }
      />

      {/* Double-Bezel Hero: Health Ring + Summary / Findings */}
      <section className="glass-bezel" aria-label={dict.healthScoreLabel}>
        <div className="glass-bezel-core flex flex-col gap-6 p-6 md:flex-row md:items-center md:p-7">
          <HealthRing
            score={smartScan ? smartScan.healthScore : null}
            label={dict.healthScoreLabel}
            scanning={scanning}
          />

          <div className="min-w-0 flex-1 space-y-4">
            {scanning && (
              <LoadingActivityBar
                variant="compact"
                tone="crimson"
                title={
                  scanProgress
                    ? lang === "hu"
                      ? scanProgress.stageHu
                      : scanProgress.stageEn
                    : dict.progressSmartScan
                }
                detail={scanProgress?.detail ?? undefined}
                current={scanProgress?.current ?? undefined}
                total={scanProgress?.total ?? undefined}
                longWaitHint={dict.progressSmartScanHint}
              />
            )}

            {!smartScan ? (
              <div className="space-y-4">
                <p className="max-w-[60ch] text-[14.5px] leading-[1.55] text-[var(--ws-ink-secondary)]">
                  {dict.notScannedYet}
                </p>
                <ul className="grid grid-cols-1 gap-2 sm:grid-cols-3">
                  {[dict.preScanHint1, dict.preScanHint2, dict.preScanHint3].map(
                    (hint) => (
                      <li
                        key={hint}
                        className="glass-subtle flex items-center gap-2 rounded-[12px] px-3 py-2 text-[12px] font-medium text-[var(--ws-ink-secondary)]"
                      >
                        <CheckCircle
                          size={14}
                          weight="duotone"
                          aria-hidden="true"
                          className="shrink-0 text-[var(--ws-ink)]"
                        />
                        <span>{hint}</span>
                      </li>
                    )
                  )}
                </ul>
              </div>
            ) : (
              <>
                <div className="grid grid-cols-2 gap-3 sm:grid-cols-3">
                  <div className="glass-subtle rounded-[14px] px-4 py-3">
                    <div className="text-[11.5px] font-medium text-[var(--ws-ink-muted)]">
                      {dict.reclaimableLabel}
                    </div>
                    <div className="tabular-nums mt-1 text-[20px] font-bold tracking-[-0.02em] text-[var(--ws-ink)]">
                      {formatBytes(smartScan.reclaimableBytes)}
                    </div>
                    <div className="tabular-nums text-[11.5px] text-[var(--ws-ink-muted)]">
                      {smartScan.reclaimableFiles} {dict.filesCount}
                    </div>
                  </div>

                  <div className="glass-subtle rounded-[14px] px-4 py-3">
                    <div className="text-[11.5px] font-medium text-[var(--ws-ink-muted)]">
                      {dict.restorePointsLabel}
                    </div>
                    <div className="tabular-nums mt-1 text-[20px] font-bold tracking-[-0.02em] text-[var(--ws-ink)]">
                      {smartScan.restorePointCount}
                    </div>
                    <div className="truncate text-[11.5px] text-[var(--ws-ink-muted)]">
                      {formatDateTime(smartScan.scannedAt, lang)}
                    </div>
                  </div>

                  <div className="glass-subtle col-span-2 rounded-[14px] px-4 py-3 sm:col-span-1">
                    <div className="text-[11.5px] font-medium text-[var(--ws-ink-muted)]">
                      {dict.uptimeLabel}
                    </div>
                    <div className="tabular-nums mt-1 text-[20px] font-bold tracking-[-0.02em] text-[var(--ws-ink)]">
                      {overview ? formatDuration(overview.uptimeSeconds, lang) : "--"}
                    </div>
                    <div className="truncate text-[11.5px] text-[var(--ws-ink-muted)]">
                      {overview?.osVersion || overview?.osName || ""}
                    </div>
                  </div>
                </div>

                <div className="space-y-2">
                  {smartScan.recommendations.map((rec) => {
                    const Icon =
                      rec.severity === "warning"
                        ? Warning
                        : rec.severity === "info"
                        ? Info
                        : CheckCircle;
                    const title = lang === "hu" ? rec.titleHu : rec.titleEn;
                    return (
                      <div
                        key={rec.id}
                        className="flex items-center justify-between gap-3 rounded-[12px] border border-[var(--ws-glass-border)] bg-[var(--ws-pill-bg)] px-3.5 py-2.5"
                      >
                        <div className="flex min-w-0 items-center gap-2.5">
                          <Icon
                            size={16}
                            weight="duotone"
                            aria-hidden="true"
                            className={
                              rec.severity === "warning"
                                ? "shrink-0 text-[var(--ws-red)]"
                                : "shrink-0 text-[var(--ws-ink)]"
                            }
                          />
                          <div className="min-w-0">
                            <div className="truncate text-[13px] font-semibold text-[var(--ws-ink)]">
                              {title}
                            </div>
                            <div className="truncate text-[12px] text-[var(--ws-ink-muted)]">
                              {lang === "hu" ? rec.detailHu : rec.detailEn}
                            </div>
                          </div>
                        </div>
                        {rec.actionTab !== "dashboard" && (
                          <button
                            type="button"
                            onClick={() => onNavigate(rec.actionTab as NavTab)}
                            aria-label={`${dict.openModule}: ${title}`}
                            className="btn-ghost shrink-0 rounded-[8px] px-2.5 py-1 text-[11.5px] font-semibold"
                          >
                            {dict.openModule}
                          </button>
                        )}
                      </div>
                    );
                  })}
                </div>
              </>
            )}
          </div>
        </div>
      </section>

      {/* Asymmetric 12-column Bento Telemetry */}
      <section className="grid grid-cols-1 gap-4 lg:grid-cols-12">
        {/* Compute card: CPU + Memory */}
        <div className="glass-panel rounded-[var(--ws-radius-card)] p-5 lg:col-span-7">
          <h2 className="mb-4 text-[13.5px] font-semibold text-[var(--ws-ink)]">
            {dict.computeTitle}
          </h2>

          {!overview ? (
            <div className="space-y-4" aria-busy="true">
              <div className="ws-skeleton h-14 w-full rounded-[12px]" aria-hidden="true" />
              <div className="ws-skeleton h-14 w-full rounded-[12px]" aria-hidden="true" />
            </div>
          ) : (
            <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
              <div className="glass-subtle rounded-[14px] p-4">
                <div className="flex items-center justify-between">
                  <span className="flex items-center gap-2 text-[12.5px] font-medium text-[var(--ws-ink-secondary)]">
                    <Cpu size={15} weight="duotone" aria-hidden="true" />
                    {dict.cpuTitle}
                  </span>
                  <span className="tabular-nums text-[22px] font-bold tracking-[-0.02em] text-[var(--ws-ink)]">
                    {cpuPct}%
                  </span>
                </div>
                <div
                  className="mt-3 h-2 overflow-hidden rounded-full bg-[var(--ws-pill-bg)]"
                  role="progressbar"
                  aria-label={dict.cpuTitle}
                  aria-valuemin={0}
                  aria-valuemax={100}
                  aria-valuenow={cpuPct}
                >
                  <div
                    className="h-full w-full origin-left rounded-full transition-transform duration-500 ease-[cubic-bezier(0.22,1,0.36,1)]"
                    style={{
                      transform: `scaleX(${Math.max(0.02, cpuPct / 100)})`,
                      background: cpuPct >= 80 ? "var(--ws-red)" : "var(--ws-ink)",
                    }}
                  />
                </div>
                <div className="mt-2.5 truncate text-[11.5px] text-[var(--ws-ink-muted)]">
                  {overview.cpuBrand} · {overview.cpuCores} {dict.coresLabel}
                </div>
              </div>

              <div className="glass-subtle rounded-[14px] p-4">
                <div className="flex items-center justify-between">
                  <span className="flex items-center gap-2 text-[12.5px] font-medium text-[var(--ws-ink-secondary)]">
                    <Memory size={15} weight="duotone" aria-hidden="true" />
                    {dict.memoryTitle}
                  </span>
                  <span className="tabular-nums text-[22px] font-bold tracking-[-0.02em] text-[var(--ws-ink)]">
                    {memPct}%
                  </span>
                </div>
                <div
                  className="mt-3 h-2 overflow-hidden rounded-full bg-[var(--ws-pill-bg)]"
                  role="progressbar"
                  aria-label={dict.memoryTitle}
                  aria-valuemin={0}
                  aria-valuemax={100}
                  aria-valuenow={memPct}
                >
                  <div
                    className="h-full w-full origin-left rounded-full transition-transform duration-500 ease-[cubic-bezier(0.22,1,0.36,1)]"
                    style={{
                      transform: `scaleX(${Math.max(0.02, memPct / 100)})`,
                      background: memPct >= 85 ? "var(--ws-red)" : "var(--ws-ink)",
                    }}
                  />
                </div>
                <div className="tabular-nums mt-2.5 text-[11.5px] text-[var(--ws-ink-muted)]">
                  {formatBytes(overview.usedMemoryBytes)} / {formatBytes(overview.totalMemoryBytes)} {dict.usedLabel}
                </div>
              </div>
            </div>
          )}
        </div>

        {/* Drives card: lists ALL mounted drives */}
        <div className="glass-panel rounded-[var(--ws-radius-card)] p-5 lg:col-span-5">
          <h2 className="mb-4 flex items-center gap-2 text-[13.5px] font-semibold text-[var(--ws-ink)]">
            <HardDrive size={15} weight="duotone" aria-hidden="true" />
            {dict.disksTitle}
          </h2>
          {!overview ? (
            <div className="space-y-3" aria-busy="true">
              <div className="ws-skeleton h-12 w-full rounded-[12px]" aria-hidden="true" />
            </div>
          ) : (
            <ul className="space-y-3">
              {overview.disks.slice(0, 4).map((disk) => {
                const pct = Math.round(disk.usedPercent);
                return (
                  <li key={disk.mountPoint} className="space-y-1.5">
                    <div className="flex items-center justify-between gap-2 text-[12.5px]">
                      <span className="truncate font-semibold text-[var(--ws-ink)]">
                        {disk.name}{" "}
                        <span className="font-mono text-[11px] font-normal text-[var(--ws-ink-muted)]">
                          ({disk.mountPoint})
                        </span>
                      </span>
                      <span className="tabular-nums shrink-0 font-semibold text-[var(--ws-ink)]">
                        {pct}%
                      </span>
                    </div>
                    <div
                      className="h-2 overflow-hidden rounded-full bg-[var(--ws-pill-bg)]"
                      role="progressbar"
                      aria-label={disk.mountPoint}
                      aria-valuemin={0}
                      aria-valuemax={100}
                      aria-valuenow={pct}
                    >
                      <div
                        className="h-full w-full origin-left rounded-full transition-transform duration-500 ease-[cubic-bezier(0.22,1,0.36,1)]"
                        style={{
                          transform: `scaleX(${Math.max(0.02, pct / 100)})`,
                          background: pct >= 85 ? "var(--ws-red)" : "var(--ws-ink)",
                        }}
                      />
                    </div>
                    <div className="tabular-nums text-[11.5px] text-[var(--ws-ink-muted)]">
                      {formatBytes(disk.availableBytes)} {dict.freeLabel} / {formatBytes(disk.totalBytes)}
                    </div>
                  </li>
                );
              })}
            </ul>
          )}
        </div>
      </section>

      {/* Quick actions (3x2) + Recent activity */}
      <section className="grid grid-cols-1 gap-4 lg:grid-cols-12">
        <div className="space-y-3 lg:col-span-8">
          <h2 className="px-0.5 text-[13px] font-semibold text-[var(--ws-ink)]">
            {dict.quickActions}
          </h2>
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 md:grid-cols-3">
            {quickActions.map(({ id, title, sub, icon: Icon }) => (
              <button
                key={id}
                type="button"
                onClick={() => onNavigate(id)}
                className="glass-card-interactive flex flex-col justify-between rounded-[var(--ws-radius-card)] p-4 text-left"
              >
                <div className="flex items-center justify-between">
                  <div className="flex h-9 w-9 items-center justify-center rounded-[10px] border border-[var(--ws-glass-border)] bg-[var(--ws-pill-bg)] text-[var(--ws-ink)]">
                    <Icon size={17} weight="duotone" aria-hidden="true" />
                  </div>
                  <ArrowRight
                    size={15}
                    aria-hidden="true"
                    className="text-[var(--ws-ink-muted)]"
                  />
                </div>
                <div className="mt-3.5">
                  <div className="text-[13.5px] font-semibold text-[var(--ws-ink)]">
                    {title}
                  </div>
                  <div className="mt-0.5 text-[12px] leading-snug text-[var(--ws-ink-muted)]">
                    {sub}
                  </div>
                </div>
              </button>
            ))}
          </div>
        </div>

        <div className="space-y-3 lg:col-span-4">
          <div className="flex items-center justify-between px-0.5">
            <h2 className="text-[13px] font-semibold text-[var(--ws-ink)]">
              {dict.recentActivityTitle}
            </h2>
            {history.length > 0 && (
              <button
                type="button"
                onClick={() => onNavigate("rollback")}
                className="text-[12px] font-semibold text-[var(--ws-red-text)] hover:underline"
              >
                {dict.viewAllBtn}
              </button>
            )}
          </div>
          <div className="glass-panel rounded-[var(--ws-radius-card)] p-4">
            {history.length === 0 ? (
              <p className="py-6 text-center text-[12.5px] text-[var(--ws-ink-muted)]">
                {dict.noActivityYet}
              </p>
            ) : (
              <ul className="divide-y divide-[var(--ws-glass-border)]">
                {history.slice(0, 4).map((entry) => (
                  <li key={entry.id} className="py-2.5 first:pt-0 last:pb-0">
                    <div className="truncate text-[12.5px] font-semibold text-[var(--ws-ink)]">
                      {lang === "hu" ? entry.summaryHu : entry.summaryEn}
                    </div>
                    <div className="tabular-nums mt-0.5 text-[11px] text-[var(--ws-ink-muted)]">
                      {formatDateTime(entry.timestamp, lang)}
                      {entry.bytesAffected > 0
                        ? ` · ${formatBytes(entry.bytesAffected)}`
                        : ""}
                    </div>
                  </li>
                ))}
              </ul>
            )}
          </div>
        </div>
      </section>
    </div>
  );
}
