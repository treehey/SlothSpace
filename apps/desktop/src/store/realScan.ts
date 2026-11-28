import type {
  CancelScanResponse,
  FileNode,
  RealScanEventEnvelope,
  RealScanIssueDto,
  RealScanNodeDto,
  RealScanPhase,
  RealScanTreeMode,
  ScanRuntimeMetricsDto,
  ScanScopeRemainderDto,
  ScanScopeResponse,
  ScanStatusResponse,
} from "@slothspace/shared-types";

export type RealScanStatus =
  | "idle"
  | "picking"
  | "starting"
  | "preparing"
  | "enumerating"
  | "aggregating"
  | "completed"
  | "partial"
  | "cancel-requested"
  | "cancelled"
  | "failed";

type ResumableRealScanStatus = "picking" | "starting" | RealScanPhase;

export interface IndexedScopeMeta {
  totalMatchingChildren: number;
  hasMore: boolean;
  remainder: ScanScopeRemainderDto | null;
  queryKey: string;
}

export interface RealScanSession {
  status: RealScanStatus;
  treeMode: RealScanTreeMode;
  attemptId: string | null;
  taskId: string | null;
  rootLabel: string | null;
  rootLabelEscaped: boolean;
  rootId: string | null;
  lastSequence: number;
  /**
   * Normalized scan storage. Batches mutate this Map in place and bump nodeRevision,
   * avoiding an O(total nodes) object spread for every event.
   */
  nodeIndex: Map<string, RealScanNodeDto>;
  nodeRevision: number;
  /** 仅在有界发现预览实际变更时递增，避免预览满额后每次批次触发 Worker 重复索引与布局。 */
  livePreviewRevision: number;
  /** 仅在完整投影树（或按需拉取的索引子树）实际变更时递增。 */
  treeRevision: number;
  duplicateNodeIds: Set<string>;
  /** Bounded, explicitly incomplete file preview exposed before directory aggregation. */
  livePreviewRoot: FileNode | null;
  livePreviewOmittedCount: number;
  /**
   * O(1) lookup index for livePreviewRoot children.
   * Kept in sync with livePreviewRoot; null before first preview and after terminal arrives.
   */
  livePreviewNodeMap: ReadonlyMap<string, FileNode> | null;
  projectedRoot: FileNode | null;
  /**
   * O(1) lookup index for the projected/hydrated FileNode tree.
   */
  projectedNodeMap: ReadonlyMap<string, FileNode> | null;
  /** Rust 索引模式下各已加载目录的筛选/分页/省略项汇总元信息。 */
  indexedScopeMeta: ReadonlyMap<string, IndexedScopeMeta>;
  /** Rust 索引模式下最近一次搜索命中的节点缓存，便于点击结果时立即可见详情。 */
  indexedSearchNodes: ReadonlyMap<string, FileNode>;
  issues: RealScanIssueDto[];
  entriesSeen: string;
  directoriesSeen: string;
  logicalBytesSeen: string;
  allocatedBytesSeen: string | null;
  issueCount: string;
  lingeringWorkers: string;
  runtime: ScanRuntimeMetricsDto | null;
  currentDisplayPath: string | null;
  currentPathEscaped: boolean;
  elapsedMs: number | null;
  message: string | null;
  protocolError: string | null;
  resumeStatus: ResumableRealScanStatus | null;
  /** A terminal observed through command/status IPC before preceding events arrive. */
  pendingTerminal: RealScanEventEnvelope | null;
  pendingTerminalObservedAfterSequence: number | null;
  pendingTerminalGapObservations: number;
}

const MAX_RETAINED_ISSUES = 2_000;

export const isRealScanTerminalStatus = (status: RealScanStatus): boolean =>
  status === "completed" || status === "partial" || status === "cancelled" || status === "failed";

const isActiveStatus = (status: RealScanStatus): boolean =>
  status !== "idle" && !isRealScanTerminalStatus(status);

