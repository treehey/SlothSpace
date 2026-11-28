import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { useAppStore } from "../store/appStore";
import { emptyRealScanSession } from "../store/realScan";
import { rescanCurrentRoot } from "../lib/scanClient";
import { RescanButton } from "./RescanButton";

vi.mock("../lib/scanClient", async (original) => ({
  ...(await original<typeof import("../lib/scanClient")>()),
  createScanAttemptId: () => "attempt-rescan-test",
  rescanCurrentRoot: vi.fn(),
}));

describe("RescanButton", () => {
  beforeEach(() => {
    vi.mocked(rescanCurrentRoot).mockReset();
    useAppStore.setState({
      screen: "workspace",
      locale: "zh",
      dataSource: "real",
      scanChannelState: "ready",
      realScan: {
        ...emptyRealScanSession(),
        status: "completed",
        taskId: "scan-old",
        attemptId: "attempt-old",
      },
    });
  });
  it("clears the old projection and binds the new task without a path request", async () => {
    vi.mocked(rescanCurrentRoot).mockResolvedValue({
      attemptId: "attempt-rescan-test",
      taskId: "scan-new",
      rootLabel: "D:\\fixture",
      rootLabelEscaped: false,
    });
    render(<RescanButton />);
    fireEvent.click(screen.getByRole("button", { name: "重新扫描" }));
    expect(useAppStore.getState().realScan.status).toBe("starting");
    expect(useAppStore.getState().realScan.nodeIndex.size).toBe(0);
    await waitFor(() => expect(useAppStore.getState().realScan.taskId).toBe("scan-new"));
    expect(rescanCurrentRoot).toHaveBeenCalledExactlyOnceWith("scan-old", "attempt-rescan-test");
  });
  it("shows a truthful failure without exposing native error text", async () => {
    vi.mocked(rescanCurrentRoot).mockRejectedValue(new Error("private path"));
    render(<RescanButton />);
    fireEvent.click(screen.getByRole("button"));
    await waitFor(() => expect(useAppStore.getState().realScan.status).toBe("failed"));
    expect(useAppStore.getState().realScan.message).toContain("重新选择文件夹");
    expect(useAppStore.getState().realScan.message).not.toContain("private");
  });
  it("blocks starts without a ready channel and hides synthetic mode", () => {
    useAppStore.setState({ scanChannelState: "connecting" });
    const view = render(<RescanButton />);
    expect(screen.getByRole("button")).toBeDisabled();
    useAppStore.setState({ dataSource: "synthetic" });
    view.rerender(<RescanButton />);
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });
});
