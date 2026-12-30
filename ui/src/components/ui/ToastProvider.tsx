import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { CheckCircle, Info, WarningCircle, X } from "@phosphor-icons/react";

export type ToastTone = "success" | "info" | "error";

export interface ToastOptions {
  title: string;
  detail?: string;
  tone?: ToastTone;
  durationMs?: number;
  action?: {
    label: string;
    onClick: () => void | Promise<void>;
  };
}

interface ToastRecord extends ToastOptions {
  id: number;
  tone: ToastTone;
}

interface ToastContextValue {
  pushToast: (opts: ToastOptions) => void;
  setCloseLabel: (label: string) => void;
}

const ToastContext = createContext<ToastContextValue | null>(null);

export function useToast(): ToastContextValue {
  const ctx = useContext(ToastContext);
  if (!ctx) {
    return { pushToast: () => {}, setCloseLabel: () => {} };
  }
  return ctx;
}

export function ToastProvider({
  children,
}: {
  children: ReactNode;
}) {
  const [closeLabel, setCloseLabel] = useState("Bezárás");
  const [toasts, setToasts] = useState<ToastRecord[]>([]);
  const nextId = useRef(1);
  const timers = useRef<Map<number, number>>(new Map());

  const dismiss = useCallback((id: number) => {
    const t = timers.current.get(id);
    if (t !== undefined) {
      window.clearTimeout(t);
      timers.current.delete(id);
    }
    setToasts((prev) => prev.filter((item) => item.id !== id));
  }, []);

  const pushToast = useCallback(
    (opts: ToastOptions) => {
      const id = nextId.current++;
      const tone: ToastTone = opts.tone ?? "info";
      const record: ToastRecord = { ...opts, id, tone };
      setToasts((prev) => [...prev.slice(-3), record]);
      const delay = opts.durationMs ?? (opts.action ? 6000 : 4200);
      const timer = window.setTimeout(() => dismiss(id), delay);
      timers.current.set(id, timer);
    },
    [dismiss]
  );

  useEffect(() => {
    const activeTimers = timers.current;
    return () => {
      activeTimers.forEach((t) => window.clearTimeout(t));
      activeTimers.clear();
    };
  }, []);

  return (
    <ToastContext.Provider value={{ pushToast, setCloseLabel }}>
      {children}
      <div
        className="pointer-events-none fixed bottom-5 right-5 z-[var(--ws-z-toast)] flex w-[340px] max-w-[calc(100vw-2.5rem)] flex-col gap-2.5"
        aria-live="polite"
        aria-relevant="additions"
      >
        {toasts.map((t) => {
          const Icon =
            t.tone === "error"
              ? WarningCircle
              : t.tone === "success"
              ? CheckCircle
              : Info;
          return (
            <div
              key={t.id}
              role={t.tone === "error" ? "alert" : "status"}
              className="glass-chrome ws-modal-enter pointer-events-auto flex items-start gap-3 rounded-[16px] px-4 py-3"
            >
              <Icon
                size={18}
                weight="duotone"
                aria-hidden="true"
                className={`mt-0.5 shrink-0 ${
                  t.tone === "error"
                    ? "text-[var(--ws-red-text)]"
                    : "text-[var(--ws-ink)]"
                }`}
              />
              <div className="min-w-0 flex-1">
                <div className="text-[13px] font-semibold text-[var(--ws-ink)]">
                  {t.title}
                </div>
                {t.detail && (
                  <div className="mt-0.5 text-[12px] text-[var(--ws-ink-secondary)]">
                    {t.detail}
                  </div>
                )}
                {t.action && (
                  <button
                    type="button"
                    onClick={async () => {
                      await t.action?.onClick();
                      dismiss(t.id);
                    }}
                    className="btn-ghost mt-2 rounded-lg px-2.5 py-1 text-[11.5px] font-semibold"
                  >
                    {t.action.label}
                  </button>
                )}
              </div>
              <button
                type="button"
                onClick={() => dismiss(t.id)}
                aria-label={closeLabel}
                className="rounded-lg p-1 text-[var(--ws-ink-muted)] transition hover:bg-[var(--ws-pill-bg)] hover:text-[var(--ws-ink)]"
              >
                <X size={14} aria-hidden="true" />
              </button>
            </div>
          );
        })}
      </div>
    </ToastContext.Provider>
  );
}