const isResumableStatus = (status: RealScanStatus): status is ResumableRealScanStatus =>
  status === "picking" ||
  status === "starting" ||
  status === "preparing" ||
  status === "enumerating" ||
  status === "aggregating";

export const emptyRealScanSession = (): RealScanSession => ({
  status: "idle",
  treeMode: "streamed",
  attemptId: null,
  taskId: null,
  rootLabel: null,
  rootLabelEscaped: false,
  rootId: null,
  lastSequence: 0,
  nodeIndex: new Map(),
  nodeRevision: 0,
  livePreviewRevision: 0,
  treeRevision: 0,
  duplicateNodeIds: new Set(),
  livePreviewRoot: null,
  livePreviewOmittedCount: 0,
  livePreviewNodeMap: null,
  projectedRoot: null,
  projectedNodeMap: null,
  indexedScopeMeta: new Map(),
  indexedSearchNodes: new Map(),
  issues: [],
  entriesSeen: "0",
  directoriesSeen: "0",
  logicalBytesSeen: "0",
  allocatedBytesSeen: "0",
  issueCount: "0",
  lingeringWorkers: "0",
  runtime: null,
  currentDisplayPath: null,
  currentPathEscaped: false,
  elapsedMs: null,
  message: null,
  protocolError: null,
  resumeStatus: null,
  pendingTerminal: null,
  pendingTerminalObservedAfterSequence: null,
  pendingTerminalGapObservations: 0,
});

export const prepareRealScan = (
  status: "picking" | "starting",
  attemptId: string,
): RealScanSession => ({
  ...emptyRealScanSession(),
  status,
  attemptId,
  resumeStatus: status,
});

const failProtocol = (session: RealScanSession, message: string): RealScanSession => ({
  ...session,
  status: "failed",
  currentDisplayPath: null,
  currentPathEscaped: false,
  message: null,
  protocolError: message,
  pendingTerminal: null,
  pendingTerminalObservedAfterSequence: null,
  pendingTerminalGapObservations: 0,
});

export const failRealScanProtocol = (
  session: RealScanSession,
  message: string,
): RealScanSession => {
  if (session.status === "idle" || isRealScanTerminalStatus(session.status)) return session;
  return failProtocol(session, message);
};

export const bindRealScanTask = (
  session: RealScanSession,
  attemptId: string,
  taskId: string,
  rootLabel: string,
  rootLabelEscaped: boolean,
): RealScanSession => {
  if (session.status === "idle" || session.status === "failed" || session.attemptId !== attemptId)
    return session;
  if (session.taskId !== null && session.taskId !== taskId) {
    return failProtocol(session, "扫描启动响应与已收到的事件任务不一致。");
  }
  const next = { ...session, taskId, rootLabel, rootLabelEscaped };
  return next.livePreviewRoot
    ? {
        ...next,
        livePreviewRoot: {
          ...next.livePreviewRoot,
          path: rootLabel,
          displayPathEscaped: rootLabelEscaped,
        },
      }
    : next;
};

const decimalToLayoutNumber = (value: string): number => {
  const number = Number(value);
  return Number.isFinite(number) ? number : Number.MAX_VALUE;
};

const decimalToSafeCount = (value: string): number =>
  Math.min(decimalToLayoutNumber(value), Number.MAX_SAFE_INTEGER);

const modifiedAt = (value: string | null): string | null => {
  if (value === null) return null;
  const milliseconds = decimalToLayoutNumber(value);
  if (milliseconds > 8_640_000_000_000_000) return null;
  const date = new Date(milliseconds);
  return Number.isNaN(date.valueOf()) ? null : date.toISOString();
};

