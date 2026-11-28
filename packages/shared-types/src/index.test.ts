import { describe, expect, it } from "vitest";
import {
  isDecimalString,
  isScanAttemptId,
  parseCancelScanResponse,
  parseRealScanEventEnvelope,
  parseScanScopeResponse,
  parseScanSearchResponse,
  parseScanStartResponse,
  parseScanStatusResponse,
} from "./index";

const validTerminal = {
  protocolVersion: 1,
  attemptId: "attempt-7",
  taskId: "scan-7",
  sequence: 3,
  event: {
    type: "terminal",
    status: "partial",
    treeMode: "streamed",
    rootId: "42",
    entriesSeen: "9007199254740993",
    directoriesSeen: "12",
    logicalBytes: "18446744073709551615",
    allocatedBytes: null,
    issueCount: "2",
    lingeringWorkers: "0",
    runtime: {
      peakQueuedDirectoryJobs: "4",
      peakOutstandingDirectoryJobs: "8",
      peakBufferedWorkerChunks: "2",
      peakBufferedWorkerOutcomes: "3",
      peakEventQueueDepth: "16",
    },
    elapsedMs: 41,
    message: null,
  },
} as const;

describe("M1 scan protocol validation", () => {
  it("retains u64 values as lossless decimal strings", () => {
    const parsed = parseRealScanEventEnvelope(validTerminal);
    expect(parsed?.event.type).toBe("terminal");
    if (parsed?.event.type !== "terminal") throw new Error("expected terminal event");
    expect(parsed.event.logicalBytes).toBe("18446744073709551615");
    expect(BigInt(parsed.event.entriesSeen)).toBe(9_007_199_254_740_993n);
  });

  it("rejects unsafe numbers, unknown keys, and malformed decimal text", () => {
    expect(
      parseRealScanEventEnvelope({ ...validTerminal, sequence: Number.MAX_SAFE_INTEGER + 1 }),
    ).toBeNull();
    expect(parseRealScanEventEnvelope({ ...validTerminal, unexpected: true })).toBeNull();
    expect(
      parseRealScanEventEnvelope({
        ...validTerminal,
        event: { ...validTerminal.event, logicalBytes: "01" },
      }),
    ).toBeNull();
    expect(isDecimalString("-1")).toBe(false);
  });

  it("rejects unknown event variants rather than treating them as progress", () => {
    expect(
      parseRealScanEventEnvelope({
        protocolVersion: 1,
        attemptId: "attempt-7",
        taskId: "scan-7",
        sequence: 4,
        event: { type: "execute-shell", command: "ignored" },
      }),
    ).toBeNull();
  });

  it("validates start, cancellation, and status envelopes as correlated contracts", () => {
    expect(
      parseScanStartResponse({
        taskId: "scan-7",
        attemptId: "attempt-7",
        rootLabel: "D:\\fixture",
        rootLabelEscaped: false,
      }),
    ).not.toBeNull();
    expect(isScanAttemptId("attempt-中文")).toBe(false);

    expect(
      parseCancelScanResponse({ accepted: false, alreadyTerminal: true, terminal: validTerminal }),
    ).not.toBeNull();
    expect(
      parseCancelScanResponse({
        accepted: false,
        alreadyTerminal: false,
        terminal: {
          protocolVersion: 1,
          attemptId: "attempt-7",
          taskId: "scan-7",
          sequence: 1,
          event: { type: "node-batch", nodes: [] },
        },
      }),
    ).toBeNull();

    const status = {
      active: false,
      taskId: "scan-7",
      lastSequence: validTerminal.sequence,
      terminal: validTerminal,
      cleanupPending: false,
    } as const;
    expect(parseScanStatusResponse(status)).not.toBeNull();
    expect(
      parseScanStatusResponse({ ...status, lastSequence: validTerminal.sequence + 1 }),
    ).toBeNull();
    expect(parseScanStatusResponse({ ...status, taskId: "scan-other" })).toBeNull();
  });

  it("enforces the runtime metrics and batch-count bounds", () => {
    expect(
      parseRealScanEventEnvelope({
        ...validTerminal,
        event: { ...validTerminal.event, runtime: { ...validTerminal.event.runtime, extra: "1" } },
      }),
    ).toBeNull();

    const validNode = {
      id: "1",
      parentId: null,
      displayName: "fixture",
      displayPath: "D:\\fixture",
      displayPathEscaped: false,
      kind: "directory",
      logicalBytes: "0",
      allocatedBytes: "0",
      fileCount: "0",
      directoryCount: "0",
      modifiedAtMs: null,
      extension: null,
      state: "complete",
      hardLinkCount: null,
      reparseTag: null,
      isSparse: false,
      isCompressed: false,
    } as const;
    expect(
      parseRealScanEventEnvelope({
        protocolVersion: 1,
        attemptId: "attempt-7",
        taskId: "scan-7",
        sequence: 1,
        event: { type: "node-batch", nodes: Array.from({ length: 257 }, () => validNode) },
      }),
    ).toBeNull();
  });

  it("validates bounded scope and search query responses strictly", () => {
    const validNode = {
      id: "1",
      parentId: null,
      displayName: "fixture",
      displayPath: "D:\\fixture",
      displayPathEscaped: false,
      kind: "directory",
      logicalBytes: "1024",
      allocatedBytes: "4096",
      fileCount: "2",
      directoryCount: "0",
      modifiedAtMs: null,
      extension: null,
      state: "complete",
      hardLinkCount: null,
      reparseTag: null,
      isSparse: false,
      isCompressed: false,
    } as const;
    const scope = {
      taskId: "scan-7",
      nodeId: "1",
      ancestors: [validNode],
      children: [],
      offset: 0,
      totalChildren: 2,
      totalMatchingChildren: 2,
      hasMore: true,
      remainder: {
        itemCount: 2,
        logicalBytes: "1024",
        allocatedBytes: "4096",
        fileCount: "2",
        directoryCount: "0",
      },
      nestedChildren: [],
    };
    expect(parseScanScopeResponse(scope)).not.toBeNull();
    expect(parseScanScopeResponse({ ...scope, ancestors: [] })).toBeNull();
    expect(parseScanScopeResponse({ ...scope, extra: true })).toBeNull();

    const search = {
      taskId: "scan-7",
      matches: [validNode],
      totalMatches: 1,
      truncated: false,
    };
    expect(parseScanSearchResponse(search)).not.toBeNull();
    expect(parseScanSearchResponse({ ...search, extra: 1 })).toBeNull();
  });
});
