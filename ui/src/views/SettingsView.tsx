import { useEffect, useId, useRef, useState } from "react";
import {
  ArrowCircleUp,
  ArrowSquareOut,
  ArrowsClockwise,
  CheckCircle,
  DownloadSimple,
  Eye,
  EyeSlash,
  FileArrowDown,
  FloppyDisk,
  FolderPlus,
  Monitor,
  Moon,
  Plus,
  Sun,
  Trash,
} from "@phosphor-icons/react";
import tigerMark from "../assets/tiger-mark.png";
import { ConfirmModal } from "../components/ConfirmModal";
import { CopyButton } from "../components/ui/Controls";
import { GlassSwitch } from "../components/ui/GlassSwitch";
import { InlineBanner } from "../components/ui/InlineBanner";
import { LoadingActivityBar, PageHeader } from "../components/ui/Primitives";
import { SegmentedControl } from "../components/ui/SegmentedControl";
import { useToast } from "../components/ui/ToastProvider";
import { api } from "../lib/api";
import { formatDateTime, safeHttpsUrl } from "../lib/format";
import type { Dict } from "../lib/i18n";
import type { AppSettings, AppUpdateInfo, Lang, Theme } from "../lib/types";

interface SettingsViewProps {
  settings: AppSettings;
  appVersion: string;
  isPortable?: boolean;
  updateInfo?: AppUpdateInfo | null;
  onUpdateInfoChange?: (info: AppUpdateInfo | null) => void;
  focusUpdateSeq?: number;
  onSave: (next: AppSettings) => Promise<void>;
  onRefreshSettings: () => Promise<void>;
  lang: Lang;
  dict: Dict;
}

