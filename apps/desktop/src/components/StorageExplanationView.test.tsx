import { render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { StorageExplanationView } from "./StorageExplanationView";

const client = vi.hoisted(() => ({ summary: vi.fn(), details: vi.fn() }));
vi.mock("../lib/storageExplanationClient", () => ({
  getStorageExplanationSummary: client.summary,
  getStorageExplanationDetails: client.details,
}));

describe("workflow explanation presentation", () => {
  it("preserves experimental, read-only and redacted scope without a scan or action", () => {
    render(<StorageExplanationView taskId={null} />);
    expect(screen.getByRole("heading", { name: "项目与工作流" })).toBeInTheDocument();
    expect(screen.getByText("Experimental · Informational only · Redacted")).toBeInTheDocument();
    expect(client.summary).not.toHaveBeenCalled();
    expect(client.details).not.toHaveBeenCalled();
    expect(screen.queryByRole("button", { name: /清理|卸载|删除/ })).not.toBeInTheDocument();
  });
});
