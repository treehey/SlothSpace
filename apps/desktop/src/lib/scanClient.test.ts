import { beforeEach, describe, expect, it, vi } from "vitest";
import type { EventCallback, UnlistenFn } from "@tauri-apps/api/event";
import type {
  LocalVolumeDto,
  RealScanEventEnvelope,
  ScanStartResponse,
} from "@slothspace/shared-types";

const tauriMocks = vi.hoisted(() => ({
  invoke: vi.fn<typeof import("@tauri-apps/api/core").invoke>(),
  isTauri: vi.fn<typeof import("@tauri-apps/api/core").isTauri>(),
  listen: vi.fn<typeof import("@tauri-apps/api/event").listen>(),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: tauriMocks.invoke,
  isTauri: tauriMocks.isTauri,
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: tauriMocks.listen,
}));

import {
  SCAN_EVENT_NAME,
  ScanProtocolError,
  cancelScan,
  cleanupAvailable,
  openScannedItemLocation,
  rescanCurrentRoot,
  getScanStatus,
  listScanRoots,
  pickAndStartScan,
  startVolumeScan,
  subscribeScanEvents,
} from "./scanClient";

const ATTEMPT = "attempt-client-1";

it("reveals only opaque scan ids and rejects paths before IPC", async () => {
  tauriMocks.isTauri.mockReturnValue(true);
  tauriMocks.invoke.mockResolvedValue(null);
  await openScannedItemLocation("scan-1", "42");
  expect(tauriMocks.invoke).toHaveBeenCalledWith("open_scanned_item_location", {
    request: { taskId: "scan-1", nodeId: "42" },
  });
  tauriMocks.invoke.mockClear();
  await expect(openScannedItemLocation("scan-1", "C:\\untrusted")).rejects.toThrow();
  expect(tauriMocks.invoke).not.toHaveBeenCalled();
});
const TASK = "scan-00000001";

it("correlates a rescan response and sends only the old task and a new attempt", async () => {
  tauriMocks.isTauri.mockReturnValue(true);
  tauriMocks.invoke.mockResolvedValue({
    attemptId: ATTEMPT,
    taskId: "scan-new",
    rootLabel: "D:\\fixture",
    rootLabelEscaped: false,
  });
  expect((await rescanCurrentRoot(TASK, ATTEMPT)).taskId).toBe("scan-new");
  expect(tauriMocks.invoke).toHaveBeenCalledWith("rescan_current_root", {
    request: { taskId: TASK, attemptId: ATTEMPT },
  });
  tauriMocks.invoke.mockResolvedValue({
    attemptId: "attempt-wrong",
    taskId: "scan-new",
    rootLabel: "D:\\fixture",
    rootLabelEscaped: false,
  });
  await expect(rescanCurrentRoot(TASK, ATTEMPT)).rejects.toThrow(ScanProtocolError);
});

const volume: LocalVolumeDto = {
  id: "volume-C",
  rootLabel: "C:",
  displayName: "Windows",
  filesystem: "NTFS",
  totalBytes: "18446744073709551615",
  availableBytes: "9007199254740993",
  isReady: true,
  supportsHardLinks: true,
  platformError: null,
};

const startResponse = (overrides: Partial<ScanStartResponse> = {}): ScanStartResponse => ({
  attemptId: ATTEMPT,
  taskId: TASK,
  rootLabel: "C:\\fixture",
  rootLabelEscaped: false,
  ...overrides,
});

const runtime = {
  peakQueuedDirectoryJobs: "8",
  peakOutstandingDirectoryJobs: "4",
  peakBufferedWorkerChunks: "2",
  peakBufferedWorkerOutcomes: "64",
  peakEventQueueDepth: "3",
};

const terminalEnvelope = (
  overrides: Partial<Pick<RealScanEventEnvelope, "attemptId" | "taskId" | "sequence">> = {},
): RealScanEventEnvelope => ({
  protocolVersion: 1,
  attemptId: ATTEMPT,
  taskId: TASK,
  sequence: 2,
  event: {
    type: "terminal",
    status: "cancelled",
    treeMode: "streamed",
    rootId: null,
    entriesSeen: "9007199254740993",
    directoriesSeen: "2",
    logicalBytes: "18446744073709551615",
    allocatedBytes: null,
    issueCount: "1",
    lingeringWorkers: "0",
    runtime,
    elapsedMs: 42,
    message: null,
  },
  ...overrides,
});

const progressEnvelope = (): RealScanEventEnvelope => ({
  protocolVersion: 1,
  attemptId: ATTEMPT,
  taskId: TASK,
  sequence: 1,
  event: {
    type: "progress",
    phase: "enumerating",
    entriesSeen: "1",
    directoriesSeen: "1",
    logicalBytesSeen: "4096",
    allocatedBytesSeen: null,
    issueCount: "0",
    currentDisplayPath: "C:\\fixture",
    currentPathEscaped: false,
  },
});

