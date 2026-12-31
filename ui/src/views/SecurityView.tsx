import { useCallback, useEffect, useRef, useState } from "react";
import {
  Archive,
  ArrowCounterClockwise,
  ArrowsClockwise,
  CheckCircle,
  FolderOpen,
  Globe,
  MagnifyingGlass,
  ShieldCheck,
  ShieldWarning,
  Trash,
  Warning,
} from "@phosphor-icons/react";
import { ConfirmModal } from "../components/ConfirmModal";
import { CopyButton } from "../components/ui/Controls";
import { InlineBanner } from "../components/ui/InlineBanner";
import { EmptyState, PageHeader, SkeletonList } from "../components/ui/Primitives";
import { SegmentedControl } from "../components/ui/SegmentedControl";
import { useToast } from "../components/ui/ToastProvider";
import { api, isCancelledError } from "../lib/api";
import { formatBytes, formatDateTime, safeHttpsUrl, shortPath } from "../lib/format";
import { useProgressEvent } from "../lib/useProgressEvent";
import type { Dict } from "../lib/i18n";
import type {
  DefenderStatus,
  HashLookupResult,
  Lang,
  PersistenceAuditResult,
  QuarantineEntry,
  SecurityScanMode,
  SecurityScanResult,
  ThreatFinding,
  ThreatSeverity,
} from "../lib/types";

interface SecurityViewProps {
  onChanged: () => Promise<void>;
  whitelistPaths?: string[];
  onAddWhitelistPath?: (path: string) => Promise<void>;
  lang: Lang;
  dict: Dict;
}

type SecSubTab = "scan" | "audit" | "quarantine" | "hash";

function severityBadgeClass(sev: ThreatSeverity): string {
  if (sev === "critical" || sev === "high") {
    return "bg-[var(--ws-red-soft)] text-[var(--ws-red-text)]";
  }
  return "bg-[var(--ws-pill-bg)] text-[var(--ws-ink-secondary)]";
}

