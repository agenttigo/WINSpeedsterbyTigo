import { describe, expect, it } from "vitest";
import { getInstallerDict } from "../installer/i18n";
import { getDict } from "../lib/i18n";

function collectStringLeaves(obj: Record<string, unknown>, prefix = ""): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [k, v] of Object.entries(obj)) {
    const key = prefix ? `${prefix}.${k}` : k;
    if (typeof v === "string") {
      out[key] = v;
    } else if (Array.isArray(v)) {
      v.forEach((item, idx) => {
        if (typeof item === "string") out[`${key}[${idx}]`] = item;
      });
    } else if (v && typeof v === "object") {
      Object.assign(out, collectStringLeaves(v as Record<string, unknown>, key));
    }
  }
  return out;
}

describe("i18n dictionary integrity", () => {
  const hu = getDict("hu");
  const en = getDict("en");

  it("has full HU/EN key parity", () => {
    const huKeys = Object.keys(hu).sort();
    const enKeys = Object.keys(en).sort();
    expect(enKeys).toEqual(huKeys);
  });

  it("contains no empty strings or em-dashes in HU or EN", () => {
    for (const [lang, dict] of [
      ["hu", hu],
      ["en", en],
      ["installer.hu", getInstallerDict("hu")],
      ["installer.en", getInstallerDict("en")],
    ] as const) {
      const leaves = collectStringLeaves(dict as unknown as Record<string, unknown>);
      for (const [key, val] of Object.entries(leaves)) {
        expect(val.trim().length, `${lang}.${key} should not be empty`).toBeGreaterThan(0);
        expect(val, `${lang}.${key} should not contain em-dash`).not.toContain("\u2014");
        expect(val, `${lang}.${key} should not contain en-dash`).not.toContain("\u2013");
      }
    }
  });

  it("has full HU/EN key parity for installer dictionary", () => {
    expect(Object.keys(getInstallerDict("en")).sort()).toEqual(
      Object.keys(getInstallerDict("hu")).sort()
    );
  });
});
