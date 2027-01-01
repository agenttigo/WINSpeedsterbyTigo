import { Component, type ErrorInfo, type ReactNode } from "react";
import { ArrowsClockwise, Copy, FileArrowDown, WarningCircle } from "@phosphor-icons/react";

export interface BaseErrorBoundaryProps {
  children: ReactNode;
  brandName?: string;
  onReportError?: (scope: string, detail: string) => void;
  onExportLog?: (dialogTitle: string) => Promise<boolean>;
}

interface ErrorBoundaryState {
  hasError: boolean;
  message: string;
  copied: boolean;
  exporting: boolean;
  statusMessage: string | null;
}

function getFallbackCopy(brandName: string) {
  const isEn =
    typeof document !== "undefined" &&
    document.documentElement.lang.toLowerCase().startsWith("en");
  if (isEn) {
    return {
      title: "Unexpected interface error",
      body: `${brandName} caught a rendering error. Your files and system settings were not modified.`,
      detailsLabel: "Error details",
      reload: "Reload window",
      copy: "Copy details",
      copied: "Copied",
      copyFailed: "Could not copy details to clipboard.",
      exportLog: "Export log",
      exported: "Diagnostic log saved.",
      exportFailed: "Could not export diagnostic log.",
    };
  }
  return {
    title: "Váratlan felülethiba történt",
    body: `A ${brandName} elkapott egy megjelenítési hibát. A fájljaid és a rendszerbeállításaid érintetlenek maradtak.`,
    detailsLabel: "Hibarészletek",
    reload: "Ablak újratöltése",
    copy: "Részletek másolása",
    copied: "Másolva",
    copyFailed: "Nem sikerült a vágólapra másolni a hibarészleteket.",
    exportLog: "Napló exportálása",
    exported: "Diagnosztikai napló elmentve.",
    exportFailed: "A diagnosztikai napló mentése sikertelen.",
  };
}

export class BaseErrorBoundary extends Component<
  BaseErrorBoundaryProps,
  ErrorBoundaryState
> {
  private copyTimer: number | null = null;

  state: ErrorBoundaryState = {
    hasError: false,
    message: "",
    copied: false,
    exporting: false,
    statusMessage: null,
  };

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return {
      hasError: true,
      message: error?.message || String(error),
      copied: false,
      exporting: false,
      statusMessage: null,
    };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    const stackSnippet = (info.componentStack || "").replace(/\s+/g, " ").trim().slice(0, 400);
    const detail = `${error?.name || "Error"}: ${error?.message || String(error)}${
      stackSnippet ? ` | ${stackSnippet}` : ""
    }`;
    this.props.onReportError?.("ui.errorBoundary", detail);
  }

  componentWillUnmount() {
    if (this.copyTimer !== null) {
      window.clearTimeout(this.copyTimer);
      this.copyTimer = null;
    }
  }

  private handleReload = () => {
    window.location.reload();
  };

  private handleCopy = async () => {
    const copy = getFallbackCopy(this.props.brandName ?? "WINSpeedster");
    try {
      await navigator.clipboard.writeText(this.state.message);
      this.setState({ copied: true, statusMessage: copy.copied });
      if (this.copyTimer !== null) window.clearTimeout(this.copyTimer);
      this.copyTimer = window.setTimeout(() => {
        this.copyTimer = null;
        this.setState({ copied: false });
      }, 2000);
    } catch {
      this.setState({ statusMessage: copy.copyFailed });
    }
  };

  private handleExport = async () => {
    if (this.state.exporting || !this.props.onExportLog) return;
    const copy = getFallbackCopy(this.props.brandName ?? "WINSpeedster");
    this.setState({ exporting: true });
    try {
      const saved = await this.props.onExportLog(copy.exportLog);
      if (saved) {
        this.setState({ statusMessage: copy.exported });
      }
    } catch {
      this.setState({ statusMessage: copy.exportFailed });
    } finally {
      this.setState({ exporting: false });
    }
  };

  render() {
    if (!this.state.hasError) {
      return this.props.children;
    }
    const copy = getFallbackCopy(this.props.brandName ?? "WINSpeedster");
    return (
      <div className="flex h-full w-full items-start justify-center overflow-y-auto p-6">
        <div className="glass-panel my-auto w-full max-w-[540px] space-y-5 rounded-[var(--ws-radius-card)] p-7">
          <div role="alert" className="flex items-start gap-3.5">
            <div className="flex h-11 w-11 shrink-0 items-center justify-center rounded-[14px] bg-[var(--ws-red-soft)] text-[var(--ws-red-text)]">
              <WarningCircle size={24} weight="duotone" aria-hidden="true" />
            </div>
            <div className="min-w-0">
              <h1 className="text-[19px] font-bold tracking-[-0.02em] text-[var(--ws-ink)]">
                {copy.title}
              </h1>
              <p className="mt-1 text-[13.5px] leading-[1.5] text-[var(--ws-ink-secondary)]">
                {copy.body}
              </p>
            </div>
          </div>

          {this.state.message && (
            <pre
              tabIndex={0}
              aria-label={copy.detailsLabel}
              className="max-h-36 overflow-auto whitespace-pre-wrap break-words rounded-[12px] border border-[var(--ws-glass-border)] bg-[var(--ws-subtle-bg)] px-4 py-3 font-mono text-[12px] text-[var(--ws-ink)] focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ws-red)]"
            >
              {this.state.message}
            </pre>
          )}

          <div
            role="status"
            aria-live="polite"
            className="min-h-[18px] text-[12.5px] font-medium text-[var(--ws-ink-secondary)]"
          >
            {this.state.statusMessage ?? ""}
          </div>

          <div className="flex flex-wrap items-center gap-2.5">
            <button
              type="button"
              onClick={this.handleReload}
              className="btn-red inline-flex items-center gap-1.5 px-4 py-2 text-[13px] font-semibold"
            >
              <ArrowsClockwise size={14} aria-hidden="true" />
              {copy.reload}
            </button>
            <button
              type="button"
              onClick={this.handleCopy}
              className="btn-ghost inline-flex items-center gap-1.5 px-3.5 py-2 text-[12.5px] font-semibold"
            >
              <Copy size={14} aria-hidden="true" />
              {this.state.copied ? copy.copied : copy.copy}
            </button>
            {this.props.onExportLog && (
              <button
                type="button"
                onClick={this.handleExport}
                aria-disabled={this.state.exporting || undefined}
                aria-busy={this.state.exporting || undefined}
                className={`btn-ghost inline-flex items-center gap-1.5 px-3.5 py-2 text-[12.5px] font-semibold ${
                  this.state.exporting ? "cursor-wait opacity-60" : ""
                }`}
              >
                <FileArrowDown size={14} aria-hidden="true" />
                {copy.exportLog}
              </button>
            )}
          </div>
        </div>
      </div>
    );
  }
}