export const scanNodeDtoToFileNode = (node: RealScanNodeDto): FileNode => ({
  id: node.id,
  parentId: node.parentId,
  name: node.displayName,
  path: node.displayPath,
  displayPathEscaped: node.displayPathEscaped,
  sourceScanState: node.state,
  kind: node.kind,
  logicalSize: decimalToLayoutNumber(node.logicalBytes),
  logicalSizeExact: node.logicalBytes,
  allocatedSize: node.allocatedBytes === null ? null : decimalToLayoutNumber(node.allocatedBytes),
  allocatedSizeExact: node.allocatedBytes,
  fileCount: decimalToSafeCount(node.fileCount),
  directoryCount: decimalToSafeCount(node.directoryCount),
  modifiedAt: modifiedAt(node.modifiedAtMs),
  extension: node.extension ?? undefined,
  category: "unknown",
  risk: "high",
  scanState:
    node.state === "link-not-followed"
      ? "link-skipped"
      : node.state === "complete"
        ? "complete"
        : "unavailable",
  hardLinkCount: node.hardLinkCount ?? undefined,
  reparseTag: node.reparseTag ?? undefined,
  isSparse: node.isSparse,
  isCompressed: node.isCompressed,
});

const toFileNode = scanNodeDtoToFileNode;

const compareProjectionNodes = (left: RealScanNodeDto, right: RealScanNodeDto): number => {
  const sizeOrder = BigInt(right.logicalBytes) - BigInt(left.logicalBytes);
  if (sizeOrder !== 0n) return sizeOrder > 0n ? 1 : -1;
  const nameOrder = left.displayName.localeCompare(right.displayName, undefined, {
    sensitivity: "base",
  });
  return nameOrder === 0 ? left.id.localeCompare(right.id) : nameOrder;
};

const MAX_LIVE_PREVIEW_NODES = 512;

const previewRootId = (session: RealScanSession) =>
  `scan-preview:${session.attemptId ?? "pending"}`;

const previewSummary = (children: FileNode[]) => {
  const logical = children.reduce(
    (total, child) => total + BigInt(child.logicalSizeExact ?? "0"),
    0n,
  );
  const allocatedKnown = children.every((child) => child.allocatedSizeExact !== null);
  const allocated = allocatedKnown
    ? children.reduce((total, child) => total + BigInt(child.allocatedSizeExact ?? "0"), 0n)
    : null;
  return {
    logicalSize: decimalToLayoutNumber(logical.toString()),
    logicalSizeExact: logical.toString(),
    allocatedSize: allocated === null ? null : decimalToLayoutNumber(allocated.toString()),
    allocatedSizeExact: allocated?.toString() ?? null,
  };
};

/**
 * Files arrive during enumeration, while final directory nodes only arrive after
 * aggregation. This shows a bounded flat discovery preview without fabricating
 * a directory hierarchy or claiming that the scan is complete.
 */
