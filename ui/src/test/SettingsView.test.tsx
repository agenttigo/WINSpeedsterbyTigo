import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { ToastProvider } from "../components/ui/ToastProvider";
import { api } from "../lib/api";
import { getDict } from "../lib/i18n";
import { SettingsView } from "../views/SettingsView";

describe("SettingsView v0.5.0 controls", () => {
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
});