export function SecurityView({
  onChanged,
  whitelistPaths = [],
  onAddWhitelistPath,
  lang,
  dict,
}: SecurityViewProps) {
  const [subTab, setSubTab] = useState<SecSubTab>("scan");
  const [mode, setMode] = useState<SecurityScanMode>("quick");
  const [customPath, setCustomPath] = useState("");
  const [scanResult, setScanResult] = useState<SecurityScanResult | null>(null);
  const [quarantineTarget, setQuarantineTarget] = useState<ThreatFinding | null>(
    null
  );

  const [defender, setDefender] = useState<DefenderStatus | null>(null);
  const [audit, setAudit] = useState<PersistenceAuditResult | null>(null);

  const [quarantine, setQuarantine] = useState<QuarantineEntry[]>([]);
  const [quarantineLoaded, setQuarantineLoaded] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<QuarantineEntry | null>(null);

  const [hashInput, setHashInput] = useState("");
  const [hashResult, setHashResult] = useState<HashLookupResult | null>(null);

  const [busy, setBusy] = useState<string | null>(null);
  const [cancellingScan, setCancellingScan] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const scanBtnRef = useRef<HTMLButtonElement>(null);
  const whitelistedBadgeRefs = useRef<Record<string, HTMLSpanElement | null>>({});
  const { pushToast } = useToast();
  const scanProgress = useProgressEvent("security_scan", busy === "scan");

  const loadDefenderAndAudit = useCallback(async () => {
    setBusy("audit");
    setError(null);
    try {
      const [st, au] = await Promise.all([
        api.getDefenderStatus(),
        api.runPersistenceAudit(),
      ]);
      setDefender(st);
      setAudit(au);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  }, []);

  const loadQuarantine = useCallback(async () => {
    try {
      setQuarantine(await api.listQuarantine());
      setQuarantineLoaded(true);
    } catch (e) {
      setError(String(e));
    }
  }, []);

  useEffect(() => {
    if (subTab === "audit" && !defender) loadDefenderAndAudit();
    else if (subTab === "quarantine" && !quarantineLoaded) loadQuarantine();
  }, [subTab, defender, quarantineLoaded, loadDefenderAndAudit, loadQuarantine]);

  const handlePickFolder = async () => {
    const picked = await api.pickFolder(dict.secModeCustom);
    if (picked) {
      setCustomPath(picked);
      setMode("customFolder");
    }
  };

  const handleRunScan = async () => {
    setBusy("scan");
    setCancellingScan(false);
    setError(null);
    let wasCancelled = false;
    try {
      const res = await api.runSecurityScan(
        mode,
        mode === "customFolder" ? customPath.trim() : undefined
      );
      setScanResult(res);
      await onChanged();
    } catch (e) {
      if (isCancelledError(e)) {
        wasCancelled = true;
        pushToast({ title: dict.opCancelledToast, tone: "info", durationMs: 2600 });
      } else {
        setError(String(e));
      }
    } finally {
      setBusy(null);
      setCancellingScan(false);
      if (wasCancelled) {
        window.setTimeout(() => scanBtnRef.current?.focus(), 0);
      }
    }
  };

  const handleCancelScan = () => {
    setCancellingScan(true);
    void api.cancelOperation("security_scan").catch(() => {});
  };

  const handleWhitelistFinding = async (finding: ThreatFinding) => {
    if (!finding.filePath || !onAddWhitelistPath) return;
    setError(null);
    try {
      await onAddWhitelistPath(finding.filePath);
      pushToast({
        title: `${dict.secWhitelistedToast} ${shortPath(finding.filePath, 48)}`,
        tone: "success",
      });
      window.setTimeout(() => {
        whitelistedBadgeRefs.current[finding.id]?.focus();
      }, 0);
    } catch (e) {
      setError(String(e));
    }
  };

  const handleQuarantine = async () => {
    if (!quarantineTarget || !quarantineTarget.filePath) return;
    setBusy("quarantine");
    setError(null);
    try {
      const entry = await api.quarantineThreat(
        quarantineTarget.filePath,
        quarantineTarget.ruleName
      );
      setQuarantineTarget(null);
      pushToast({
        title: `${dict.secQuarantinedMsg} ${entry.fileName}`,
        tone: "success",
      });
      setScanResult((prev) =>
        prev
          ? {
              ...prev,
              findings: prev.findings.filter(
                (f) => f.filePath !== entry.originalPath
              ),
            }
          : null
      );
      await Promise.all([loadQuarantine(), onChanged()]);
    } catch (e) {
      setError(String(e));
      setQuarantineTarget(null);
    } finally {
      setBusy(null);
    }
  };

  const handleRestoreQuarantine = async (id: string) => {
    setBusy(`q_restore:${id}`);
    setError(null);
    try {
      await api.restoreQuarantineEntry(id);
      await Promise.all([loadQuarantine(), onChanged()]);
      pushToast({ title: dict.secRestoreBtn, tone: "success" });
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  };

  const handleDeleteQuarantine = async () => {
    if (!deleteTarget) return;
    setBusy("q_delete");
    setError(null);
    try {
      await api.deleteQuarantineEntry(deleteTarget.id);
      setDeleteTarget(null);
      await Promise.all([loadQuarantine(), onChanged()]);
      pushToast({ title: dict.secDeletePermBtn, tone: "info" });
    } catch (e) {
      setError(String(e));
      setDeleteTarget(null);
    } finally {
      setBusy(null);
    }
  };

  const handleHashLookup = async (rawHash?: string) => {
    const h = (rawHash ?? hashInput).trim();
    if (!h) return;
    if (rawHash) {
      setHashInput(rawHash);
      setSubTab("hash");
    }
    setBusy("hash");
    setError(null);
    setHashResult(null);
    try {
      setHashResult(await api.lookupFileHash(h));
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  };

  const modeHint =
    mode === "quick"
      ? dict.secModeQuickDesc
      : mode === "customFolder"
      ? dict.secModeCustomDesc
      : dict.secModeDefenderDesc;

  return (
    <div className="mx-auto max-w-[1080px] space-y-5 pb-6">
      <PageHeader
        title={dict.secTitle}
        subtitle={dict.secSubtitle}
        actions={
          <SegmentedControl<SecSubTab>
            mode="tablist"
            idPrefix="sec"
            floating
            ariaLabel={dict.secTitle}
            value={subTab}
            onChange={(next) => {
              setSubTab(next);
              setError(null);
            }}
            options={[
              { id: "scan", label: dict.secTabScan, icon: MagnifyingGlass },
              { id: "audit", label: dict.secTabAudit, icon: ShieldCheck },
              {
                id: "quarantine",
                label: dict.secTabQuarantine,
                icon: Archive,
                count: quarantineLoaded ? quarantine.length : undefined,
              },
              { id: "hash", label: dict.secTabHash, icon: Globe },
            ]}
          />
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

      {/* SCANNER TAB */}
      {subTab === "scan" && (
        <div
          role="tabpanel"
          id="sec-panel-scan"
          aria-labelledby="sec-tab-scan"
          className="space-y-4"
        >
          <div
            className="grid grid-cols-1 gap-3 md:grid-cols-3"
            role="radiogroup"
            aria-label={dict.secTabScan}
          >
            {(
              [
                {
                  id: "quick" as SecurityScanMode,
                  title: dict.secModeQuick,
                  desc: dict.secModeQuickDesc,
                },
                {
                  id: "customFolder" as SecurityScanMode,
                  title: dict.secModeCustom,
                  desc: dict.secModeCustomDesc,
                },
                {
                  id: "defenderQuick" as SecurityScanMode,
                  title: dict.secModeDefender,
                  desc: dict.secModeDefenderDesc,
                },
              ]
            ).map((m) => (
              <button
                key={m.id}
                type="button"
                role="radio"
                aria-checked={mode === m.id}
                onClick={() => setMode(m.id)}
                className={`glass-panel rounded-[var(--ws-radius-card)] p-4 text-left transition ${
                  mode === m.id
                    ? "ring-2 ring-[var(--ws-red)]"
                    : "hover:border-[var(--ws-input-border)]"
                }`}
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="text-[14px] font-semibold text-[var(--ws-ink)]">
                    {m.title}
                  </span>
                  {mode === m.id && (
                    <span
                      aria-hidden="true"
                      className="h-2 w-2 rounded-full bg-[var(--ws-red)]"
                    />
                  )}
                </div>
                <p className="mt-1 text-[12px] leading-snug text-[var(--ws-ink-muted)]">
                  {m.desc}
                </p>
              </button>
            ))}
          </div>

          <div className="glass-panel flex flex-wrap items-center justify-between gap-3 rounded-[var(--ws-radius-card)] p-4">
            {mode === "customFolder" ? (
              <div className="flex min-w-[240px] flex-1 items-center gap-2">
                <input
                  type="text"
                  value={customPath}
                  onChange={(e) => setCustomPath(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && customPath.trim()) handleRunScan();
                  }}
                  aria-label={dict.secModeCustom}
                  placeholder={dict.rootPathPlaceholder}
                  className="ws-input flex-1 px-3.5 py-2 font-mono text-[12.5px]"
                />
                <button
                  type="button"
                  onClick={handlePickFolder}
                  className="btn-ghost inline-flex items-center gap-1.5 px-3.5 py-2 text-[12.5px] font-semibold"
                >
                  <FolderOpen size={14} aria-hidden="true" />
                  {dict.pickFolderBtn}
                </button>
              </div>
            ) : (
              <div className="tabular-nums text-[13px] text-[var(--ws-ink-secondary)]">
                {scanResult
                  ? `${scanResult.scannedFiles} ${dict.secScannedFiles} · ${scanResult.durationMs} ms`
                  : modeHint}
              </div>
            )}

            <button
              ref={scanBtnRef}
              type="button"
              onClick={handleRunScan}
              disabled={busy !== null || (mode === "customFolder" && !customPath.trim())}
              className="btn-red inline-flex items-center gap-2 px-5 py-2.5 text-[13.5px] font-semibold"
            >
              <ArrowsClockwise
                size={15}
                aria-hidden="true"
                className={busy === "scan" ? "motion-safe:animate-spin" : ""}
              />
              {dict.secStartScanBtn}
            </button>
          </div>

          {busy === "scan" ? (
            <SkeletonList
              count={4}
              activity={{
                title: scanProgress
                  ? lang === "hu"
                    ? scanProgress.stageHu
                    : scanProgress.stageEn
                  : mode === "quick"
                  ? dict.progressSecQuick
                  : mode === "customFolder"
                  ? dict.progressSecCustom
                  : dict.progressSecDefender,
                detail: mode === "customFolder" ? customPath : undefined,
                current: scanProgress?.current ?? undefined,
                total: scanProgress?.total ?? undefined,
                longWaitHint:
                  mode === "quick"
                    ? dict.progressSecQuickHint
                    : mode === "customFolder"
                    ? dict.progressSecCustomHint
                    : dict.progressSecDefenderHint,
                tone: "crimson",
                onCancel: mode !== "defenderQuick" ? handleCancelScan : undefined,
                cancelLabel: cancellingScan ? dict.cancellingOpLabel : dict.cancelOpBtn,
                cancelling: cancellingScan,
              }}
            />
          ) : (
            scanResult && (
              <div className="space-y-3" role="status" aria-live="polite">
                {scanResult.defenderSummary && (
                  <div className="glass-panel rounded-[14px] px-4 py-3 text-[13px] text-[var(--ws-ink)]">
                    {scanResult.defenderSummary}
                  </div>
                )}

                {scanResult.findings.length === 0 ? (
                  <EmptyState icon={CheckCircle} title={dict.secCleanResult} />
                ) : (
                  <div className="glass-panel overflow-hidden rounded-[var(--ws-radius-card)] divide-y divide-[var(--ws-glass-border)]">
                    {scanResult.findings.map((f) => (
                      <div
                        key={f.id}
                        className="flex flex-wrap items-center justify-between gap-4 px-5 py-4"
                      >
                        <div className="flex min-w-0 flex-1 items-start gap-3">
                          <ShieldWarning
                            size={19}
                            weight="duotone"
                            aria-hidden="true"
                            className={`mt-0.5 shrink-0 ${
                              f.severity === "critical" || f.severity === "high"
                                ? "text-[var(--ws-red)]"
                                : "text-[var(--ws-ink)]"
                            }`}
                          />
                          <div className="min-w-0">
                            <div className="flex flex-wrap items-center gap-2">
                              <span className="text-[13.5px] font-semibold text-[var(--ws-ink)]">
                                {f.title}
                              </span>
                              <span
                                className={`rounded-[6px] px-1.5 py-0.5 text-[10.5px] font-bold ${severityBadgeClass(
                                  f.severity
                                )}`}
                              >
                                {dict.severities[f.severity]}
                              </span>
                              <span className="rounded-[6px] bg-[var(--ws-pill-bg)] px-1.5 py-0.5 font-mono text-[10.5px] text-[var(--ws-ink-muted)]">
                                {f.ruleName}
                              </span>
                            </div>
                            <div className="mt-0.5 text-[12px] text-[var(--ws-ink-secondary)]">
                              {lang === "hu" ? f.descriptionHu : f.descriptionEn}
                            </div>
                            {f.filePath && (
                              <div className="mt-1 truncate font-mono text-[11px] text-[var(--ws-ink-muted)]">
                                {shortPath(f.filePath, 80)}
                              </div>
                            )}
                          </div>
                        </div>

                        <div className="flex shrink-0 flex-wrap items-center gap-2">
                          {f.sha256 && (
                            <button
                              type="button"
                              aria-label={`${dict.secCloudCheckBtn}: ${f.title}`}
                              onClick={() => handleHashLookup(f.sha256!)}
                              className="btn-ghost px-3 py-1.5 text-[12px] font-semibold"
                            >
                              {dict.secCloudCheckBtn}
                            </button>
                          )}
                          {f.filePath && onAddWhitelistPath && (
                            whitelistPaths.includes(f.filePath) ? (
                              <span
                                ref={(el) => {
                                  whitelistedBadgeRefs.current[f.id] = el;
                                }}
                                tabIndex={-1}
                                className="rounded-[8px] bg-[var(--ws-pill-bg)] px-2.5 py-1.5 text-[11.5px] font-semibold text-[var(--ws-ink-muted)] focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ws-red)]"
                              >
                                {dict.secWhitelistedBadge}
                              </span>
                            ) : (
                              <button
                                type="button"
                                aria-label={`${dict.secWhitelistBtn}: ${f.title}`}
                                onClick={() => handleWhitelistFinding(f)}
                                className="btn-ghost px-3 py-1.5 text-[12px] font-semibold"
                              >
                                {dict.secWhitelistBtn}
                              </button>
                            )
                          )}
                          {f.canQuarantine && f.filePath && (
                            <button
                              type="button"
                              aria-label={`${dict.secQuarantineBtn}: ${f.title}`}
                              onClick={() => setQuarantineTarget(f)}
                              className="btn-red px-3 py-1.5 text-[12px] font-semibold"
                            >
                              {dict.secQuarantineBtn}
                            </button>
                          )}
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            )
          )}
        </div>
      )}

      {/* DEFENDER & AUDIT TAB */}
      {subTab === "audit" && (
        <div
          role="tabpanel"
          id="sec-panel-audit"
          aria-labelledby="sec-tab-audit"
          className="space-y-4"
        >
          <div className="flex justify-end">
            <button
              type="button"
              onClick={loadDefenderAndAudit}
              disabled={busy !== null}
              className="btn-dark inline-flex items-center gap-2 px-4 py-2 text-[13px] font-semibold"
            >
              <ArrowsClockwise
                size={14}
                aria-hidden="true"
                className={busy === "audit" ? "motion-safe:animate-spin" : ""}
              />
              {dict.secRunAuditBtn}
            </button>
          </div>

          {!defender || busy === "audit" ? (
            <SkeletonList
              count={4}
              activity={{ title: dict.progressSecAudit, tone: "obsidian" }}
            />
          ) : (
            <>
              <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
                <div className="glass-panel rounded-[var(--ws-radius-card)] p-4">
                  <div className="text-[12px] font-medium text-[var(--ws-ink-muted)]">
                    {dict.secDefenderEnabled}
                  </div>
                  <div
                    className={`mt-1 text-[18px] font-bold ${
                      defender.enabled
                        ? "text-[var(--ws-ink)]"
                        : "text-[var(--ws-red-text)]"
                    }`}
                  >
                    {defender.enabled
                      ? dict.secDefenderActive
                      : dict.secDefenderOff}
                  </div>
                </div>
                <div className="glass-panel rounded-[var(--ws-radius-card)] p-4">
                  <div className="text-[12px] font-medium text-[var(--ws-ink-muted)]">
                    {dict.secDefenderRt}
                  </div>
                  <div
                    className={`mt-1 text-[18px] font-bold ${
                      defender.realtimeProtection
                        ? "text-[var(--ws-ink)]"
                        : "text-[var(--ws-red-text)]"
                    }`}
                  >
                    {defender.realtimeProtection
                      ? dict.secDefenderActive
                      : dict.secDefenderOff}
                  </div>
                </div>
                <div className="glass-panel rounded-[var(--ws-radius-card)] p-4">
                  <div className="text-[12px] font-medium text-[var(--ws-ink-muted)]">
                    {dict.secDefenderSig}
                  </div>
                  <div className="tabular-nums mt-1 font-mono text-[16px] font-bold text-[var(--ws-ink)]">
                    {defender.signatureVersion || "--"}
                  </div>
                </div>
              </div>

              <section className="glass-panel space-y-2.5 rounded-[var(--ws-radius-card)] p-5">
                <h2 className="text-[14px] font-semibold text-[var(--ws-ink)]">
                  {dict.secDefenderExcl}
                </h2>
                {defender.exclusionsPaths.length === 0 &&
                defender.exclusionsExtensions.length === 0 &&
                defender.exclusionsProcesses.length === 0 ? (
                  <p className="text-[13px] text-[var(--ws-ink-muted)]">
                    {dict.secNoExcl}
                  </p>
                ) : (
                  <div className="flex flex-wrap gap-2">
                    {[
                      ...defender.exclusionsPaths,
                      ...defender.exclusionsExtensions,
                      ...defender.exclusionsProcesses,
                    ].map((ex) => (
                      <span
                        key={ex}
                        className="rounded-[8px] bg-[var(--ws-red-soft)] px-2.5 py-1 font-mono text-[11.5px] font-semibold text-[var(--ws-red-text)]"
                      >
                        {ex}
                      </span>
                    ))}
                  </div>
                )}
              </section>

              {audit && (
                <section className="glass-panel overflow-hidden rounded-[var(--ws-radius-card)]">
                  <h2 className="border-b border-[var(--ws-glass-border)] px-5 py-3 text-[13px] font-semibold text-[var(--ws-ink)]">
                    {dict.secAuditTitle} ({audit.checkedAreas})
                  </h2>
                  {audit.items.length === 0 ? (
                    <p className="px-5 py-10 text-center text-[13.5px] text-[var(--ws-ink-secondary)]">
                      {dict.secAuditClean}
                    </p>
                  ) : (
                    <div className="divide-y divide-[var(--ws-glass-border)]">
                      {audit.items.map((item) => (
                        <div
                          key={item.id}
                          className="flex items-start gap-3 px-5 py-3.5"
                        >
                          <Warning
                            size={17}
                            weight="duotone"
                            aria-hidden="true"
                            className={`mt-0.5 shrink-0 ${
                              item.severity === "high" ||
                              item.severity === "critical"
                                ? "text-[var(--ws-red)]"
                                : "text-[var(--ws-ink)]"
                            }`}
                          />
                          <div className="min-w-0">
                            <div className="flex flex-wrap items-center gap-2">
                              <span className="text-[13.5px] font-semibold text-[var(--ws-ink)]">
                                {lang === "hu" ? item.titleHu : item.titleEn}
                              </span>
                              <span
                                className={`rounded-[6px] px-1.5 py-0.5 text-[10.5px] font-bold ${severityBadgeClass(
                                  item.severity
                                )}`}
                              >
                                {dict.severities[item.severity]}
                              </span>
                            </div>
                            <div className="mt-0.5 font-mono text-[11.5px] text-[var(--ws-ink-secondary)]">
                              {item.detail}
                            </div>
                            <div className="text-[11px] text-[var(--ws-ink-muted)]">
                              {item.location}
                            </div>
                          </div>
                        </div>
                      ))}
                    </div>
                  )}
                </section>
              )}
            </>
          )}
        </div>
      )}

      {/* QUARANTINE TAB */}
      {subTab === "quarantine" && (
        <div
          role="tabpanel"
          id="sec-panel-quarantine"
          aria-labelledby="sec-tab-quarantine"
        >
        {!quarantineLoaded ? (
          <SkeletonList
            count={3}
            activity={{ title: dict.secTabQuarantine, tone: "obsidian" }}
          />
        ) : quarantine.length === 0 ? (
          <EmptyState icon={Archive} title={dict.secNoQuarantine} />
        ) : (
          <div className="glass-panel overflow-hidden rounded-[var(--ws-radius-card)] divide-y divide-[var(--ws-glass-border)]">
            {quarantine.map((q) => (
              <div
                key={q.id}
                className="flex flex-wrap items-center justify-between gap-4 px-5 py-4"
              >
                <div className="min-w-0 flex-1">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="text-[13.5px] font-semibold text-[var(--ws-ink)]">
                      {q.fileName}
                    </span>
                    <span className="rounded-[6px] bg-[var(--ws-red-soft)] px-1.5 py-0.5 font-mono text-[10.5px] font-semibold text-[var(--ws-red-text)]">
                      {q.reason}
                    </span>
                  </div>
                  <div className="mt-0.5 truncate font-mono text-[11px] text-[var(--ws-ink-muted)]">
                    {shortPath(q.originalPath, 72)} · SHA-256:{" "}
                    {q.sha256.slice(0, 12)}...
                  </div>
                  <div className="tabular-nums text-[11px] text-[var(--ws-ink-muted)]">
                    {formatBytes(q.sizeBytes)} ·{" "}
                    {formatDateTime(q.quarantinedAt, lang)}
                  </div>
                </div>
                <div className="flex items-center gap-2">
                  <CopyButton
                    text={q.sha256}
                    ariaLabel={`${dict.drvCopyUrlBtn}: SHA-256`}
                    copiedLabel={dict.drvCopiedMsg}
                  />
                  <button
                    type="button"
                    disabled={busy !== null}
                    onClick={() => handleRestoreQuarantine(q.id)}
                    className="btn-dark inline-flex items-center gap-1.5 px-3 py-1.5 text-[12px] font-semibold"
                  >
                    <ArrowCounterClockwise size={13} aria-hidden="true" />
                    {dict.secRestoreBtn}
                  </button>
                  <button
                    type="button"
                    disabled={busy !== null}
                    aria-label={`${dict.secDeletePermBtn}: ${q.fileName}`}
                    title={dict.secDeletePermBtn}
                    onClick={() => setDeleteTarget(q)}
                    className="btn-ghost p-2 text-[var(--ws-red-text)]"
                  >
                    <Trash size={14} aria-hidden="true" />
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}
        </div>
      )}

      {/* HASH LOOKUP TAB */}
      {subTab === "hash" && (
        <div
          role="tabpanel"
          id="sec-panel-hash"
          aria-labelledby="sec-tab-hash"
          className="space-y-4"
        >
          <div className="glass-panel space-y-3 rounded-[var(--ws-radius-card)] p-5">
            <div className="flex flex-wrap gap-2.5">
              <input
                type="text"
                value={hashInput}
                onChange={(e) => setHashInput(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && hashInput.trim()) handleHashLookup();
                }}
                aria-label={dict.secHashPlaceholder}
                placeholder={dict.secHashPlaceholder}
                className="ws-input min-w-[240px] flex-1 px-3.5 py-2 font-mono text-[12.5px]"
              />
              <button
                type="button"
                disabled={busy !== null || !hashInput.trim()}
                onClick={() => handleHashLookup()}
                className="btn-dark inline-flex items-center gap-2 px-4 py-2 text-[13px] font-semibold"
              >
                <ArrowsClockwise
                  size={14}
                  aria-hidden="true"
                  className={busy === "hash" ? "motion-safe:animate-spin" : ""}
                />
                {dict.secHashLookupBtn}
              </button>
            </div>
            <p className="text-[12px] text-[var(--ws-ink-muted)]">
              {dict.secHashPrivacyNote}
            </p>
          </div>

          {busy === "hash" && (
            <SkeletonList
              count={1}
              activity={{ title: dict.progressSecHash, tone: "obsidian" }}
            />
          )}

          {hashResult && (
            <div
              role="status"
              aria-live="polite"
              className="glass-panel space-y-2.5 rounded-[var(--ws-radius-card)] p-5"
            >
              <div className="flex flex-wrap items-center justify-between gap-3">
                <span
                  className={`text-[17px] font-bold ${
                    hashResult.verdict === "malicious"
                      ? "text-[var(--ws-red-text)]"
                      : "text-[var(--ws-ink)]"
                  }`}
                >
                  {dict.verdicts[hashResult.verdict]}
                </span>
                <span className="rounded-[8px] bg-[var(--ws-pill-bg)] px-2.5 py-1 text-[12px] font-semibold text-[var(--ws-ink-secondary)]">
                  {hashResult.provider}
                  {hashResult.totalEngines > 0
                    ? ` · ${hashResult.positives}/${hashResult.totalEngines}`
                    : ""}
                </span>
              </div>
              <div className="flex flex-wrap items-center gap-2">
                <span className="break-all font-mono text-[11.5px] text-[var(--ws-ink-muted)]">
                  {hashResult.sha256}
                </span>
                <CopyButton
                  text={hashResult.sha256}
                  ariaLabel={`${dict.drvCopyUrlBtn}: SHA-256`}
                  copiedLabel={dict.drvCopiedMsg}
                />
              </div>
              <p className="text-[13.5px] text-[var(--ws-ink-secondary)]">
                {hashResult.detail}
              </p>
              {(() => {
                const safeRefUrl = safeHttpsUrl(hashResult.referenceUrl);
                if (!safeRefUrl) return null;
                return (
                  <div className="flex flex-wrap items-center gap-2 pt-1">
                    <a
                      href={safeRefUrl}
                      target="_blank"
                      rel="noopener noreferrer"
                      className="font-mono text-[11.5px] text-[var(--ws-ink)] underline"
                    >
                      {safeRefUrl}
                    </a>
                    <CopyButton
                      text={safeRefUrl}
                      ariaLabel={dict.drvCopyUrlBtn}
                      copiedLabel={dict.drvCopiedMsg}
                    />
                  </div>
                );
              })()}
            </div>
          )}
        </div>
      )}

      <ConfirmModal
        open={quarantineTarget !== null}
        title={dict.secQuarantineConfirmTitle}
        body={dict.secQuarantineConfirmBody}
        highlights={
          quarantineTarget?.filePath ? [shortPath(quarantineTarget.filePath, 60)] : []
        }
        confirmLabel={dict.secQuarantineBtn}
        cancelLabel={dict.cancel}
        onConfirm={handleQuarantine}
        onCancel={() => setQuarantineTarget(null)}
        busy={busy === "quarantine"}
        busyLabel={dict.secQuarantineBtn}
      />

      <ConfirmModal
        open={deleteTarget !== null}
        title={dict.secDeleteConfirmTitle}
        body={dict.secDeleteConfirmBody}
        highlights={deleteTarget ? [deleteTarget.fileName] : []}
        confirmLabel={dict.secDeletePermBtn}
        cancelLabel={dict.cancel}
        onConfirm={handleDeleteQuarantine}
        onCancel={() => setDeleteTarget(null)}
        busy={busy === "q_delete"}
        busyLabel={dict.secDeletePermBtn}
      />
    </div>
  );
}
