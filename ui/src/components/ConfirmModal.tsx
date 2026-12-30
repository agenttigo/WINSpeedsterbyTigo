import { useEffect, useId, useRef } from "react";
import { Warning } from "@phosphor-icons/react";
import { LoadingActivityBar } from "./ui/LoadingActivityBar";

interface ConfirmModalProps {
  open: boolean;
  title: string;
  body: string;
  highlights?: string[];
  moreLabel?: (count: number) => string;
  confirmLabel: string;
  cancelLabel: string;
  onConfirm: () => void;
  onCancel: () => void;
  busy?: boolean;
  busyLabel?: string;
  busyHint?: string;
  busyDetail?: string;
  busyCurrent?: number;
  busyTotal?: number;
}

const MAX_HIGHLIGHTS = 8;

export function ConfirmModal({
  open,
  title,
  body,
  highlights = [],
  moreLabel,
  confirmLabel,
  cancelLabel,
  onConfirm,
  onCancel,
  busy = false,
  busyLabel,
  busyHint,
  busyDetail,
  busyCurrent,
  busyTotal,
}: ConfirmModalProps) {
  const titleId = useId();
  const bodyId = useId();
  const dialogRef = useRef<HTMLDivElement>(null);
  const cancelBtnRef = useRef<HTMLButtonElement>(null);
  const prevFocusRef = useRef<HTMLElement | null>(null);

  useEffect(() => {
    if (!open) return;
    prevFocusRef.current = document.activeElement as HTMLElement | null;
    const focusTimer = window.setTimeout(() => cancelBtnRef.current?.focus(), 0);

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !busy) {
        e.preventDefault();
        onCancel();
        return;
      }
      if (e.key === "Tab" && dialogRef.current) {
        const focusable = dialogRef.current.querySelectorAll<HTMLElement>(
          'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])'
        );
        if (focusable.length === 0) return;
        const first = focusable[0];
        const last = focusable[focusable.length - 1];
        if (e.shiftKey && document.activeElement === first) {
          e.preventDefault();
          last.focus();
        } else if (!e.shiftKey && document.activeElement === last) {
          e.preventDefault();
          first.focus();
        }
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.clearTimeout(focusTimer);
      window.removeEventListener("keydown", onKeyDown);
      prevFocusRef.current?.focus?.();
    };
  }, [open, busy, onCancel]);

  if (!open) return null;

  const visible = highlights.slice(0, MAX_HIGHLIGHTS);
  const overflow = Math.max(0, highlights.length - visible.length);

  return (
    <div
      className="fixed inset-0 z-[var(--ws-z-modal)] flex items-center justify-center bg-black/35 p-4 backdrop-blur-[6px]"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget && !busy) onCancel();
      }}
    >
      <div
        ref={dialogRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        aria-describedby={bodyId}
        className="glass-bezel glass-chrome ws-modal-enter w-full max-w-md"
      >
        <div className="glass-bezel-core p-6">
          <div className="flex items-start gap-3.5">
            <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-[12px] bg-[var(--ws-red-soft)] text-[var(--ws-red-text)]">
              <Warning size={20} weight="duotone" aria-hidden="true" />
            </div>
            <div className="min-w-0">
              <h2
                id={titleId}
                className="text-[16px] font-semibold leading-snug tracking-[-0.015em] text-[var(--ws-ink)]"
              >
                {title}
              </h2>
              <p
                id={bodyId}
                className="mt-1 text-[13px] leading-[1.5] text-[var(--ws-ink-secondary)]"
              >
                {body}
              </p>
            </div>
          </div>

          {visible.length > 0 && (
            <ul className="glass-subtle mt-4 max-h-44 space-y-1.5 overflow-y-auto rounded-[12px] p-3 text-[12.5px] text-[var(--ws-ink)]">
              {visible.map((item, idx) => (
                <li
                  key={`${item}-${idx}`}
                  className="truncate border-l-2 border-[var(--ws-red)] pl-2.5 font-mono text-[11.5px]"
                >
                  {item}
                </li>
              ))}
              {overflow > 0 && (
                <li className="pl-2.5 text-[11.5px] font-medium text-[var(--ws-ink-muted)]">
                  {moreLabel ? moreLabel(overflow) : `+${overflow}`}
                </li>
              )}
            </ul>
          )}

          {busy && (
            <LoadingActivityBar
              variant="compact"
              tone="crimson"
              title={busyLabel ?? confirmLabel}
              detail={busyDetail}
              longWaitHint={busyHint}
              current={busyCurrent}
              total={busyTotal}
              className="mt-4"
            />
          )}

          <div className="mt-5 flex justify-end gap-2.5">
            <button
              ref={cancelBtnRef}
              type="button"
              onClick={onCancel}
              disabled={busy}
              className="btn-ghost px-4 py-2 text-[13px] font-semibold"
            >
              {cancelLabel}
            </button>
            <button
              type="button"
              onClick={onConfirm}
              disabled={busy}
              className="btn-red px-4 py-2 text-[13px] font-semibold"
            >
              {confirmLabel}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
