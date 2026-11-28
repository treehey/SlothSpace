import { beforeEach, describe, expect, it } from "vitest";
import type { FileNode, RealScanEventEnvelope, RealScanNodeDto } from "@slothspace/shared-types";
import { calculateBasketBytes, cleanupItemFromNode, currentRoot, useAppStore } from "./appStore";
import { emptyRealScanSession } from "./realScan";

const mockNode = (overrides: Partial<FileNode> = {}): FileNode => ({
  id: "cache",
  parentId: "root",
  name: "Cache",
  path: "C:\\Cache",
  kind: "directory",
  logicalSize: 400,
  allocatedSize: 512,
  fileCount: 4,
  directoryCount: 0,
  modifiedAt: null,
  category: "cache",
  application: "Example",
  risk: "low",
  scanState: "complete",
  ...overrides,
});

const ATTEMPT = "attempt-store-1";
const TASK = "task-store-1";

const scanNode = (overrides: Partial<RealScanNodeDto> = {}): RealScanNodeDto => ({
  id: "1",
  parentId: null,
  displayName: "fixture",
  displayPath: "D:\\fixture",
  displayPathEscaped: false,
  kind: "directory",
  logicalBytes: "9007199254740993",
  allocatedBytes: "4096",
  fileCount: "1",
  directoryCount: "0",
  modifiedAtMs: null,
  extension: null,
  state: "complete",
  hardLinkCount: null,
  reparseTag: null,
  isSparse: false,
  isCompressed: false,
  ...overrides,
});

const scanEnvelope = (
  sequence: number,
  event: RealScanEventEnvelope["event"],
  attemptId = ATTEMPT,
): RealScanEventEnvelope => ({
  protocolVersion: 1,
  attemptId,
  taskId: TASK,
  sequence,
  event,
});

const completedTerminal = (status: "completed" | "partial" = "completed"): RealScanEventEnvelope =>
  scanEnvelope(2, {
    type: "terminal",
    status,
    treeMode: "streamed",
    rootId: "1",
    entriesSeen: "1",
    directoriesSeen: "1",
    logicalBytes: "9007199254740993",
    allocatedBytes: "4096",
    issueCount: status === "partial" ? "1" : "0",
    lingeringWorkers: "0",
    runtime: {
      peakQueuedDirectoryJobs: "1",
      peakOutstandingDirectoryJobs: "1",
      peakBufferedWorkerChunks: "1",
      peakBufferedWorkerOutcomes: "1",
      peakEventQueueDepth: "1",
    },
    elapsedMs: 7,
    message: status === "partial" ? "部分路径未能完整读取。" : null,
  });

beforeEach(() => {
  useAppStore.setState({
    screen: "start",
    dataSource: "synthetic",
    view: "space",
    focusId: "root",
    selectedId: null,
    selectedIds: [],
    navigationBack: [],
    navigationForward: [],
    realScan: emptyRealScanSession(),
    scanChannelState: "connecting",
    scanChannelMessage: null,
  });
});

describe("cleanup basket planning", () => {
  it("calculates expected reclaimable logical bytes", () => {
    const first = cleanupItemFromNode(mockNode())!;
    const second = cleanupItemFromNode(
      mockNode({ id: "ordinary", logicalSize: 600, category: "ordinary" }),
    )!;
    expect(calculateBasketBytes([first, second])).toBe(1000);
  });

  it("blocks protected and unresolved nodes from the basket", () => {
    expect(cleanupItemFromNode(mockNode({ risk: "blocked" }))).toBeNull();
    expect(cleanupItemFromNode(mockNode({ scanState: "unavailable" }))).toBeNull();
    expect(cleanupItemFromNode(mockNode({ parentId: null }))).toBeNull();
  });

  it("keeps uninstall and user-data preservation separate", () => {
    const item = cleanupItemFromNode(mockNode({ category: "application" }))!;
    expect(item.action).toBe("official-uninstall");
    expect(item.preserved).toContain("项目文件与存档");
  });

  it("keeps user data, system content and unknown ownership out of executable previews", () => {
    expect(cleanupItemFromNode(mockNode({ category: "user-data", risk: "high" }))).toBeNull();
    expect(cleanupItemFromNode(mockNode({ category: "system" }))).toBeNull();
    expect(cleanupItemFromNode(mockNode({ category: "unknown" }))).toBeNull();
  });
});

describe("M2 navigation and read-only selection state", () => {
  it("keeps focus history separate from a multiple-selection set", () => {
    const store = useAppStore.getState();
    store.setFocus("folder-a");
    store.setFocus("folder-b");
    store.setSelectedIds(["file-a", "file-b"], "file-a");
    expect(useAppStore.getState()).toMatchObject({
      focusId: "folder-b",
      selectedId: "file-a",
      selectedIds: ["file-a", "file-b"],
      navigationBack: ["root", "folder-a"],
    });

    useAppStore.getState().goBack();
    expect(useAppStore.getState()).toMatchObject({
      focusId: "folder-a",
      selectedId: "folder-a",
      selectedIds: ["folder-a"],
      navigationForward: ["folder-b"],
    });

    useAppStore.getState().goForward();
    useAppStore.getState().toggleSelected("file-c");
    expect(useAppStore.getState()).toMatchObject({
      focusId: "folder-b",
      selectedId: "file-c",
      selectedIds: ["folder-b", "file-c"],
    });
  });
});

