import type { ReactNode } from "react";
import { Info, Warning, WarningCircle, X } from "@phosphor-icons/react";

interface InlineBannerProps {
  tone: "error" | "warning" | "info";
  title?: string;
  body: string;
  action?: ReactNode;
  onDismiss?: () => void;
  dismissLabel?: string;
}

export function InlineBanner({
  tone,
  title,
  body,
  action,
  onDismiss,
  dismissLabel = "Dismiss",
}: InlineBannerProps) {
  const Icon =
    tone === "error" ? WarningCircle : tone === "warning" ? Warning : Info;
  const isAlert = tone === "error" || tone === "warning";
  const toneCls =
    tone === "error" || tone === "warning"
      ? "border-[var(--ws-red-ring)] bg-[var(--ws-red-soft)] text-[var(--ws-red-text)]"
      : "border-[var(--ws-input-border)] bg-[var(--ws-subtle-bg)] text-[var(--ws-ink)]";

  return (
    <div
      role={isAlert ? "alert" : "status"}
      className={`flex flex-wrap items-center gap-3 rounded-[14px] border px-4 py-3 text-[13px] ${toneCls}`}
    >
      <Icon size={17} weight="duotone" aria-hidden="true" className="shrink-0" />
      <div className="min-w-0 flex-1">
        {title && <div className="font-semibold">{title}</div>}
        <div className={title ? "mt-0.5" : "font-medium"}>{body}</div>
      </div>
      {action && <div className="shrink-0">{action}</div>}
      {onDismiss && (
        <button
          type="button"
          onClick={onDismiss}
          aria-label={dismissLabel}
          className="rounded-lg p-1 opacity-75 transition hover:bg-black/[0.06] hover:opacity-100 dark:hover:bg-white/[0.1]"
        >
          <X size={14} aria-hidden="true" />
        </button>
      )}
    </div>
  );
}
