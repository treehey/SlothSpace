import { describe, expect, it } from "vitest";
import type {
  CancelScanResponse,
  RealScanEvent,
  RealScanEventEnvelope,
  RealScanNodeDto,
  ScanStatusResponse,
} from "@slothspace/shared-types";
import {
  bindRealScanTask,
  buildRealScanTree,
  cacheIndexedSearchNodes,
  emptyRealScanSession,
  mergeIndexedScanScope,
  prepareRealScan,
  reconcileRealScanStatus,
  reduceRealScanEvent,
  requestRealScanCancellation,
  resolveRealScanCancellation,
} from "./realScan";

const ATTEMPT = "attempt-scan-1";
const TASK = "scan-1";

const node = (overrides: Partial<RealScanNodeDto> = {}): RealScanNodeDto => ({
  id: "1",
  parentId: null,
  displayName: "授权目录",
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
  ...overrides,
});

const envelope = (
  sequence: number,
  event: RealScanEvent,
  overrides: Partial<Pick<RealScanEventEnvelope, "attemptId" | "taskId">> = {},
): RealScanEventEnvelope => ({
  protocolVersion: 1,
  attemptId: ATTEMPT,
  taskId: TASK,
  sequence,
  event,
  ...overrides,
});

const batch = (
  sequence: number,
  nodes: RealScanNodeDto[],
  overrides: Partial<Pick<RealScanEventEnvelope, "attemptId" | "taskId">> = {},
): RealScanEventEnvelope => envelope(sequence, { type: "node-batch", nodes }, overrides);

const terminal = (
  sequence: number,
  overrides: Partial<Extract<RealScanEvent, { type: "terminal" }>> = {},
): RealScanEventEnvelope =>
  envelope(sequence, {
    type: "terminal",
    status: "completed",
    treeMode: "streamed",
    rootId: "1",
    entriesSeen: "1",
    directoriesSeen: "1",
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
    elapsedMs: 10,
    message: null,
    ...overrides,
  });

const statusWithTerminal = (event: RealScanEventEnvelope): ScanStatusResponse => ({
  active: false,
  taskId: TASK,
  lastSequence: event.sequence,
  terminal: event,
  cleanupPending: false,
});