beforeEach(() => {
  tauriMocks.invoke.mockReset();
  tauriMocks.isTauri.mockReset();
  tauriMocks.isTauri.mockReturnValue(true);
  tauriMocks.listen.mockReset();
});

describe("scan command IPC", () => {
  it.each([false, undefined, "true", null])(
    "does not enable cleanup from an invalid or missing capability %s",
    async (cleanup) => {
      tauriMocks.invoke.mockResolvedValue({ cleanupAvailable: cleanup });
      expect(await cleanupAvailable()).toBe(false);
    },
  );

  it("enables cleanup only from an explicit native capability", async () => {
    tauriMocks.invoke.mockResolvedValue({ cleanupAvailable: true });
    expect(await cleanupAvailable()).toBe(true);
  });
  it("lists roots with no user-controlled arguments and validates every volume", async () => {
    tauriMocks.invoke.mockResolvedValueOnce([volume]);
    await expect(listScanRoots()).resolves.toEqual([volume]);
    expect(tauriMocks.invoke).toHaveBeenCalledWith("list_scan_roots");

    tauriMocks.invoke.mockResolvedValueOnce([{ ...volume, unexpected: true }]);
    await expect(listScanRoots()).rejects.toBeInstanceOf(ScanProtocolError);
  });

  it("passes the attempt to the native picker and accepts an explicit cancellation", async () => {
    tauriMocks.invoke.mockResolvedValueOnce(startResponse());
    await expect(pickAndStartScan(ATTEMPT)).resolves.toEqual(startResponse());
    expect(tauriMocks.invoke).toHaveBeenCalledWith("pick_and_start_scan", {
      attemptId: ATTEMPT,
    });

    tauriMocks.invoke.mockResolvedValueOnce(null);
    await expect(pickAndStartScan(ATTEMPT)).resolves.toBeNull();

    tauriMocks.invoke.mockResolvedValueOnce(startResponse({ attemptId: "attempt-foreign" }));
    await expect(pickAndStartScan(ATTEMPT)).rejects.toBeInstanceOf(ScanProtocolError);
  });

  it("starts only the selected opaque volume and rejects a foreign attempt response", async () => {
    tauriMocks.invoke.mockResolvedValueOnce(startResponse());
    await expect(startVolumeScan(volume.id, ATTEMPT)).resolves.toEqual(startResponse());
    expect(tauriMocks.invoke).toHaveBeenCalledWith("start_volume_scan", {
      volumeId: volume.id,
      attemptId: ATTEMPT,
    });

    tauriMocks.invoke.mockResolvedValueOnce(startResponse({ attemptId: "attempt-foreign" }));
    await expect(startVolumeScan(volume.id, ATTEMPT)).rejects.toBeInstanceOf(ScanProtocolError);
  });

  it("preserves Windows volume GUID syntax instead of applying task-token grammar", async () => {
    const volumeGuid = "\\\\?\\Volume{12345678-1234-1234-1234-123456789abc}\\";
    tauriMocks.invoke.mockResolvedValueOnce(startResponse());
    await expect(startVolumeScan(volumeGuid, ATTEMPT)).resolves.toEqual(startResponse());
    expect(tauriMocks.invoke).toHaveBeenCalledWith("start_volume_scan", {
      volumeId: volumeGuid,
      attemptId: ATTEMPT,
    });
  });

  it("rejects malformed start responses and invalid attempt, task, or volume tokens", async () => {
    tauriMocks.invoke.mockResolvedValueOnce({ ...startResponse(), extra: true });
    await expect(pickAndStartScan(ATTEMPT)).rejects.toBeInstanceOf(ScanProtocolError);

    await expect(pickAndStartScan("attempt with spaces")).rejects.toBeInstanceOf(ScanProtocolError);
    await expect(startVolumeScan("", ATTEMPT)).rejects.toBeInstanceOf(ScanProtocolError);
    await expect(startVolumeScan("volume\0injected", ATTEMPT)).rejects.toBeInstanceOf(
      ScanProtocolError,
    );
    await expect(cancelScan("task with spaces", ATTEMPT)).rejects.toBeInstanceOf(ScanProtocolError);
    expect(tauriMocks.invoke).toHaveBeenCalledTimes(1);
  });

  it("passes both correlation ids to cancel and verifies a returned terminal", async () => {
    const response = { accepted: false, alreadyTerminal: true, terminal: terminalEnvelope() };
    tauriMocks.invoke.mockResolvedValueOnce(response);
    await expect(cancelScan(TASK, ATTEMPT)).resolves.toEqual(response);
    expect(tauriMocks.invoke).toHaveBeenCalledWith("cancel_scan", {
      taskId: TASK,
      attemptId: ATTEMPT,
    });

    tauriMocks.invoke.mockResolvedValueOnce({
      ...response,
      terminal: terminalEnvelope({ taskId: "scan-foreign" }),
    });
    await expect(cancelScan(TASK, ATTEMPT)).rejects.toBeInstanceOf(ScanProtocolError);

    tauriMocks.invoke.mockResolvedValueOnce({
      ...response,
      terminal: terminalEnvelope({ attemptId: "attempt-foreign" }),
    });
    await expect(cancelScan(TASK, ATTEMPT)).rejects.toBeInstanceOf(ScanProtocolError);
  });

  it("rejects a non-terminal event smuggled through the cancel terminal field", async () => {
    tauriMocks.invoke.mockResolvedValueOnce({
      accepted: false,
      alreadyTerminal: true,
      terminal: progressEnvelope(),
    });
    await expect(cancelScan(TASK, ATTEMPT)).rejects.toBeInstanceOf(ScanProtocolError);
  });

  it("polls by attempt and validates status terminal sequence and associations", async () => {
    const terminal = terminalEnvelope();
    const response = {
      active: false,
      taskId: TASK,
      lastSequence: terminal.sequence,
      terminal,
      cleanupPending: false,
    };
    tauriMocks.invoke.mockResolvedValueOnce(response);
    await expect(getScanStatus(ATTEMPT)).resolves.toEqual(response);
    expect(tauriMocks.invoke).toHaveBeenCalledWith("get_scan_status", { attemptId: ATTEMPT });

    tauriMocks.invoke.mockResolvedValueOnce({
      ...response,
      terminal: terminalEnvelope({ attemptId: "attempt-foreign" }),
    });
    await expect(getScanStatus(ATTEMPT)).rejects.toBeInstanceOf(ScanProtocolError);

    tauriMocks.invoke.mockResolvedValueOnce({ ...response, taskId: "scan-foreign" });
    await expect(getScanStatus(ATTEMPT)).rejects.toBeInstanceOf(ScanProtocolError);

    tauriMocks.invoke.mockResolvedValueOnce({ ...response, lastSequence: 3 });
    await expect(getScanStatus(ATTEMPT)).rejects.toBeInstanceOf(ScanProtocolError);
  });

  it("accepts an active non-terminal status but rejects progress in the terminal field", async () => {
    const active = {
      active: true,
      taskId: TASK,
      lastSequence: 1,
      terminal: null,
      cleanupPending: false,
    };
    tauriMocks.invoke.mockResolvedValueOnce(active);
    await expect(getScanStatus(ATTEMPT)).resolves.toEqual(active);

    tauriMocks.invoke.mockResolvedValueOnce({
      ...active,
      active: false,
      terminal: progressEnvelope(),
    });
    await expect(getScanStatus(ATTEMPT)).rejects.toBeInstanceOf(ScanProtocolError);
  });
});

