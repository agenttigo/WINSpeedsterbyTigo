import { useEffect, useId, useState } from "react";
import { X } from "@phosphor-icons/react";

export interface LoadingActivityBarProps {
  title: string;
  detail?: string;
  longWaitHint?: string;
  longWaitThresholdSec?: number;
  current?: number;
  total?: number;
  valueFormat?: "ratio" | "percent";
  variant?: "panel" | "embedded" | "compact";
  tone?: "crimson" | "obsidian";
  showElapsed?: boolean;
  onCancel?: () => void;
  cancelLabel?: string;
  cancelling?: boolean;
  className?: string;
}

export function useElapsedSeconds(active: boolean): number {
  const [elapsed, setElapsed] = useState(0);

  useEffect(() => {
    if (!active) {
      setElapsed(0);
      return;
    }
    const startedAt = Date.now();
    setElapsed(0);
    const id = window.setInterval(() => {
      setElapsed(Math.floor((Date.now() - startedAt) / 1000));
    }, 1000);
    return () => window.clearInterval(id);
  }, [active]);

  return elapsed;
}

function formatElapsed(sec: number): string {
  const m = Math.floor(sec / 60);
  const s = sec % 60;
  return `${m}:${String(s).padStart(2, "0")}`;
}

export function LoadingActivityBar({
  title,
  detail,
  longWaitHint,
  longWaitThresholdSec = 10,
  current,
  total,
  valueFormat = "ratio",
  variant = "panel",
  tone = "crimson",
  showElapsed = true,
  onCancel,
  cancelLabel,
  cancelling = false,
  className = "",
}: LoadingActivityBarProps) {
  const labelId = useId();
  const elapsedSec = useElapsedSeconds(true);

  const isDeterminate =
    typeof current === "number" &&
    typeof total === "number" &&
    total > 0 &&
    current >= 0;

  const pct = isDeterminate
    ? Math.max(0.02, Math.min(1, current / total))
    : 0;
  const pctText = isDeterminate ? `${Math.round((current / total) * 100)}%` : "";
  const formattedValue =
    isDeterminate && valueFormat === "percent" ? pctText : `${current} / ${total}`;

  const showHint = Boolean(longWaitHint && elapsedSec >= longWaitThresholdSec);
  const secondaryText = showHint ? longWaitHint : detail;

  const toneColor = tone === "obsidian" ? "var(--ws-ink)" : "var(--ws-red)";
  const containerClass =
    variant === "panel"
      ? "glass-panel rounded-[var(--ws-radius-card)] px-5 py-3.5"
      : variant === "embedded"
      ? "border-b border-[var(--ws-glass-border)] bg-[var(--ws-subtle-bg)] px-5 py-3.5"
      : "rounded-[12px] border border-[var(--ws-glass-border)] bg-[var(--ws-subtle-bg)] px-3.5 py-2.5";

  return (
    <div className={`${containerClass} space-y-2 ${className}`}>
      <div className="flex flex-wrap items-start justify-between gap-x-3 gap-y-2">
        <div className="flex min-w-[200px] flex-1 items-start gap-2.5">
          {/* Decorative live indicator dot sits outside aria-live */}
          <span
            aria-hidden="true"
            className="relative mt-[5px] flex h-2 w-2 shrink-0 items-center justify-center"
          >
            <span
              className="ws-live-ring absolute inset-0 rounded-full"
              style={{ backgroundColor: toneColor }}
            />
            <span
              className="relative h-2 w-2 rounded-full"
              style={{ backgroundColor: toneColor }}
            />
          </span>

          {/* Screen readers announce operation stage changes (and cancelling state) */}
          <div className="min-w-0 flex-1">
            <div
              id={labelId}
              role="status"
              aria-live="polite"
              aria-atomic="true"
              className={`${
                variant === "compact" ? "text-[12.5px]" : "text-[13.5px]"
              } font-semibold leading-snug text-[var(--ws-ink)]`}
            >
              {cancelling && cancelLabel ? `${title} (${cancelLabel})` : title}
            </div>
            {secondaryText && (
              <div
                className={`mt-0.5 text-[12px] leading-snug text-[var(--ws-ink-muted)] ${
                  variant === "compact" ? "truncate" : "break-words"
                }`}
              >
                {secondaryText}
              </div>
            )}
          </div>
        </div>

        {/* Elapsed timer, batch counter & cancel action sit OUTSIDE aria-live to prevent SR spam */}
        <div className="tabular-nums shrink-0 flex items-center gap-2 pt-0.5 text-[11.5px] font-medium text-[var(--ws-ink-muted)]">
          {isDeterminate && (
            <span className="font-semibold text-[var(--ws-ink)]">
              {formattedValue}
            </span>
          )}
          {showElapsed && (
            <span aria-hidden="true">{formatElapsed(elapsedSec)}</span>
          )}
          {onCancel && cancelLabel && (
            <button
              type="button"
              onClick={() => {
                if (!cancelling) onCancel();
              }}
              aria-disabled={cancelling || undefined}
              className={`btn-ghost ml-1 inline-flex min-h-[28px] items-center gap-1 rounded-[8px] px-2.5 py-1.5 text-[11.5px] font-semibold ${
                cancelling ? "cursor-wait opacity-60" : ""
              }`}
            >
              <X size={12} aria-hidden="true" />
              {cancelLabel}
            </button>
          )}
        </div>
      </div>

      {/* Progress bar: omit aria-valuenow/min/max when indeterminate (WCAG 4.1.2) */}
      <div
        role="progressbar"
        aria-labelledby={labelId}
        aria-valuemin={isDeterminate ? 0 : undefined}
        aria-valuemax={isDeterminate ? total : undefined}
        aria-valuenow={isDeterminate ? current : undefined}
        aria-valuetext={isDeterminate ? formattedValue : undefined}
        className="ws-progress-track"
        style={{ color: toneColor }}
      >
        {isDeterminate ? (
          <div
            className="ws-bar-determinate"
            style={{
              backgroundColor: toneColor,
              transform: `scaleX(${pct})`,
            }}
          />
        ) : (
          <>
            <div
              className="ws-bar-sweep-primary"
              style={{ backgroundColor: toneColor }}
            />
            <div
              className="ws-bar-sweep-secondary"
              style={{ backgroundColor: toneColor }}
            />
          </>
        )}
      </div>
    </div>
  );
}