describe("real scan store boundary", () => {
  it("gates scan attempts on a ready event channel", () => {
    expect(useAppStore.getState().beginRealScan("starting", ATTEMPT)).toBe(false);
    expect(useAppStore.getState().realScan.status).toBe("idle");

    useAppStore.getState().markScanChannelReady();
    expect(useAppStore.getState().beginRealScan("starting", ATTEMPT)).toBe(true);
    expect(useAppStore.getState().realScan.attemptId).toBe(ATTEMPT);
    expect(useAppStore.getState().beginRealScan("starting", "attempt-second")).toBe(false);
  });

  it("accepts an early event, ignores foreign attempts, and binds the matching response", () => {
    useAppStore.getState().markScanChannelReady();
    useAppStore.getState().beginRealScan("starting", ATTEMPT);
    useAppStore
      .getState()
      .applyRealScanEvent(scanEnvelope(1, { type: "node-batch", nodes: [scanNode()] }));
    expect(useAppStore.getState().realScan.taskId).toBe(TASK);

    const stateBeforeForeign = useAppStore.getState();
    useAppStore
      .getState()
      .applyRealScanEvent(scanEnvelope(2, { type: "node-batch", nodes: [] }, "attempt-foreign"));
    expect(useAppStore.getState()).toBe(stateBeforeForeign);

    useAppStore.getState().bindRealTask(ATTEMPT, TASK, "D:\\fixture", false);
    expect(useAppStore.getState().realScan.rootLabel).toBe("D:\\fixture");
  });

  it("caches the completed M1 projection and currentRoot returns that same object", () => {
    useAppStore.getState().markScanChannelReady();
    useAppStore.getState().beginRealScan("starting", ATTEMPT);
    useAppStore
      .getState()
      .applyRealScanEvent(scanEnvelope(1, { type: "node-batch", nodes: [scanNode()] }));
    useAppStore.getState().applyRealScanEvent(completedTerminal());
    const state = useAppStore.getState();
    expect(state.realScan.projectedRoot?.logicalSizeExact).toBe("9007199254740993");
    expect(currentRoot(state)).toBe(state.realScan.projectedRoot);
    expect(state.screen).toBe("workspace");
  });

  it("enters the workspace when cancellation IPC wins the completed-terminal race", () => {
    useAppStore.getState().markScanChannelReady();
    useAppStore.getState().beginRealScan("starting", ATTEMPT);
    useAppStore
      .getState()
      .applyRealScanEvent(scanEnvelope(1, { type: "node-batch", nodes: [scanNode()] }));
    useAppStore.getState().bindRealTask(ATTEMPT, TASK, "D:\\fixture", false);
    useAppStore.getState().requestRealScanCancellation();

    const terminal = completedTerminal("partial");
    useAppStore.getState().resolveRealScanCancellation({
      accepted: false,
      alreadyTerminal: true,
      terminal,
    });

    const recovered = useAppStore.getState();
    expect(recovered.realScan.status).toBe("partial");
    expect(recovered.realScan.projectedRoot?.id).toBe("1");
    expect(recovered.screen).toBe("workspace");
    expect(recovered.focusId).toBe("1");
    expect(recovered.selectedId).toBe("1");

    useAppStore.getState().applyRealScanEvent(terminal);
    expect(useAppStore.getState()).toBe(recovered);
  });

  it("enters the workspace when status IPC wins the completed-terminal race", () => {
    useAppStore.getState().markScanChannelReady();
    useAppStore.getState().beginRealScan("starting", ATTEMPT);
    useAppStore
      .getState()
      .applyRealScanEvent(scanEnvelope(1, { type: "node-batch", nodes: [scanNode()] }));
    useAppStore.getState().bindRealTask(ATTEMPT, TASK, "D:\\fixture", false);

    const terminal = completedTerminal();
    useAppStore.getState().reconcileRealScanStatus(ATTEMPT, {
      active: false,
      taskId: TASK,
      lastSequence: terminal.sequence,
      terminal,
      cleanupPending: false,
    });

    const recovered = useAppStore.getState();
    expect(recovered.realScan.status).toBe("completed");
    expect(recovered.realScan.projectedRoot?.id).toBe("1");
    expect(recovered.screen).toBe("workspace");
    expect(recovered.focusId).toBe("1");
    expect(recovered.selectedId).toBe("1");

    useAppStore.getState().applyRealScanEvent(terminal);
    expect(useAppStore.getState()).toBe(recovered);
  });

  it("restores the active phase when cancellation transport fails", () => {
    useAppStore.getState().markScanChannelReady();
    useAppStore.getState().beginRealScan("starting", ATTEMPT);
    useAppStore.getState().bindRealTask(ATTEMPT, TASK, "D:\\fixture", false);
    useAppStore.getState().requestRealScanCancellation();
    expect(useAppStore.getState().realScan.status).toBe("cancel-requested");

    useAppStore.getState().reportRealScanCancellationFailure("无法发送取消请求。");
    expect(useAppStore.getState().realScan.status).toBe("starting");
    expect(useAppStore.getState().realScan.message).toContain("扫描仍在继续");
  });

  it("makes a channel failure sticky for an active attempt", () => {
    useAppStore.getState().markScanChannelReady();
    useAppStore.getState().beginRealScan("starting", ATTEMPT);
    useAppStore.getState().failScanChannel("事件监听失败");
    expect(useAppStore.getState().scanChannelState).toBe("failed");
    expect(useAppStore.getState().realScan.status).toBe("failed");

    useAppStore
      .getState()
      .applyRealScanEvent(scanEnvelope(1, { type: "node-batch", nodes: [scanNode()] }));
    expect(useAppStore.getState().realScan.nodeIndex.size).toBe(0);
  });
});
