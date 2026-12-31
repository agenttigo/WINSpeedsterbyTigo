import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { Sidebar } from "../components/Sidebar";
import { getDict } from "../lib/i18n";

describe("Sidebar", () => {
  it("shows update badge on Settings when an update is available", () => {
    const onSelect = vi.fn();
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
        appVersion="0.5.0"
        overviewLoaded={true}
        hasUpdate={true}
        latestVersion="0.6.0"
        dict={dict}
      />
    );

    const settingsBtn = screen.getByRole("button", {
      name: /Settings \(Update available v0\.6\.0\)/i,
    });
    expect(settingsBtn).toBeInTheDocument();
    fireEvent.click(settingsBtn);
    expect(onSelect).toHaveBeenCalledWith("settings");
  });
});
