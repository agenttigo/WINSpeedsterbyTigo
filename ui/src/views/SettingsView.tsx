import { useId, useState } from "react";
import {
  CheckCircle,
  Eye,
  EyeSlash,
  FloppyDisk,
  FolderPlus,
  Plus,
  Trash,
} from "@phosphor-icons/react";
import tigerMark from "../assets/tiger-mark.png";
import { GlassSwitch } from "../components/ui/GlassSwitch";
import { PageHeader } from "../components/ui/Primitives";
import { SegmentedControl } from "../components/ui/SegmentedControl";
import { useToast } from "../components/ui/ToastProvider";
import { api } from "../lib/api";
import type { Dict } from "../lib/i18n";
import type { AppSettings, Lang, Theme } from "../lib/types";

interface SettingsViewProps {
  settings: AppSettings;
  appVersion: string;
  onSave: (next: AppSettings) => Promise<void>;
  onRefreshSettings: () => Promise<void>;
  dict: Dict;
}

export function SettingsView({
  settings,
  appVersion,
  onSave,
  onRefreshSettings,
  dict,
}: SettingsViewProps) {
  const [newPath, setNewPath] = useState("");
  const [vtKey, setVtKey] = useState("");
  const [showVtKey, setShowVtKey] = useState(false);
  const [savingKey, setSavingKey] = useState(false);
  const vtTitleId = useId();
  const vtDescId = useId();
  const { pushToast } = useToast();

  const commit = async (next: AppSettings) => {
    await onSave(next);
    pushToast({ title: dict.savedToast, tone: "success", durationMs: 2600 });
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
    const picked = await api.pickFolder(dict.whitelistTitle);
    if (picked) await addWhitelist(picked);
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
              { id: "light", label: dict.themeLight },
              { id: "dark", label: dict.themeDark },
            ]}
          />
        </div>

        <div className="flex items-start justify-between gap-4 border-t border-[var(--ws-glass-border)] pt-5">
          <div>
            <div className="text-[14px] font-semibold text-[var(--ws-ink)]">
              {dict.autoRpLabel}
            </div>
            <div className="mt-0.5 text-[12.5px] text-[var(--ws-ink-muted)]">
              {dict.autoRpDesc}
            </div>
          </div>
          <GlassSwitch
            checked={settings.autoRestorePoint}
            label={dict.autoRpLabel}
            onChange={(next) => commit({ ...settings, autoRestorePoint: next })}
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
            <span className="inline-flex items-center gap-1.5 rounded-full border border-emerald-500/25 bg-emerald-500/10 px-2.5 py-1 text-[11.5px] font-semibold text-emerald-700 dark:text-emerald-300">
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
              className="rounded p-1 text-[var(--ws-ink-muted)] transition hover:bg-[var(--ws-pill-bg)] hover:text-[var(--ws-ink)]"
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
    </div>
  );
}