const updateLivePreview = (
  session: RealScanSession,
  acceptedNodes: RealScanNodeDto[],
): RealScanSession => {
  const existing = session.livePreviewRoot?.children ?? [];
  // The discovery preview is intentionally the first bounded set of files, not a live
  // top-N ranking. Once full, later batches only change the omitted count; keeping its
  // identity stable avoids sorting/reindexing and relaying identical geometry to the worker.
  if (existing.length >= MAX_LIVE_PREVIEW_NODES) {
    const omitted = acceptedNodes.reduce(
      (count, node) => count + Number(node.kind !== "directory"),
      0,
    );
    return omitted === 0
      ? session
      : { ...session, livePreviewOmittedCount: session.livePreviewOmittedCount + omitted };
  }
  const ids = new Set(existing.map((node) => node.id));
  const previewId = previewRootId(session);
  const additions: FileNode[] = [];
  let omitted = session.livePreviewOmittedCount;
  for (const node of acceptedNodes) {
    if (node.kind === "directory" || ids.has(node.id)) {
      continue;
    }
    if (existing.length + additions.length >= MAX_LIVE_PREVIEW_NODES) {
      omitted += 1;
      continue;
    }
    additions.push({ ...toFileNode(node), parentId: previewId });
    ids.add(node.id);
  }
  if (additions.length === 0) return session;
  const children = [...existing, ...additions].sort((left, right) => {
    const difference = BigInt(right.logicalSizeExact ?? "0") - BigInt(left.logicalSizeExact ?? "0");
    return difference === 0n ? left.id.localeCompare(right.id) : difference > 0n ? 1 : -1;
  });
  const summary = previewSummary(children);
  const livePreviewRoot: FileNode = {
    id: previewId,
    parentId: null,
    name: "正在发现文件",
    path: session.rootLabel ?? "",
    displayPathEscaped: session.rootLabelEscaped,
    kind: "directory",
    ...summary,
    fileCount: children.reduce((count, child) => count + child.fileCount, 0),
    directoryCount: 0,
    modifiedAt: null,
    category: "unknown",
    risk: "high",
    scanState: "unavailable",
    children,
  };
  // 构建预览节点 Map（根 + 子节点），使 realScanStoreUpdate 可 O(1) 查找
  const livePreviewNodeMap = new Map<string, FileNode>();
  livePreviewNodeMap.set(livePreviewRoot.id, livePreviewRoot);
  for (const child of children) {
    livePreviewNodeMap.set(child.id, child);
  }
  return {
    ...session,
    livePreviewRoot,
    livePreviewOmittedCount: omitted,
    livePreviewNodeMap,
    livePreviewRevision: session.livePreviewRevision + 1,
  };
};

const validateAndProject = (
  session: RealScanSession,
  terminal: Extract<RealScanEventEnvelope["event"], { type: "terminal" }>,
): { root: FileNode; nodeMap: Map<string, FileNode> } | { error: string } => {
  if (session.duplicateNodeIds.size > 0) {
    return { error: "扫描结果包含重复节点标识，已停止展示以避免错误聚合。" };
  }

  const roots: RealScanNodeDto[] = [];
  for (const node of session.nodeIndex.values()) {
    if (node.parentId === null) roots.push(node);
    else if (!session.nodeIndex.has(node.parentId)) {
      return { error: `扫描结果节点 ${node.id} 的父节点缺失，已停止展示。` };
    } else if (session.nodeIndex.get(node.parentId)!.kind !== "directory") {
      return { error: `扫描结果节点 ${node.id} 的父节点不是目录，已停止展示。` };
    }
  }
  if (roots.length !== 1) {
    return { error: `扫描结果必须且只能包含一个根节点；当前为 ${roots.length} 个。` };
  }
  const root = roots[0]!;
  if (terminal.rootId === null || root.id !== terminal.rootId) {
    return { error: "扫描终态声明的根节点与节点数据不一致。" };
  }
  if (root.kind !== "directory") {
    return { error: "扫描根节点不是目录，已停止展示。" };
  }

  // Every node has at most one parent. A three-colour iterative walk proves that
  // all parent chains terminate instead of looping, without recursion depth risk.
  const colours = new Map<string, 1 | 2>();
  for (const startId of session.nodeIndex.keys()) {
    if (colours.get(startId) === 2) continue;
    const trail: string[] = [];
    let currentId: string | null = startId;
    while (currentId !== null) {
      const colour = colours.get(currentId);
      if (colour === 1) return { error: "扫描结果包含父子循环，已停止展示。" };
      if (colour === 2) break;
      colours.set(currentId, 1);
      trail.push(currentId);
      currentId = session.nodeIndex.get(currentId)!.parentId;
    }
    for (const id of trail) colours.set(id, 2);
  }

  // M2 builds one complete hierarchy after terminal validation. The normalized DTO Map remains
  // the source of truth; this projection is created once per terminal instead of on every batch.
  const projectedById = new Map<string, FileNode>();
  for (const node of session.nodeIndex.values()) {
    projectedById.set(node.id, {
      ...toFileNode(node),
      children: node.kind === "directory" ? [] : undefined,
    });
  }
  for (const node of session.nodeIndex.values()) {
    if (node.parentId === null) continue;
    projectedById.get(node.parentId)!.children!.push(projectedById.get(node.id)!);
  }
  for (const node of session.nodeIndex.values()) {
    if (node.kind !== "directory") continue;
    const projected = projectedById.get(node.id)!;
    projected.children!.sort((left, right) => {
      const leftSource = session.nodeIndex.get(left.id)!;
      const rightSource = session.nodeIndex.get(right.id)!;
      return compareProjectionNodes(leftSource, rightSource);
    });
  }
  // projectedById 已是完整的 FileNode Map，直接复用作为 O(1) 查找索引
  return { root: projectedById.get(root.id)!, nodeMap: projectedById };
};

