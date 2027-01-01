interface GlassSwitchProps {
  checked: boolean;
  disabled?: boolean;
  label: string;
  describedBy?: string;
  onChange: (next: boolean) => void;
}

export function GlassSwitch({
  checked,
  disabled = false,
  label,
  describedBy,
  onChange,
}: GlassSwitchProps) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      aria-describedby={describedBy}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={`relative inline-flex h-[24px] w-[44px] shrink-0 cursor-pointer items-center rounded-full border transition-all duration-200 disabled:cursor-not-allowed disabled:opacity-45 ${
        checked
          ? "border-[var(--ws-red)] bg-[var(--ws-red)]"
          : "border-[var(--ws-input-border)] bg-[var(--ws-switch-track)]"
      }`}
    >
      <span
        aria-hidden="true"
        className={`inline-block h-[18px] w-[18px] rounded-full bg-[var(--ws-switch-thumb)] shadow-sm transition-transform duration-200 ${
          checked ? "translate-x-[22px]" : "translate-x-[2px]"
        }`}
      />
    </button>
  );
}
