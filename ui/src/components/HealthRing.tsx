import { useEffect, useState } from "react";

interface HealthRingProps {
  score: number | null;
  label: string;
  scanning?: boolean;
}

export function HealthRing({ score, label, scanning = false }: HealthRingProps) {
  const [displayScore, setDisplayScore] = useState<number | null>(score);

  useEffect(() => {
    if (score === null) {
      setDisplayScore(null);
      return;
    }
    const reduced =
      typeof window !== "undefined" &&
      window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (reduced) {
      setDisplayScore(score);
      return;
    }
    let raf = 0;
    const start = performance.now();
    const from = displayScore ?? 0;
    const duration = 420;
    const step = (now: number) => {
      const t = Math.min(1, (now - start) / duration);
      const eased = 1 - Math.pow(1 - t, 3);
      setDisplayScore(Math.round(from + (score - from) * eased));
      if (t < 1) raf = requestAnimationFrame(step);
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  }, [score]);

  const size = 148;
  const stroke = 10;
  const radius = (size - stroke) / 2;
  const circumference = 2 * Math.PI * radius;
  const clamped = score === null ? 0 : Math.max(0, Math.min(100, score));
  const offset = circumference - (clamped / 100) * circumference;

  const strokeColor =
    score === null
      ? "var(--ws-ink-muted)"
      : score >= 85
      ? "var(--ws-ink)"
      : score >= 65
      ? "var(--ws-ink-secondary)"
      : "var(--ws-red)";

  const isActiveMeter = !scanning && score !== null;

  return (
    <div
      className="relative flex h-[148px] w-[148px] shrink-0 items-center justify-center"
      role={isActiveMeter ? "meter" : "status"}
      aria-label={scanning ? `${label} (...)` : label}
      aria-valuemin={isActiveMeter ? 0 : undefined}
      aria-valuemax={isActiveMeter ? 100 : undefined}
      aria-valuenow={isActiveMeter ? clamped : undefined}
    >
      <svg width={size} height={size} className="-rotate-90" aria-hidden="true">
        <circle
          cx={size / 2}
          cy={size / 2}
          r={radius}
          fill="none"
          stroke="var(--ws-pill-bg)"
          strokeWidth={stroke}
        />
        {scanning ? (
          <circle
            cx={size / 2}
            cy={size / 2}
            r={radius}
            fill="none"
            stroke="var(--ws-red)"
            strokeWidth={stroke}
            strokeLinecap="round"
            strokeDasharray={`${circumference * 0.24} ${circumference * 0.76}`}
            className="ws-ring-sweep"
          />
        ) : (
          <circle
            cx={size / 2}
            cy={size / 2}
            r={radius}
            fill="none"
            stroke={strokeColor}
            strokeWidth={stroke}
            strokeLinecap="round"
            strokeDasharray={circumference}
            strokeDashoffset={offset}
            className="transition-[stroke-dashoffset,stroke] duration-500 ease-[cubic-bezier(0.22,1,0.36,1)]"
          />
        )}
      </svg>
      <div className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center text-center">
        <span className="tabular-nums text-[38px] font-bold leading-none tracking-[-0.03em] text-[var(--ws-ink)]">
          {scanning ? "..." : displayScore === null ? "--" : displayScore}
        </span>
        <span className="mt-1.5 text-[11px] font-medium text-[var(--ws-ink-muted)]">
          {label}
        </span>
      </div>
    </div>
  );
}