const applyContinuousTerminal = (
  session: RealScanSession,
  envelope: RealScanEventEnvelope,
): RealScanSession => {
  const terminal = envelope.event;
  if (terminal.type !== "terminal") return session;
  const base: RealScanSession = {
    ...session,
    taskId: session.taskId ?? envelope.taskId,
    lastSequence: envelope.sequence,
    status: terminal.status,
    treeMode: terminal.treeMode,
    rootId: terminal.rootId,
    entriesSeen: terminal.entriesSeen,
    directoriesSeen: terminal.directoriesSeen,
    logicalBytesSeen: terminal.logicalBytes,
    allocatedBytesSeen: terminal.allocatedBytes,
    issueCount: terminal.issueCount,
    lingeringWorkers: terminal.lingeringWorkers,
    runtime: terminal.runtime,
    currentDisplayPath: null,
    currentPathEscaped: false,
    elapsedMs: terminal.elapsedMs,
    message: terminal.message,
    pendingTerminal: null,
    pendingTerminalObservedAfterSequence: null,
    pendingTerminalGapObservations: 0,
  };
  if (terminal.status !== "completed" && terminal.status !== "partial") {
    base.nodeIndex.clear();
    return base;
  }
  if (terminal.treeMode === "indexed") {
    if (terminal.rootId === null) {
      return failProtocol(base, "扫描终态缺少根节点标识，无法加载索引目录树。");
    }
    // 索引模式下释放预览节点 Map，后续目录视图由 Rust 按需分页提供，保持渲染内存常驻有界。
    base.nodeIndex.clear();
    return {
      ...base,
      projectedRoot: null,
      projectedNodeMap: null,
      indexedScopeMeta: new Map(),
      indexedSearchNodes: new Map(),
      livePreviewNodeMap: null,
    };
  }
  const projection = validateAndProject(base, terminal);
  if ("error" in projection) return failProtocol(base, projection.error);
  return {
    ...base,
    projectedRoot: projection.root,
    projectedNodeMap: projection.nodeMap,
    treeRevision: base.treeRevision + 1,
    // 终态到达后，实时预览 Map 不再需要，释放内存
    livePreviewNodeMap: null,
  };
};

const applyPendingTerminalIfContinuous = (session: RealScanSession): RealScanSession => {
  const pending = session.pendingTerminal;
  if (!pending || pending.sequence !== session.lastSequence + 1) return session;
  return applyContinuousTerminal(session, pending);
};

