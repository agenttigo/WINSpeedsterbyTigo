import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { InstallerApp } from "../installer/InstallerApp";
import { installerApi } from "../installer/api";

describe("InstallerApp", () => {
  beforeEach(() => {
    vi.spyOn(installerApi, "onProgress").mockResolvedValue(() => {});
    vi.spyOn(installerApi, "launchApp").mockResolvedValue();
    vi.spyOn(installerApi, "close").mockResolvedValue();
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("renders upgrade state, cycles theme, and toggles accessible license", async () => {
    vi.spyOn(installerApi, "getState").mockResolvedValue({
      targetVersion: "0.6.0",
      installedVersion: "0.5.0",
      mode: "upgrade",
      installDir: "C:\\Program Files\\WINSpeedster",
      canUninstall: true,
      helperRunning: false,
      payloadEmbedded: true,
      isWindows: true,
      isMockMode: false,
      requiresElevation: true,
      isElevated: false,
    });

    render(<InstallerApp />);
    await waitFor(() => {
      expect(screen.getByText(/v0\.5\.0/)).toBeInTheDocument();
      expect(screen.getByText(/v0\.6\.0/)).toBeInTheDocument();
    });

    const licenseBtn = screen.getByRole("button", { name: /MIT/i });
    fireEvent.click(licenseBtn);
    const licenseRegion = screen.getByRole("region", { name: /MIT/i });
    expect(licenseRegion).toHaveAttribute("tabIndex", "0");
    expect(licenseRegion).toHaveTextContent(/Copyright \(c\) 2026 agenttigo/);

    const themeBtn = screen.getByRole("button", { name: /Theme|Téma/i });
    fireEvent.click(themeBtn);
    expect(document.documentElement.getAttribute("data-theme")).toBe("light");
    fireEvent.click(themeBtn);
    expect(document.documentElement.getAttribute("data-theme")).toBe("dark");
  });

  it("disables primary and uninstall actions while ws-helper is running", async () => {
    vi.spyOn(installerApi, "getState").mockResolvedValue({
      targetVersion: "0.6.0",
      installedVersion: "0.5.0",
      mode: "upgrade",
      installDir: "C:\\Program Files\\WINSpeedster",
      canUninstall: true,
      helperRunning: true,
      payloadEmbedded: true,
      isWindows: true,
      isMockMode: false,
      requiresElevation: true,
      isElevated: false,
    });

    render(<InstallerApp />);
    await waitFor(() => {
      expect(screen.getByRole("alert")).toHaveTextContent(/ws-helper\.exe/);
    });
    expect(screen.getByRole("button", { name: /Upgrade now|Frissítés indítása/i })).toBeDisabled();
    expect(screen.getByRole("button", { name: /Uninstall|Eltávolítás/i })).toBeDisabled();
  });

  it("keeps focus on uninstall vault switch when toggled and passes value", async () => {
    vi.spyOn(installerApi, "getState").mockResolvedValue({
      targetVersion: "0.6.0",
      installedVersion: "0.6.0",
      mode: "repair",
      installDir: "C:\\Program Files\\WINSpeedster",
      canUninstall: true,
      helperRunning: false,
      payloadEmbedded: true,
      isWindows: true,
      isMockMode: false,
      requiresElevation: true,
      isElevated: false,
    });
    const runSpy = vi.spyOn(installerApi, "runAction").mockResolvedValue({
      success: true,
      exitCode: 0,
      action: "uninstall",
      cancelled: false,
      messageHu: "Kész",
      messageEn: "Done",
    });

    render(<InstallerApp />);
    await waitFor(() => {
      expect(screen.getByRole("button", { name: /Uninstall|Eltávolítás/i })).toBeEnabled();
    });

    fireEvent.click(screen.getByRole("button", { name: /Uninstall|Eltávolítás/i }));
    const dialog = screen.getByRole("dialog");
    expect(dialog).toHaveTextContent(/uninstall\.exe/i);
    const vaultSwitch = within(dialog).getByRole("switch");
    vaultSwitch.focus();
    fireEvent.click(vaultSwitch);
    expect(vaultSwitch).toHaveAttribute("aria-checked", "true");
    await waitFor(() => {
      expect(document.activeElement).toBe(vaultSwitch);
    });

    fireEvent.click(screen.getByRole("button", { name: /Start uninstall|Eltávolítás indítása/i }));
    await waitFor(() => {
      expect(runSpy).toHaveBeenCalledWith("uninstall", true);
    });
  });

  it("handles IPC rejection cleanly without getting stuck on running screen", async () => {
    vi.spyOn(installerApi, "getState").mockResolvedValue({
      targetVersion: "0.6.0",
      installedVersion: null,
      mode: "clean",
      installDir: "C:\\Program Files\\WINSpeedster",
      canUninstall: false,
      helperRunning: false,
      payloadEmbedded: true,
      isWindows: true,
      isMockMode: false,
      requiresElevation: true,
      isElevated: false,
    });
    vi.spyOn(installerApi, "runAction").mockRejectedValue(new Error("IPC failure"));

    render(<InstallerApp />);
    await waitFor(() => {
      expect(screen.getByRole("button", { name: /^Install$|^Telepítés$/i })).toBeEnabled();
    });
    fireEvent.click(screen.getByRole("button", { name: /^Install$|^Telepítés$/i }));
    await waitFor(() => {
      expect(screen.getByRole("alert")).toBeInTheDocument();
    });
  });

  it("requires confirmation modal before downgrading", async () => {
    vi.spyOn(installerApi, "getState").mockResolvedValue({
      targetVersion: "0.5.0",
      installedVersion: "0.6.0",
      mode: "downgrade",
      installDir: "C:\\Program Files\\WINSpeedster",
      canUninstall: true,
      helperRunning: false,
      payloadEmbedded: true,
      isWindows: true,
      isMockMode: false,
      requiresElevation: true,
      isElevated: false,
    });
    const runSpy = vi.spyOn(installerApi, "runAction").mockResolvedValue({
      success: true,
      exitCode: 0,
      action: "downgrade",
      cancelled: false,
      messageHu: "Kész",
      messageEn: "Done",
    });

    render(<InstallerApp />);
    await waitFor(() => {
      expect(screen.getByRole("button", { name: /Downgrade|Visszaállítás/i })).toBeEnabled();
    });
    fireEvent.click(screen.getByRole("button", { name: /Downgrade|Visszaállítás/i }));
    const dialog = screen.getByRole("dialog");
    expect(dialog).toBeInTheDocument();
    fireEvent.click(within(dialog).getByRole("button", { name: /Yes, downgrade|Igen, visszaállítom/i }));
    await waitFor(() => {
      expect(runSpy).toHaveBeenCalledWith("downgrade", false);
    });
  });

  it("auto-closes installer after successful auto-launch and stays open if launch fails", async () => {
    vi.spyOn(installerApi, "getState").mockResolvedValue({
      targetVersion: "1.1.0",
      installedVersion: null,
      mode: "clean",
      installDir: "C:\\Program Files\\WINSpeedster",
      canUninstall: false,
      helperRunning: false,
      payloadEmbedded: true,
      isWindows: true,
      isMockMode: false,
      requiresElevation: true,
      isElevated: false,
    });
    vi.spyOn(installerApi, "runAction").mockResolvedValue({
      success: true,
      exitCode: 0,
      action: "install",
      cancelled: false,
      messageHu: "Kész",
      messageEn: "Done",
    });
    const launchSpy = vi.spyOn(installerApi, "launchApp").mockResolvedValue();
    const closeSpy = vi.spyOn(installerApi, "close").mockResolvedValue();

    const { unmount } = render(<InstallerApp />);
    await waitFor(() => {
      expect(screen.getByRole("button", { name: /^Install$|^Telepítés$/i })).toBeEnabled();
    });
    fireEvent.click(screen.getByRole("button", { name: /^Install$|^Telepítés$/i }));
    await waitFor(() => {
      expect(launchSpy).toHaveBeenCalledTimes(1);
      expect(closeSpy).toHaveBeenCalledTimes(1);
    });
    unmount();

    launchSpy.mockRejectedValueOnce(new Error("launch blocked"));
    closeSpy.mockClear();
    const { unmount: unmount2 } = render(<InstallerApp />);
    await waitFor(() => {
      expect(screen.getByRole("button", { name: /^Install$|^Telepítés$/i })).toBeEnabled();
    });
    fireEvent.click(screen.getByRole("button", { name: /^Install$|^Telepítés$/i }));
    await waitFor(() => {
      expect(screen.getByRole("alert")).toBeInTheDocument();
    });
    expect(closeSpy).not.toHaveBeenCalled();
    unmount2();

    launchSpy.mockResolvedValueOnce();
    closeSpy.mockRejectedValueOnce(new Error("close failed"));
    render(<InstallerApp />);
    await waitFor(() => {
      expect(screen.getByRole("button", { name: /^Install$|^Telepítés$/i })).toBeEnabled();
    });
    fireEvent.click(screen.getByRole("button", { name: /^Install$|^Telepítés$/i }));
    await waitFor(() => {
      expect(screen.getByRole("status")).toBeInTheDocument();
    });
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });
});