export function SettingsView({
  settings,
  appVersion,
  isPortable = false,
  updateInfo: controlledUpdateInfo,
  onUpdateInfoChange,
  focusUpdateSeq = 0,
  onSave,
  onRefreshSettings,
  lang,
  dict,
}: SettingsViewProps) {
  const [newPath, setNewPath] = useState("");
  const [vtKey, setVtKey] = useState("");
  const [showVtKey, setShowVtKey] = useState(false);
  const [savingKey, setSavingKey] = useState(false);
  const [localUpdateInfo, setLocalUpdateInfo] = useState<AppUpdateInfo | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [downloadingUpdate, setDownloadingUpdate] = useState(false);
  const [confirmUpdateOpen, setConfirmUpdateOpen] = useState(false);
  const [updateError, setUpdateError] = useState<string | null>(null);
  const [exportingLog, setExportingLog] = useState(false);
  const [diagError, setDiagError] = useState<string | null>(null);
  const vtTitleId = useId();
  const vtDescId = useId();
  const autoRpDescId = useId();
  const autoUpdDescId = useId();
  const updTitleId = useId();
  const updateSectionRef = useRef<HTMLElement>(null);
  const { pushToast } = useToast();

  useEffect(() => {
    if (focusUpdateSeq <= 0) return;
    const el = updateSectionRef.current;
    if (!el) return;
    if (typeof el.scrollIntoView === "function") {
      const reduced =
        typeof window !== "undefined" &&
        typeof window.matchMedia === "function" &&
        window.matchMedia("(prefers-reduced-motion: reduce)").matches;
      el.scrollIntoView({ behavior: reduced ? "auto" : "smooth", block: "start" });
    }
    el.focus({ preventScroll: true });
  }, [focusUpdateSeq]);

  const updateInfo =
    controlledUpdateInfo !== undefined ? controlledUpdateInfo : localUpdateInfo;
  const setUpdateInfo = (next: AppUpdateInfo | null) => {
    setLocalUpdateInfo(next);
    onUpdateInfoChange?.(next);
  };

  const handleExportLog = async () => {
    if (exportingLog) return;
    setExportingLog(true);
    setDiagError(null);
    try {
      const res = await api.saveDiagnosticLog(dict.diagSaveDialogTitle);
      if (res) {
        pushToast({
          title: dict.diagExportedToast,
          detail: res.path,
          tone: "success",
        });
      }
    } catch (e) {
      setDiagError(String(e));
    } finally {
      setExportingLog(false);
    }
  };

  const handleCheckUpdate = async () => {
    if (checkingUpdate || downloadingUpdate) return;
    setCheckingUpdate(true);
    setUpdateError(null);
    try {
      const info = await api.checkAppUpdate();
      setUpdateInfo(info);
    } catch (e) {
      setUpdateError(String(e));
    } finally {
      setCheckingUpdate(false);
    }
  };

  const handleInstallUpdate = async () => {
    if (!updateInfo) return;
    setDownloadingUpdate(true);
    setUpdateError(null);
    try {
      const res = await api.downloadAndLaunchUpdate(updateInfo.latestVersion, true);
      setConfirmUpdateOpen(false);
      pushToast({
        title: res.launched ? dict.updLaunchedToast : dict.updVerifiedToast,
        detail: `${res.verifiedSignature ? "Ed25519 OK · " : ""}SHA-256: ${res.sha256.slice(0, 12)}...`,
        tone: "success",
      });
    } catch (e) {
      setUpdateError(String(e));
      setConfirmUpdateOpen(false);
    } finally {
      setDownloadingUpdate(false);
    }
  };

  const commit = async (next: AppSettings) => {
    try {
      await onSave(next);
      pushToast({ title: dict.savedToast, tone: "success", durationMs: 2600 });
    } catch (e) {
      pushToast({ title: String(e), tone: "error" });
    }
  };

  const addWhitelist = async (raw?: string) => {
    const value = (raw ?? newPath).trim();
    if (!value) return;
    if (settings.whitelistPaths.includes(value)) {
      setNewPath("");
      return;
    }
    setNewPath("");
    await commit({
      ...settings,
      whitelistPaths: [...settings.whitelistPaths, value],
    });
  };

  const pickWhitelistFolder = async () => {
    try {
      const picked = await api.pickFolder(dict.whitelistTitle);
      if (picked) await addWhitelist(picked);
    } catch (e) {
      pushToast({ title: String(e), tone: "error" });
    }
  };

  const removeWhitelist = async (target: string) => {
    await commit({
      ...settings,
      whitelistPaths: settings.whitelistPaths.filter((p) => p !== target),
    });
  };

  const saveVtKey = async () => {
    const trimmed = vtKey.trim();
    if (!trimmed) return;
    setSavingKey(true);
    try {
      await api.setVirustotalApiKey(trimmed);
      setVtKey("");
      setShowVtKey(false);
      await onRefreshSettings();
      pushToast({ title: dict.savedToast, tone: "success", durationMs: 2600 });
    } catch (e) {
      pushToast({ title: String(e), tone: "error" });
    } finally {
      setSavingKey(false);
    }
  };

  const clearVtKey = async () => {
    setSavingKey(true);
    try {
      await api.clearVirustotalApiKey();
      setVtKey("");
      await onRefreshSettings();
      pushToast({ title: dict.savedToast, tone: "success", durationMs: 2600 });
    } catch (e) {
      pushToast({ title: String(e), tone: "error" });
    } finally {
      setSavingKey(false);
    }
  };

  const vtDirty = vtKey.trim().length > 0;

  return (
    <div className="mx-auto max-w-[1080px] space-y-5 pb-6">
      <PageHeader title={dict.settingsTitle} subtitle={dict.settingsSubtitle} />

      {/* Language, Theme & Restore Point */}
      <section className="glass-panel space-y-5 rounded-[var(--ws-radius-card)] p-6">
        <div className="flex flex-wrap items-center justify-between gap-4">
          <div className="text-[14px] font-semibold text-[var(--ws-ink)]">
            {dict.languageLabel}
          </div>
          <SegmentedControl<Lang>
            mode="radiogroup"
            ariaLabel={dict.languageLabel}
            value={settings.language}
            onChange={(code) => commit({ ...settings, language: code })}
            options={[
              { id: "hu", label: "Magyar" },
              { id: "en", label: "English" },
            ]}
          />
        </div>

        <div className="flex flex-wrap items-center justify-between gap-4 border-t border-[var(--ws-glass-border)] pt-5">
          <div className="text-[14px] font-semibold text-[var(--ws-ink)]">
            {dict.themeLabel}
          </div>
          <SegmentedControl<Theme>
            mode="radiogroup"
            ariaLabel={dict.themeLabel}
            value={settings.theme}
            onChange={(t) => commit({ ...settings, theme: t })}
            options={[
              { id: "system", label: dict.themeSystem, icon: Monitor },
              { id: "light", label: dict.themeLight, icon: Sun },
              { id: "dark", label: dict.themeDark, icon: Moon },
            ]}
          />
        </div>

        <div className="flex items-start justify-between gap-4 border-t border-[var(--ws-glass-border)] pt-5">
          <div>
            <div className="text-[14px] font-semibold text-[var(--ws-ink)]">
              {dict.autoRpLabel}
            </div>
            <div
              id={autoRpDescId}
              className="mt-0.5 text-[12.5px] text-[var(--ws-ink-muted)]"
            >
              {dict.autoRpDesc}
            </div>
          </div>
          <GlassSwitch
            checked={settings.autoRestorePoint}
            label={dict.autoRpLabel}
            describedBy={autoRpDescId}
            onChange={(next) => commit({ ...settings, autoRestorePoint: next })}
          />
        </div>

        <div className="flex items-start justify-between gap-4 border-t border-[var(--ws-glass-border)] pt-5">
          <div>
            <div className="text-[14px] font-semibold text-[var(--ws-ink)]">
              {dict.autoCheckUpdatesLabel}
            </div>
            <div
              id={autoUpdDescId}
              className="mt-0.5 text-[12.5px] text-[var(--ws-ink-muted)]"
            >
              {dict.autoCheckUpdatesDesc}
            </div>
          </div>
          <GlassSwitch
            checked={settings.autoCheckUpdates}
            label={dict.autoCheckUpdatesLabel}
            describedBy={autoUpdDescId}
            onChange={(next) => commit({ ...settings, autoCheckUpdates: next })}
          />
        </div>
      </section>

      {/* Whitelist */}
      <section className="glass-panel space-y-4 rounded-[var(--ws-radius-card)] p-6">
        <div>
          <h2 className="text-[14.5px] font-semibold text-[var(--ws-ink)]">
            {dict.whitelistTitle}
          </h2>
          <p className="mt-0.5 text-[12.5px] text-[var(--ws-ink-muted)]">
            {dict.whitelistDesc}
          </p>
        </div>

        <div className="flex flex-wrap gap-2">
          <input
            type="text"
            value={newPath}
            onChange={(e) => setNewPath(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") addWhitelist();
            }}
            aria-label={dict.whitelistPlaceholder}
            placeholder={dict.whitelistPlaceholder}
            className="ws-input min-w-[200px] flex-1 px-3.5 py-2 font-mono text-[12.5px]"
          />
          <button
            type="button"
            onClick={pickWhitelistFolder}
            className="btn-ghost inline-flex items-center gap-1.5 px-3.5 py-2 text-[12.5px] font-semibold"
          >
            <FolderPlus size={15} aria-hidden="true" />
            {dict.pickFolderBtn}
          </button>
          <button
            type="button"
            onClick={() => addWhitelist()}
            className="btn-dark inline-flex items-center gap-1.5 px-3.5 py-2 text-[12.5px] font-semibold"
          >
            <Plus size={14} aria-hidden="true" />
            {dict.addBtn}
          </button>
        </div>

        {settings.whitelistPaths.length === 0 ? (
          <div className="glass-subtle rounded-[12px] px-4 py-4 text-[12.5px] text-[var(--ws-ink-muted)]">
            {dict.emptyWhitelist}
          </div>
        ) : (
          <ul className="divide-y divide-[var(--ws-glass-border)] rounded-[14px] border border-[var(--ws-glass-border)] bg-[var(--ws-subtle-bg)]">
            {settings.whitelistPaths.map((p) => (
              <li
                key={p}
                className="flex items-center justify-between gap-3 px-4 py-2.5 text-[12.5px]"
              >
                <span className="truncate font-mono text-[var(--ws-ink)]">{p}</span>
                <button
                  type="button"
                  onClick={() => removeWhitelist(p)}
                  aria-label={`${dict.removeLabel}: ${p}`}
                  title={dict.removeLabel}
                  className="btn-ghost rounded-[8px] p-1.5 text-[var(--ws-red-text)]"
                >
                  <Trash size={14} aria-hidden="true" />
                </button>
              </li>
            ))}
          </ul>
        )}
      </section>

      {/* Optional VirusTotal API Key (write-only OS-protected storage) */}
      <section className="glass-panel space-y-3 rounded-[var(--ws-radius-card)] p-6">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div>
            <h2
              id={vtTitleId}
              className="text-[14.5px] font-semibold text-[var(--ws-ink)]"
            >
              {dict.secVtKeyLabel}
            </h2>
            <p
              id={vtDescId}
              className="mt-0.5 text-[12.5px] text-[var(--ws-ink-muted)]"
            >
              {dict.secVtKeyDesc}
            </p>
          </div>
          {settings.hasVirustotalApiKey && (
            <span className="inline-flex items-center gap-1.5 rounded-full border border-[var(--ws-glass-border)] bg-[var(--ws-active-bg)] px-2.5 py-1 text-[11.5px] font-semibold text-[var(--ws-active-ink)]">
              <CheckCircle size={13} weight="fill" aria-hidden="true" />
              {dict.secVtKeyStored}
            </span>
          )}
        </div>
        <div className="flex flex-wrap gap-2">
          <div className="ws-input flex min-w-[220px] flex-1 items-center gap-2 px-3 py-1.5">
            <input
              type={showVtKey ? "text" : "password"}
              value={vtKey}
              autoComplete="off"
              spellCheck={false}
              onChange={(e) => setVtKey(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && vtDirty && !savingKey) saveVtKey();
              }}
              aria-labelledby={vtTitleId}
              aria-describedby={vtDescId}
              placeholder={dict.secVtKeyPlaceholder}
              className="w-full bg-transparent font-mono text-[12.5px] text-[var(--ws-ink)] placeholder:text-[var(--ws-ink-muted)] focus:outline-none"
            />
            <button
              type="button"
              onClick={() => setShowVtKey((v) => !v)}
              aria-label={showVtKey ? dict.hideLabel : dict.showLabel}
              className="rounded p-1.5 text-[var(--ws-ink-muted)] transition hover:bg-[var(--ws-pill-bg)] hover:text-[var(--ws-ink)]"
            >
              {showVtKey ? (
                <EyeSlash size={15} aria-hidden="true" />
              ) : (
                <Eye size={15} aria-hidden="true" />
              )}
            </button>
          </div>
          <button
            type="button"
            disabled={!vtDirty || savingKey}
            onClick={saveVtKey}
            className="btn-dark inline-flex items-center gap-1.5 px-4 py-2 text-[12.5px] font-semibold"
          >
            <FloppyDisk size={14} aria-hidden="true" />
            {dict.saveBtn}
          </button>
          {settings.hasVirustotalApiKey && (
            <button
              type="button"
              disabled={savingKey}
              onClick={clearVtKey}
              className="btn-ghost inline-flex items-center gap-1.5 px-3.5 py-2 text-[12.5px] font-semibold text-[var(--ws-red-text)]"
            >
              <Trash size={14} aria-hidden="true" />
              {dict.secVtKeyClearBtn}
            </button>
          )}
        </div>
      </section>

      {/* App Updates (GitHub Releases + Ed25519 + SHA-256 Verification) */}
      <section
        id="ws-app-update-section"
        ref={updateSectionRef}
        tabIndex={-1}
        aria-labelledby={updTitleId}
        className="glass-panel scroll-mt-4 space-y-4 rounded-[var(--ws-radius-card)] p-6 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ws-red)]"
      >
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div>
            <h2
              id={updTitleId}
              className="text-[14.5px] font-semibold text-[var(--ws-ink)]"
            >
              {dict.updTitle}
            </h2>
            <p className="mt-0.5 text-[12.5px] text-[var(--ws-ink-muted)]">
              {dict.updDesc} · v{appVersion}
            </p>
          </div>
          <button
            type="button"
            onClick={handleCheckUpdate}
            aria-disabled={checkingUpdate || downloadingUpdate || undefined}
            aria-busy={checkingUpdate || undefined}
            className={`btn-ghost inline-flex items-center gap-1.5 px-3.5 py-2 text-[12.5px] font-semibold ${
              checkingUpdate || downloadingUpdate ? "cursor-wait opacity-60" : ""
            }`}
          >
            <ArrowsClockwise
              size={14}
              aria-hidden="true"
              className={checkingUpdate ? "motion-safe:animate-spin" : ""}
            />
            {dict.updCheckBtn}
          </button>
        </div>

        {isPortable && (
          <InlineBanner
            tone="info"
            title={dict.updPortableNoticeTitle}
            body={dict.updPortableNoticeBody}
          />
        )}

        {checkingUpdate && (
          <LoadingActivityBar
            variant="compact"
            tone="obsidian"
            title={dict.updCheckingLabel}
          />
        )}

        {downloadingUpdate && (
          <LoadingActivityBar
            variant="compact"
            tone="crimson"
            title={dict.updDownloadingLabel}
          />
        )}

        {updateError && (
          <InlineBanner
            tone="error"
            body={updateError}
            onDismiss={() => setUpdateError(null)}
            dismissLabel={dict.close}
          />
        )}

        {updateInfo && !checkingUpdate && (
          <div className="glass-subtle space-y-3 rounded-[14px] p-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2 text-[13.5px] font-semibold text-[var(--ws-ink)]">
                {updateInfo.updateAvailable ? (
                  <ArrowCircleUp
                    size={16}
                    weight="duotone"
                    aria-hidden="true"
                    className="text-[var(--ws-red)]"
                  />
                ) : (
                  <CheckCircle
                    size={16}
                    weight="duotone"
                    aria-hidden="true"
                    className="text-[var(--ws-ink)]"
                  />
                )}
                <span role="status" aria-live="polite" aria-atomic="true">
                  {updateInfo.updateAvailable
                    ? `${dict.updAvailableLabel}: v${updateInfo.latestVersion}`
                    : `${dict.updUpToDateLabel} (v${updateInfo.latestVersion})`}
                </span>
              </div>
              {updateInfo.publishedAt && (
                <span className="tabular-nums text-[11.5px] text-[var(--ws-ink-muted)]">
                  {formatDateTime(updateInfo.publishedAt, lang)}
                </span>
              )}
            </div>

            {updateInfo.releaseNotes && (
              <pre
                tabIndex={0}
                role="region"
                aria-label={`${dict.changelogTitle} (v${updateInfo.latestVersion})`}
                className="max-h-48 overflow-auto whitespace-pre-wrap rounded-[10px] border border-[var(--ws-glass-border)] bg-[var(--ws-panel-solid)] px-3 py-2 font-sans text-[12px] leading-[1.5] text-[var(--ws-ink-secondary)] focus:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--ws-red)]"
              >
                {updateInfo.releaseNotes}
              </pre>
            )}

            {updateInfo.updateAvailable && !updateInfo.installerUrl && (
              <p className="text-[12px] text-[var(--ws-ink-muted)]">
                {dict.updNoInstallerNote}
              </p>
            )}

            {updateInfo.updateAvailable &&
              updateInfo.installerUrl &&
              (!updateInfo.checksumsUrl || !updateInfo.signatureUrl) && (
                <InlineBanner
                  tone="info"
                  body={dict.updMissingSignatureNote}
                />
              )}

            <div className="flex flex-wrap items-center gap-2.5">
              {updateInfo.updateAvailable &&
                updateInfo.installerUrl &&
                updateInfo.checksumsUrl &&
                updateInfo.signatureUrl && (
                  <button
                    type="button"
                    disabled={downloadingUpdate}
                    onClick={() => setConfirmUpdateOpen(true)}
                    className="btn-red inline-flex items-center gap-1.5 px-4 py-2 text-[12.5px] font-semibold"
                  >
                    <DownloadSimple size={14} aria-hidden="true" />
                    {dict.updDownloadBtn}
                  </button>
                )}
              {(() => {
                const safeUrl = safeHttpsUrl(updateInfo.releaseUrl);
                if (!safeUrl) return null;
                return (
                  <div className="flex flex-wrap items-center gap-2">
                    <a
                      href={safeUrl}
                      target="_blank"
                      rel="noopener noreferrer"
                      className="btn-ghost inline-flex items-center gap-1.5 px-3.5 py-2 text-[12.5px] font-semibold"
                    >
                      <ArrowSquareOut size={14} aria-hidden="true" />
                      {dict.updOpenReleaseBtn}
                    </a>
                    <CopyButton
                      text={safeUrl}
                      label={dict.drvCopyUrlBtn}
                      copiedLabel={dict.drvCopiedMsg}
                      ariaLabel={dict.updCopyReleaseAria}
                    />
                  </div>
                );
              })()}
            </div>
          </div>
        )}
      </section>

      {/* Diagnostics & Local Log Export */}
      <section className="glass-panel space-y-3 rounded-[var(--ws-radius-card)] p-6">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div>
            <h2 className="text-[14.5px] font-semibold text-[var(--ws-ink)]">
              {dict.diagTitle}
            </h2>
            <p className="mt-0.5 text-[12.5px] text-[var(--ws-ink-muted)]">
              {dict.diagDesc}
            </p>
          </div>
          <button
            type="button"
            onClick={handleExportLog}
            aria-disabled={exportingLog || undefined}
            aria-busy={exportingLog || undefined}
            className={`btn-ghost inline-flex items-center gap-1.5 px-3.5 py-2 text-[12.5px] font-semibold ${
              exportingLog ? "cursor-wait opacity-60" : ""
            }`}
          >
            <FileArrowDown size={14} aria-hidden="true" />
            {dict.diagExportBtn}
          </button>
        </div>

        {exportingLog && (
          <LoadingActivityBar
            variant="compact"
            tone="obsidian"
            title={dict.diagExportingLabel}
          />
        )}

        {diagError && (
          <InlineBanner
            tone="error"
            body={diagError}
            onDismiss={() => setDiagError(null)}
            dismissLabel={dict.close}
          />
        )}
      </section>

      {/* About & What's New */}
      <section className="glass-panel space-y-4 rounded-[var(--ws-radius-card)] p-6">
        <div className="flex items-center gap-4">
          <div className="flex h-12 w-12 shrink-0 items-center justify-center rounded-[14px] bg-[#111114] ring-1 ring-black/15 dark:ring-white/15">
            <img
              src={tigerMark}
              alt=""
              className="h-9 w-9 scale-110 object-contain"
            />
          </div>
          <div>
            <h2 className="text-[14px] font-semibold text-[var(--ws-ink)]">
              {dict.aboutTitle}{" "}
              <span className="font-mono text-[11.5px] font-normal text-[var(--ws-ink-muted)]">
                v{appVersion}
              </span>
            </h2>
            <p className="mt-0.5 text-[13px] text-[var(--ws-ink-secondary)]">
              {dict.aboutDesc}
            </p>
          </div>
        </div>
        <div className="border-t border-[var(--ws-glass-border)] pt-3.5">
          <h3 className="text-[12.5px] font-semibold text-[var(--ws-ink)]">
            {dict.changelogTitle} (v{appVersion})
          </h3>
          <ul className="mt-1.5 list-disc space-y-1 pl-5 text-[12.5px] text-[var(--ws-ink-secondary)]">
            {dict.changelogItems.map((item, idx) => (
              <li key={idx}>{item}</li>
            ))}
          </ul>
        </div>
      </section>

      <ConfirmModal
        open={confirmUpdateOpen}
        title={dict.updConfirmTitle}
        body={dict.updConfirmBody}
        highlights={
          updateInfo
            ? [
                `v${updateInfo.currentVersion} → v${updateInfo.latestVersion}`,
                updateInfo.installerName ?? "x64-setup.exe",
                ...(isPortable ? [dict.updPortableHighlight] : []),
              ]
            : []
        }
        confirmLabel={dict.updDownloadBtn}
        cancelLabel={dict.cancel}
        onConfirm={handleInstallUpdate}
        onCancel={() => setConfirmUpdateOpen(false)}
        busy={downloadingUpdate}
        busyLabel={dict.updDownloadingLabel}
      />
    </div>
  );
}