/** Apply one validated event while rejecting idle, stale, foreign, terminal-late, or gapped data. */
export const reduceRealScanEvent = (
  session: RealScanSession,
  envelope: RealScanEventEnvelope,
): RealScanSession => {
  if (!isActiveStatus(session.status)) return session;
  if (session.attemptId === null || envelope.attemptId !== session.attemptId) return session;
  if (session.taskId !== null && envelope.taskId !== session.taskId) return session;
  if (envelope.sequence <= session.lastSequence) return session;
  if (envelope.sequence !== session.lastSequence + 1) {
    return failProtocol(
      session,
      `扫描事件序列不连续：期望 ${session.lastSequence + 1}，收到 ${envelope.sequence}。`,
    );
  }

  const base: RealScanSession = {
    ...session,
    taskId: session.taskId ?? envelope.taskId,
    lastSequence: envelope.sequence,
    // Receiving a missing event makes an earlier status-IPC gap observation stale.
    pendingTerminalObservedAfterSequence: null,
    pendingTerminalGapObservations: 0,
  };
  const event = envelope.event;
  let next: RealScanSession;
  switch (event.type) {
    case "progress": {
      let livePreviewOmittedCount = session.livePreviewOmittedCount;
      const previewCount = session.livePreviewRoot?.children?.length ?? 0;
      if (previewCount >= MAX_LIVE_PREVIEW_NODES) {
        const observedNonDirs = BigInt(event.entriesSeen) - BigInt(event.directoriesSeen);
        const estimated =
          observedNonDirs > BigInt(previewCount)
            ? Number(
                observedNonDirs - BigInt(previewCount) > BigInt(Number.MAX_SAFE_INTEGER)
                  ? BigInt(Number.MAX_SAFE_INTEGER)
                  : observedNonDirs - BigInt(previewCount),
              )
            : 0;
        if (estimated > livePreviewOmittedCount) {
          livePreviewOmittedCount = estimated;
        }
      }
      next = {
        ...base,
        status: session.status === "cancel-requested" ? "cancel-requested" : event.phase,
        resumeStatus: event.phase,
        entriesSeen: event.entriesSeen,
        directoriesSeen: event.directoriesSeen,
        logicalBytesSeen: event.logicalBytesSeen,
        allocatedBytesSeen: event.allocatedBytesSeen,
        issueCount: event.issueCount,
        currentDisplayPath: event.currentDisplayPath,
        currentPathEscaped: event.currentPathEscaped,
        livePreviewOmittedCount,
        message: null,
      };
      break;
    }
    case "node-batch": {
      let mutated = false;
      const acceptedNodes: RealScanNodeDto[] = [];
      for (const node of event.nodes) {
        if (session.nodeIndex.has(node.id)) {
          session.duplicateNodeIds.add(node.id);
          mutated = true;
          continue;
        }
        session.nodeIndex.set(node.id, node);
        acceptedNodes.push(node);
        mutated = true;
      }
      next = mutated
        ? updateLivePreview({ ...base, nodeRevision: session.nodeRevision + 1 }, acceptedNodes)
        : base;
      break;
    }
    case "issue-batch":
      next = {
        ...base,
        issues: [...session.issues, ...event.issues].slice(0, MAX_RETAINED_ISSUES),
      };
      break;
    case "terminal":
      return applyContinuousTerminal(base, envelope);
  }
  return applyPendingTerminalIfContinuous(next);
};

const observeOutOfBandTerminal = (
  session: RealScanSession,
  envelope: RealScanEventEnvelope,
): RealScanSession => {
  if (!isActiveStatus(session.status)) return session;
  if (
    session.attemptId === null ||
    envelope.attemptId !== session.attemptId ||
    envelope.event.type !== "terminal"
  )
    return session;
  if (session.taskId !== null && envelope.taskId !== session.taskId) return session;
  if (envelope.sequence === session.lastSequence + 1) {
    return applyContinuousTerminal(session, envelope);
  }
  if (envelope.sequence <= session.lastSequence) {
    return failProtocol(session, "扫描终态序列早于已接收事件，已停止展示。");
  }

  const sameUnchangedGap =
    session.pendingTerminal?.attemptId === envelope.attemptId &&
    session.pendingTerminal.taskId === envelope.taskId &&
    session.pendingTerminal.sequence === envelope.sequence &&
    session.pendingTerminalObservedAfterSequence === session.lastSequence;
  const observations = sameUnchangedGap ? session.pendingTerminalGapObservations + 1 : 1;
  if (observations >= 3) {
    return failProtocol(
      session,
      `扫描终态前缺少事件：本地停在 ${session.lastSequence}，终态为 ${envelope.sequence}。`,
    );
  }
  return {
    ...session,
    taskId: session.taskId ?? envelope.taskId,
    pendingTerminal: envelope,
    pendingTerminalObservedAfterSequence: session.lastSequence,
    pendingTerminalGapObservations: observations,
  };
};

