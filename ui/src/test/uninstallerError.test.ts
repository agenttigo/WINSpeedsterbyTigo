import { describe, expect, it } from "vitest";
import { getDict } from "../lib/i18n";
import { formatUninstallerError } from "../lib/uninstallerError";

describe("formatUninstallerError", () => {
  const hu = getDict("hu");
  const en = getDict("en");

  it("explains Chromium code 20 and vendor code 11111 in HU and EN", () => {
    expect(formatUninstallerError("Uninstaller exited with status 20", hu)).toContain("Copilot");
    expect(formatUninstallerError("Uninstaller exited with status 20", hu)).toContain("20");
    expect(formatUninstallerError("Uninstaller exited with status 20", en)).toContain("Copilot");

    expect(formatUninstallerError("Uninstaller exited with status 11111", hu)).toContain("CCleaner 7");
    expect(formatUninstallerError("Uninstaller exited with status 11111", en)).toContain("CCleaner 7");
    expect(formatUninstallerError("Uninstaller exited with status 11111", en)).toContain("11111");
  });

  it("explains standard Windows Installer codes and unknown fallback codes", () => {
    expect(formatUninstallerError("msiexec exited with status 1602", en)).toContain("cancelled");
    expect(formatUninstallerError("msiexec exited with status 1603", hu)).toContain("használatban");
    expect(formatUninstallerError("msiexec exited with status 1618", en)).toContain("Another installation");
    expect(formatUninstallerError("Uninstaller exited with status 999", hu)).toContain("999");
    expect(formatUninstallerError("Uninstaller exited with status 999", en)).toContain("999");
  });

  it("passes through unrelated errors unchanged", () => {
    expect(formatUninstallerError("Network timeout", en)).toBe("Network timeout");
  });
});
