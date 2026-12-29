import type { ComponentType } from "react";
import type { IconProps } from "@phosphor-icons/react";

export interface SegmentOption<T extends string> {
  id: T;
  label: string;
  icon?: ComponentType<IconProps>;
  count?: number;
}

interface SegmentedControlProps<T extends string> {
  options: SegmentOption<T>[];
  value: T;
  onChange: (next: T) => void;
  ariaLabel: string;
  mode?: "tablist" | "radiogroup";
  floating?: boolean;
  className?: string;
}

export function SegmentedControl<T extends string>({
  options,
  value,
  onChange,
  ariaLabel,
  mode = "tablist",
  floating = false,
  className = "",
}: SegmentedControlProps<T>) {
  const handleKeyDown = (e: React.KeyboardEvent, idx: number) => {
    if (options.length === 0) return;
    let nextIdx = -1;
    if (e.key === "ArrowRight") nextIdx = (idx + 1) % options.length;
    else if (e.key === "ArrowLeft") nextIdx = (idx - 1 + options.length) % options.length;
    else if (e.key === "Home") nextIdx = 0;
    else if (e.key === "End") nextIdx = options.length - 1;
    if (nextIdx !== -1) {
      e.preventDefault();
      onChange(options[nextIdx].id);
      const container = e.currentTarget.parentElement;
      const buttons = container?.querySelectorAll<HTMLButtonElement>("button");
      buttons?.[nextIdx]?.focus();
    }
  };

  const containerCls = floating
    ? "glass-chrome inline-flex flex-wrap items-center gap-1 rounded-[14px] p-1"
    : "inline-flex flex-wrap items-center gap-1 rounded-[12px] border border-[var(--ws-glass-border)] bg-[var(--ws-pill-bg)] p-1";

  return (
    <div
      role={mode}
      aria-label={ariaLabel}
      className={`${containerCls} ${className}`}
    >
      {options.map((opt, idx) => {
        const active = opt.id === value;
        const Icon = opt.icon;
        return (
          <button
            key={opt.id}
            type="button"
            role={mode === "tablist" ? "tab" : "radio"}
            aria-selected={mode === "tablist" ? active : undefined}
            aria-checked={mode === "radiogroup" ? active : undefined}
            tabIndex={active ? 0 : -1}
            onClick={() => onChange(opt.id)}
            onKeyDown={(e) => handleKeyDown(e, idx)}
            className={`inline-flex items-center gap-1.5 rounded-[10px] px-3 py-1.5 text-[12.5px] font-semibold transition-all duration-150 ${
              active
                ? "border border-[var(--ws-active-border)] bg-[var(--ws-active-bg)] text-[var(--ws-active-ink)] shadow-sm"
                : "border border-transparent text-[var(--ws-ink-secondary)] hover:bg-[var(--ws-pill-hover)] hover:text-[var(--ws-ink)]"
            }`}
          >
            {Icon && (
              <Icon
                size={14}
                weight={active ? "duotone" : "regular"}
                aria-hidden="true"
              />
            )}
            <span>{opt.label}</span>
            {opt.count !== undefined && (
              <span
                className={`tabular-nums rounded-[6px] px-1.5 py-0.5 text-[10.5px] font-semibold ${
                  active
                    ? "bg-white/15 text-white"
                    : "bg-[var(--ws-pill-bg)] text-[var(--ws-ink-muted)]"
                }`}
              >
                {opt.count}
              </span>
            )}
          </button>
        );
      })}
    </div>
  );
}