export const requestRealScanCancellation = (session: RealScanSession): RealScanSession => {
  if (!isResumableStatus(session.status) || !session.taskId) return session;
  return {
    ...session,
    status: "cancel-requested",
    resumeStatus: session.status,
    message: null,
  };
};

export const resolveRealScanCancellation = (
  session: RealScanSession,
  response: CancelScanResponse,
): RealScanSession => {
  // A response without a terminal envelope has no correlation fields of its own.
  // Only the attempt that is still visibly waiting for cancellation may consume it.
  if (session.status !== "cancel-requested") return session;
  if (response.terminal) return observeOutOfBandTerminal(session, response.terminal);
  if (response.accepted || response.alreadyTerminal) return session;
  return {
    ...session,
    status: session.resumeStatus ?? "enumerating",
    message: "扫描器未接受取消请求，扫描仍在继续。",
  };
};

export const reportRealScanCancellationFailure = (
  session: RealScanSession,
  message: string,
): RealScanSession => {
  if (session.status !== "cancel-requested") return session;
  return {
    ...session,
    status: session.resumeStatus ?? "enumerating",
    message: `${message} 扫描仍在继续。`,
  };
};

export const reconcileRealScanStatus = (
  session: RealScanSession,
  attemptId: string,
  response: ScanStatusResponse,
): RealScanSession => {
  if (!isActiveStatus(session.status) || session.attemptId !== attemptId) return session;
  if (response.taskId && session.taskId && response.taskId !== session.taskId) {
    return failProtocol(session, "扫描状态响应指向了其他任务，已停止展示。");
  }
  const next =
    response.taskId && !session.taskId ? { ...session, taskId: response.taskId } : session;
  if (response.terminal) return observeOutOfBandTerminal(next, response.terminal);
  if (!response.active) {
    return failProtocol(next, "扫描任务已结束，但状态响应没有可验证的终态。");
  }
  return next;
};

export const reportRealScanStatusFailure = (
  session: RealScanSession,
  attemptId: string,
  message: string,
): RealScanSession => {
  if (!isActiveStatus(session.status) || session.attemptId !== attemptId) return session;
  return { ...session, message: `${message} 事件通道仍在监听。` };
};

