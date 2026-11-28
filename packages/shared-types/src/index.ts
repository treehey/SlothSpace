export type NodeKind = "directory" | "file" | "aggregate" | "link" | "unavailable";

export type ContentCategory =
  "application" | "cache" | "user-data" | "system" | "ordinary" | "unknown";

export type RiskLevel = "blocked" | "high" | "medium" | "low";

export type ViewMode = "type" | "age" | "owner";

export interface FileNode {
  id: string;
  parentId: string | null;
  name: string;
  path: string;
  kind: NodeKind;
  logicalSize: number;
  /** Lossless source value for real scans; synthetic nodes may omit it. */
  logicalSizeExact?: DecimalString | undefined;
  allocatedSize: number | null;
  /** Lossless source value for real scans; synthetic nodes may omit it. */
  allocatedSizeExact?: DecimalString | null | undefined;
  /** True when the Windows display path contains explicit escaped UTF-16 units. */
  displayPathEscaped?: boolean | undefined;
  /** Original read-only scan state retained for truthful M1 explanations. */
  sourceScanState?: RealScanNodeState | undefined;
  hardLinkCount?: number | undefined;
  reparseTag?: number | undefined;
  isSparse?: boolean | undefined;
  isCompressed?: boolean | undefined;
  fileCount: number;
  directoryCount: number;
  modifiedAt: string | null;
  extension?: string | undefined;
  category: ContentCategory;
  application?: string | undefined;
  risk: RiskLevel;
  scanState: "complete" | "unavailable" | "link-skipped";
  hardLinkGroup?: string | undefined;
  /** Real node IDs represented by a deterministic visual-only aggregate. */
  aggregateMemberIds?: string[] | undefined;
  /** Rust 索引模式下该目录已知的直接子项总数（用于按需分页加载与显示剩余项数）。 */
  totalChildrenCount?: number | undefined;
  /** Rust 索引模式下该目录的首批直接子项是否已从后端加载。 */
  childrenLoaded?: boolean | undefined;
  children?: FileNode[] | undefined;
}

export interface SyntheticDataset {
  id: string;
  label: string;
  generatedAt: string;
  root: FileNode;
  logicalNodeCount: number;
  description: string;
}

export interface CleanupItem {
  id: string;
  nodeId: string;
  name: string;
  path: string;
  bytes: number;
  action: "recycle" | "clear-cache" | "official-uninstall";
  category: ContentCategory;
  risk: RiskLevel;
  recoverable: boolean;
  requiresAppClosed: boolean;
  requiresElevation: boolean;
  application?: string | undefined;
  preserved: string[];
}

export interface SnapshotDelta {
  nodeId: string;
  name: string;
  before: number;
  after: number;
  delta: number;
  state: "added" | "removed" | "grown" | "shrunk" | "unchanged" | "unknown";
}

/** A lossless u64 transported across JSON as canonical base-10 text. */
export type DecimalString = string;

export const MAX_SCAN_NODE_BATCH = 256;
export const MAX_SCAN_ISSUE_BATCH = 64;
export const MAX_U32 = 4_294_967_295;
export const MAX_U64_DECIMAL = "18446744073709551615";

const MAX_IDENTIFIER_LENGTH = 128;
const MAX_VOLUME_ID_LENGTH = 1_024;
const MAX_DISPLAY_TEXT_LENGTH = 65_536;
const MAX_SHORT_TEXT_LENGTH = 4_096;

export interface LocalVolumeDto {
  id: string;
  rootLabel: string;
  displayName: string;
  filesystem: string | null;
  totalBytes: DecimalString | null;
  availableBytes: DecimalString | null;
  isReady: boolean;
  supportsHardLinks: boolean;
  platformError: number | null;
}

export interface ScanStartResponse {
  attemptId: string;
  taskId: string;
  rootLabel: string;
  rootLabelEscaped: boolean;
}

