import {
  AppWindow,
  ArrowCircleUp,
  Broom,
  ClockCounterClockwise,
  Cpu,
  FirstAidKit,
  Gauge,
  GearSix,
  HardDrive,
  Monitor,
  Moon,
  ShieldCheck,
  SquaresFour,
  Sun,
} from "@phosphor-icons/react";
import tigerMark from "../assets/tiger-mark.png";
import type { Dict } from "../lib/i18n";
import { getNextTheme } from "../lib/useResolvedTheme";
import type { Lang, NavTab, Theme } from "../lib/types";

interface SidebarProps {
  activeTab: NavTab;
  onSelect: (tab: NavTab) => void;
  lang: Lang;
  onToggleLang: () => void;
  theme: Theme;
  onToggleTheme: () => void;
  isMockMode: boolean;
  appVersion: string;
  overviewLoaded: boolean;
  hasUpdate?: boolean;
  latestVersion?: string;
  onOpenUpdate?: () => void;
  dict: Dict;
}

export function Sidebar({
  activeTab,
  onSelect,
  lang,
  onToggleLang,
  theme,
  onToggleTheme,
  isMockMode,
  appVersion,
  overviewLoaded,
  hasUpdate = false,
  latestVersion,
  onOpenUpdate,
  dict,
}: SidebarProps) {
  const maintainItems: { id: NavTab; label: string; title?: string; icon: typeof SquaresFour }[] = [
    { id: "dashboard", label: dict.navDashboard, icon: SquaresFour },
    { id: "cleaner", label: dict.navCleaner, icon: Broom },
    { id: "storage", label: dict.navStorage, icon: HardDrive },
    { id: "optimizer", label: dict.navOptimizer, icon: Gauge },
    { id: "apps", label: dict.navApps, title: dict.appsTitle, icon: AppWindow },
    { id: "drivers", label: dict.navDrivers, icon: Cpu },
    { id: "security", label: dict.navSecurity, icon: ShieldCheck },
  ];

  const systemItems: { id: NavTab; label: string; title?: string; icon: typeof GearSix }[] = [
    { id: "repair", label: dict.navRepair, icon: FirstAidKit },
    { id: "rollback", label: dict.navRollback, icon: ClockCounterClockwise },
    { id: "settings", label: dict.navSettings, icon: GearSix },
  ];

  const renderGroup = (
    heading: string,
    items: { id: NavTab; label: string; title?: string; icon: typeof SquaresFour }[]
  ) => (
    <div>
      <div className="mb-1.5 hidden px-2.5 text-[11px] font-medium text-[var(--ws-ink-muted)] lg:block">
        {heading}
      </div>
      <ul className="space-y-1">
        {items.map(({ id, label, title, icon: Icon }) => {
          const active = activeTab === id;
          const showUpdateBadge = id === "settings" && hasUpdate;
          const accessibleLabel = showUpdateBadge
            ? `${label} (${dict.updBadgeLabel}${latestVersion ? ` v${latestVersion}` : ""})`
            : label;
          return (
            <li key={id}>
              <button
                type="button"
                onClick={() =>
                  showUpdateBadge && onOpenUpdate ? onOpenUpdate() : onSelect(id)
                }
                aria-current={active ? "page" : undefined}
                aria-label={accessibleLabel}
                title={title ?? accessibleLabel}
                className={`relative flex w-full items-center justify-center gap-2.5 rounded-[12px] px-2.5 py-2 text-[13.5px] font-medium transition-all duration-150 lg:justify-start lg:px-3 ${
                  active
                    ? "border border-[var(--ws-active-border)] bg-[var(--ws-active-bg)] text-[var(--ws-active-ink)] shadow-sm"
                    : "border border-transparent text-[var(--ws-ink-secondary)] hover:bg-[var(--ws-pill-bg)] hover:text-[var(--ws-ink)]"
                }`}
              >
                {active && (
                  <span
                    className="absolute left-1 top-1/2 hidden h-4 w-[3px] -translate-y-1/2 rounded-full bg-[var(--ws-red)] lg:block"
                    aria-hidden="true"
                  />
                )}
                <Icon
                  size={17}
                  weight={active ? "duotone" : "regular"}
                  aria-hidden="true"
                  className={active ? "lg:ml-1 text-[var(--ws-red)]" : "opacity-85"}
                />
                <span className="hidden flex-1 truncate text-left lg:inline">{label}</span>
                {showUpdateBadge && (
                  <span
                    aria-hidden="true"
                    className="absolute right-2 top-2 h-2 w-2 rounded-full bg-[var(--ws-red)] ring-2 ring-[var(--ws-chrome-bg)] dark:bg-[var(--ws-red-text)] lg:hidden"
                  />
                )}
              </button>
            </li>
          );
        })}
      </ul>
    </div>
  );

  return (
    <aside className="glass-chrome z-[var(--ws-z-chrome)] flex h-full w-[76px] shrink-0 flex-col rounded-[var(--ws-radius-shell)] p-3 transition-[width] duration-200 lg:w-[244px] lg:p-4">
      {/* Brand mark inside dark obsidian capsule so white Tiger speed chevrons stay sharp in both themes */}
      <button
        type="button"
        onClick={() => onSelect("dashboard")}
        aria-label="WINSpeedster by Tigo"
        className="group mb-5 flex items-center justify-center gap-3 rounded-[16px] p-1.5 text-left transition hover:bg-[var(--ws-row-hover)] lg:justify-start"
      >
        <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-[12px] bg-[#111114] shadow-sm ring-1 ring-black/15 dark:ring-white/15">
          <img
            src={tigerMark}
            alt=""
            className="h-8 w-8 scale-110 object-contain transition-transform duration-200 group-hover:scale-[1.15]"
          />
        </div>
        <div className="hidden min-w-0 leading-tight lg:block">
          <div className="flex items-baseline gap-0.5 text-[15.5px] tracking-[-0.02em]">
            <span className="font-semibold text-[var(--ws-ink)]">WIN</span>
            <span className="font-extrabold italic text-[var(--ws-ink)]">Speedster</span>
          </div>
          <div className="mt-0.5 text-[11px] font-semibold text-[var(--ws-red-text)]">
            by Tigo
          </div>
        </div>
      </button>

      {/* Navigation */}
      <nav
        aria-label={dict.navPrimaryLabel}
        className="flex flex-1 flex-col gap-5 overflow-y-auto pr-0.5"
      >
        {renderGroup(dict.navMaintain, maintainItems)}
        {renderGroup(dict.navSystem, systemItems)}
      </nav>

      {/* Dedicated Update Callout */}
      {hasUpdate && (
        <button
          type="button"
          onClick={() => (onOpenUpdate ? onOpenUpdate() : onSelect("settings"))}
          aria-label={`${dict.updSidebarTitle}${latestVersion ? ` v${latestVersion}` : ""}: ${dict.updSidebarCta}`}
          title={`${dict.updSidebarTitle}${latestVersion ? ` v${latestVersion}` : ""}`}
          className="mt-3 flex w-full items-center justify-center gap-2.5 rounded-[14px] border border-[var(--ws-red-ring)] bg-[var(--ws-red-soft)] p-2.5 text-left transition hover:opacity-90 lg:justify-start lg:px-3"
        >
          <ArrowCircleUp
            size={18}
            weight="duotone"
            aria-hidden="true"
            className="shrink-0 text-[var(--ws-red-text)]"
          />
          <div className="hidden min-w-0 flex-1 leading-tight lg:block">
            <div className="flex items-center justify-between gap-1 text-[11.5px] font-bold text-[var(--ws-red-text)]">
              <span className="truncate">{dict.updSidebarTitle}</span>
              {latestVersion && (
                <span className="tabular-nums shrink-0 font-mono text-[10.5px]">
                  v{latestVersion}
                </span>
              )}
            </div>
            <div className="mt-0.5 truncate text-[11px] font-medium text-[var(--ws-ink-secondary)]">
              {dict.updSidebarCta}
            </div>
          </div>
        </button>
      )}

      {/* Footer controls */}
      <div className="mt-4 space-y-2 border-t border-[var(--ws-glass-border)] pt-3.5">
        <div className="flex flex-col items-center justify-between gap-2 lg:flex-row lg:px-1">
          {overviewLoaded && isMockMode ? (
            <span className="hidden rounded-[6px] bg-[var(--ws-red-soft)] px-2 py-0.5 text-[10px] font-bold tracking-wider text-[var(--ws-red-text)] lg:inline-flex">
              {dict.devMockBadge}
            </span>
          ) : (
            <span className="hidden rounded-[6px] bg-[var(--ws-pill-bg)] px-2 py-0.5 font-mono text-[10.5px] font-semibold text-[var(--ws-ink-muted)] lg:inline-flex">
              v{appVersion}
            </span>
          )}

          <div className="flex flex-col items-center gap-1.5 lg:flex-row">
            {(() => {
              const themeName = (t: Theme) =>
                t === "system"
                  ? dict.themeSystem
                  : t === "light"
                    ? dict.themeLight
                    : dict.themeDark;
              const label = dict.themeCycleLabel(
                themeName(theme),
                themeName(getNextTheme(theme))
              );
              return (
                <button
                  type="button"
                  onClick={onToggleTheme}
                  aria-label={label}
                  title={label}
                  className="btn-ghost flex h-7 w-7 items-center justify-center rounded-[8px] p-0"
                >
                  {theme === "system" ? (
                    <Monitor size={14} weight="duotone" aria-hidden="true" />
                  ) : theme === "dark" ? (
                    <Moon size={14} weight="duotone" aria-hidden="true" />
                  ) : (
                    <Sun size={14} weight="duotone" aria-hidden="true" />
                  )}
                </button>
              );
            })()}

            <button
              type="button"
              onClick={onToggleLang}
              aria-label={dict.langSwitchLabel(
                lang === "hu" ? "Magyar" : "English",
                lang === "hu" ? "English" : "Magyar"
              )}
              title={`${dict.languageLabel}: HU / EN`}
              className="btn-ghost h-7 rounded-[8px] px-2 text-[11px] font-bold"
            >
              {lang === "hu" ? "HU" : "EN"}
            </button>
          </div>
        </div>

        <div className="hidden px-1.5 text-[11px] text-[var(--ws-ink-muted)] lg:block">
          {dict.zeroBgLabel}
        </div>
      </div>
    </aside>
  );
}
