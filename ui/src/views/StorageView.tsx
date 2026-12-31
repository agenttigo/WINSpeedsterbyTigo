import { useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowUp,
  ArrowsClockwise,
  Copy,
  File as FileIcon,
  Folder,
  FolderOpen,
  HardDrive,
  Trash,
} from "@phosphor-icons/react";
import { ConfirmModal } from "../components/ConfirmModal";
import { InlineBanner } from "../components/ui/InlineBanner";
import { EmptyState, PageHeader, SkeletonList } from "../components/ui/Primitives";
import { SegmentedControl } from "../components/ui/SegmentedControl";
import { useToast } from "../components/ui/ToastProvider";
import { api, isCancelledError } from "../lib/api";
import { formatBytes, shortPath } from "../lib/format";
import { useProgressEvent } from "../lib/useProgressEvent";
import type { Dict } from "../lib/i18n";
import type { DuplicateScanResult, Lang, StorageAnalysisResult } from "../lib/types";

interface StorageViewProps {
  onFilesDeleted: () => void;
  lang: Lang;
  dict: Dict;
}

type SubTab = "map" | "duplicates";

const SEGMENT_VARS = [
  "var(--ws-seg-1)",
  "var(--ws-seg-2)",
  "var(--ws-seg-3)",
  "var(--ws-seg-4)",
  "var(--ws-seg-5)",
  "var(--ws-seg-6)",
];

function parentOf(path: string): string | null {
  const normalized = path.replace(/[\\/]+$/, "");
  const idx = Math.max(normalized.lastIndexOf("/"), normalized.lastIndexOf("\\"));
  if (idx <= 0) return null;
  if (idx === 2 && normalized[1] === ":") return `${normalized.slice(0, 2)}\\`;
  return normalized.slice(0, idx);
}