export interface CancelScanResponse {
  accepted: boolean;
  alreadyTerminal: boolean;
  terminal: RealScanEventEnvelope | null;
}

export interface ScanStatusResponse {
  active: boolean;
  taskId: string | null;
  lastSequence: number;
  terminal: RealScanEventEnvelope | null;
  cleanupPending: boolean;
}

export type RealScanNodeKind = "directory" | "file" | "link";
export type RealScanNodeState =
  | "complete"
  | "access-denied"
  | "link-not-followed"
  | "disappeared"
  | "changed-during-scan"
  | "descendant-incomplete"
  | "metadata-unavailable";

export interface RealScanNodeDto {
  id: string;
  parentId: string | null;
  displayName: string;
  displayPath: string;
  displayPathEscaped: boolean;
  kind: RealScanNodeKind;
  logicalBytes: DecimalString;
  allocatedBytes: DecimalString | null;
  fileCount: DecimalString;
  directoryCount: DecimalString;
  modifiedAtMs: DecimalString | null;
  extension: string | null;
  state: RealScanNodeState;
  hardLinkCount: number | null;
  reparseTag: number | null;
  isSparse: boolean;
  isCompressed: boolean;
}

export type RealScanIssueKind =
  | "access-denied"
  | "not-found"
  | "changed-during-scan"
  | "reparse-point-not-followed"
  | "metadata-unavailable"
  | "invalid-root"
  | "unsupported-root"
  | "platform";

export interface RealScanIssueDto {
  kind: RealScanIssueKind;
  displayPath: string;
  displayPathEscaped: boolean;
  platformCode: number | null;
  detail: string;
}

export type RealScanPhase = "preparing" | "enumerating" | "aggregating";
export type RealScanTreeMode = "streamed" | "indexed";

export interface ScanRuntimeMetricsDto {
  peakQueuedDirectoryJobs: DecimalString;
  peakOutstandingDirectoryJobs: DecimalString;
  peakBufferedWorkerChunks: DecimalString;
  peakBufferedWorkerOutcomes: DecimalString;
  peakEventQueueDepth: DecimalString;
}

export interface ScanScopeRemainderDto {
  itemCount: number;
  logicalBytes: DecimalString;
  allocatedBytes: DecimalString | null;
  fileCount: DecimalString;
  directoryCount: DecimalString;
}

export interface ScanNestedChildrenDto {
  parentId: string;
  children: RealScanNodeDto[];
  totalChildren: number;
}

export interface ScanScopeResponse {
  taskId: string;
  nodeId: string;
  ancestors: RealScanNodeDto[];
  children: RealScanNodeDto[];
  offset: number;
  totalChildren: number;
  totalMatchingChildren: number;
  hasMore: boolean;
  remainder: ScanScopeRemainderDto | null;
  nestedChildren: ScanNestedChildrenDto[];
}

export interface ScanSearchResponse {
  taskId: string;
  matches: RealScanNodeDto[];
  totalMatches: number;
  truncated: boolean;
}

export type RealScanEvent =
  | {
      type: "progress";
      phase: RealScanPhase;
      entriesSeen: DecimalString;
      directoriesSeen: DecimalString;
      logicalBytesSeen: DecimalString;
      allocatedBytesSeen: DecimalString | null;
      issueCount: DecimalString;
      currentDisplayPath: string | null;
      currentPathEscaped: boolean;
    }
  | { type: "node-batch"; nodes: RealScanNodeDto[] }
  | { type: "issue-batch"; issues: RealScanIssueDto[] }
  | {
      type: "terminal";
      status: "completed" | "partial" | "cancelled" | "failed";
      treeMode: RealScanTreeMode;
      rootId: string | null;
      entriesSeen: DecimalString;
      directoriesSeen: DecimalString;
      logicalBytes: DecimalString;
      allocatedBytes: DecimalString | null;
      issueCount: DecimalString;
      lingeringWorkers: DecimalString;
      runtime: ScanRuntimeMetricsDto;
      elapsedMs: number;
      message: string | null;
    };

