import { useState } from "react";
import {
  ArrowCounterClockwise,
  ArrowsClockwise,
  ClockCounterClockwise,
  Plus,
  ShieldCheck,
  Trash,
} from "@phosphor-icons/react";
import { ConfirmModal } from "../components/ConfirmModal";
import { InlineBanner } from "../components/ui/InlineBanner";
import {
  LoadingActivityBar,
  PageHeader,
  SkeletonList,
} from "../components/ui/Primitives";
import { useToast } from "../components/ui/ToastProvider";
import { api } from "../lib/api";
import { formatDateTime } from "../lib/format";
import type { Dict } from "../lib/i18n";
import type { HistoryEntry, Lang, RestorePointInfo } from "../lib/types";

interface RollbackViewProps {
  restorePoints: RestorePointInfo[];
  history: HistoryEntry[];
  loading: boolean;
  isElevated: boolean;
  isDirectElevated: boolean;
  onRestorePointsChange: (pts: RestorePointInfo[]) => void;
  onRefresh: () => Promise<void>;
  lang: Lang;
  dict: Dict;
}

export function RollbackView({
  restorePoints,
  history,
  loading,
  isElevated,
  isDirectElevated,
  onRestorePointsChange,
  onRefresh,
  lang,
  dict,
}: RollbackViewProps) {
  const [description, setDescription] = useState("");
  const [creating, setCreating] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const [undoingId, setUndoingId] = useState<string | null>(null);
  const [confirmClearOpen, setConfirmClearOpen] = useState(false);
  const [clearing, setClearing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const { pushToast } = useToast();

  const handleRefreshPoints = async () => {
    setRefreshing(true);
    setError(null);
    try {
      const pts = await api.listRestorePoints(true);
      onRestorePointsChange(pts);
      pushToast({ title: dict.rpRefreshedToast, tone: "info", durationMs: 2400 });
    } catch (e) {
      setError(String(e));
    } finally {
      setRefreshing(false);
    }
  };

  const handleUndo = async (entry: HistoryEntry) => {
    setUndoingId(entry.id);
    setError(null);
    try {
      await api.undoHistoryEntry(entry.id);
      await onRefresh();
      pushToast({ title: dict.undoneToast, tone: "success" });
    } catch (e) {
      setError(String(e));
    } finally {
      setUndoingId(null);
    }
  };

  const handleCreate = async () => {
    setCreating(true);
    setError(null);
    try {
      await api.createRestorePoint(description);
      setDescription("");
      await onRefresh();
      pushToast({ title: dict.createdRpToast, tone: "success" });
    } catch (e) {
      setError(String(e));
    } finally {
      setCreating(false);
    }
  };

  const handleClearHistory = async () => {
    setClearing(true);
    setError(null);
    try {
      await api.clearHistory();
      setConfirmClearOpen(false);
      await onRefresh();
      pushToast({ title: dict.clearedHistoryToast, tone: "info" });
    } catch (e) {
      setError(String(e));
      setConfirmClearOpen(false);
    } finally {
      setClearing(false);
    }
  };

  return (
    <div className="mx-auto max-w-[1080px] space-y-5 pb-6">
      <PageHeader title={dict.rollbackTitle} subtitle={dict.rollbackSubtitle} />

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

      {/* Restore Points */}
      <section className="glass-panel space-y-4 rounded-[var(--ws-radius-card)] p-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <h2 className="flex items-center gap-2 text-[14.5px] font-semibold text-[var(--ws-ink)]">
            <ShieldCheck size={18} weight="duotone" aria-hidden="true" />
            {dict.restorePointsTitle}
          </h2>
          <div className="flex flex-wrap items-center gap-2">
            <input
              type="text"
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !creating && isElevated) handleCreate();
              }}
              aria-label={dict.createRpPlaceholder}
              placeholder={dict.createRpPlaceholder}
              className="ws-input w-64 px-3 py-1.5 text-[12.5px]"
            />
            <button
              type="button"
              onClick={handleRefreshPoints}
              disabled={refreshing || creating || !isElevated}
              aria-busy={refreshing}
              className="btn-ghost inline-flex items-center gap-1.5 px-3 py-1.5 text-[12.5px] font-semibold"
            >
              <ArrowsClockwise
                size={14}
                aria-hidden="true"
                className={refreshing ? "motion-safe:animate-spin" : ""}
              />
              {isDirectElevated ? dict.refreshRpBtn : dict.refreshRpUacBtn}
            </button>
            <button
              type="button"
              onClick={handleCreate}
              disabled={creating || refreshing || !isElevated}
              aria-busy={creating}
              className="btn-dark inline-flex items-center gap-1.5 px-3.5 py-1.5 text-[12.5px] font-semibold"
            >
              <Plus size={14} aria-hidden="true" />
              {dict.createRpBtn}
            </button>
          </div>
        </div>

        {creating && (
          <LoadingActivityBar
            variant="compact"
            tone="crimson"
            title={dict.progressRpCreate}
            longWaitHint={dict.progressRpCreateHint}
          />
        )}

        {loading || refreshing ? (
          <SkeletonList
            count={3}
            activity={{ title: dict.progressRpLoad, tone: "obsidian" }}
          />
        ) : restorePoints.length === 0 ? (
          <div className="space-y-2 py-5 text-center">
            <p className="text-[13px] text-[var(--ws-ink-muted)]">
              {dict.noRestorePoints}
            </p>
            {!isDirectElevated && isElevated && (
              <p className="mx-auto max-w-lg text-[12px] text-[var(--ws-ink-secondary)]">
                {dict.rpCacheHint}
              </p>
            )}
          </div>
        ) : (
          <div className="divide-y divide-[var(--ws-glass-border)] rounded-[14px] border border-[var(--ws-glass-border)] bg-[var(--ws-subtle-bg)]">
            {restorePoints.map((rp) => (
              <div
                key={`${rp.sequenceNumber}-${rp.createdAt}`}
                className="flex flex-wrap items-center justify-between gap-3 px-4 py-3 text-[13px]"
              >
                <div className="flex items-center gap-3">
                  <span className="tabular-nums rounded-[6px] bg-[var(--ws-pill-bg)] px-2 py-0.5 text-[11px] font-bold text-[var(--ws-ink)]">
                    #{rp.sequenceNumber}
                  </span>
                  <div>
                    <div className="flex items-center gap-2 font-semibold text-[var(--ws-ink)]">
                      <span>{rp.description}</span>
                      {rp.isMock && (
                        <span className="rounded-[6px] bg-[var(--ws-red-soft)] px-1.5 py-0.5 text-[10px] font-bold text-[var(--ws-red-text)]">
                          {dict.mockTag}
                        </span>
                      )}
                    </div>
                    <div className="text-[11.5px] text-[var(--ws-ink-muted)]">
                      {rp.restorePointType}
                    </div>
                  </div>
                </div>
                <span className="tabular-nums text-[12px] text-[var(--ws-ink-muted)]">
                  {formatDateTime(rp.createdAt, lang)}
                </span>
              </div>
            ))}
          </div>
        )}
      </section>

      {/* Action History */}
      <section className="glass-panel space-y-4 rounded-[var(--ws-radius-card)] p-5">
        <div className="flex items-center justify-between gap-3">
          <h2 className="flex items-center gap-2 text-[14.5px] font-semibold text-[var(--ws-ink)]">
            <ClockCounterClockwise size={18} weight="duotone" aria-hidden="true" />
            {dict.historyTitle}
          </h2>
          {history.length > 0 && (
            <button
              type="button"
              onClick={() => setConfirmClearOpen(true)}
              className="btn-ghost inline-flex items-center gap-1.5 px-3 py-1.5 text-[12px] font-semibold text-[var(--ws-red-text)]"
            >
              <Trash size={13} aria-hidden="true" />
              {dict.clearHistoryBtn}
            </button>
          )}
        </div>

        {undoingId !== null && (
          <LoadingActivityBar
            variant="compact"
            tone="crimson"
            title={dict.progressUndo}
          />
        )}

        {history.length === 0 ? (
          <p className="py-8 text-center text-[13px] text-[var(--ws-ink-muted)]">
            {dict.noActivityYet}
          </p>
        ) : (
          <ul className="divide-y divide-[var(--ws-glass-border)]">
            {history.map((entry) => {
              const summary = lang === "hu" ? entry.summaryHu : entry.summaryEn;
              const isDestructive =
                entry.action === "clean" ||
                entry.action === "delete_files" ||
                entry.action === "quarantine" ||
                entry.action === "quarantine_delete";
              return (
                <li
                  key={entry.id}
                  className="flex flex-wrap items-center justify-between gap-3 py-3 text-[13px]"
                >
                  <div className="flex min-w-0 items-center gap-2.5">
                    <span
                      aria-hidden="true"
                      className={`h-1.5 w-1.5 shrink-0 rounded-full ${
                        isDestructive
                          ? "bg-[var(--ws-red)]"
                          : "bg-[var(--ws-ink-muted)]"
                      }`}
                    />
                    <span
                      className={`font-semibold ${
                        entry.reverted
                          ? "text-[var(--ws-ink-muted)] line-through"
                          : "text-[var(--ws-ink)]"
                      }`}
                    >
                      {summary}
                    </span>
                    {entry.isMock && (
                      <span className="rounded-[6px] bg-[var(--ws-pill-bg)] px-1.5 py-0.5 text-[10px] font-bold text-[var(--ws-ink-muted)]">
                        {dict.mockTag}
                      </span>
                    )}
                    {entry.reverted && (
                      <span className="rounded-[6px] bg-[var(--ws-pill-bg)] px-1.5 py-0.5 text-[10.5px] font-semibold text-[var(--ws-ink-muted)]">
                        {dict.revertedBadge}
                      </span>
                    )}
                  </div>
                  <div className="flex items-center gap-3">
                    {entry.reversible && !entry.reverted && (
                      <button
                        type="button"
                        disabled={undoingId === entry.id}
                        aria-label={`${dict.undoBtn}: ${summary}`}
                        onClick={() => handleUndo(entry)}
                        className="btn-ghost inline-flex items-center gap-1 rounded-[8px] px-2.5 py-1 text-[11.5px] font-semibold"
                      >
                        <ArrowCounterClockwise size={12} aria-hidden="true" />
                        {dict.undoBtn}
                      </button>
                    )}
                    <span className="tabular-nums text-[12px] text-[var(--ws-ink-muted)]">
                      {formatDateTime(entry.timestamp, lang)}
                    </span>
                  </div>
                </li>
              );
            })}
          </ul>
        )}
      </section>

      <ConfirmModal
        open={confirmClearOpen}
        title={dict.clearHistoryConfirmTitle}
        body={dict.clearHistoryConfirmBody}
        confirmLabel={dict.clearHistoryBtn}
        cancelLabel={dict.cancel}
        onConfirm={handleClearHistory}
        onCancel={() => setConfirmClearOpen(false)}
        busy={clearing}
      />
    </div>
  );
}
