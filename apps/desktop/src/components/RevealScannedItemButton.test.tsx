import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FileNode } from "@slothspace/shared-types";
import { useAppStore } from "../store/appStore";
import { emptyRealScanSession } from "../store/realScan";
import { openScannedItemLocation } from "../lib/scanClient";
import { RevealScannedItemButton } from "./RevealScannedItemButton";

vi.mock("../lib/scanClient", async (original) => ({
  ...(await original<typeof import("../lib/scanClient")>()),
  openScannedItemLocation: vi.fn(),
}));

const node: FileNode = {
  id: "42",
  parentId: "1",
  name: "sample",
  path: "C:\\display-only",
  kind: "file",
  logicalSize: 1,
  allocatedSize: 1,
  fileCount: 1,
  directoryCount: 0,
  modifiedAt: null,
  category: "unknown",
  risk: "high",
  scanState: "complete",
};

describe("read-only scan location", () => {
  beforeEach(() => {
    vi.mocked(openScannedItemLocation).mockReset();
    useAppStore.setState({
      locale: "zh",
      dataSource: "real",
      realScan: {
        ...emptyRealScanSession(),
        taskId: "scan-1",
        status: "completed",
      },
    });
  });
  it("sends only task/node ids and reports an opening failure without paths", async () => {
    vi.mocked(openScannedItemLocation).mockRejectedValue(new Error("C:\\private"));
    render(<RevealScannedItemButton node={node} />);
    fireEvent.click(screen.getByRole("button", { name: "在资源管理器中显示" }));
    await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent("请重新扫描"));
    expect(openScannedItemLocation).toHaveBeenCalledWith("scan-1", "42");
    expect(screen.queryByText(/private/)).not.toBeInTheDocument();
  });
  it("blocks links and hides the action for partial results and synthetic data", () => {
    const view = render(<RevealScannedItemButton node={{ ...node, kind: "link" }} />);
    expect(screen.getByRole("button")).toBeDisabled();
    useAppStore.setState({ dataSource: "synthetic" });
    view.rerender(<RevealScannedItemButton node={node} />);
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
    useAppStore.setState({
      dataSource: "real",
      realScan: { ...emptyRealScanSession(), taskId: "scan-1", status: "partial" },
    });
    view.rerender(<RevealScannedItemButton node={node} />);
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });
  it("does not show an old request result after selection changes", async () => {
    let finish!: () => void;
    vi.mocked(openScannedItemLocation).mockImplementation(
      () =>
        new Promise<void>((resolve) => {
          finish = resolve;
        }),
    );
    const view = render(<RevealScannedItemButton node={node} />);
    fireEvent.click(screen.getByRole("button"));
    expect(screen.getByRole("button")).toBeDisabled();
    view.rerender(<RevealScannedItemButton node={{ ...node, id: "43" }} />);
    finish();
    await waitFor(() => expect(screen.getByRole("button")).toBeEnabled());
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });
});