/** 将 Rust 侧按需返回的目录分页与次级预览合并进前端轻量投影树。 */
export const mergeIndexedScanScope = (
  session: RealScanSession,
  scope: ScanScopeResponse,
  queryKey: string,
  append: boolean,
): RealScanSession => {
  if (
    session.treeMode !== "indexed" ||
    session.taskId !== scope.taskId ||
    (session.status !== "completed" && session.status !== "partial") ||
    scope.ancestors.length === 0
  ) {
    return session;
  }

  const rootDto = scope.ancestors[0]!;
  if (session.rootId !== null && rootDto.id !== session.rootId) {
    return failProtocol(session, "扫描目录视图返回的根节点与终态不一致。");
  }

  const nodeMap = new Map<string, FileNode>(session.projectedNodeMap ?? []);

  const upsert = (dto: RealScanNodeDto): FileNode => {
    const existing = nodeMap.get(dto.id);
    const fresh = toFileNode(dto);
    const merged: FileNode =
      dto.kind === "directory"
        ? {
            ...fresh,
            children: existing?.children ? [...existing.children] : [],
            childrenLoaded: existing?.childrenLoaded ?? false,
            totalChildrenCount: existing?.totalChildrenCount,
          }
        : fresh;
    nodeMap.set(dto.id, merged);
    return merged;
  };

  // 1. 合并祖先链，确保即使直接跳转到深层搜索结果也能完整显示面包屑与左侧树路径。
  const ancestorNodes = scope.ancestors.map((dto) => upsert(dto));
  for (let index = 0; index < ancestorNodes.length - 1; index += 1) {
    const parent = ancestorNodes[index]!;
    const child = ancestorNodes[index + 1]!;
    const currentChildren = parent.children ?? [];
    const existingIndex = currentChildren.findIndex((item) => item.id === child.id);
    if (existingIndex === -1) {
      parent.children = [...currentChildren, child];
    } else {
      const updated = [...currentChildren];
      updated[existingIndex] = child;
      parent.children = updated;
    }
  }

  // 2. 合并目标目录的直接子项（首页替换或分页追加）。
  const targetNode = nodeMap.get(scope.nodeId);
  if (!targetNode) return session;
  const incomingChildren = scope.children.map((dto) => upsert(dto));
  if (append && scope.offset > 0 && targetNode.children?.length) {
    const seen = new Set(targetNode.children.map((item) => item.id));
    const combined = [...targetNode.children];
    for (const child of incomingChildren) {
      if (!seen.has(child.id)) {
        combined.push(child);
        seen.add(child.id);
      }
    }
    targetNode.children = combined;
  } else {
    targetNode.children = incomingChildren;
  }
  targetNode.totalChildrenCount = scope.totalChildren;
  targetNode.childrenLoaded = true;

  // 3. 合并次级嵌套预览（供 Treemap 块内展示，不覆盖已完整加载的子目录）。
  for (const nested of scope.nestedChildren) {
    const dir = nodeMap.get(nested.parentId);
    if (!dir || dir.kind !== "directory") continue;
    dir.totalChildrenCount = nested.totalChildren;
    if (!dir.childrenLoaded) {
      dir.children = nested.children.map((dto) => upsert(dto));
    }
  }

  // 4. 沿祖先链自底向上重建浅拷贝引用，确保 React 依赖 focus/root 的组件准确刷新。
  for (let index = ancestorNodes.length - 1; index >= 0; index -= 1) {
    const current = nodeMap.get(ancestorNodes[index]!.id)!;
    const cloned: FileNode = current.children
      ? {
          ...current,
          children: current.children.map((child) => nodeMap.get(child.id) ?? child),
        }
      : { ...current };
    nodeMap.set(cloned.id, cloned);
    if (index > 0) {
      const parent = nodeMap.get(ancestorNodes[index - 1]!.id)!;
      if (parent.children) {
        parent.children = parent.children.map((child) =>
          child.id === cloned.id ? cloned : (nodeMap.get(child.id) ?? child),
        );
      }
    }
  }

  const nextScopeMeta = new Map(session.indexedScopeMeta);
  const existingMeta = nextScopeMeta.get(scope.nodeId);
  nextScopeMeta.set(scope.nodeId, {
    totalMatchingChildren: scope.totalMatchingChildren,
    hasMore: scope.hasMore,
    remainder:
      append && scope.offset > 0 ? (existingMeta?.remainder ?? scope.remainder) : scope.remainder,
    queryKey,
  });

  const projectedRoot = nodeMap.get(rootDto.id)!;
  return {
    ...session,
    projectedRoot,
    projectedNodeMap: nodeMap,
    indexedScopeMeta: nextScopeMeta,
    treeRevision: session.treeRevision + 1,
    livePreviewNodeMap: null,
  };
};

/** 缓存最近一次 Rust 索引搜索命中的节点，使选中深层搜索结果时详情面板立即可用。 */
export const cacheIndexedSearchNodes = (
  session: RealScanSession,
  nodes: readonly FileNode[],
): RealScanSession => {
  if (session.treeMode !== "indexed") return session;
  const next = new Map<string, FileNode>();
  for (const node of nodes) next.set(node.id, node);
  return { ...session, indexedSearchNodes: next };
};

/** Return the once-validated complete M2 hierarchy. No hierarchy is rebuilt here. */
export const buildRealScanTree = (session: RealScanSession): FileNode | null =>
  session.projectedRoot;
