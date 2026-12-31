import { useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowCounterClockwise,
  ArrowsClockwise,
  Broom,
  CaretDown,
  CaretRight,
  CheckCircle,
  Lock,
  MagnifyingGlass,
  Trash,
  X,
} from "@phosphor-icons/react";
import { ConfirmModal } from "../components/ConfirmModal";
import { InlineBanner } from "../components/ui/InlineBanner";
import { EmptyState, PageHeader, SkeletonList } from "../components/ui/Primitives";
import { SegmentedControl } from "../components/ui/SegmentedControl";
import { useToast } from "../components/ui/ToastProvider";
import { api, isCancelledError } from "../lib/api";
import { formatBytes } from "../lib/format";
import { useProgressEvent } from "../lib/useProgressEvent";
import type { Dict } from "../lib/i18n";
import type {
  CleanExecutionResult,
  CleanerCategory,
  CleanerScanItem,
  CleanerScanResult,
  Lang,
} from "../lib/types";

interface CleanerViewProps {
  scanResult: CleanerScanResult | null;
  onScanUpdate: (res: CleanerScanResult) => void;
  onCleaned: () => void;
  isMockMode: boolean;
  lang: Lang;
  dict: Dict;
}

type CategoryFilter = "all" | CleanerCategory;

export function CleanerView({
  scanResult,
  onScanUpdate,
  onCleaned,
  isMockMode,
  lang,
  dict,
}: CleanerViewProps) {
  const [filter, setFilter] = useState<CategoryFilter>("all");
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [expanded, setExpanded] = useState<Set<string>>(new Set());
  const [scanning, setScanning] = useState(false);
  const [cancelling, setCancelling] = useState(false);
  const [cleaning, setCleaning] = useState(false);
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [lastResult, setLastResult] = useState<CleanExecutionResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const appliedScanAt = useRef<string | null>(null);
  const analyzeBtnRef = useRef<HTMLButtonElement>(null);
  const { pushToast } = useToast();
  const scanProgress = useProgressEvent("cleaner_scan", scanning);
  const cleanProgress = useProgressEvent("cleaner_exec", cleaning);

  // Sync default-enabled selection whenever a fresh scan arrives (including from Smart Scan)
  useEffect(() => {
    if (!scanResult || appliedScanAt.current === scanResult.scannedAt) return;
    appliedScanAt.current = scanResult.scannedAt;
    const defaults = new Set<string>();
    for (const item of scanResult.items) {
      if (item.status === "ready" && item.defaultEnabled && item.totalBytes > 0) {
        defaults.add(item.ruleId);
      }
    }
    setSelected(defaults);
  }, [scanResult]);

  const runScan = async () => {
    setScanning(true);
    setCancelling(false);
    setError(null);
    setLastResult(null);
    let wasCancelled = false;
    try {
      const res = await api.scanCleaner();
      onScanUpdate(res);
    } catch (e) {
      if (isCancelledError(e)) {
        wasCancelled = true;
        pushToast({ title: dict.opCancelledToast, tone: "info", durationMs: 2600 });
      } else {
        setError(String(e));
      }
    } finally {
      setScanning(false);
      setCancelling(false);
      if (wasCancelled) {
        window.setTimeout(() => analyzeBtnRef.current?.focus(), 0);
      }
    }
  };

  const handleCancelScan = () => {
    setCancelling(true);
    void api.cancelOperation("cleaner_scan").catch(() => {});
  };

  const handleReseedMock = async () => {
    setError(null);
    try {
      await api.resetMockSandbox();
      await runScan();
    } catch (e) {
      setError(String(e));
    }
  };

  const counts = useMemo(() => {
    const items = scanResult?.items ?? [];
    return {
      all: items.length,
      windowsSystem: items.filter((i) => i.category === "windowsSystem").length,
      browsers: items.filter((i) => i.category === "browsers").length,
      devAndGaming: items.filter((i) => i.category === "devAndGaming").length,
    };
  }, [scanResult]);

  const visibleItems = useMemo(() => {
    if (!scanResult) return [];
    const list =
      filter === "all"
        ? scanResult.items
        : scanResult.items.filter((i) => i.category === filter);
    return [...list].sort((a, b) => b.totalBytes - a.totalBytes);
  }, [scanResult, filter]);

  const selectedItems = useMemo(() => {
    if (!scanResult) return [];
    return scanResult.items.filter(
      (i) => selected.has(i.ruleId) && i.status === "ready"
    );
  }, [scanResult, selected]);

  const selectedBytes = useMemo(
    () => selectedItems.reduce((sum, i) => sum + i.totalBytes, 0),
    [selectedItems]
  );

  const toggleItem = (item: CleanerScanItem) => {
    if (item.status !== "ready" || item.fileCount === 0) return;
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(item.ruleId)) next.delete(item.ruleId);
      else next.add(item.ruleId);
      return next;
    });
  };

  const toggleExpand = (id: string) => {
    setExpanded((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const selectRecommended = () => {
    if (!scanResult) return;
    const next = new Set<string>();
    for (const item of scanResult.items) {
      if (
        item.status === "ready" &&
        item.defaultEnabled &&
        item.risk === "safe" &&
        item.fileCount > 0
      ) {
        next.add(item.ruleId);
      }
    }
    setSelected(next);
  };

  const selectAllVisible = () => {
    setSelected((prev) => {
      const next = new Set(prev);
      for (const item of visibleItems) {
        if (item.status === "ready" && item.fileCount > 0) next.add(item.ruleId);
      }
      return next;
    });
  };

  const selectNone = () => setSelected(new Set());

  const executeClean = async () => {
    setCleaning(true);
    setError(null);
    try {
      const ids = Array.from(selected);
      const result = await api.executeClean(ids);
      setLastResult(result);
      setConfirmOpen(false);
      pushToast({
        title: `${dict.cleanResultTitle}: ${formatBytes(result.freedBytes)}`,
        detail: `${result.deletedFiles} ${dict.filesCount}`,
        tone: "success",
      });
      const refreshed = await api.scanCleaner();
      appliedScanAt.current = refreshed.scannedAt;
      onScanUpdate(refreshed);
      setSelected(new Set());
      onCleaned();
    } catch (e) {
      setError(String(e));
      setConfirmOpen(false);
    } finally {
      setCleaning(false);
    }
  };

  return (
    <div className="mx-auto max-w-[1080px] space-y-5 pb-6">
      <PageHeader
        title={dict.cleanerTitle}
        subtitle={dict.cleanerSubtitle}
        actions={
          <>
            {isMockMode && (
              <button
                type="button"
                onClick={handleReseedMock}
                disabled={scanning || cleaning}
                className="btn-ghost inline-flex items-center gap-1.5 px-3.5 py-2 text-[12.5px] font-semibold"
              >
                <ArrowCounterClockwise size={14} aria-hidden="true" />
                <span>{dict.reseedMockBtn}</span>
              </button>
            )}

            <button
              ref={analyzeBtnRef}
              type="button"
              onClick={runScan}
              disabled={scanning || cleaning}
              className="btn-dark inline-flex items-center gap-2 px-4 py-2 text-[13px] font-semibold"
            >
              {scanning ? (
                <ArrowsClockwise
                  size={15}
                  aria-hidden="true"
                  className="motion-safe:animate-spin"
                />
              ) : (
                <MagnifyingGlass size={15} aria-hidden="true" />
              )}
              <span>{scanning ? dict.scanningBtn : dict.analyzeBtn}</span>
            </button>

            <button
              type="button"
              onClick={() => setConfirmOpen(true)}
              disabled={selectedItems.length === 0 || scanning || cleaning}
              className="btn-red inline-flex items-center gap-2 px-4 py-2 text-[13px] font-semibold"
            >
              <Trash size={15} aria-hidden="true" />
              <span>
                {cleaning
                  ? dict.cleaningBtn
                  : `${dict.cleanSelectedBtn}${
                      selectedBytes > 0 ? ` (${formatBytes(selectedBytes)})` : ""
                    }`}
              </span>
            </button>
          </>
        }
      />

      {error && (
        <InlineBanner
          tone="error"
          body={error}
          onDismiss={() => setError(null)}
          dismissLabel={dict.close}
        />
      )}

      {lastResult && (
        <div
          role="status"
          aria-live="polite"
          className="glass-panel flex flex-wrap items-center justify-between gap-3 rounded-[var(--ws-radius-card)] px-5 py-3.5"
        >
          <div className="flex items-center gap-3">
            <div className="flex h-9 w-9 items-center justify-center rounded-[10px] bg-[var(--ws-active-bg)] text-[var(--ws-active-ink)]">
              <CheckCircle size={18} weight="duotone" aria-hidden="true" />
            </div>
            <div>
              <div className="tabular-nums text-[13.5px] font-semibold text-[var(--ws-ink)]">
                {dict.cleanResultTitle}: {formatBytes(lastResult.freedBytes)}
              </div>
              <div className="tabular-nums text-[12px] text-[var(--ws-ink-muted)]">
                {lastResult.deletedFiles} {dict.filesCount}
                {lastResult.skippedFiles > 0
                  ? ` · ${lastResult.skippedFiles} ${dict.skippedFilesLabel}`
                  : ""}
              </div>
            </div>
          </div>
          <button
            type="button"
            onClick={() => setLastResult(null)}
            aria-label={dict.close}
            className="btn-ghost rounded-[8px] p-1.5"
          >
            <X size={14} aria-hidden="true" />
          </button>
        </div>
      )}

      {/* Filter bar */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <SegmentedControl<CategoryFilter>
          mode="radiogroup"
          ariaLabel={dict.cleanerTitle}
          value={filter}
          onChange={setFilter}
          options={[
            { id: "all", label: dict.catAll, count: scanResult ? counts.all : undefined },
            {
              id: "windowsSystem",
              label: dict.catWindows,
              count: scanResult ? counts.windowsSystem : undefined,
            },
            {
              id: "browsers",
              label: dict.catBrowsers,
              count: scanResult ? counts.browsers : undefined,
            },
            {
              id: "devAndGaming",
              label: dict.catDevGaming,
              count: scanResult ? counts.devAndGaming : undefined,
            },
          ]}
        />

        {scanResult && (
          <div className="flex flex-wrap items-center gap-2 text-[12px]">
            <span className="tabular-nums font-medium text-[var(--ws-ink-muted)]">
              {selectedItems.length} {dict.selectedLabel} · {formatBytes(selectedBytes)}
            </span>
            <button
              type="button"
              onClick={selectRecommended}
              className="btn-ghost rounded-[8px] px-2.5 py-1 font-semibold"
            >
              {dict.selectRecommended}
            </button>
            <button
              type="button"
              onClick={selectAllVisible}
              className="btn-ghost rounded-[8px] px-2.5 py-1 font-semibold"
            >
              {dict.selectAll}
            </button>
            <button
              type="button"
              onClick={selectNone}
              className="btn-ghost rounded-[8px] px-2.5 py-1 font-semibold"
            >
              {dict.selectNone}
            </button>
          </div>
        )}
      </div>

      {/* Results list */}
      {scanning ? (
        <SkeletonList
          count={6}
          activity={{
            title: scanProgress
              ? lang === "hu"
                ? scanProgress.stageHu
                : scanProgress.stageEn
              : dict.progressCleanerScan,
            detail: scanProgress
              ? (lang === "hu" ? scanProgress.detailHu : scanProgress.detailEn) ??
                scanProgress.detail ??
                undefined
              : undefined,
            current: scanProgress?.current ?? undefined,
            total: scanProgress?.total ?? undefined,
            longWaitHint: dict.progressCleanerScanHint,
            tone: "crimson",
            onCancel: handleCancelScan,
            cancelLabel: cancelling ? dict.cancellingOpLabel : dict.cancelOpBtn,
            cancelling,
          }}
        />
      ) : !scanResult ? (
        <EmptyState
          icon={Broom}
          title={dict.cleanerTitle}
          description={dict.cleanEmptyHint}
          action={
            <button
              type="button"
              onClick={runScan}
              className="btn-dark inline-flex items-center gap-2 px-4 py-2 text-[13px] font-semibold"
            >
              <MagnifyingGlass size={15} aria-hidden="true" />
              {dict.analyzeBtn}
            </button>
          }
        />
      ) : visibleItems.length === 0 ? (
        <EmptyState icon={MagnifyingGlass} title={dict.cleanNoMatches} />
      ) : (
        <div className="glass-panel overflow-hidden rounded-[var(--ws-radius-card)] divide-y divide-[var(--ws-glass-border)]">
          {visibleItems.map((item) => {
            const isChecked = selected.has(item.ruleId);
            const isExpanded = expanded.has(item.ruleId);
            const disabled = item.status !== "ready" || item.fileCount === 0;
            const name = lang === "hu" ? item.nameHu : item.nameEn;

            return (
              <div
                key={item.ruleId}
                className="transition-colors hover:bg-[var(--ws-row-hover)]"
              >
                <div className="flex items-center gap-3.5 px-5 py-3.5">
                  <input
                    type="checkbox"
                    className="ws-check"
                    aria-label={name}
                    checked={isChecked && !disabled}
                    disabled={disabled}
                    onChange={() => toggleItem(item)}
                  />

                  <button
                    type="button"
                    aria-expanded={isExpanded}
                    onClick={() => toggleExpand(item.ruleId)}
                    className="ws-focus-inset flex min-w-0 flex-1 items-center gap-2.5 rounded-[8px] text-left"
                  >
                    {isExpanded ? (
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
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="text-[13.5px] font-semibold text-[var(--ws-ink)]">
                          {name}
                        </span>
                        <span
                          className={`rounded-[6px] px-1.5 py-0.5 text-[10.5px] font-semibold ${
                            item.risk === "moderate"
                              ? "bg-[var(--ws-red-soft)] text-[var(--ws-red-text)]"
                              : "bg-[var(--ws-pill-bg)] text-[var(--ws-ink-secondary)]"
                          }`}
                        >
                          {item.risk === "moderate" ? dict.riskModerate : dict.riskSafe}
                        </span>
                        {item.requiresAdmin && (
                          <span className="inline-flex items-center gap-1 rounded-[6px] bg-[var(--ws-pill-bg)] px-1.5 py-0.5 text-[10.5px] font-semibold text-[var(--ws-ink-muted)]">
                            <Lock size={11} aria-hidden="true" />
                            {dict.adminRequired}
                          </span>
                        )}
                      </div>
                      <div className="mt-0.5 truncate text-[12px] text-[var(--ws-ink-muted)]">
                        {lang === "hu" ? item.descriptionHu : item.descriptionEn}
                      </div>
                    </div>
                  </button>

                  <div className="shrink-0 text-right">
                    {item.status === "skippedAdmin" ? (
                      <span className="text-[12px] font-semibold text-[var(--ws-red-text)]">
                        {dict.statusSkippedAdmin}
                      </span>
                    ) : item.status === "notFound" ? (
                      <span className="text-[12px] text-[var(--ws-ink-muted)]">
                        {dict.statusNotFound}
                      </span>
                    ) : (
                      <>
                        <div className="tabular-nums text-[14px] font-bold text-[var(--ws-ink)]">
                          {formatBytes(item.totalBytes)}
                        </div>
                        <div className="tabular-nums text-[11px] text-[var(--ws-ink-muted)]">
                          {item.fileCount} {dict.filesCount}
                        </div>
                      </>
                    )}
                  </div>
                </div>

                {isExpanded && (
                  <div className="border-t border-[var(--ws-glass-border)] bg-[var(--ws-pill-bg)] px-12 py-3 text-[12px]">
                    <div className="mb-1.5 font-semibold text-[var(--ws-ink-secondary)]">
                      {dict.sampleFilesLabel}
                    </div>
                    {item.sampleFiles.length === 0 ? (
                      <div className="text-[var(--ws-ink-muted)]">{dict.noSamples}</div>
                    ) : (
                      <ul className="space-y-1">
                        {item.sampleFiles.slice(0, 8).map((f) => (
                          <li
                            key={f.path}
                            className="flex items-center justify-between gap-4"
                          >
                            <span className="truncate font-mono text-[11.5px] text-[var(--ws-ink-secondary)]">
                              {f.name}
                            </span>
                            <span className="tabular-nums shrink-0 font-semibold text-[var(--ws-ink)]">
                              {formatBytes(f.sizeBytes)}
                            </span>
                          </li>
                        ))}
                      </ul>
                    )}
                  </div>
                )}
              </div>
            );
          })}
        </div>
      )}

      <ConfirmModal
        open={confirmOpen}
        title={dict.cleanConfirmTitle}
        body={dict.cleanConfirmBody}
        highlights={selectedItems.map(
          (i) => `${lang === "hu" ? i.nameHu : i.nameEn} · ${formatBytes(i.totalBytes)}`
        )}
        moreLabel={dict.moreItems}
        confirmLabel={dict.confirmDelete}
        cancelLabel={dict.cancel}
        onConfirm={executeClean}
        onCancel={() => setConfirmOpen(false)}
        busy={cleaning}
        busyLabel={
          cleanProgress
            ? lang === "hu"
              ? cleanProgress.stageHu
              : cleanProgress.stageEn
            : dict.progressCleanerExec
        }
        busyDetail={
          cleanProgress
            ? (lang === "hu" ? cleanProgress.detailHu : cleanProgress.detailEn) ??
              cleanProgress.detail ??
              undefined
            : undefined
        }
        busyCurrent={cleanProgress?.current ?? undefined}
        busyTotal={cleanProgress?.total ?? undefined}
        busyHint={dict.progressCleanerExecHint}
      />
    </div>
  );
}
