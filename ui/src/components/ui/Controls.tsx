import { useState } from "react";
import { Check, Copy, MagnifyingGlass, X } from "@phosphor-icons/react";

export function SearchInput({
  value,
  onChange,
  placeholder,
  ariaLabel,
  clearLabel = "Clear",
  className = "",
}: {
  value: string;
  onChange: (next: string) => void;
  placeholder: string;
  ariaLabel: string;
  clearLabel?: string;
  className?: string;
}) {
  return (
    <div className={`ws-input flex items-center gap-2 px-3 py-1.5 ${className}`}>
      <MagnifyingGlass
        size={15}
        aria-hidden="true"
        className="shrink-0 text-[var(--ws-ink-muted)]"
      />
      <input
        type="text"
        value={value}
        onChange={(e) => onChange(e.target.value)}
        placeholder={placeholder}
        aria-label={ariaLabel}
        className="w-full min-w-0 bg-transparent text-[13px] text-[var(--ws-ink)] placeholder:text-[var(--ws-ink-muted)] focus:outline-none"
      />
      {value && (
        <button
          type="button"
          onClick={() => onChange("")}
          aria-label={clearLabel}
          className="rounded p-0.5 text-[var(--ws-ink-muted)] transition hover:bg-[var(--ws-pill-bg)] hover:text-[var(--ws-ink)]"
        >
          <X size={13} aria-hidden="true" />
        </button>
      )}
    </div>
  );
}

export function CopyButton({
  text,
  label,
  copiedLabel,
  ariaLabel,
  onCopied,
}: {
  text: string;
  label?: string;
  copiedLabel?: string;
  ariaLabel: string;
  onCopied?: () => void;
}) {
  const [copied, setCopied] = useState(false);

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      // Ignore clipboard failures in restricted webviews
    }
    setCopied(true);
    onCopied?.();
    window.setTimeout(() => setCopied(false), 1500);
  };

  return (
    <button
      type="button"
      onClick={handleCopy}
      aria-label={copied ? copiedLabel ?? ariaLabel : ariaLabel}
      className="btn-ghost inline-flex items-center gap-1.5 rounded-[10px] px-2.5 py-1 text-[12px] font-semibold"
    >
      {copied ? (
        <Check size={13} weight="bold" aria-hidden="true" />
      ) : (
        <Copy size={13} aria-hidden="true" />
      )}
      {label && <span>{copied ? copiedLabel ?? label : label}</span>}
    </button>
  );
}
