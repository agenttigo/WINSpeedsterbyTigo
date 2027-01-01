import { useCallback, useEffect, useId, useRef, useState } from "react";
import {
  ArrowRight,
  CaretDown,
  CheckCircle,
  FolderSimple,
  Monitor,
  Moon,
  Play,
  ShieldCheck,
  Sun,
  Trash,
  WarningCircle,
  XCircle,
} from "@phosphor-icons/react";
import tigerMark from "../assets/tiger-mark.png";
import { ConfirmModal } from "../components/ConfirmModal";
import { GlassSwitch } from "../components/ui/GlassSwitch";
import { InlineBanner } from "../components/ui/InlineBanner";
import { LoadingActivityBar } from "../components/ui/LoadingActivityBar";
import type { Lang, Theme } from "../lib/types";
import { getNextTheme, useResolvedTheme } from "../lib/useResolvedTheme";
import {
  installerApi,
  type InstallerAction,
  type InstallerProgressEvent,
  type InstallerRunResult,
  type InstallerState,
} from "./api";
import {
  detectDefaultLang,
  getInstallerDict,
  MIT_LICENSE_TEXT,
} from "./i18n";

type Stage = "loading" | "ready" | "running" | "done";

const STAGE_ORDER = ["extract", "verify", "install", "done"] as const;