export interface RealScanEventEnvelope {
  protocolVersion: 1;
  attemptId: string;
  taskId: string;
  sequence: number;
  event: RealScanEvent;
}

const ownRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === "object" && value !== null && !Array.isArray(value);

const exactKeys = (value: Record<string, unknown>, keys: readonly string[]) => {
  const actual = Object.keys(value).sort();
  const expected = [...keys].sort();
  return actual.length === expected.length && actual.every((key, index) => key === expected[index]);
};

const isBoundedString = (value: unknown, maximum: number, allowEmpty = true): value is string =>
  typeof value === "string" && value.length <= maximum && (allowEmpty || value.length > 0);

const isNullableBoundedString = (value: unknown, maximum: number): value is string | null =>
  value === null || isBoundedString(value, maximum);

const isU32 = (value: unknown): value is number =>
  typeof value === "number" && Number.isSafeInteger(value) && value >= 0 && value <= MAX_U32;

const isNullableU32 = (value: unknown): value is number | null => value === null || isU32(value);

export const isScanAttemptId = (value: unknown): value is string =>
  isBoundedString(value, MAX_IDENTIFIER_LENGTH, false) && /^[A-Za-z0-9_:-]+$/.test(value);

const isTaskId = (value: unknown): value is string =>
  isBoundedString(value, MAX_IDENTIFIER_LENGTH, false) && /^[A-Za-z0-9_:-]+$/.test(value);

/** Validate canonical u64 text without converting through Number. */
export const isDecimalString = (value: unknown): value is DecimalString => {
  if (typeof value !== "string" || !/^(0|[1-9]\d*)$/.test(value)) return false;
  return (
    value.length < MAX_U64_DECIMAL.length ||
    (value.length === MAX_U64_DECIMAL.length && value <= MAX_U64_DECIMAL)
  );
};

const isNodeId = (value: unknown): value is string => isDecimalString(value);
const isNullableNodeId = (value: unknown): value is string | null =>
  value === null || isNodeId(value);

const isRealScanNode = (value: unknown): value is RealScanNodeDto => {
  if (!ownRecord(value)) return false;
  if (
    !exactKeys(value, [
      "id",
      "parentId",
      "displayName",
      "displayPath",
      "displayPathEscaped",
      "kind",
      "logicalBytes",
      "allocatedBytes",
      "fileCount",
      "directoryCount",
      "modifiedAtMs",
      "extension",
      "state",
      "hardLinkCount",
      "reparseTag",
      "isSparse",
      "isCompressed",
    ])
  )
    return false;
  return (
    isNodeId(value.id) &&
    isNullableNodeId(value.parentId) &&
    isBoundedString(value.displayName, MAX_DISPLAY_TEXT_LENGTH) &&
    isBoundedString(value.displayPath, MAX_DISPLAY_TEXT_LENGTH) &&
    typeof value.displayPathEscaped === "boolean" &&
    ["directory", "file", "link"].includes(String(value.kind)) &&
    isDecimalString(value.logicalBytes) &&
    (value.allocatedBytes === null || isDecimalString(value.allocatedBytes)) &&
    isDecimalString(value.fileCount) &&
    isDecimalString(value.directoryCount) &&
    (value.modifiedAtMs === null || isDecimalString(value.modifiedAtMs)) &&
    isNullableBoundedString(value.extension, 1_024) &&
    [
      "complete",
      "access-denied",
      "link-not-followed",
      "disappeared",
      "changed-during-scan",
      "descendant-incomplete",
      "metadata-unavailable",
    ].includes(String(value.state)) &&
    isNullableU32(value.hardLinkCount) &&
    isNullableU32(value.reparseTag) &&
    typeof value.isSparse === "boolean" &&
    typeof value.isCompressed === "boolean"
  );
};