export function StorageView({ onFilesDeleted, lang, dict }: StorageViewProps) {
  const [subTab, setSubTab] = useState<SubTab>("map");
  const [roots, setRoots] = useState<string[]>([]);
  const [rootPath, setRootPath] = useState("");
  const [minSizeKb, setMinSizeKb] = useState(64);
  const [analysis, setAnalysis] = useState<StorageAnalysisResult | null>(null);
  const [duplicates, setDuplicates] = useState<DuplicateScanResult | null>(null);
  const [selectedFiles, setSelectedFiles] = useState<Set<string>>(new Set());
  const [activeOp, setActiveOp] = useState<"storage_map" | "storage_dup" | null>(null);
  const [cancelling, setCancelling] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const runBtnRef = useRef<HTMLButtonElement>(null);
  const { pushToast } = useToast();
  const busy = activeOp !== null;
  const mapProgress = useProgressEvent("storage_map", activeOp === "storage_map");
  const dupProgress = useProgressEvent("storage_dup", activeOp === "storage_dup");

  useEffect(() => {
    api
      .getDefaultScanRoots()
      .then((list) => {
        setRoots(list);
        if (list.length > 0 && !rootPath) setRootPath(list[0]);
      })
      .catch(() => {
        // Ignore transient default-root read errors
      });
  }, []);

  const handlePickFolder = async () => {
    const picked = await api.pickFolder(dict.pickFolderBtn);
    if (picked) {
      setRootPath(picked);
      setRoots((prev) => (prev.includes(picked) ? prev : [picked, ...prev]));
    }
  };

  const runAnalysis = async (overridePath?: string) => {
    const target = (overridePath ?? rootPath).trim();
    if (!target) return;
    if (overridePath) setRootPath(target);
    setActiveOp("storage_map");
    setCancelling(false);
    setError(null);
    setSelectedFiles(new Set());
    let wasCancelled = false;
    try {
      const res = await api.analyzeStorage(target);
      setAnalysis(res);
    } catch (e) {
      if (isCancelledError(e)) {
        wasCancelled = true;
        pushToast({ title: dict.opCancelledToast, tone: "info", durationMs: 2600 });
      } else {
        setError(String(e));
      }
    } finally {
      setActiveOp(null);
      setCancelling(false);
      if (wasCancelled) {
        window.setTimeout(() => runBtnRef.current?.focus(), 0);
      }
    }
  };

  const runDuplicates = async () => {
    if (!rootPath.trim()) return;
    setActiveOp("storage_dup");
    setCancelling(false);
    setError(null);
    setSelectedFiles(new Set());
    let wasCancelled = false;
    try {
      const res = await api.findDuplicates(rootPath.trim(), minSizeKb * 1024);
      setDuplicates(res);
    } catch (e) {
      if (isCancelledError(e)) {
        wasCancelled = true;
        pushToast({ title: dict.opCancelledToast, tone: "info", durationMs: 2600 });
      } else {
        setError(String(e));
      }
    } finally {
      setActiveOp(null);
      setCancelling(false);
      if (wasCancelled) {
        window.setTimeout(() => runBtnRef.current?.focus(), 0);
      }
    }
  };

  const handleCancelStorage = () => {
    if (!activeOp) return;
    setCancelling(true);
    void api.cancelOperation(activeOp).catch(() => {});
  };

  const toggleFile = (path: string) => {
    setSelectedFiles((prev) => {
      const next = new Set(prev);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  };

  const selectExtraCopies = () => {
    if (!duplicates) return;
    const next = new Set<string>();
    for (const g of duplicates.groups) {
      g.files.slice(1).forEach((f) => next.add(f.path));
    }
    setSelectedFiles(next);
  };

  const selectedBytes = useMemo(() => {
    let total = 0;
    if (subTab === "map" && analysis) {
      for (const f of analysis.largestFiles) {
        if (selectedFiles.has(f.path)) total += f.sizeBytes;
      }
    } else if (subTab === "duplicates" && duplicates) {
      for (const g of duplicates.groups) {
        for (const f of g.files) {
          if (selectedFiles.has(f.path)) total += f.sizeBytes;
        }
      }
    }
    return total;
  }, [subTab, analysis, duplicates, selectedFiles]);

  const deleteSelected = async () => {
    setDeleting(true);
    setError(null);
    try {
      const res = await api.deleteFiles(Array.from(selectedFiles));
      setConfirmOpen(false);
      setSelectedFiles(new Set());
      pushToast({
        title: `${dict.deletedFilesToast}: ${formatBytes(res.freedBytes)}`,
        detail: `${res.deletedFiles} ${dict.filesCount}`,
        tone: "success",
      });
      onFilesDeleted();
      if (subTab === "map") await runAnalysis();
      else await runDuplicates();
    } catch (e) {
      setError(String(e));
      setConfirmOpen(false);
    } finally {
      setDeleting(false);
    }
  };

  const topSegments = useMemo(() => {
    if (!analysis) return [];
    return analysis.folders.slice(0, 6);
  }, [analysis]);

  const parentPath = parentOf(rootPath);

  return (
    <div className="mx-auto max-w-[1080px] space-y-5 pb-6">
      <PageHeader
        title={dict.storageTitle}
        subtitle={dict.storageSubtitle}
        actions={
          <SegmentedControl<SubTab>
            mode="tablist"
            idPrefix="stg"
            floating
            disabled={busy}
            ariaLabel={dict.storageTitle}
            value={subTab}
            onChange={(next) => {
              setSubTab(next);
              setSelectedFiles(new Set());
            }}
            options={[
              { id: "map", label: dict.tabDiskMap, icon: HardDrive },
              { id: "duplicates", label: dict.tabDuplicates, icon: Copy },
            ]}
          />
        }
      />

      {/* Controls */}
      <div className="glass-panel space-y-3 rounded-[var(--ws-radius-card)] p-4">
        <div className="flex flex-wrap items-center gap-2.5">
          {parentPath && (
            <button
              type="button"
              onClick={() => runAnalysis(parentPath)}
              disabled={busy}
              aria-label={dict.parentFolderBtn}
              title={dict.parentFolderBtn}
              className="btn-ghost flex h-9 w-9 shrink-0 items-center justify-center p-0"
            >
              <ArrowUp size={15} aria-hidden="true" />
            </button>
          )}
          <input
            type="text"
            value={rootPath}
            onChange={(e) => setRootPath(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                if (subTab === "map") runAnalysis();
                else runDuplicates();
              }
            }}
            aria-label={dict.rootPathLabel}
            placeholder={dict.rootPathPlaceholder}
            className="ws-input min-w-[220px] flex-1 px-3.5 py-2 font-mono text-[12.5px]"
          />
          <button
            type="button"
            onClick={handlePickFolder}
            className="btn-ghost inline-flex items-center gap-1.5 px-3.5 py-2 text-[12.5px] font-semibold"
          >
            <FolderOpen size={15} aria-hidden="true" />
            {dict.pickFolderBtn}
          </button>
          {subTab === "duplicates" && (
            <select
              value={minSizeKb}
              onChange={(e) => setMinSizeKb(Number(e.target.value))}
              aria-label={dict.minSizeLabel}
              className="ws-input px-3 py-2 text-[12.5px] font-semibold"
            >
              <option value={16}>≥ 16 KB</option>
              <option value={64}>≥ 64 KB</option>
              <option value={1024}>≥ 1 MB</option>
              <option value={10240}>≥ 10 MB</option>
            </select>
          )}
          <button
            ref={runBtnRef}
            type="button"
            onClick={() => (subTab === "map" ? runAnalysis() : runDuplicates())}
            disabled={busy || !rootPath.trim()}
            aria-busy={busy}
            className="btn-red inline-flex items-center gap-2 px-4 py-2 text-[13px] font-semibold"
          >
            <ArrowsClockwise
              size={14}
              aria-hidden="true"
              className={busy ? "motion-safe:animate-spin" : ""}
            />
            {subTab === "map" ? dict.analyzeStorageBtn : dict.findDuplicatesBtn}
          </button>
        </div>

        {roots.length > 0 && (
          <div className="flex flex-wrap gap-1.5">
            {roots.slice(0, 4).map((r) => (
              <button
                key={r}
                type="button"
                onClick={() => setRootPath(r)}
                aria-pressed={rootPath === r}
                className={`rounded-[8px] px-2.5 py-1 font-mono text-[11px] transition ${
                  rootPath === r
                    ? "bg-[var(--ws-active-bg)] text-[var(--ws-active-ink)]"
                    : "bg-[var(--ws-pill-bg)] text-[var(--ws-ink-secondary)] hover:bg-[var(--ws-pill-hover)]"
                }`}
              >
                {shortPath(r, 42)}
              </button>
            ))}
          </div>
        )}
      </div>

      {error && (
        <InlineBanner
          tone="error"
          body={error}
          onDismiss={() => setError(null)}
          dismissLabel={dict.close}
        />
      )}

      {/* Disk Map */}
      {subTab === "map" && (
        <div
          role="tabpanel"
          id="stg-panel-map"
          aria-labelledby="stg-tab-map"
        >
        {busy ? (
          <SkeletonList
            count={5}
            activity={{
              title: mapProgress
                ? lang === "hu"
                  ? mapProgress.stageHu
                  : mapProgress.stageEn
                : dict.progressStorageMap,
              detail: mapProgress?.detail ?? rootPath,
              current: mapProgress?.current ?? undefined,
              total: mapProgress?.total ?? undefined,
              longWaitHint: dict.progressStorageMapHint,
              tone: "crimson",
              onCancel: handleCancelStorage,
              cancelLabel: cancelling ? dict.cancellingOpLabel : dict.cancelOpBtn,
              cancelling,
            }}
          />
        ) : !analysis ? (
          <EmptyState
            icon={HardDrive}
            title={dict.tabDiskMap}
            description={dict.storageEmptyHint}
          />
        ) : (
          <div className="space-y-4">
            <div className="glass-panel rounded-[var(--ws-radius-card)] p-5">
              <div className="flex flex-wrap items-baseline justify-between gap-4">
                <div>
                  <div className="text-[12px] font-medium text-[var(--ws-ink-muted)]">
                    {dict.totalSizeLabel}
                  </div>
                  <div className="tabular-nums text-[28px] font-bold tracking-[-0.025em] text-[var(--ws-ink)]">
                    {formatBytes(analysis.totalBytes)}
                  </div>
                </div>
                <div className="tabular-nums text-[12.5px] text-[var(--ws-ink-muted)]">
                  {analysis.fileCount} {dict.filesCount} · {analysis.dirCount}{" "}
                  {dict.foldersCountLabel.toLowerCase()} · {analysis.durationMs} ms
                </div>
              </div>

              <div
                className="mt-4 flex h-3.5 overflow-hidden rounded-full bg-[var(--ws-pill-bg)]"
                aria-hidden="true"
              >
                {topSegments.map((seg, i) => (
                  <div
                    key={seg.path + seg.name}
                    style={{
                      width: `${Math.max(seg.sharePercent, 1.5)}%`,
                      backgroundColor: SEGMENT_VARS[i % SEGMENT_VARS.length],
                    }}
                  />
                ))}
              </div>

              <div className="mt-3 flex flex-wrap gap-3 text-[12px] text-[var(--ws-ink-secondary)]">
                {topSegments.map((seg, i) => (
                  <span
                    key={seg.path + seg.name}
                    className="inline-flex items-center gap-1.5"
                  >
                    <span
                      aria-hidden="true"
                      className="h-2.5 w-2.5 rounded-[3px]"
                      style={{
                        backgroundColor: SEGMENT_VARS[i % SEGMENT_VARS.length],
                      }}
                    />
                    <span className="max-w-[140px] truncate font-medium">
                      {seg.name}
                    </span>
                    <span className="tabular-nums text-[var(--ws-ink-muted)]">
                      {seg.sharePercent.toFixed(0)}%
                    </span>
                  </span>
                ))}
              </div>
            </div>

            <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
              <div className="glass-panel rounded-[var(--ws-radius-card)] p-5">
                <h2 className="mb-3 text-[13.5px] font-semibold text-[var(--ws-ink)]">
                  {dict.topFoldersTitle}
                </h2>
                <ul className="space-y-2">
                  {analysis.folders.slice(0, 10).map((f) => {
                    const drillable =
                      f.path !== analysis.rootPath && f.name !== "Other";
                    return (
                      <li key={f.path + f.name}>
                        <button
                          type="button"
                          disabled={!drillable}
                          onClick={() => drillable && runAnalysis(f.path)}
                          className="w-full space-y-1 rounded-[10px] p-1.5 text-left transition hover:bg-[var(--ws-row-hover)] disabled:cursor-default disabled:hover:bg-transparent"
                        >
                          <div className="flex items-center justify-between gap-3 text-[12.5px]">
                            <span className="flex min-w-0 items-center gap-2 font-medium text-[var(--ws-ink)]">
                              <Folder
                                size={14}
                                weight="duotone"
                                aria-hidden="true"
                                className="shrink-0 text-[var(--ws-ink-muted)]"
                              />
                              <span className="truncate">{f.name}</span>
                            </span>
                            <span className="tabular-nums shrink-0 font-semibold text-[var(--ws-ink)]">
                              {formatBytes(f.sizeBytes)}
                            </span>
                          </div>
                          <div className="h-1.5 overflow-hidden rounded-full bg-[var(--ws-pill-bg)]">
                            <div
                              className="h-full w-full origin-left rounded-full bg-[var(--ws-ink)]"
                              style={{
                                transform: `scaleX(${Math.max(
                                  0.02,
                                  f.sharePercent / 100
                                )})`,
                              }}
                            />
                          </div>
                        </button>
                      </li>
                    );
                  })}
                </ul>
              </div>

              <div className="glass-panel rounded-[var(--ws-radius-card)] p-5">
                <h2 className="mb-3 text-[13.5px] font-semibold text-[var(--ws-ink)]">
                  {dict.extensionsTitle}
                </h2>
                <ul className="space-y-2.5">
                  {analysis.extensions.slice(0, 10).map((ext) => (
                    <li key={ext.extension} className="space-y-1">
                      <div className="flex items-center justify-between gap-3 text-[12.5px]">
                        <span className="font-mono font-semibold text-[var(--ws-ink)]">
                          {ext.extension === "(none)"
                            ? ext.extension
                            : `.${ext.extension}`}
                        </span>
                        <span className="tabular-nums text-[var(--ws-ink-secondary)]">
                          {formatBytes(ext.sizeBytes)} · {ext.fileCount}
                        </span>
                      </div>
                      <div className="h-1.5 overflow-hidden rounded-full bg-[var(--ws-pill-bg)]">
                        <div
                          className="h-full w-full origin-left rounded-full bg-[var(--ws-ink)]"
                          style={{
                            transform: `scaleX(${Math.max(
                              0.02,
                              ext.sharePercent / 100
                            )})`,
                          }}
                        />
                      </div>
                    </li>
                  ))}
                </ul>
              </div>
            </div>

            <div className="glass-panel overflow-hidden rounded-[var(--ws-radius-card)]">
              <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--ws-glass-border)] px-5 py-3.5">
                <h2 className="text-[13.5px] font-semibold text-[var(--ws-ink)]">
                  {dict.largestFilesTitle}
                </h2>
                {selectedFiles.size > 0 && (
                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      onClick={() => setSelectedFiles(new Set())}
                      className="btn-ghost rounded-[8px] px-2.5 py-1 text-[12px] font-semibold"
                    >
                      {dict.selectNone}
                    </button>
                    <button
                      type="button"
                      onClick={() => setConfirmOpen(true)}
                      className="btn-red inline-flex items-center gap-1.5 px-3 py-1.5 text-[12px] font-semibold"
                    >
                      <Trash size={13} aria-hidden="true" />
                      {dict.deleteSelectedBtn} ({selectedFiles.size} ·{" "}
                      {formatBytes(selectedBytes)})
                    </button>
                  </div>
                )}
              </div>
              <div className="max-h-80 overflow-y-auto divide-y divide-[var(--ws-glass-border)]">
                {analysis.largestFiles.map((f) => (
                  <label
                    key={f.path}
                    className="flex cursor-pointer items-center justify-between gap-3 px-5 py-2.5 text-[12.5px] transition hover:bg-[var(--ws-row-hover)]"
                  >
                    <div className="flex min-w-0 items-center gap-3">
                      <input
                        type="checkbox"
                        className="ws-check"
                        checked={selectedFiles.has(f.path)}
                        onChange={() => toggleFile(f.path)}
                      />
                      <FileIcon
                        size={14}
                        aria-hidden="true"
                        className="shrink-0 text-[var(--ws-ink-muted)]"
                      />
                      <div className="min-w-0">
                        <div className="truncate font-semibold text-[var(--ws-ink)]">
                          {f.name}
                        </div>
                        <div className="truncate font-mono text-[11px] text-[var(--ws-ink-muted)]">
                          {shortPath(f.path, 76)}
                        </div>
                      </div>
                    </div>
                    <span className="tabular-nums shrink-0 font-semibold text-[var(--ws-ink)]">
                      {formatBytes(f.sizeBytes)}
                    </span>
                  </label>
                ))}
              </div>
            </div>
          </div>
        )}
        </div>
      )}

      {/* Duplicates */}
      {subTab === "duplicates" && (
        <div
          role="tabpanel"
          id="stg-panel-duplicates"
          aria-labelledby="stg-tab-duplicates"
        >
        {busy ? (
          <SkeletonList
            count={4}
            activity={{
              title: dupProgress
                ? lang === "hu"
                  ? dupProgress.stageHu
                  : dupProgress.stageEn
                : dict.progressStorageDup,
              detail: dupProgress?.detail ?? rootPath,
              current: dupProgress?.current ?? undefined,
              total: dupProgress?.total ?? undefined,
              longWaitHint: dict.progressStorageDupHint,
              tone: "crimson",
              onCancel: handleCancelStorage,
              cancelLabel: cancelling ? dict.cancellingOpLabel : dict.cancelOpBtn,
              cancelling,
            }}
          />
        ) : !duplicates ? (
          <EmptyState
            icon={Copy}
            title={dict.tabDuplicates}
            description={dict.storageEmptyHint}
          />
        ) : duplicates.groups.length === 0 ? (
          <EmptyState icon={Copy} title={dict.noDuplicatesFound} />
        ) : (
          <div className="space-y-4">
            <div className="glass-panel flex flex-wrap items-center justify-between gap-3 rounded-[var(--ws-radius-card)] px-5 py-4">
              <div className="flex items-center gap-6">
                <div>
                  <div className="text-[12px] font-medium text-[var(--ws-ink-muted)]">
                    {dict.wastedSpaceLabel}
                  </div>
                  <div className="tabular-nums text-[22px] font-bold text-[var(--ws-red-text)]">
                    {formatBytes(duplicates.totalWastedBytes)}
                  </div>
                </div>
                <div>
                  <div className="text-[12px] font-medium text-[var(--ws-ink-muted)]">
                    {dict.duplicateGroupsLabel}
                  </div>
                  <div className="tabular-nums text-[22px] font-bold text-[var(--ws-ink)]">
                    {duplicates.groups.length}
                  </div>
                </div>
              </div>

              <div className="flex flex-wrap gap-2">
                <button
                  type="button"
                  onClick={selectExtraCopies}
                  className="btn-ghost px-3.5 py-2 text-[12.5px] font-semibold"
                >
                  {dict.selectExtraCopies}
                </button>
                <button
                  type="button"
                  onClick={() => setConfirmOpen(true)}
                  disabled={selectedFiles.size === 0}
                  className="btn-red inline-flex items-center gap-1.5 px-3.5 py-2 text-[12.5px] font-semibold"
                >
                  <Trash size={14} aria-hidden="true" />
                  {dict.deleteSelectedBtn} ({selectedFiles.size}
                  {selectedBytes > 0 ? ` · ${formatBytes(selectedBytes)}` : ""})
                </button>
              </div>
            </div>

            <div className="space-y-3">
              {duplicates.groups.map((g) => (
                <div
                  key={g.hash}
                  className="glass-panel overflow-hidden rounded-[var(--ws-radius-card)]"
                >
                  <div className="flex items-center justify-between border-b border-[var(--ws-glass-border)] px-5 py-2.5 text-[12px]">
                    <span className="font-mono text-[var(--ws-ink-muted)]">
                      SHA-256: {g.hash.slice(0, 14)}...
                    </span>
                    <span className="tabular-nums font-semibold text-[var(--ws-ink)]">
                      {formatBytes(g.sizeBytes)} × {g.files.length}
                    </span>
                  </div>
                  <div className="divide-y divide-[var(--ws-glass-border)]">
                    {g.files.map((f, idx) => (
                      <label
                        key={f.path}
                        className="flex cursor-pointer items-center justify-between gap-3 px-5 py-2.5 text-[12.5px] transition hover:bg-[var(--ws-row-hover)]"
                      >
                        <div className="flex min-w-0 items-center gap-3">
                          <input
                            type="checkbox"
                            className="ws-check"
                            checked={selectedFiles.has(f.path)}
                            onChange={() => toggleFile(f.path)}
                          />
                          <div className="min-w-0">
                            <div className="flex items-center gap-2">
                              <span className="truncate font-semibold text-[var(--ws-ink)]">
                                {f.name}
                              </span>
                              {idx === 0 && (
                                <span className="rounded-[6px] bg-[var(--ws-pill-bg)] px-1.5 py-0.5 text-[10.5px] font-semibold text-[var(--ws-ink-secondary)]">
                                  #1
                                </span>
                              )}
                            </div>
                            <div className="truncate font-mono text-[11px] text-[var(--ws-ink-muted)]">
                              {shortPath(f.path, 80)}
                            </div>
                          </div>
                        </div>
                      </label>
                    ))}
                  </div>
                </div>
              ))}
            </div>
          </div>
        )}
        </div>
      )}

      <ConfirmModal
        open={confirmOpen}
        title={dict.dupConfirmTitle}
        body={dict.dupConfirmBody}
        highlights={Array.from(selectedFiles).map((p) => shortPath(p, 52))}
        moreLabel={dict.moreItems}
        confirmLabel={dict.confirmDelete}
        cancelLabel={dict.cancel}
        onConfirm={deleteSelected}
        onCancel={() => setConfirmOpen(false)}
        busy={deleting}
        busyLabel={dict.progressStorageDel}
      />
    </div>
  );
}
