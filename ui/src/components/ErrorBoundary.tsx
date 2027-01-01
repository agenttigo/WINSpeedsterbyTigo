import type { ReactNode } from "react";
import { api } from "../lib/api";
import { BaseErrorBoundary } from "./BaseErrorBoundary";

export function ErrorBoundary({ children }: { children: ReactNode }) {
  return (
    <BaseErrorBoundary
      brandName="WINSpeedster"
      onReportError={(scope, detail) => {
        void api.logFrontendError(scope, detail);
      }}
      onExportLog={async (dialogTitle) => {
        const res = await api.saveDiagnosticLog(dialogTitle);
        return Boolean(res);
      }}
    >
      {children}
    </BaseErrorBoundary>
  );
}