describe("real scan event reducer", () => {
  it("ignores idle, foreign, stale, and terminal-late events as exact no-ops", () => {
    const idle = emptyRealScanSession();
    expect(reduceRealScanEvent(idle, batch(1, [node()]))).toBe(idle);

    const prepared = prepareRealScan("starting", ATTEMPT);
    expect(
      reduceRealScanEvent(prepared, batch(1, [node()], { attemptId: "attempt-foreign" })),
    ).toBe(prepared);

    const first = reduceRealScanEvent(prepared, batch(1, [node()]));
    expect(reduceRealScanEvent(first, batch(1, []))).toBe(first);
    expect(reduceRealScanEvent(first, batch(2, [], { taskId: "foreign-task" }))).toBe(first);

    const complete = reduceRealScanEvent(
      first,
      terminal(2, {
        lingeringWorkers: "1",
        runtime: {
          peakQueuedDirectoryJobs: "2",
          peakOutstandingDirectoryJobs: "3",
          peakBufferedWorkerChunks: "4",
          peakBufferedWorkerOutcomes: "5",
          peakEventQueueDepth: "6",
        },
      }),
    );
    expect(complete.status).toBe("completed");
    expect(complete.lingeringWorkers).toBe("1");
    expect(complete.runtime?.peakEventQueueDepth).toBe("6");
    expect(reduceRealScanEvent(complete, batch(3, []))).toBe(complete);
  });

  it("binds an event that arrives before the start response to the prepared attempt", () => {
    const prepared = prepareRealScan("picking", ATTEMPT);
    const early = reduceRealScanEvent(prepared, batch(1, [node()]));
    expect(early.taskId).toBe(TASK);
    expect(early.nodeIndex.get("1")).toBeDefined();

    const bound = bindRealScanTask(early, ATTEMPT, TASK, "D:\\fixture", false);
    expect(bound.status).not.toBe("failed");
    expect(bound.rootLabel).toBe("D:\\fixture");

    const staleResponse = bindRealScanTask(bound, "attempt-older", "different-task", "C:\\", false);
    expect(staleResponse).toBe(bound);
  });

  it("lets a matching start response fill labels after an extremely fast terminal", () => {
    const early = reduceRealScanEvent(prepareRealScan("starting", ATTEMPT), batch(1, [node()]));
    const complete = reduceRealScanEvent(early, terminal(2));
    const labelled = bindRealScanTask(complete, ATTEMPT, TASK, "D:\\fixture", true);
    expect(labelled.status).toBe("completed");
    expect(labelled.rootLabel).toBe("D:\\fixture");
    expect(labelled.rootLabelEscaped).toBe(true);
  });

  it("fails closed immediately for a gap on the live event channel", () => {
    const session = reduceRealScanEvent(prepareRealScan("starting", ATTEMPT), batch(2, [node()]));
    expect(session.status).toBe("failed");
    expect(session.protocolError).toContain("期望 1");
    expect(session.nodeIndex.size).toBe(0);
  });

  it("mutates the normalized Map and advances a revision without cloning the index", () => {
    const prepared = prepareRealScan("starting", ATTEMPT);
    const index = prepared.nodeIndex;
    const first = reduceRealScanEvent(prepared, batch(1, [node()]));
    const second = reduceRealScanEvent(
      first,
      batch(2, [node({ id: "2", parentId: "1", kind: "file" })]),
    );
    expect(first.nodeIndex).toBe(index);
    expect(second.nodeIndex).toBe(index);
    expect(second.nodeRevision).toBe(2);
    expect(second.nodeIndex.size).toBe(2);
  });

  it("exposes a bounded, explicitly temporary discovery preview before directory aggregation", () => {
    const first = reduceRealScanEvent(
      prepareRealScan("starting", ATTEMPT),
      batch(1, [node({ id: "2", parentId: "1", kind: "file", logicalBytes: "4096" })]),
    );
    const preview = first.livePreviewRoot;
    expect(preview).toMatchObject({
      id: "scan-preview:attempt-scan-1",
      name: "正在发现文件",
      logicalSizeExact: "4096",
    });
    expect(preview?.children).toMatchObject([{ id: "2", parentId: preview?.id }]);
    expect(first.projectedRoot).toBeNull();

    const complete = reduceRealScanEvent(
      first,
      batch(2, [node(), node({ id: "3", parentId: "1", kind: "file", logicalBytes: "1" })]),
    );
    const terminalResult = reduceRealScanEvent(complete, terminal(3, { entriesSeen: "3" }));
    expect(terminalResult.projectedRoot?.id).toBe("1");
    expect(terminalResult.projectedRoot?.children?.map((child) => child.id)).toEqual(["2", "3"]);
  });

  it("counts only newly observed non-directory nodes omitted from the bounded preview", () => {
    const files = Array.from({ length: 513 }, (_, index) =>
      node({
        id: String(index + 2),
        parentId: "1",
        kind: "file",
        logicalBytes: "1",
      }),
    );
    const first = reduceRealScanEvent(prepareRealScan("starting", ATTEMPT), batch(1, files));
    expect(first.livePreviewRoot?.children).toHaveLength(512);
    expect(first.livePreviewOmittedCount).toBe(1);

    const repeated = reduceRealScanEvent(first, batch(2, files));
    expect(repeated.livePreviewOmittedCount).toBe(1);
  });

  it("keeps a full discovery preview stable while retaining later scan nodes", () => {
    const files = Array.from({ length: 512 }, (_, index) =>
      node({ id: String(index + 2), parentId: "1", kind: "file", logicalBytes: "1" }),
    );
    const first = reduceRealScanEvent(prepareRealScan("starting", ATTEMPT), batch(1, files));
    const next = reduceRealScanEvent(
      first,
      batch(2, [node({ id: "514", parentId: "1", kind: "file", logicalBytes: "1000" })]),
    );
    expect(next.nodeIndex.has("514")).toBe(true);
    expect(next.livePreviewOmittedCount).toBe(1);
    expect(next.livePreviewRoot).toBe(first.livePreviewRoot);
    expect(next.livePreviewNodeMap).toBe(first.livePreviewNodeMap);
    expect(next.livePreviewRevision).toBe(first.livePreviewRevision);
    const rooted = reduceRealScanEvent(
      next,
      batch(3, [node({ logicalBytes: "1512", fileCount: "513" })]),
    );
    const completed = reduceRealScanEvent(
      rooted,
      terminal(4, { entriesSeen: "514", logicalBytes: "1512" }),
    );
    expect(completed.status).toBe("completed");
    expect(completed.projectedNodeMap?.size).toBe(514);
    expect(completed.projectedNodeMap?.get("514")?.logicalSizeExact).toBe("1000");
  });

  it.skipIf(process.env.SLOTHSPACE_SCAN_BENCHMARK !== "1")(
    "measures scan ingestion with fragmented and full node batches",
    () => {
      for (const batchSize of [10, 256]) {
        for (let sample = 0; sample < 4; sample += 1) {
          let session = prepareRealScan("starting", ATTEMPT);
          let sequence = 0;
          const started = performance.now();
          for (let offset = 0; offset < 100_000; offset += batchSize) {
            const files = Array.from(
              { length: Math.min(batchSize, 100_000 - offset) },
              (_, index) =>
                node({
                  id: String(offset + index + 2),
                  parentId: "1",
                  kind: "file",
                  logicalBytes: "1",
                }),
            );
            session = reduceRealScanEvent(session, batch(++sequence, files));
          }
          expect(session.nodeIndex.size).toBe(100_000);
          expect(session.livePreviewOmittedCount).toBe(100_000 - 512);
          // eslint-disable-next-line no-console -- Explicit opt-in performance measurement.
          console.log(
            JSON.stringify({
              benchmark: "scan-ingestion",
              batchSize,
              sample,
              entries: session.nodeIndex.size,
              elapsedMs: Number((performance.now() - started).toFixed(3)),
            }),
          );
        }
      }
    },
    60_000,
  );

  it("keeps cancel-requested sticky across progress and absorbs a continuous terminal", () => {
    const prepared = reduceRealScanEvent(prepareRealScan("starting", ATTEMPT), batch(1, [node()]));
    expect(
      resolveRealScanCancellation(prepared, {
        accepted: false,
        alreadyTerminal: false,
        terminal: null,
      }),
    ).toBe(prepared);
    const cancelling = requestRealScanCancellation(prepared);
    const progress = reduceRealScanEvent(
      cancelling,
      envelope(2, {
        type: "progress",
        phase: "aggregating",
        entriesSeen: "1",
        directoriesSeen: "1",
        logicalBytesSeen: "12",
        allocatedBytesSeen: "16",
        issueCount: "0",
        currentDisplayPath: null,
        currentPathEscaped: false,
      }),
    );
    expect(progress.status).toBe("cancel-requested");
    expect(progress.resumeStatus).toBe("aggregating");

    const cancelledTerminal = terminal(3, {
      status: "cancelled",
      rootId: null,
      logicalBytes: "12",
      allocatedBytes: "16",
    });
    const response: CancelScanResponse = {
      accepted: false,
      alreadyTerminal: true,
      terminal: cancelledTerminal,
    };
    const cancelled = resolveRealScanCancellation(progress, response);
    expect(cancelled.status).toBe("cancelled");
    expect(reduceRealScanEvent(cancelled, batch(4, []))).toBe(cancelled);
  });

  it("projects a completed result when cancellation IPC wins the terminal race", () => {
    const withRoot = reduceRealScanEvent(prepareRealScan("starting", ATTEMPT), batch(1, [node()]));
    const cancelling = requestRealScanCancellation(withRoot);
    const completedTerminal = terminal(2);
    const recovered = resolveRealScanCancellation(cancelling, {
      accepted: false,
      alreadyTerminal: true,
      terminal: completedTerminal,
    });

    expect(recovered.status).toBe("completed");
    expect(recovered.projectedRoot?.id).toBe("1");
    expect(reduceRealScanEvent(recovered, completedTerminal)).toBe(recovered);
  });

  it("preserves lossless u64 text, Windows metadata, and deep M2 children", () => {
    const maxU64 = "18446744073709551615";
    let session = prepareRealScan("starting", ATTEMPT);
    session = reduceRealScanEvent(
      session,
      batch(1, [
        node({
          logicalBytes: maxU64,
          allocatedBytes: maxU64,
          fileCount: maxU64,
          directoryCount: "2",
        }),
        node({
          id: "2",
          parentId: "1",
          displayName: "folder",
          displayPath: "D:\\fixture\\folder",
          kind: "directory",
        }),
        node({ id: "3", parentId: "2", kind: "file", logicalBytes: "1" }),
        node({
          id: "4",
          parentId: "1",
          displayName: "link",
          displayPath: "D:\\fixture\\\\u{D800}",
          displayPathEscaped: true,
          kind: "link",
          logicalBytes: "4096",
          allocatedBytes: null,
          state: "link-not-followed",
          hardLinkCount: 3,
          reparseTag: 2_684_354_572,
          isSparse: true,
          isCompressed: true,
        }),
      ]),
    );
    session = reduceRealScanEvent(
      session,
      terminal(2, { logicalBytes: maxU64, allocatedBytes: maxU64, entriesSeen: "4" }),
    );
    const root = buildRealScanTree(session);
    expect(root).toBe(session.projectedRoot);
    expect(root?.logicalSizeExact).toBe(maxU64);
    expect(root?.fileCount).toBe(Number.MAX_SAFE_INTEGER);
    expect(root?.children).toHaveLength(2);
    const link = root?.children?.find((child) => child.id === "4");
    expect(link).toMatchObject({
      id: "4",
      displayPathEscaped: true,
      sourceScanState: "link-not-followed",
      scanState: "link-skipped",
      hardLinkCount: 3,
      reparseTag: 2_684_354_572,
      isSparse: true,
      isCompressed: true,
    });
    expect(root?.children?.find((child) => child.id === "2")?.children?.[0]?.id).toBe("3");
  });

  it("builds the complete M2 hierarchy without an omitted top-level aggregate", () => {
    let session = prepareRealScan("starting", ATTEMPT);
    const wideChildCount = 2_050;
    const nodes = [
      node({ directoryCount: String(wideChildCount) }),
      ...Array.from({ length: wideChildCount }, (_, index) =>
        node({
          id: String(index + 2),
          parentId: "1",
          displayName: `item-${index}`,
          kind: "file",
          logicalBytes: "1",
          allocatedBytes: "1",
          fileCount: "1",
        }),
      ),
    ];
    let sequence = 1;
    for (let offset = 0; offset < nodes.length; offset += 256) {
      session = reduceRealScanEvent(session, batch(sequence, nodes.slice(offset, offset + 256)));
      sequence += 1;
    }
    session = reduceRealScanEvent(
      session,
      terminal(sequence, { entriesSeen: String(nodes.length), logicalBytes: "2050" }),
    );
    expect(session.status).toBe("completed");
    expect(session.projectedRoot?.children).toHaveLength(wideChildCount);
    expect(session.projectedRoot?.children?.every((child) => child.kind !== "aggregate")).toBe(
      true,
    );
    expect(session.nodeIndex.size).toBe(nodes.length);
  });

  it.each([
    {
      name: "duplicate ids",
      nodes: [node(), node({ displayName: "duplicate" })],
      expected: "重复节点",
    },
    {
      name: "missing parents",
      nodes: [node(), node({ id: "2", parentId: "99", kind: "file" })],
      expected: "父节点缺失",
    },
    {
      name: "multiple roots",
      nodes: [node(), node({ id: "2", parentId: null })],
      expected: "只能包含一个根节点",
    },
    {
      name: "parent cycles",
      nodes: [node(), node({ id: "2", parentId: "3" }), node({ id: "3", parentId: "2" })],
      expected: "父子循环",
    },
  ])("rejects $name before exposing a projection", ({ nodes, expected }) => {
    const withNodes = reduceRealScanEvent(prepareRealScan("starting", ATTEMPT), batch(1, nodes));
    const complete = reduceRealScanEvent(withNodes, terminal(2));
    expect(complete.status).toBe("failed");
    expect(complete.protocolError).toContain(expected);
    expect(complete.projectedRoot).toBeNull();
  });

  it("recovers a continuous terminal from status IPC and gives an unchanged gap one poll grace", () => {
    const withRoot = reduceRealScanEvent(prepareRealScan("starting", ATTEMPT), batch(1, [node()]));
    const continuousTerminal = terminal(2);
    const recovered = reconcileRealScanStatus(
      withRoot,
      ATTEMPT,
      statusWithTerminal(continuousTerminal),
    );
    expect(recovered.status).toBe("completed");
    expect(recovered.projectedRoot?.id).toBe("1");
    expect(reduceRealScanEvent(recovered, continuousTerminal)).toBe(recovered);

    const gappedTerminal = terminal(3);
    const firstObservation = reconcileRealScanStatus(
      withRoot,
      ATTEMPT,
      statusWithTerminal(gappedTerminal),
    );
    expect(firstObservation.status).not.toBe("failed");
    expect(firstObservation.pendingTerminal).toBe(gappedTerminal);

    const caughtUp = reduceRealScanEvent(
      firstObservation,
      envelope(2, { type: "node-batch", nodes: [] }),
    );
    expect(caughtUp.status).toBe("completed");

    const secondObservation = reconcileRealScanStatus(
      firstObservation,
      ATTEMPT,
      statusWithTerminal(gappedTerminal),
    );
    expect(secondObservation.status).not.toBe("failed");
    const thirdObservation = reconcileRealScanStatus(
      secondObservation,
      ATTEMPT,
      statusWithTerminal(gappedTerminal),
    );
    expect(thirdObservation.status).toBe("failed");
    expect(thirdObservation.protocolError).toContain("缺少事件");
  });

  it("clears preview buffer on indexed terminal and hydrates scopes lazily with remainder", () => {
    let session = prepareRealScan("starting", ATTEMPT);
    session = reduceRealScanEvent(
      session,
      batch(1, [node({ id: "2", parentId: "1", kind: "file", logicalBytes: "4096" })]),
    );
    expect(session.nodeIndex.size).toBe(1);

    session = reduceRealScanEvent(
      session,
      terminal(2, {
        treeMode: "indexed",
        entriesSeen: "50000",
        directoriesSeen: "100",
        logicalBytes: "999999",
      }),
    );
    expect(session.status).toBe("completed");
    expect(session.treeMode).toBe("indexed");
    expect(session.nodeIndex.size).toBe(0);
    expect(session.projectedRoot).toBeNull();

    const rootDto = node({
      id: "1",
      logicalBytes: "999999",
      fileCount: "49900",
      directoryCount: "99",
    });
    const subDto = node({
      id: "2",
      parentId: "1",
      displayName: "games",
      displayPath: "D:\\fixture\\games",
      kind: "directory",
      logicalBytes: "600000",
      fileCount: "10",
    });
    const childDto = node({
      id: "3",
      parentId: "2",
      displayName: "pak.bin",
      displayPath: "D:\\fixture\\games\\pak.bin",
      kind: "file",
      logicalBytes: "500000",
      fileCount: "1",
    });
    const hydrated = mergeIndexedScanScope(
      session,
      {
        taskId: TASK,
        nodeId: "1",
        ancestors: [rootDto],
        children: [subDto],
        offset: 0,
        totalChildren: 2000,
        totalMatchingChildren: 2000,
        hasMore: true,
        remainder: {
          itemCount: 1999,
          logicalBytes: "399999",
          allocatedBytes: "399999",
          fileCount: "1999",
          directoryCount: "0",
        },
        nestedChildren: [{ parentId: "2", children: [childDto], totalChildren: 10 }],
      },
      "size-desc:logical:all:all",
      false,
    );
    expect(hydrated.projectedRoot?.id).toBe("1");
    expect(hydrated.projectedRoot?.totalChildrenCount).toBe(2000);
    expect(hydrated.projectedRoot?.childrenLoaded).toBe(true);
    expect(hydrated.projectedNodeMap?.get("2")?.children?.[0]?.id).toBe("3");
    expect(hydrated.projectedNodeMap?.get("2")?.childrenLoaded).toBe(false);
    expect(hydrated.indexedScopeMeta.get("1")?.remainder?.itemCount).toBe(1999);

    // 校验错误根节点时按失败关闭。
    const badRoot = mergeIndexedScanScope(
      hydrated,
      {
        taskId: TASK,
        nodeId: "99",
        ancestors: [node({ id: "99" })],
        children: [],
        offset: 0,
        totalChildren: 0,
        totalMatchingChildren: 0,
        hasMore: false,
        remainder: null,
        nestedChildren: [],
      },
      "size-desc:logical:all:all",
      false,
    );
    expect(badRoot.status).toBe("failed");

    // 缓存搜索结果节点便于选中展示。
    const withSearch = cacheIndexedSearchNodes(hydrated, [
      {
        ...hydrated.projectedNodeMap!.get("3")!,
        id: "999",
      },
    ]);
    expect(withSearch.indexedSearchNodes.has("999")).toBe(true);
  });
});
