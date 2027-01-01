import { act, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { resolveTheme, useResolvedTheme } from "../lib/useResolvedTheme";

type ChangeListener = (event: MediaQueryListEvent) => void;

function mockMatchMedia(initialDark: boolean) {
  let dark = initialDark;
  const listeners = new Set<ChangeListener>();
  const mql = {
    get matches() {
      return dark;
    },
    media: "(prefers-color-scheme: dark)",
    onchange: null,
    addEventListener: vi.fn((_type: string, cb: ChangeListener) => {
      listeners.add(cb);
    }),
    removeEventListener: vi.fn((_type: string, cb: ChangeListener) => {
      listeners.delete(cb);
    }),
    addListener: vi.fn(),
    removeListener: vi.fn(),
    dispatchEvent: vi.fn(),
  } as unknown as MediaQueryList;

  vi.stubGlobal("matchMedia", vi.fn(() => mql));

  return {
    emit(nextDark: boolean) {
      dark = nextDark;
      for (const cb of listeners) {
        cb({ matches: nextDark, media: mql.media } as MediaQueryListEvent);
      }
    },
    listeners,
  };
}

describe("resolveTheme & useResolvedTheme", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    document.documentElement.removeAttribute("data-theme");
  });

  it("resolves explicit and system themes", () => {
    expect(resolveTheme("light", true)).toBe("light");
    expect(resolveTheme("dark", false)).toBe("dark");
    expect(resolveTheme("system", false)).toBe("light");
    expect(resolveTheme("system", true)).toBe("dark");
  });

  it("updates data-theme live when OS preference changes in system mode", () => {
    const mm = mockMatchMedia(false);
    const { result, rerender } = renderHook(
      ({ theme }: { theme: "system" | "light" | "dark" }) =>
        useResolvedTheme(theme),
      { initialProps: { theme: "system" as "system" | "light" | "dark" } }
    );

    expect(result.current).toBe("light");
    expect(document.documentElement.getAttribute("data-theme")).toBe("light");

    act(() => {
      mm.emit(true);
    });
    expect(result.current).toBe("dark");
    expect(document.documentElement.getAttribute("data-theme")).toBe("dark");

    rerender({ theme: "light" });
    expect(result.current).toBe("light");
    expect(document.documentElement.getAttribute("data-theme")).toBe("light");
  });
});