export function InstallerApp() {
  const [lang, setLang] = useState<Lang>(detectDefaultLang);
  const [theme, setTheme] = useState<Theme>("system");
  const [stage, setStage] = useState<Stage>("loading");
  const [state, setState] = useState<InstallerState | null>(null);
  const [loadErrorDetail, setLoadErrorDetail] = useState<string | null>(null);
  const [launchAfter, setLaunchAfter] = useState(true);
  const [showLicense, setShowLicense] = useState(false);
  const [uninstallOpen, setUninstallOpen] = useState(false);
  const [downgradeOpen, setDowngradeOpen] = useState(false);
  const [promptVaultDelete, setPromptVaultDelete] = useState(false);
  const [activeAction, setActiveAction] = useState<InstallerAction | null>(null);
  const [progress, setProgress] = useState<InstallerProgressEvent | null>(null);
  const [result, setResult] = useState<InstallerRunResult | null>(null);
  const [launchError, setLaunchError] = useState<string | null>(null);
  const [launching, setLaunching] = useState(false);

  const inFlightRef = useRef(false);
  const launchingRef = useRef(false);
  const runningHeadingRef = useRef<HTMLDivElement>(null);
  const resultHeadingRef = useRef<HTMLHeadingElement>(null);
  const licenseId = useId();
  const launchDescId = useId();
  const vaultDescId = useId();

  useResolvedTheme(theme);
  const dict = getInstallerDict(lang);

  useEffect(() => {
    document.documentElement.lang = lang;
  }, [lang]);

  useEffect(() => {
    if (stage === "running") {
      runningHeadingRef.current?.focus();
    } else if (stage === "done") {
      resultHeadingRef.current?.focus();
    }
  }, [stage]);

  const refreshState = useCallback(async () => {
    if (inFlightRef.current) return;
    setLoadErrorDetail(null);
    try {
      const next = await installerApi.getState();
      setState(next);
      setStage("ready");
    } catch (e) {
      setLoadErrorDetail(String(e));
      setStage("ready");
    }
  }, []);

  useEffect(() => {
    void refreshState();
  }, [refreshState]);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    installerApi
      .onProgress((evt) => {
        if (active) setProgress(evt);
      })
      .then((fn) => {
        if (active) unlisten = fn;
        else fn();
      })
      .catch(() => {});
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  const themeName = (t: Theme) =>
    t === "system" ? dict.themeSystem : t === "light" ? dict.themeLight : dict.themeDark;

  const themeLabel = dict.themeCycleLabel(
    themeName(theme),
    themeName(getNextTheme(theme))
  );

  const modeLabel = (m: InstallerState["mode"]) =>
    m === "clean"
      ? dict.modeClean
      : m === "upgrade"
        ? dict.modeUpgrade
        : m === "repair"
          ? dict.modeRepair
          : dict.modeDowngrade;

  const modeDescription = (m: InstallerState["mode"]) =>
    m === "clean"
      ? dict.descClean
      : m === "upgrade"
        ? dict.descUpgrade
        : m === "repair"
          ? dict.descRepair
          : dict.descDowngrade;

  const primaryActionForMode = (m: InstallerState["mode"]): InstallerAction =>
    m === "clean"
      ? "install"
      : m === "upgrade"
        ? "upgrade"
        : m === "downgrade"
          ? "downgrade"
          : "repair";

  const primaryButtonLabel = (m: InstallerState["mode"]) =>
    m === "clean"
      ? dict.installBtn
      : m === "upgrade"
        ? dict.upgradeBtn
        : m === "repair"
          ? dict.repairBtn
          : dict.downgradeBtn;

  const handleRun = async (action: InstallerAction, vaultPrompt = false) => {
    if (inFlightRef.current) return;
    inFlightRef.current = true;
    setUninstallOpen(false);
    setDowngradeOpen(false);
    setLaunchError(null);
    setResult(null);
    setActiveAction(action);
    setProgress({
      stage: action === "uninstall" ? "uninstall" : "extract",
      messageHu: action === "uninstall" ? dict.uninstallStarting : dict.installStarting,
      messageEn: action === "uninstall" ? dict.uninstallStarting : dict.installStarting,
      percent: 10,
    });
    setStage("running");

    try {
      const res = await installerApi.runAction(action, vaultPrompt);
      if (res.success && action !== "uninstall" && launchAfter) {
        try {
          await installerApi.launchApp();
        } catch {
          setResult(res);
          setLaunchError(dict.launchError);
          setStage("done");
          return;
        }
        try {
          await installerApi.close();
        } catch {
          // App already launched; do not report a misleading launch error if window close fails.
          setResult(res);
          setStage("done");
        }
        return;
      }
      setResult(res);
      setStage("done");
    } catch {
      setResult({
        success: false,
        exitCode: 1,
        action,
        cancelled: false,
        messageHu: dict.actionFailedGeneric,
        messageEn: dict.actionFailedGeneric,
      });
      setStage("done");
    } finally {
      inFlightRef.current = false;
    }
  };

  const handleLaunchNow = async () => {
    if (launchingRef.current) return;
    launchingRef.current = true;
    setLaunching(true);
    setLaunchError(null);
    try {
      await installerApi.launchApp();
    } catch {
      setLaunchError(dict.launchError);
      launchingRef.current = false;
      setLaunching(false);
      return;
    }
    try {
      await installerApi.close();
    } catch {
      // App launched successfully; keep user able to close manually if needed.
    } finally {
      launchingRef.current = false;
      setLaunching(false);
    }
  };

  const blockedByHelper = Boolean(state?.helperRunning);
  const blockedByMissingPayload = Boolean(
    state && state.isWindows && !state.payloadEmbedded
  );
  const currentStageIdx = progress
    ? STAGE_ORDER.indexOf(progress.stage as (typeof STAGE_ORDER)[number])
    : -1;
  const showUacHint = Boolean(
    state?.requiresElevation &&
      (progress?.stage === "install" || progress?.stage === "uninstall")
  );
  const uninstallerDisplayPath = state
    ? `${state.installDir.replace(/[\\/]+$/, "")}\\uninstall.exe`
    : "";

  return (
    <div className="relative flex h-full w-full items-start justify-center overflow-y-auto p-4 sm:p-6">
      <main className="glass-bezel glass-chrome my-auto w-full max-w-[540px]">
        <div className="glass-bezel-core flex flex-col gap-5 p-6">
          {/* Header */}
          <header className="flex items-center justify-between gap-3">
            <div className="flex min-w-0 items-center gap-3">
              <div className="flex h-11 w-11 shrink-0 items-center justify-center rounded-[13px] bg-[#111114] shadow-sm ring-1 ring-black/15 dark:ring-white/15">
                <img
                  src={tigerMark}
                  alt=""
                  className="h-9 w-9 scale-110 object-contain"
                />
              </div>
              <div className="min-w-0 leading-tight">
                <h1 className="flex items-baseline gap-0.5 text-[18px] tracking-[-0.025em] text-[var(--ws-ink)]">
                  <span className="font-semibold">WIN</span>
                  <span className="font-extrabold italic">Speedster</span>
                </h1>
                <div className="mt-0.5 text-[11.5px] font-semibold text-[var(--ws-red-text)]">
                  {dict.setupTitle}
                </div>
              </div>
            </div>

            <div className="flex shrink-0 items-center gap-1.5">
              <button
                type="button"
                onClick={() => setTheme((prev) => getNextTheme(prev))}
                aria-label={themeLabel}
                title={themeLabel}
                className="btn-ghost flex h-8 w-8 items-center justify-center rounded-[9px] p-0"
              >
                {theme === "system" ? (
                  <Monitor size={15} weight="duotone" aria-hidden="true" />
                ) : theme === "dark" ? (
                  <Moon size={15} weight="duotone" aria-hidden="true" />
                ) : (
                  <Sun size={15} weight="duotone" aria-hidden="true" />
                )}
              </button>
              <button
                type="button"
                disabled={stage === "running"}
                onClick={() => setLang((prev) => (prev === "hu" ? "en" : "hu"))}
                aria-label={dict.langSwitchLabel(
                  lang === "hu" ? "Magyar" : "English",
                  lang === "hu" ? "English" : "Magyar"
                )}
                title={`${dict.languageLabel}: HU / EN`}
                className="btn-ghost h-8 rounded-[9px] px-2.5 text-[11.5px] font-bold"
              >
                {lang === "hu" ? "HU" : "EN"}
              </button>
            </div>
          </header>

          {/* Body */}
          {stage === "loading" && (
            <div className="py-8">
              <LoadingActivityBar
                variant="compact"
                tone="crimson"
                title={dict.loadingState}
                showElapsed={false}
              />
            </div>
          )}

          {stage === "ready" && (
            <div className="space-y-4">
              {loadErrorDetail && (
                <>
                  <InlineBanner
                    tone="error"
                    body={`${dict.loadError} ${loadErrorDetail}`}
                    action={
                      <button
                        type="button"
                        onClick={() => void refreshState()}
                        className="btn-ghost px-3 py-1 text-[12px] font-semibold"
                      >
                        {dict.retry}
                      </button>
                    }
                  />
                  {!state && (
                    <div className="flex justify-end">
                      <button
                        type="button"
                        onClick={() => void installerApi.close()}
                        className="btn-ghost px-4 py-2 text-[13px] font-semibold"
                      >
                        {dict.close}
                      </button>
                    </div>
                  )}
                </>
              )}

              {state?.isMockMode && (
                <InlineBanner
                  tone="info"
                  title={dict.previewNoticeTitle}
                  body={dict.previewNoticeBody}
                />
              )}

              {blockedByMissingPayload && (
                <InlineBanner
                  tone="warning"
                  title={dict.devNoPayloadTitle}
                  body={dict.devNoPayloadBody}
                />
              )}

              {blockedByHelper && (
                <InlineBanner
                  tone="warning"
                  title={dict.helperTitle}
                  body={dict.helperBody}
                  action={
                    <button
                      type="button"
                      onClick={() => void refreshState()}
                      className="btn-ghost px-3 py-1 text-[12px] font-semibold"
                    >
                      {dict.recheckBtn}
                    </button>
                  }
                />
              )}

              {state && (
                <>
                  {/* Mode & version card */}
                  <section className="glass-subtle space-y-3 rounded-[16px] p-4">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <span className="inline-flex items-center gap-1.5 rounded-full bg-[var(--ws-red-soft)] px-2.5 py-1 text-[11.5px] font-bold text-[var(--ws-red-text)]">
                        <ShieldCheck size={14} weight="duotone" aria-hidden="true" />
                        {modeLabel(state.mode)}
                      </span>
                      <div className="tabular-nums flex items-center gap-1.5 font-mono text-[12px] font-semibold text-[var(--ws-ink)]">
                        {state.installedVersion ? (
                          <>
                            <span className="text-[var(--ws-ink-muted)]">
                              <span className="sr-only">{dict.installedLabel}: </span>
                              v{state.installedVersion}
                            </span>
                            <span className="sr-only"> {dict.versionArrowLabel} </span>
                            <ArrowRight
                              size={12}
                              aria-hidden="true"
                              className="text-[var(--ws-red-text)]"
                            />
                            <span>
                              <span className="sr-only">{dict.targetLabel}: </span>
                              v{state.targetVersion}
                            </span>
                          </>
                        ) : (
                          <span>
                            <span className="sr-only">{dict.targetLabel}: </span>
                            v{state.targetVersion}
                          </span>
                        )}
                      </div>
                    </div>

                    <p className="text-[13px] leading-[1.5] text-[var(--ws-ink-secondary)]">
                      {modeDescription(state.mode)}
                    </p>

                    <div className="flex items-center gap-2 rounded-[10px] border border-[var(--ws-glass-border)] bg-[var(--ws-panel-solid)] px-3 py-2">
                      <FolderSimple
                        size={15}
                        weight="duotone"
                        aria-hidden="true"
                        className="shrink-0 text-[var(--ws-ink-muted)]"
                      />
                      <div className="min-w-0 flex-1">
                        <div className="text-[10.5px] font-medium text-[var(--ws-ink-muted)]">
                          {dict.targetDirLabel}
                        </div>
                        <div
                          title={state.installDir}
                          className="truncate font-mono text-[12px] text-[var(--ws-ink)]"
                        >
                          {state.installDir}
                        </div>
                      </div>
                    </div>
                  </section>

                  {/* Launch option */}
                  <div className="flex items-center justify-between gap-4 rounded-[14px] border border-[var(--ws-glass-border)] bg-[var(--ws-subtle-bg)] px-4 py-3">
                    <div className="min-w-0">
                      <div className="text-[13px] font-semibold text-[var(--ws-ink)]">
                        {dict.launchAfterLabel}
                      </div>
                      <div
                        id={launchDescId}
                        className="text-[11.5px] text-[var(--ws-ink-muted)]"
                      >
                        {state.isElevated
                          ? dict.launchAfterElevatedNote
                          : dict.launchAfterDesc}
                      </div>
                    </div>
                    <GlassSwitch
                      checked={launchAfter}
                      label={dict.launchAfterLabel}
                      describedBy={launchDescId}
                      onChange={setLaunchAfter}
                    />
                  </div>

                  {/* Collapsible MIT license */}
                  <div className="rounded-[12px] border border-[var(--ws-glass-border)] bg-[var(--ws-subtle-bg)]">
                    <button
                      type="button"
                      onClick={() => setShowLicense((v) => !v)}
                      aria-expanded={showLicense}
                      aria-controls={licenseId}
                      className="flex w-full items-center justify-between px-3.5 py-2 text-[12px] font-medium text-[var(--ws-ink-secondary)] transition hover:text-[var(--ws-ink)]"
                    >
                      <span>{dict.licenseToggle}</span>
                      <CaretDown
                        size={14}
                        aria-hidden="true"
                        className={`transition-transform duration-150 ${
                          showLicense ? "rotate-180" : ""
                        }`}
                      />
                    </button>
                    {showLicense && (
                      <pre
                        id={licenseId}
                        role="region"
                        tabIndex={0}
                        aria-label={dict.licenseTitle}
                        className="max-h-36 overflow-y-auto border-t border-[var(--ws-glass-border)] px-3.5 py-2.5 font-mono text-[10.5px] leading-[1.45] whitespace-pre-wrap text-[var(--ws-ink-muted)] focus:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--ws-red)]"
                      >
                        {MIT_LICENSE_TEXT}
                      </pre>
                    )}
                  </div>

                  {state.requiresElevation && (
                    <div className="text-[11.5px] text-[var(--ws-ink-muted)]">
                      {dict.elevationNote}
                    </div>
                  )}

                  {/* Actions */}
                  <div className="flex flex-wrap items-center justify-between gap-2.5 pt-1">
                    {state.canUninstall ? (
                      <button
                        type="button"
                        disabled={blockedByHelper}
                        onClick={() => {
                          setPromptVaultDelete(false);
                          setUninstallOpen(true);
                        }}
                        className="btn-ghost inline-flex items-center gap-1.5 px-3.5 py-2 text-[12.5px] font-semibold"
                      >
                        <Trash size={14} aria-hidden="true" />
                        {dict.uninstallBtn}
                      </button>
                    ) : (
                      <span />
                    )}

                    <div className="flex flex-wrap items-center gap-2">
                      <button
                        type="button"
                        onClick={() => void installerApi.close()}
                        className="btn-ghost px-3.5 py-2 text-[13px] font-semibold"
                      >
                        {dict.cancel}
                      </button>
                      <button
                        type="button"
                        disabled={blockedByHelper || blockedByMissingPayload}
                        onClick={() => {
                          if (state.mode === "downgrade") {
                            setDowngradeOpen(true);
                          } else {
                            void handleRun(primaryActionForMode(state.mode));
                          }
                        }}
                        className="btn-red px-5 py-2 text-[13px] font-semibold"
                      >
                        {primaryButtonLabel(state.mode)}
                      </button>
                    </div>
                  </div>
                </>
              )}
            </div>
          )}

          {stage === "running" && (
            <div className="space-y-4 py-4">
              <div
                ref={runningHeadingRef}
                tabIndex={-1}
                className="focus:outline-none"
              >
                <LoadingActivityBar
                  variant="panel"
                  tone="crimson"
                  title={
                    activeAction === "uninstall"
                      ? dict.workingUninstallTitle
                      : dict.workingTitle
                  }
                  detail={
                    progress
                      ? lang === "hu"
                        ? progress.messageHu
                        : progress.messageEn
                      : dict.installStarting
                  }
                  longWaitHint={showUacHint ? dict.uacHint : undefined}
                  longWaitThresholdSec={6}
                  current={progress?.percent ?? 10}
                  total={100}
                  valueFormat="percent"
                />
              </div>

              {activeAction !== "uninstall" && (
                <div
                  className="grid grid-cols-2 gap-2 text-center text-[11px] font-medium sm:grid-cols-4"
                  aria-hidden="true"
                >
                  {STAGE_ORDER.map((key, idx) => {
                    const label =
                      key === "extract"
                        ? dict.stageExtract
                        : key === "verify"
                          ? dict.stageVerify
                          : key === "install"
                            ? dict.stageInstall
                            : dict.stageDone;
                    const active = currentStageIdx >= idx;
                    return (
                      <div
                        key={key}
                        className={`rounded-[9px] border px-2 py-1.5 transition ${
                          active
                            ? "border-[var(--ws-red-ring)] bg-[var(--ws-red-soft)] text-[var(--ws-red-text)]"
                            : "border-[var(--ws-glass-border)] bg-[var(--ws-subtle-bg)] text-[var(--ws-ink-muted)]"
                        }`}
                      >
                        {label}
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          )}

          {stage === "done" && result && (
            <div className="space-y-4 py-2">
              <div
                role={result.success || result.cancelled ? "status" : "alert"}
                className={`flex items-start gap-3.5 rounded-[16px] border p-4 ${
                  result.success || result.cancelled
                    ? "border-[var(--ws-glass-border)] bg-[var(--ws-subtle-bg)]"
                    : "border-[var(--ws-red-ring)] bg-[var(--ws-red-soft)]"
                }`}
              >
                {result.success ? (
                  <CheckCircle
                    size={26}
                    weight="duotone"
                    aria-hidden="true"
                    className="shrink-0 text-[var(--ws-ink)]"
                  />
                ) : result.cancelled ? (
                  <WarningCircle
                    size={26}
                    weight="duotone"
                    aria-hidden="true"
                    className="shrink-0 text-[var(--ws-ink-secondary)]"
                  />
                ) : (
                  <XCircle
                    size={26}
                    weight="duotone"
                    aria-hidden="true"
                    className="shrink-0 text-[var(--ws-red-text)]"
                  />
                )}
                <div className="min-w-0">
                  <h2
                    ref={resultHeadingRef}
                    tabIndex={-1}
                    className="text-[16px] font-bold text-[var(--ws-ink)] focus:outline-none"
                  >
                    {result.success
                      ? dict.doneTitle
                      : result.cancelled
                        ? dict.cancelledTitle
                        : result.action === "uninstall"
                          ? dict.uninstallErrorTitle
                          : dict.errorTitle}
                  </h2>
                  <p className="mt-1 text-[13px] leading-[1.5] text-[var(--ws-ink-secondary)]">
                    {lang === "hu" ? result.messageHu : result.messageEn}
                  </p>
                </div>
              </div>

              {launchError && <InlineBanner tone="warning" body={launchError} />}

              <div className="flex flex-wrap items-center justify-end gap-2.5">
                {!result.success && (
                  <button
                    type="button"
                    onClick={() => void refreshState()}
                    className="btn-ghost px-4 py-2 text-[13px] font-semibold"
                  >
                    {dict.retry}
                  </button>
                )}
                {result.success && result.action !== "uninstall" && (
                  <button
                    type="button"
                    disabled={launching}
                    onClick={() => void handleLaunchNow()}
                    className="btn-red inline-flex items-center gap-1.5 px-4 py-2 text-[13px] font-semibold"
                  >
                    <Play size={14} weight="fill" aria-hidden="true" />
                    {dict.launchNow}
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => void installerApi.close()}
                  className={
                    result.success && result.action === "uninstall"
                      ? "btn-red px-5 py-2 text-[13px] font-semibold"
                      : "btn-ghost px-4 py-2 text-[13px] font-semibold"
                  }
                >
                  {dict.close}
                </button>
              </div>
            </div>
          )}
        </div>
      </main>

      <ConfirmModal
        open={downgradeOpen}
        title={dict.downgradeModalTitle}
        body={dict.downgradeModalBody}
        highlights={
          state?.installedVersion
            ? [`v${state.installedVersion} -> v${state.targetVersion}`]
            : undefined
        }
        confirmLabel={dict.downgradeConfirm}
        cancelLabel={dict.cancel}
        onCancel={() => setDowngradeOpen(false)}
        onConfirm={() => void handleRun("downgrade")}
      />

      <ConfirmModal
        open={uninstallOpen}
        title={dict.uninstallModalTitle}
        body={dict.uninstallModalBody}
        highlights={uninstallerDisplayPath ? [uninstallerDisplayPath] : undefined}
        confirmLabel={dict.uninstallConfirm}
        cancelLabel={dict.cancel}
        onCancel={() => setUninstallOpen(false)}
        onConfirm={() => void handleRun("uninstall", promptVaultDelete)}
      >
        <div className="mt-4 flex items-center justify-between gap-3 rounded-[12px] border border-[var(--ws-glass-border)] bg-[var(--ws-subtle-bg)] px-3.5 py-2.5">
          <div className="min-w-0">
            <div className="text-[12.5px] font-semibold text-[var(--ws-ink)]">
              {dict.uninstallVaultLabel}
            </div>
            <div
              id={vaultDescId}
              className="mt-0.5 text-[11px] leading-snug text-[var(--ws-ink-muted)]"
            >
              {dict.uninstallVaultDesc}
            </div>
          </div>
          <GlassSwitch
            checked={promptVaultDelete}
            label={dict.uninstallVaultLabel}
            describedBy={vaultDescId}
            onChange={setPromptVaultDelete}
          />
        </div>
      </ConfirmModal>
    </div>
  );
}