const isRealScanIssue = (value: unknown): value is RealScanIssueDto => {
  if (!ownRecord(value)) return false;
  if (!exactKeys(value, ["kind", "displayPath", "displayPathEscaped", "platformCode", "detail"]))
    return false;
  return (
    [
      "access-denied",
      "not-found",
      "changed-during-scan",
      "reparse-point-not-followed",
      "metadata-unavailable",
      "invalid-root",
      "unsupported-root",
      "platform",
    ].includes(String(value.kind)) &&
    isBoundedString(value.displayPath, MAX_DISPLAY_TEXT_LENGTH) &&
    typeof value.displayPathEscaped === "boolean" &&
    isNullableU32(value.platformCode) &&
    isBoundedString(value.detail, MAX_DISPLAY_TEXT_LENGTH)
  );
};

const isScanRuntimeMetrics = (value: unknown): value is ScanRuntimeMetricsDto =>
  ownRecord(value) &&
  exactKeys(value, [
    "peakQueuedDirectoryJobs",
    "peakOutstandingDirectoryJobs",
    "peakBufferedWorkerChunks",
    "peakBufferedWorkerOutcomes",
    "peakEventQueueDepth",
  ]) &&
  isDecimalString(value.peakQueuedDirectoryJobs) &&
  isDecimalString(value.peakOutstandingDirectoryJobs) &&
  isDecimalString(value.peakBufferedWorkerChunks) &&
  isDecimalString(value.peakBufferedWorkerOutcomes) &&
  isDecimalString(value.peakEventQueueDepth);

const isRealScanEvent = (value: unknown): value is RealScanEvent => {
  if (!ownRecord(value) || typeof value.type !== "string") return false;
  switch (value.type) {
    case "progress":
      return (
        exactKeys(value, [
          "type",
          "phase",
          "entriesSeen",
          "directoriesSeen",
          "logicalBytesSeen",
          "allocatedBytesSeen",
          "issueCount",
          "currentDisplayPath",
          "currentPathEscaped",
        ]) &&
        ["preparing", "enumerating", "aggregating"].includes(String(value.phase)) &&
        isDecimalString(value.entriesSeen) &&
        isDecimalString(value.directoriesSeen) &&
        isDecimalString(value.logicalBytesSeen) &&
        (value.allocatedBytesSeen === null || isDecimalString(value.allocatedBytesSeen)) &&
        isDecimalString(value.issueCount) &&
        isNullableBoundedString(value.currentDisplayPath, MAX_DISPLAY_TEXT_LENGTH) &&
        typeof value.currentPathEscaped === "boolean"
      );
    case "node-batch":
      return (
        exactKeys(value, ["type", "nodes"]) &&
        Array.isArray(value.nodes) &&
        value.nodes.length <= MAX_SCAN_NODE_BATCH &&
        value.nodes.every(isRealScanNode)
      );
    case "issue-batch":
      return (
        exactKeys(value, ["type", "issues"]) &&
        Array.isArray(value.issues) &&
        value.issues.length <= MAX_SCAN_ISSUE_BATCH &&
        value.issues.every(isRealScanIssue)
      );
    case "terminal":
      return (
        exactKeys(value, [
          "type",
          "status",
          "treeMode",
          "rootId",
          "entriesSeen",
          "directoriesSeen",
          "logicalBytes",
          "allocatedBytes",
          "issueCount",
          "lingeringWorkers",
          "runtime",
          "elapsedMs",
          "message",
        ]) &&
        ["completed", "partial", "cancelled", "failed"].includes(String(value.status)) &&
        ["streamed", "indexed"].includes(String(value.treeMode)) &&
        isNullableNodeId(value.rootId) &&
        isDecimalString(value.entriesSeen) &&
        isDecimalString(value.directoriesSeen) &&
        isDecimalString(value.logicalBytes) &&
        (value.allocatedBytes === null || isDecimalString(value.allocatedBytes)) &&
        isDecimalString(value.issueCount) &&
        isDecimalString(value.lingeringWorkers) &&
        isScanRuntimeMetrics(value.runtime) &&
        isU32(value.elapsedMs) &&
        isNullableBoundedString(value.message, MAX_SHORT_TEXT_LENGTH)
      );
    default:
      return false;
  }
};

