import { describe, expect, it } from "vitest";
import { formatBytes, safeHttpsUrl, shortPath } from "../lib/format";

describe("format utilities", () => {
  it("formats byte sizes cleanly", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(1024)).toContain("KB");
    expect(formatBytes(5 * 1024 * 1024)).toContain("MB");
  });

  it("validates HTTPS URLs strictly", () => {
    expect(
      safeHttpsUrl("https://github.com/agenttigo/WINSpeedsterbyTigo/releases/tag/v0.5.0")
    ).toBe("https://github.com/agenttigo/WINSpeedsterbyTigo/releases/tag/v0.5.0");
    expect(safeHttpsUrl("http://example.com")).toBeNull();
    expect(safeHttpsUrl("javascript:alert(1)")).toBeNull();
    expect(safeHttpsUrl("")).toBeNull();
  });

  it("shortens long paths while preserving end segments", () => {
    const longPath = "C:\\Users\\Alice\\AppData\\Local\\Programs\\VeryLongApp\\cache\\file.tmp";
    const shortened = shortPath(longPath, 36);
    expect(shortened.length).toBeLessThanOrEqual(40);
    expect(shortened).toContain("file.tmp");
  });
});
