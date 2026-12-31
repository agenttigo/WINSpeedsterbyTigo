import { useEffect, useRef, useState } from "react";
import {
  CheckCircle,
  FirstAidKit,
  Gauge,
  HardDrives,
  Play,
  ShieldCheck,
  WarningCircle,
  WifiHigh,
  X,
} from "@phosphor-icons/react";
import { ConfirmModal } from "../components/ConfirmModal";
import { CopyButton } from "../components/ui/Controls";
import { InlineBanner } from "../components/ui/InlineBanner";
import { LoadingActivityBar, PageHeader } from "../components/ui/Primitives";
import { useToast } from "../components/ui/ToastProvider";
import { api, isCancelledError } from "../lib/api";
import type { Dict } from "../lib/i18n";
import type { SystemRepairAction, SystemRepairResult } from "../lib/types";

interface RepairViewProps {
  isElevated: boolean;
  onChanged: () => Promise<void>;
  dict: Dict;
}

export function RepairView({ isElevated, onChanged, dict }: RepairViewProps) {
  const [runningAction, setRunningAction] = useState<SystemRepairAction | null>(null);
  const [cancelling, setCancelling] = useState(false);
  const [confirmNetOpen, setConfirmNetOpen] = useState(false);
  const [result, setResult] = useState<SystemRepairResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const outputRef = useRef<HTMLElement>(null);
  const triggerRefs = useRef<Partial<Record<SystemRepairAction, HTMLButtonElement | null>>>({});
  const { pushToast } = useToast();

  const tools: {
    id: SystemRepairAction;
    title: string;
    desc: string;
    cmdLabel: string;
    icon: typeof FirstAidKit;
    needsConfirm?: boolean;
  }[] = [
    {
      id: "sfcScannow",
      title: dict.repSfcTitle,
      desc: dict.repSfcDesc,
      cmdLabel: "sfc /scannow",
      icon: ShieldCheck,
    },
    {
      id: "dismRestoreHealth",
      title: dict.repDismTitle,
      desc: dict.repDismDesc,
      cmdLabel: "DISM /Online /Cleanup-Image /RestoreHealth",
      icon: FirstAidKit,
    },
    {
      id: "networkReset",
      title: dict.repNetTitle,
      desc: dict.repNetDesc,
      cmdLabel: "netsh winsock + int ip reset + flushdns",
      icon: WifiHigh,
      needsConfirm: true,
    },
    {
      id: "ssdTrim",
      title: dict.repTrimTitle,
      desc: dict.repTrimDesc,
      cmdLabel: "Optimize-Volume -ReTrim",
      icon: HardDrives,
    },
  ];

  useEffect(() => {
    if (!result || !outputRef.current) return;
    const reduced =
      typeof window !== "undefined" &&
      window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    outputRef.current.scrollIntoView({
      behavior: reduced ? "auto" : "smooth",
      block: "nearest",
    });
  }, [result]);

  const executeRepair = async (action: SystemRepairAction) => {
    setConfirmNetOpen(false);
    setRunningAction(action);
    setCancelling(false);
    setError(null);
    setResult(null);
    let wasCancelled = false;
    try {
      const res = await api.runSystemRepair(action);
      setResult(res);
      await onChanged();
      pushToast({
        title: res.success ? dict.repDoneToast : dict.repWarnToast,
        tone: res.success ? "success" : "info",
      });
    } catch (e) {
      if (isCancelledError(e)) {
        wasCancelled = true;
        pushToast({ title: dict.opCancelledToast, tone: "info", durationMs: 2600 });
      } else {
        setError(String(e));
      }
    } finally {
      setRunningAction(null);
      setCancelling(false);
      if (wasCancelled) {
        window.setTimeout(() => triggerRefs.current[action]?.focus(), 0);
      }
    }
  };

  const handleCancelRepair = () => {
    setCancelling(true);
    void api.cancelOperation("system_repair").catch(() => {});
  };

  const activeTool = tools.find((t) => t.id === runningAction);
  const resultTool = result ? tools.find((t) => t.id === result.action) : null;

  return (
    <div className="mx-auto max-w-[1080px] space-y-5 pb-6">
      <PageHeader title={dict.repTitle} subtitle={dict.repSubtitle} />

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

      {result?.rebootRequired && (
        <InlineBanner tone="warning" body={dict.repRebootNotice} />
      )}

      {runningAction && activeTool && (
        <LoadingActivityBar
          variant="panel"
          tone="crimson"
          title={`${dict.repRunningLabel}: ${activeTool.title}`}
          detail={activeTool.cmdLabel}
          longWaitHint={
            runningAction === "sfcScannow" || runningAction === "dismRestoreHealth"
              ? dict.repLongWaitHint
              : undefined
          }
          onCancel={handleCancelRepair}
          cancelLabel={cancelling ? dict.cancellingOpLabel : dict.cancelOpBtn}
          cancelling={cancelling}
        />
      )}

      <section className="grid grid-cols-1 gap-4 md:grid-cols-2">
        {tools.map(({ id, title, desc, cmdLabel, icon: Icon, needsConfirm }) => {
          const isRunning = runningAction === id;
          return (
            <div
              key={id}
              className="glass-panel flex flex-col justify-between gap-4 rounded-[var(--ws-radius-card)] p-5"
            >
              <div className="space-y-2.5">
                <div className="flex items-start justify-between gap-3">
                  <div className="flex h-10 w-10 items-center justify-center rounded-[12px] border border-[var(--ws-glass-border)] bg-[var(--ws-pill-bg)] text-[var(--ws-ink)]">
                    <Icon size={20} weight="duotone" aria-hidden="true" />
                  </div>
                  <span className="rounded-[6px] bg-[var(--ws-pill-bg)] px-2 py-0.5 font-mono text-[10.5px] font-semibold text-[var(--ws-ink-muted)]">
                    {dict.adminRequired}
                  </span>
                </div>
                <div>
                  <h2 className="text-[15px] font-semibold text-[var(--ws-ink)]">
                    {title}
                  </h2>
                  <p className="mt-1 text-[12.5px] leading-[1.5] text-[var(--ws-ink-secondary)]">
                    {desc}
                  </p>
                </div>
                <div className="truncate rounded-[8px] bg-[var(--ws-subtle-bg)] px-2.5 py-1.5 font-mono text-[11px] text-[var(--ws-ink-muted)]">
                  {cmdLabel}
                </div>
              </div>

              <div className="flex justify-end">
                <button
                  ref={(el) => {
                    triggerRefs.current[id] = el;
                  }}
                  type="button"
                  disabled={!isElevated || runningAction !== null}
                  aria-busy={isRunning}
                  onClick={() =>
                    needsConfirm ? setConfirmNetOpen(true) : executeRepair(id)
                  }
                  className={`${
                    needsConfirm ? "btn-red" : "btn-dark"
                  } inline-flex items-center gap-1.5 px-4 py-2 text-[12.5px] font-semibold`}
                >
                  <Play size={13} weight="fill" aria-hidden="true" />
                  {isRunning ? dict.repRunningLabel : dict.repRunBtn}
                </button>
              </div>
            </div>
          );
        })}
      </section>

      {result && (
        <section
          ref={outputRef}
          className="glass-panel overflow-hidden rounded-[var(--ws-radius-card)]"
        >
          <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--ws-glass-border)] px-5 py-3">
            <div
              role="status"
              aria-live="polite"
              className="flex flex-wrap items-center gap-2 text-[13px] font-semibold text-[var(--ws-ink)]"
            >
              <Gauge size={16} weight="duotone" aria-hidden="true" />
              <span>{resultTool ? resultTool.title : dict.repOutputTitle}</span>
              <span
                className={`inline-flex items-center gap-1 rounded-[6px] px-1.5 py-0.5 text-[10.5px] font-bold ${
                  result.success
                    ? "bg-[var(--ws-active-bg)] text-[var(--ws-active-ink)]"
                    : "bg-[var(--ws-red-soft)] text-[var(--ws-red-text)]"
                }`}
              >
                {result.success ? (
                  <CheckCircle size={12} weight="fill" aria-hidden="true" />
                ) : (
                  <WarningCircle size={12} weight="fill" aria-hidden="true" />
                )}
                {result.success ? dict.repDoneToast : dict.repWarnToast}
              </span>
              <span className="tabular-nums font-mono text-[11.5px] font-normal text-[var(--ws-ink-muted)]">
                ({(result.durationMs / 1000).toFixed(1)} s)
              </span>
            </div>
            <div className="flex items-center gap-1.5">
              <CopyButton
                text={result.output}
                label={dict.repCopyOutputBtn}
                copiedLabel={dict.drvCopiedMsg}
                ariaLabel={`${dict.repCopyOutputBtn}: ${dict.repOutputTitle}`}
              />
              <button
                type="button"
                onClick={() => setResult(null)}
                aria-label={dict.close}
                title={dict.close}
                className="btn-ghost rounded-[8px] p-1.5"
              >
                <X size={14} aria-hidden="true" />
              </button>
            </div>
          </div>
          <pre
            tabIndex={0}
            aria-label={dict.repOutputTitle}
            className="max-h-80 overflow-auto whitespace-pre-wrap break-words bg-[var(--ws-subtle-bg)] px-5 py-4 font-mono text-[11.5px] leading-[1.55] text-[var(--ws-ink)] focus:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--ws-red)]"
          >
            {result.output || "--"}
          </pre>
        </section>
      )}

      <ConfirmModal
        open={confirmNetOpen}
        title={dict.repNetConfirmTitle}
        body={dict.repNetConfirmBody}
        confirmLabel={dict.repRunBtn}
        cancelLabel={dict.cancel}
        onConfirm={() => executeRepair("networkReset")}
        onCancel={() => setConfirmNetOpen(false)}
        busy={runningAction === "networkReset"}
        busyLabel={dict.repNetTitle}
      />
    </div>
  );
}
