import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { Sidebar } from "../components/Sidebar";
import { getDict } from "../lib/i18n";

describe("Sidebar", () => {
  it("shows Apps & Updates nav item (WCAG 2.5.3 label match), Settings update hint, and dedicated callout", () => {
    const onSelect = vi.fn();
    const onOpenUpdate = vi.fn();
    const dict = getDict("en");

    render(
      <Sidebar
        activeTab="dashboard"
        onSelect={onSelect}
        lang="en"
        onToggleLang={vi.fn()}
        theme="light"
        onToggleTheme={vi.fn()}
        isMockMode={false}
        appVersion="1.0.3"
        overviewLoaded={true}
        hasUpdate={true}
        latestVersion="1.1.0"
        onOpenUpdate={onOpenUpdate}
        dict={dict}
      />
    );

    const appsBtn = screen.getByRole("button", { name: /^Apps & Updates$/i });
    expect(appsBtn).toBeInTheDocument();
    fireEvent.click(appsBtn);
    expect(onSelect).toHaveBeenCalledWith("apps");

    const settingsBtn = screen.getByRole("button", {
      name: /Settings \(Update available v1\.1\.0\)/i,
    });
    expect(settingsBtn).toBeInTheDocument();
    fireEvent.click(settingsBtn);
    expect(onOpenUpdate).toHaveBeenCalledTimes(1);

    const calloutBtn = screen.getByRole("button", {
      name: /Update available v1\.1\.0: Open update/i,
    });
    expect(calloutBtn).toBeInTheDocument();
    fireEvent.click(calloutBtn);
    expect(onOpenUpdate).toHaveBeenCalledTimes(2);
  });
});
