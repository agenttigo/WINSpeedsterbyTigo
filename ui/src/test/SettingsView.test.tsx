import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { ToastProvider } from "../components/ui/ToastProvider";
import { api } from "../lib/api";
import { getDict } from "../lib/i18n";
import { SettingsView } from "../views/SettingsView";

describe("SettingsView controls", () => {
  it("toggles autoCheckUpdates, shows portable notice, and exports diagnostic log", async () => {
    const dict = getDict("en");
    const onSave = vi.fn().mockResolvedValue(undefined);
    const saveLogSpy = vi.spyOn(api, "saveDiagnosticLog").mockResolvedValue({
      path: "C:\\Users\\Alice\\ws.log",
      bytesWritten: 1024,
      lineCount: 20,
    });

    render(
      <ToastProvider>
        <SettingsView
          settings={{
            language: "en",
            theme: "light",
            autoRestorePoint: false,
            whitelistPaths: [],
            hasVirustotalApiKey: false,
            autoCheckUpdates: true,
          }}
          appVersion="0.5.0"
          isPortable={true}
          onSave={onSave}
          onRefreshSettings={vi.fn().mockResolvedValue(undefined)}
          lang="en"
          dict={dict}
        />
      </ToastProvider>
    );

    expect(screen.getByText(dict.updPortableNoticeTitle)).toBeInTheDocument();

    const updateSwitch = screen.getByRole("switch", {
      name: dict.autoCheckUpdatesLabel,
    });
    fireEvent.click(updateSwitch);
    await waitFor(() => {
      expect(onSave).toHaveBeenCalledWith(
        expect.objectContaining({ autoCheckUpdates: false })
      );
    });

    fireEvent.click(screen.getByRole("button", { name: dict.diagExportBtn }));
    await waitFor(() => {
      expect(saveLogSpy).toHaveBeenCalledWith(dict.diagSaveDialogTitle);
    });

    saveLogSpy.mockRestore();
  });

  it("requires Ed25519 signatureUrl before enabling automatic update download", async () => {
    const dict = getDict("en");
    const checkSpy = vi.spyOn(api, "checkAppUpdate");
    try {
      checkSpy.mockResolvedValueOnce({
        currentVersion: "1.1.0",
        latestVersion: "1.2.0",
        updateAvailable: true,
        releaseUrl: "https://github.com/agenttigo/WINSpeedsterbyTigo/releases/tag/v1.2.0",
        installerName: "WINSpeedster_1.2.0_x64-setup.exe",
        installerUrl:
          "https://github.com/agenttigo/WINSpeedsterbyTigo/releases/download/v1.2.0/WINSpeedster_1.2.0_x64-setup.exe",
        checksumsUrl:
          "https://github.com/agenttigo/WINSpeedsterbyTigo/releases/download/v1.2.0/SHA256SUMS.txt",
        signatureUrl: null,
        releaseNotes: "Signed release notes",
        publishedAt: null,
        isMock: false,
      });

      const { unmount } = render(
        <ToastProvider>
          <SettingsView
            settings={{
              language: "en",
              theme: "light",
              autoRestorePoint: false,
              whitelistPaths: [],
              hasVirustotalApiKey: false,
              autoCheckUpdates: true,
            }}
            appVersion="1.1.0"
            isPortable={false}
            onSave={vi.fn().mockResolvedValue(undefined)}
            onRefreshSettings={vi.fn().mockResolvedValue(undefined)}
            lang="en"
            dict={dict}
          />
        </ToastProvider>
      );

      fireEvent.click(screen.getByRole("button", { name: dict.updCheckBtn }));
      await waitFor(() => {
        expect(screen.getByText(dict.updMissingSignatureNote)).toBeInTheDocument();
      });
      expect(
        screen.getAllByRole("status").some((el) => el.textContent?.includes(dict.updAvailableLabel))
      ).toBe(true);
      expect(screen.queryByRole("button", { name: dict.updDownloadBtn })).not.toBeInTheDocument();
      unmount();

      // Missing checksumsUrl with signatureUrl present must also fail closed.
      checkSpy.mockResolvedValueOnce({
        currentVersion: "1.1.0",
        latestVersion: "1.2.0",
        updateAvailable: true,
        releaseUrl: "https://github.com/agenttigo/WINSpeedsterbyTigo/releases/tag/v1.2.0",
        installerName: "WINSpeedster_1.2.0_x64-setup.exe",
        installerUrl:
          "https://github.com/agenttigo/WINSpeedsterbyTigo/releases/download/v1.2.0/WINSpeedster_1.2.0_x64-setup.exe",
        checksumsUrl: null,
        signatureUrl:
          "https://github.com/agenttigo/WINSpeedsterbyTigo/releases/download/v1.2.0/SHA256SUMS.txt.sig",
        releaseNotes: "Signed release notes",
        publishedAt: null,
        isMock: false,
      });

      const { unmount: unmount2 } = render(
        <ToastProvider>
          <SettingsView
            settings={{
              language: "en",
              theme: "light",
              autoRestorePoint: false,
              whitelistPaths: [],
              hasVirustotalApiKey: false,
              autoCheckUpdates: true,
            }}
            appVersion="1.1.0"
            isPortable={false}
            onSave={vi.fn().mockResolvedValue(undefined)}
            onRefreshSettings={vi.fn().mockResolvedValue(undefined)}
            lang="en"
            dict={dict}
          />
        </ToastProvider>
      );

      fireEvent.click(screen.getByRole("button", { name: dict.updCheckBtn }));
      await waitFor(() => {
        expect(screen.getByText(dict.updMissingSignatureNote)).toBeInTheDocument();
      });
      expect(screen.queryByRole("button", { name: dict.updDownloadBtn })).not.toBeInTheDocument();
      unmount2();

      checkSpy.mockResolvedValueOnce({
        currentVersion: "1.1.0",
        latestVersion: "1.2.0",
        updateAvailable: true,
        releaseUrl: "https://github.com/agenttigo/WINSpeedsterbyTigo/releases/tag/v1.2.0",
        installerName: "WINSpeedster_1.2.0_x64-setup.exe",
        installerUrl:
          "https://github.com/agenttigo/WINSpeedsterbyTigo/releases/download/v1.2.0/WINSpeedster_1.2.0_x64-setup.exe",
        checksumsUrl:
          "https://github.com/agenttigo/WINSpeedsterbyTigo/releases/download/v1.2.0/SHA256SUMS.txt",
        signatureUrl:
          "https://github.com/agenttigo/WINSpeedsterbyTigo/releases/download/v1.2.0/SHA256SUMS.txt.sig",
        releaseNotes: "Signed release notes",
        publishedAt: null,
        isMock: false,
      });

      render(
        <ToastProvider>
          <SettingsView
            settings={{
              language: "en",
              theme: "light",
              autoRestorePoint: false,
              whitelistPaths: [],
              hasVirustotalApiKey: false,
              autoCheckUpdates: true,
            }}
            appVersion="1.1.0"
            isPortable={false}
            onSave={vi.fn().mockResolvedValue(undefined)}
            onRefreshSettings={vi.fn().mockResolvedValue(undefined)}
            lang="en"
            dict={dict}
          />
        </ToastProvider>
      );

      fireEvent.click(screen.getByRole("button", { name: dict.updCheckBtn }));
      await waitFor(() => {
        expect(screen.getByRole("button", { name: dict.updDownloadBtn })).toBeInTheDocument();
      });
      expect(screen.queryByText(dict.updMissingSignatureNote)).not.toBeInTheDocument();
      expect(screen.getByRole("region", { name: `${dict.changelogTitle} (v1.2.0)` })).toBeInTheDocument();
    } finally {
      checkSpy.mockRestore();
    }
  });
});