/** Strictly validate a Tauri scan event before it can update application state. */
export const parseRealScanEventEnvelope = (value: unknown): RealScanEventEnvelope | null => {
  if (!ownRecord(value)) return null;
  if (!exactKeys(value, ["protocolVersion", "attemptId", "taskId", "sequence", "event"]))
    return null;
  if (
    value.protocolVersion !== 1 ||
    !isScanAttemptId(value.attemptId) ||
    !isTaskId(value.taskId) ||
    !isU32(value.sequence) ||
    value.sequence < 1 ||
    !isRealScanEvent(value.event)
  )
    return null;
  return value as unknown as RealScanEventEnvelope;
};

const isLocalVolume = (value: unknown): value is LocalVolumeDto => {
  if (!ownRecord(value)) return false;
  if (
    !exactKeys(value, [
      "id",
      "rootLabel",
      "displayName",
      "filesystem",
      "totalBytes",
      "availableBytes",
      "isReady",
      "supportsHardLinks",
      "platformError",
    ])
  )
    return false;
  return (
    isBoundedString(value.id, MAX_VOLUME_ID_LENGTH, false) &&
    isBoundedString(value.rootLabel, MAX_DISPLAY_TEXT_LENGTH, false) &&
    isBoundedString(value.displayName, MAX_SHORT_TEXT_LENGTH) &&
    isNullableBoundedString(value.filesystem, 256) &&
    (value.totalBytes === null || isDecimalString(value.totalBytes)) &&
    (value.availableBytes === null || isDecimalString(value.availableBytes)) &&
    typeof value.isReady === "boolean" &&
    typeof value.supportsHardLinks === "boolean" &&
    isNullableU32(value.platformError)
  );
};

export const parseLocalVolumeDtos = (value: unknown): LocalVolumeDto[] | null =>
  Array.isArray(value) && value.length <= 256 && value.every(isLocalVolume)
    ? (value as LocalVolumeDto[])
    : null;

export const parseScanStartResponse = (value: unknown): ScanStartResponse | null => {
  if (!ownRecord(value)) return null;
  if (!exactKeys(value, ["attemptId", "taskId", "rootLabel", "rootLabelEscaped"])) return null;
  return isScanAttemptId(value.attemptId) &&
    isTaskId(value.taskId) &&
    isBoundedString(value.rootLabel, MAX_DISPLAY_TEXT_LENGTH, false) &&
    typeof value.rootLabelEscaped === "boolean"
    ? (value as unknown as ScanStartResponse)
    : null;
};

export const parseNullableScanStartResponse = (
  value: unknown,
): ScanStartResponse | null | undefined =>
  value === null ? null : (parseScanStartResponse(value) ?? undefined);

export const parseCancelScanResponse = (value: unknown): CancelScanResponse | null => {
  if (!ownRecord(value)) return null;
  if (!exactKeys(value, ["accepted", "alreadyTerminal", "terminal"])) return null;
  const terminal = value.terminal === null ? null : parseRealScanEventEnvelope(value.terminal);
  if (value.terminal !== null && terminal === null) return null;
  if (terminal !== null && terminal.event.type !== "terminal") return null;
  return typeof value.accepted === "boolean" && typeof value.alreadyTerminal === "boolean"
    ? { accepted: value.accepted, alreadyTerminal: value.alreadyTerminal, terminal }
    : null;
};