describe("scan event subscription", () => {
  it("routes valid and invalid payloads separately and returns the native unlisten", async () => {
    const unlisten = vi.fn<UnlistenFn>();
    tauriMocks.listen.mockResolvedValueOnce(unlisten);
    const onEvent = vi.fn();
    const onProtocolError = vi.fn();

    const dispose = await subscribeScanEvents(onEvent, onProtocolError);
    expect(tauriMocks.listen).toHaveBeenCalledWith(SCAN_EVENT_NAME, expect.any(Function));
    const callback = tauriMocks.listen.mock.calls[0]?.[1] as EventCallback<unknown>;

    callback({ event: SCAN_EVENT_NAME, id: 1, payload: progressEnvelope() });
    expect(onEvent).toHaveBeenCalledWith(progressEnvelope());
    expect(onProtocolError).not.toHaveBeenCalled();

    const invalidPayload = { ...progressEnvelope(), protocolVersion: 2 };
    callback({ event: SCAN_EVENT_NAME, id: 2, payload: invalidPayload });
    expect(onProtocolError).toHaveBeenCalledWith(invalidPayload);
    expect(onEvent).toHaveBeenCalledTimes(1);

    dispose();
    expect(unlisten).toHaveBeenCalledOnce();
  });

  it("does not invoke native IPC or register a listener outside Tauri", async () => {
    tauriMocks.isTauri.mockReturnValue(false);
    await expect(listScanRoots()).resolves.toEqual([]);
    await expect(pickAndStartScan(ATTEMPT)).resolves.toBeNull();
    await expect(cancelScan(TASK, ATTEMPT)).resolves.toEqual({
      accepted: false,
      alreadyTerminal: true,
      terminal: null,
    });
    await expect(getScanStatus(ATTEMPT)).resolves.toEqual({
      active: false,
      taskId: null,
      lastSequence: 0,
      terminal: null,
      cleanupPending: false,
    });
    const dispose = await subscribeScanEvents(vi.fn(), vi.fn());
    dispose();
    expect(tauriMocks.invoke).not.toHaveBeenCalled();
    expect(tauriMocks.listen).not.toHaveBeenCalled();
  });
});
