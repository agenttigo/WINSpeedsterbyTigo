import "@fontsource-variable/geist";
import "@fontsource-variable/geist-mono";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { BaseErrorBoundary } from "../components/BaseErrorBoundary";
import "../index.css";
import { detectDefaultLang } from "./i18n";
import { InstallerApp } from "./InstallerApp";

document.documentElement.lang = detectDefaultLang();

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <BaseErrorBoundary brandName="WINSpeedster Setup">
      <InstallerApp />
    </BaseErrorBoundary>
  </StrictMode>
);
