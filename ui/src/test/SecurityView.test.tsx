import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { ToastProvider } from "../components/ui/ToastProvider";
import { api } from "../lib/api";
import { getDict } from "../lib/i18n";
import { SecurityView } from "../views/SecurityView";

describe("SecurityView quick whitelist", () => {
  it("adds a finding file path to the whitelist and removes it from results", async () => {
    const dict = getDict("en");
    const onChanged = vi.fn().mockResolvedValue(undefined);
    const onAddWhitelistPath = vi.fn().mockResolvedValue(undefined);
    const scanSpy = vi.spyOn(api, "runSecurityScan").mockResolvedValue({
      mode: "quick",
      scannedFiles: 12,
      durationMs: 15,
      scannedAt: new Date().toISOString(),
      findings: [
        {
          id: "f1",
          title: "False positive script",
          descriptionHu: "Teszt",
          descriptionEn: "Test finding",
          severity: "medium",
          source: "heuristic",
          filePath: "C:\\Users\\Alice\\Scripts\\safe.ps1",
          sha256: null,
          ruleName: "WS_Test_Rule",
          canQuarantine: true,
        },
      ],
    });

    render(
      <ToastProvider>
        <SecurityView
          onChanged={onChanged}
          whitelistPaths={[]}
          onAddWhitelistPath={onAddWhitelistPath}
          lang="en"
          dict={dict}
        />
      </ToastProvider>
    );

    fireEvent.click(screen.getByRole("button", { name: dict.secStartScanBtn }));
    await waitFor(() => {
      expect(screen.getByText("False positive script")).toBeInTheDocument();
    });

    fireEvent.click(
      screen.getByRole("button", { name: `${dict.secWhitelistBtn}: False positive script` })
    );
    await waitFor(() => {
      expect(onAddWhitelistPath).toHaveBeenCalledWith("C:\\Users\\Alice\\Scripts\\safe.ps1");
    });

    scanSpy.mockRestore();
  });
});