export const parseScanStatusResponse = (value: unknown): ScanStatusResponse | null => {
  if (!ownRecord(value)) return null;
  if (!exactKeys(value, ["active", "taskId", "lastSequence", "terminal", "cleanupPending"]))
    return null;
  const terminal = value.terminal === null ? null : parseRealScanEventEnvelope(value.terminal);
  if (value.terminal !== null && terminal === null) return null;
  if (terminal !== null && terminal.event.type !== "terminal") return null;
  if (
    typeof value.active !== "boolean" ||
    !(value.taskId === null || isTaskId(value.taskId)) ||
    !isU32(value.lastSequence) ||
    typeof value.cleanupPending !== "boolean" ||
    (value.active && value.taskId === null) ||
    (terminal !== null && value.lastSequence !== terminal.sequence) ||
    (terminal !== null && value.taskId !== terminal.taskId)
  )
    return null;
  return {
    active: value.active,
    taskId: value.taskId,
    lastSequence: value.lastSequence,
    terminal,
    cleanupPending: value.cleanupPending,
  };
};

const isScanScopeRemainder = (value: unknown): value is ScanScopeRemainderDto =>
  ownRecord(value) &&
  exactKeys(value, [
    "itemCount",
    "logicalBytes",
    "allocatedBytes",
    "fileCount",
    "directoryCount",
  ]) &&
  isU32(value.itemCount) &&
  isDecimalString(value.logicalBytes) &&
  (value.allocatedBytes === null || isDecimalString(value.allocatedBytes)) &&
  isDecimalString(value.fileCount) &&
  isDecimalString(value.directoryCount);

const isScanNestedChildren = (value: unknown): value is ScanNestedChildrenDto =>
  ownRecord(value) &&
  exactKeys(value, ["parentId", "children", "totalChildren"]) &&
  isNodeId(value.parentId) &&
  Array.isArray(value.children) &&
  value.children.length <= 64 &&
  value.children.every(isRealScanNode) &&
  isU32(value.totalChildren);

/** 严格校验 Rust 侧只读视图分页查询响应。 */
export const parseScanScopeResponse = (value: unknown): ScanScopeResponse | null => {
  if (!ownRecord(value)) return null;
  if (
    !exactKeys(value, [
      "taskId",
      "nodeId",
      "ancestors",
      "children",
      "offset",
      "totalChildren",
      "totalMatchingChildren",
      "hasMore",
      "remainder",
      "nestedChildren",
    ])
  )
    return null;
  if (
    !isTaskId(value.taskId) ||
    !isNodeId(value.nodeId) ||
    !Array.isArray(value.ancestors) ||
    value.ancestors.length === 0 ||
    value.ancestors.length > 1_024 ||
    !value.ancestors.every(isRealScanNode) ||
    !Array.isArray(value.children) ||
    value.children.length > 1_024 ||
    !value.children.every(isRealScanNode) ||
    !isU32(value.offset) ||
    !isU32(value.totalChildren) ||
    !isU32(value.totalMatchingChildren) ||
    typeof value.hasMore !== "boolean" ||
    !(value.remainder === null || isScanScopeRemainder(value.remainder)) ||
    !Array.isArray(value.nestedChildren) ||
    value.nestedChildren.length > 64 ||
    !value.nestedChildren.every(isScanNestedChildren)
  )
    return null;
  return value as unknown as ScanScopeResponse;
};

/** 严格校验 Rust 侧只读全量搜索响应。 */
export const parseScanSearchResponse = (value: unknown): ScanSearchResponse | null => {
  if (!ownRecord(value)) return null;
  if (!exactKeys(value, ["taskId", "matches", "totalMatches", "truncated"])) return null;
  if (
    !isTaskId(value.taskId) ||
    !Array.isArray(value.matches) ||
    value.matches.length > 1_000 ||
    !value.matches.every(isRealScanNode) ||
    !isU32(value.totalMatches) ||
    typeof value.truncated !== "boolean"
  )
    return null;
  return value as unknown as ScanSearchResponse;
};
