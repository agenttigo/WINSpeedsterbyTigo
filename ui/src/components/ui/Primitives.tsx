import type { ComponentType, ReactNode } from "react";
import type { IconProps } from "@phosphor-icons/react";
import {
  LoadingActivityBar,
  type LoadingActivityBarProps,
} from "./LoadingActivityBar";

export { LoadingActivityBar, type LoadingActivityBarProps };

export function PageHeader({
  title,
  subtitle,
  actions,
}: {
  title: string;
  subtitle?: string;
  actions?: ReactNode;
}) {
  return (
    <header className="flex flex-wrap items-end justify-between gap-4">
      <div className="min-w-0">
        <h1 className="text-[26px] font-bold leading-[1.15] tracking-[-0.025em] text-[var(--ws-ink)]">
          {title}
        </h1>
        {subtitle && (
          <p className="mt-1 max-w-[65ch] text-[13.5px] leading-[1.5] text-[var(--ws-ink-secondary)]">
            {subtitle}
          </p>
        )}
      </div>
      {actions && <div className="flex flex-wrap items-center gap-2.5">{actions}</div>}
    </header>
  );
}

export function SkeletonList({
  count = 4,
  activity,
}: {
  count?: number;
  activity?: Omit<LoadingActivityBarProps, "variant">;
}) {
  return (
    <div
      className="glass-panel overflow-hidden rounded-[var(--ws-radius-card)]"
      aria-busy="true"
    >
      {activity && <LoadingActivityBar variant="embedded" {...activity} />}
      <div
        aria-hidden="true"
        className="divide-y divide-[var(--ws-glass-border)]"
      >
        {Array.from({ length: count }).map((_, i) => (
          <div key={i} className="flex items-center justify-between gap-4 px-5 py-4">
            <div className="flex min-w-0 flex-1 items-center gap-3.5">
              <div className="ws-skeleton h-5 w-5 rounded-[6px]" />
              <div className="min-w-0 flex-1 space-y-2">
                <div className="ws-skeleton h-3.5 w-2/5 rounded" />
                <div className="ws-skeleton h-2.5 w-3/5 rounded" />
              </div>
            </div>
            <div className="ws-skeleton h-4 w-16 rounded" />
          </div>
        ))}
      </div>
    </div>
  );
}

export function EmptyState({
  icon: Icon,
  title,
  description,
  action,
}: {
  icon: ComponentType<IconProps>;
  title: string;
  description?: string;
  action?: ReactNode;
}) {
  return (
    <div className="glass-panel flex flex-col items-center justify-center rounded-[var(--ws-radius-card)] px-6 py-14 text-center">
      <div className="flex h-12 w-12 items-center justify-center rounded-[14px] border border-[var(--ws-glass-border)] bg-[var(--ws-pill-bg)] text-[var(--ws-ink-muted)]">
        <Icon size={22} weight="duotone" aria-hidden="true" />
      </div>
      <h2 className="mt-4 text-[15px] font-semibold text-[var(--ws-ink)]">{title}</h2>
      {description && (
        <p className="mt-1 max-w-md text-[13px] leading-[1.5] text-[var(--ws-ink-secondary)]">
          {description}
        </p>
      )}
      {action && <div className="mt-5">{action}</div>}
    </div>
  );
}
