import { render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { ErrorBoundary } from "../components/ErrorBoundary";
import { api } from "../lib/api";

function Boom(): never {
  throw new Error("Render crash test");
}

describe("ErrorBoundary", () => {
  it("renders fallback UI and reports crash via logFrontendError", () => {
    const spy = vi.spyOn(api, "logFrontendError").mockResolvedValue();
    const consoleSpy = vi.spyOn(console, "error").mockImplementation(() => {});

    document.documentElement.lang = "en";
    render(
      <ErrorBoundary>
        <Boom />
      </ErrorBoundary>
    );

    expect(screen.getByRole("alert")).toBeInTheDocument();
    expect(screen.getByText("Unexpected interface error")).toBeInTheDocument();
    expect(screen.getByText("Render crash test")).toBeInTheDocument();
    expect(spy).toHaveBeenCalledWith(
      "ui.errorBoundary",
      expect.stringContaining("Render crash test")
    );

    consoleSpy.mockRestore();
    spy.mockRestore();
  });
});
