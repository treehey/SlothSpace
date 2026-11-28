import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "./App";
import { useAppStore } from "./store/appStore";
import { bindRealScanTask, emptyRealScanSession, prepareRealScan } from "./store/realScan";

const scanClientMocks = vi.hoisted(() => ({
  subscribeScanEvents: vi.fn(),
  getScanStatus: vi.fn(),
  cancelScan: vi.fn(),
}));

vi.mock("./lib/scanClient", async (importOriginal) => {
  const actual = await importOriginal<typeof import("./lib/scanClient")>();
  return {
    ...actual,
    subscribeScanEvents: scanClientMocks.subscribeScanEvents,
    getScanStatus: scanClientMocks.getScanStatus,
    cancelScan: scanClientMocks.cancelScan,
  };
});

describe("SlothSpace prototype flow", () => {
  beforeEach(() => {
    scanClientMocks.subscribeScanEvents.mockReset();
    scanClientMocks.subscribeScanEvents.mockResolvedValue(() => undefined);
    scanClientMocks.getScanStatus.mockReset();
    scanClientMocks.cancelScan.mockReset();
    scanClientMocks.cancelScan.mockResolvedValue({
      accepted: true,
      alreadyTerminal: false,
      terminal: null,
    });
    useAppStore.setState({
      screen: "start",
      dataSource: "synthetic",
      view: "space",
      theme: "dark",
      basket: [],
      basketOpen: false,
      selectedId: "appdata/adobe-cache",
      focusId: "root",
      realScan: emptyRealScanSession(),
      scanChannelState: "connecting",
      scanChannelMessage: null,
      volumeLoadState: "idle",
    });
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("starts with a calm local-first explanation", () => {
    render(<App />);
    expect(screen.getByText("存储空间分析")).toBeInTheDocument();
    expect(screen.getByText(/扫描只读取文件系统元数据/)).toBeInTheDocument();
  });

  it("opens the sample Space Map and exposes the safety explanation", () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: /打开示例 Space Map/ }));
    expect(screen.getByRole("navigation", { name: "主视图" })).toBeInTheDocument();
    expect(screen.getByText("本地演示")).toBeInTheDocument();
    expect(screen.getByText("只读分析")).toBeInTheDocument();
  });

  it("applies the light theme and explicit reduced-motion preference without leaving the view", () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: /打开示例 Space Map/ }));

    fireEvent.click(screen.getByRole("button", { name: "切换浅色主题" }));
    expect(document.documentElement.dataset.theme).toBe("light");

    fireEvent.click(screen.getByRole("checkbox", { name: "减少动画" }));
    expect(document.documentElement).toHaveClass("reduce-motion");
    expect(screen.getByRole("navigation", { name: "主视图" })).toBeInTheDocument();
  });

  it("does not present synthetic App Map ownership as a real explanation", () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: /打开示例 Space Map/ }));
    expect(screen.queryByRole("button", { name: /App Map/ })).not.toBeInTheDocument();
    expect(screen.queryByText(/安全删除|推荐清理|官方卸载/)).not.toBeInTheDocument();
  });

  it("supports keyboard selection and drill-down in the Treemap", async () => {
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: /打开示例 Space Map/ }));
    const canvas = screen.getByLabelText(/使用方向键移动/);
    await waitFor(() =>
      expect(canvas).not.toHaveAttribute("aria-label", expect.stringContaining("0 个可见区域")),
    );
    fireEvent.keyDown(canvas, { key: "ArrowRight" });
    expect(useAppStore.getState().selectedId).not.toBe("appdata/adobe-cache");
    fireEvent.keyDown(canvas, { key: "Enter" });
    expect(useAppStore.getState().focusId).not.toBe("root");
    fireEvent.keyDown(canvas, { key: "Backspace" });
    expect(useAppStore.getState().focusId).toBe("root");
  });

  it("keeps sample user data read-only in the basic build", () => {
    useAppStore.setState({ screen: "workspace", selectedId: "users/projects" });
    render(<App />);
    expect(screen.getByText("只读分析")).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: /清理|默认保留|预演卸载/ }),
    ).not.toBeInTheDocument();
  });

  it("fails the scan channel cleanly when listener registration rejects", async () => {
    scanClientMocks.subscribeScanEvents.mockRejectedValueOnce(new Error("listener unavailable"));
    render(<App />);
    await waitFor(() => expect(useAppStore.getState().scanChannelState).toBe("failed"));
    expect(useAppStore.getState().scanChannelMessage).toBe("listener unavailable");
  });

  it("does not poll status while the native picker has not created a task", async () => {
    vi.useFakeTimers();
    useAppStore.setState({
      dataSource: "real",
      realScan: prepareRealScan("picking", "attempt-picker-open"),
    });
    render(<App />);
    await vi.advanceTimersByTimeAsync(2_100);
    expect(scanClientMocks.getScanStatus).not.toHaveBeenCalled();
    expect(useAppStore.getState().realScan.status).toBe("picking");
  });

  it("best-effort cancels the native task when an event payload fails validation", async () => {
    const attemptId = "attempt-invalid-payload";
    const taskId = "task-invalid-payload";
    useAppStore.setState({
      dataSource: "real",
      realScan: bindRealScanTask(
        prepareRealScan("starting", attemptId),
        attemptId,
        taskId,
        "D:\\fixture",
        false,
      ),
    });
    render(<App />);
    await waitFor(() => expect(scanClientMocks.subscribeScanEvents).toHaveBeenCalled());
    const onProtocolError = scanClientMocks.subscribeScanEvents.mock.calls[0]?.[1] as
      ((payload: unknown) => void) | undefined;
    expect(onProtocolError).toBeTypeOf("function");

    onProtocolError?.({ type: "untrusted" });

    await waitFor(() => expect(scanClientMocks.cancelScan).toHaveBeenCalledWith(taskId, attemptId));
    expect(useAppStore.getState().scanChannelState).toBe("failed");
    expect(useAppStore.getState().realScan.status).toBe("failed");
  });

  it("polls a bound task each second and recovers a continuous terminal", async () => {
    vi.useFakeTimers();
    const attemptId = "attempt-polling";
    const taskId = "task-polling";
    useAppStore.setState({
      dataSource: "real",
      realScan: bindRealScanTask(
        prepareRealScan("starting", attemptId),
        attemptId,
        taskId,
        "D:\\fixture",
        false,
      ),
    });
    scanClientMocks.getScanStatus.mockResolvedValue({
      active: false,
      taskId,
      lastSequence: 1,
      terminal: {
        protocolVersion: 1,
        attemptId,
        taskId,
        sequence: 1,
        event: {
          type: "terminal",
          status: "cancelled",
          treeMode: "streamed",
          rootId: null,
          entriesSeen: "0",
          directoriesSeen: "0",
          logicalBytes: "0",
          allocatedBytes: "0",
          issueCount: "0",
          lingeringWorkers: "0",
          runtime: {
            peakQueuedDirectoryJobs: "1",
            peakOutstandingDirectoryJobs: "1",
            peakBufferedWorkerChunks: "1",
            peakBufferedWorkerOutcomes: "1",
            peakEventQueueDepth: "1",
          },
          elapsedMs: 3,
          message: null,
        },
      },
      cleanupPending: false,
    });
    render(<App />);
    await vi.advanceTimersByTimeAsync(999);
    expect(scanClientMocks.getScanStatus).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(scanClientMocks.getScanStatus).toHaveBeenCalledWith(attemptId);
    await vi.runAllTicks();
    expect(useAppStore.getState().realScan.status).toBe("cancelled");
  });
});
