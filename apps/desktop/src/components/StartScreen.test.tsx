import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { StartScreen } from "./StartScreen";
import { useAppStore } from "../store/appStore";
import { emptyRealScanSession } from "../store/realScan";

const scanClientMocks = vi.hoisted(() => ({
  listScanRoots: vi.fn(),
  pickAndStartScan: vi.fn(),
  startVolumeScan: vi.fn(),
  cancelScan: vi.fn(),
}));

vi.mock("../lib/scanClient", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../lib/scanClient")>();
  return {
    ...actual,
    nativeScanAvailable: () => true,
    createScanAttemptId: () => "attempt-component-test",
    listScanRoots: scanClientMocks.listScanRoots,
    pickAndStartScan: scanClientMocks.pickAndStartScan,
    startVolumeScan: scanClientMocks.startVolumeScan,
    cancelScan: scanClientMocks.cancelScan,
  };
});

describe("M1 start screen", () => {
  beforeEach(() => {
    scanClientMocks.listScanRoots.mockReset();
    scanClientMocks.listScanRoots.mockResolvedValue([]);
    scanClientMocks.pickAndStartScan.mockReset();
    scanClientMocks.startVolumeScan.mockReset();
    scanClientMocks.cancelScan.mockReset();
    useAppStore.setState({
      screen: "start",
      dataSource: "synthetic",
      scanning: false,
      scanProgress: 0,
      realScan: emptyRealScanSession(),
      scanChannelState: "ready",
      scanChannelMessage: null,
      volumes: [],
      volumeLoadState: "ready",
      volumeLoadMessage: null,
    });
  });

  it("does not authorize a scan before the validated event channel is ready", () => {
    useAppStore.setState({ scanChannelState: "connecting" });
    render(<StartScreen />);

    expect(screen.getByRole("button", { name: "选择文件夹" })).toBeDisabled();
    expect(screen.getByText(/正在建立只读扫描事件通道/)).toBeInTheDocument();
  });

  it("binds one attempt to the native task and sends correlated cancellation", async () => {
    scanClientMocks.pickAndStartScan.mockResolvedValue({
      taskId: "scan-component-test",
      attemptId: "attempt-component-test",
      rootLabel: "D:\\fixture",
      rootLabelEscaped: false,
    });
    scanClientMocks.cancelScan.mockResolvedValue({
      accepted: true,
      alreadyTerminal: false,
      terminal: null,
    });
    render(<StartScreen />);

    fireEvent.click(screen.getByRole("button", { name: "选择文件夹" }));

    await waitFor(() =>
      expect(scanClientMocks.pickAndStartScan).toHaveBeenCalledWith("attempt-component-test"),
    );
    expect(await screen.findByRole("dialog", { name: "真实只读扫描" })).toBeInTheDocument();
    expect(screen.getByText("D:\\fixture")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "取消扫描" }));
    await waitFor(() =>
      expect(scanClientMocks.cancelScan).toHaveBeenCalledWith(
        "scan-component-test",
        "attempt-component-test",
      ),
    );
    expect(useAppStore.getState().realScan.status).toBe("cancel-requested");
  });

  it("keeps keyboard focus on cancellation while scan phases continue updating", async () => {
    useAppStore.setState({
      dataSource: "real",
      realScan: {
        ...emptyRealScanSession(),
        status: "starting",
        attemptId: "attempt-focus-test",
        taskId: "scan-focus-test",
        rootLabel: String.raw`D:\fixture\很长的目录`,
      },
    });
    render(<StartScreen />);

    const dialog = screen.getByRole("dialog", { name: "真实只读扫描" });
    const dialogSurface = dialog.querySelector<HTMLElement>(".scan-modal");
    await waitFor(() => expect(dialogSurface).toHaveFocus());
    expect(document.querySelector(".start-shell")).toHaveAttribute("inert");

    const cancelButton = screen.getByRole("button", { name: "取消扫描" });
    cancelButton.focus();
    useAppStore.setState((state) => ({
      realScan: { ...state.realScan, status: "enumerating" },
    }));

    await waitFor(() => expect(cancelButton).toHaveFocus());
    expect(screen.getByText("正在读取目录元数据")).toHaveAttribute("aria-live", "polite");
  });

  it("blocks another scan when cancellation leaves a native read outstanding", () => {
    useAppStore.setState({
      realScan: {
        ...emptyRealScanSession(),
        status: "cancelled",
        lingeringWorkers: "1",
        message: "扫描已取消。",
      },
    });
    render(<StartScreen />);

    expect(screen.getByRole("button", { name: "选择文件夹" })).toBeDisabled();
    expect(screen.getByText(/请重新启动 SlothSpace 后再扫描/)).toBeInTheDocument();
  });

  it("shows the structured path and Win32 code when a root scan fails", () => {
    useAppStore.setState({
      realScan: {
        ...emptyRealScanSession(),
        status: "failed",
        message: "扫描根不可用。",
        issueCount: "1",
        issues: [
          {
            kind: "access-denied",
            displayPath: "D:\\fixture\\locked",
            displayPathEscaped: false,
            platformCode: 5,
            detail: "Windows 拒绝读取该目录。",
          },
        ],
      },
    });
    render(<StartScreen />);

    expect(screen.getByText("无权限")).toBeInTheDocument();
    expect(screen.getByText("D:\\fixture\\locked")).toBeInTheDocument();
    expect(screen.getByText(/Win32 5/)).toBeInTheDocument();
  });

  it("keeps each drive row bound to its opaque volume and labels unknown capacity honestly", async () => {
    useAppStore.setState({
      volumes: [
        {
          id: "volume-fixture-known",
          rootLabel: "C:",
          displayName: "Fixture System",
          filesystem: "NTFS",
          totalBytes: "1000",
          availableBytes: "100",
          isReady: true,
          supportsHardLinks: true,
          platformError: null,
        },
        {
          id: "volume-fixture-unknown",
          rootLabel: "D:",
          displayName: "Fixture Data",
          filesystem: null,
          totalBytes: null,
          availableBytes: null,
          isReady: false,
          supportsHardLinks: false,
          platformError: 5,
        },
      ],
    });
    scanClientMocks.startVolumeScan.mockResolvedValue({
      taskId: "scan-component-test",
      attemptId: "attempt-component-test",
      rootLabel: "C:",
      rootLabelEscaped: false,
    });
    render(<StartScreen />);
    const first = screen.getByRole("button", { name: /Fixture System/ });
    expect(first).not.toHaveClass("active");
    expect(screen.getByRole("button", { name: /Fixture Data/ })).toBeDisabled();
    expect(screen.getByText("容量未知")).toBeInTheDocument();
    fireEvent.click(first);
    await waitFor(() =>
      expect(scanClientMocks.startVolumeScan).toHaveBeenCalledWith(
        "volume-fixture-known",
        "attempt-component-test",
      ),
    );
  });
});
