import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  isScanAttemptId,
  parseCancelScanResponse,
  parseLocalVolumeDtos,
  parseNullableScanStartResponse,
  parseRealScanEventEnvelope,
  parseScanScopeResponse,
  parseScanSearchResponse,
  parseScanStartResponse,
  parseScanStatusResponse,
  type CancelScanResponse,
  type LocalVolumeDto,
  type RealScanEventEnvelope,
  type ScanScopeResponse,
  type ScanSearchResponse,
  type ScanStartResponse,
  type ScanStatusResponse,
} from "@slothspace/shared-types";

export const SCAN_EVENT_NAME = "slothspace://scan-event";

export class ScanProtocolError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "ScanProtocolError";
  }
}

let fallbackAttemptCounter = 0;
const SCAN_TOKEN_PATTERN = /^[A-Za-z0-9_:-]+$/;

/** Create the correlation id before invoking Rust so early events cannot bind to an old attempt. */
export const createScanAttemptId = (): string => {
  const randomUuid = globalThis.crypto?.randomUUID?.();
  if (randomUuid) return `attempt-${randomUuid}`;

  const bytes = new Uint32Array(4);
  globalThis.crypto?.getRandomValues?.(bytes);
  fallbackAttemptCounter += 1;
  return `attempt-${Date.now().toString(36)}-${fallbackAttemptCounter.toString(36)}-${Array.from(
    bytes,
    (value) => value.toString(16).padStart(8, "0"),
  ).join("")}`;
};

const requireAttemptId = (attemptId: string) => {
  if (!isScanAttemptId(attemptId)) {
    throw new ScanProtocolError("扫描尝试标识无效，扫描未开始。");
  }
};

const protocolFailure = (boundary: string): never => {
  throw new ScanProtocolError(`${boundary} 返回了无法验证的数据。请重新启动 SlothSpace。`);
};

export const nativeScanAvailable = () => isTauri();

/** Reveal one opaque node; display paths never cross this command boundary. */
export async function openScannedItemLocation(taskId: string, nodeId: string): Promise<void> {
  if (
    !nativeScanAvailable() ||
    !/^[A-Za-z0-9_:-]{1,128}$/.test(taskId) ||
    !/^[1-9][0-9]{0,19}$/.test(nodeId)
  ) {
    throw new ScanProtocolError("无法定位此扫描项目。");
  }
  await invoke<void>("open_scanned_item_location", { request: { taskId, nodeId } });
}

/** The default distribution is read-only; only an explicit native capability enables cleanup. */
export async function cleanupAvailable(): Promise<boolean> {
  if (!nativeScanAvailable()) return false;
  try {
    const info = await invoke<unknown>("get_app_info");
    return (
      typeof info === "object" &&
      info !== null &&
      "cleanupAvailable" in info &&
      info.cleanupAvailable === true
    );
  } catch {
    return false;
  }
}

export async function listScanRoots(): Promise<LocalVolumeDto[]> {
  if (!nativeScanAvailable()) return [];
  const parsed = parseLocalVolumeDtos(await invoke<unknown>("list_scan_roots"));
  return parsed ?? protocolFailure("本地卷目录");
}

export async function pickAndStartScan(attemptId: string): Promise<ScanStartResponse | null> {
  if (!nativeScanAvailable()) return null;
  requireAttemptId(attemptId);
  const parsed = parseNullableScanStartResponse(
    await invoke<unknown>("pick_and_start_scan", { attemptId }),
  );
  if (parsed === undefined) return protocolFailure("扫描启动");
  if (parsed !== null && parsed.attemptId !== attemptId) {
    return protocolFailure("扫描启动关联");
  }
  return parsed;
}

export async function startVolumeScan(
  volumeId: string,
  attemptId: string,
): Promise<ScanStartResponse> {
  if (!nativeScanAvailable()) {
    throw new Error("Native scan is available only in SlothSpace desktop");
  }
  requireAttemptId(attemptId);
  if (
    typeof volumeId !== "string" ||
    volumeId.length === 0 ||
    volumeId.length > 1_024 ||
    volumeId.includes("\0")
  ) {
    throw new ScanProtocolError("所选卷标识无效，扫描未开始。");
  }
  const parsed = parseScanStartResponse(
    await invoke<unknown>("start_volume_scan", { volumeId, attemptId }),
  );
  if (!parsed) return protocolFailure("扫描启动");
  if (parsed.attemptId !== attemptId) return protocolFailure("扫描启动关联");
  return parsed;
}

/** Reuse only the Rust-owned root of an exact completed scan. */
export async function rescanCurrentRoot(
  taskId: string,
  attemptId: string,
): Promise<ScanStartResponse> {
  requireAttemptId(attemptId);
  if (!nativeScanAvailable() || !/^[A-Za-z0-9_:-]{1,128}$/.test(taskId)) {
    throw new ScanProtocolError("无法重新扫描当前范围。");
  }
  const response = parseScanStartResponse(
    await invoke<unknown>("rescan_current_root", {
      request: { taskId, attemptId },
    }),
  );
  if (!response || response.attemptId !== attemptId) return protocolFailure("重扫启动关联");
  return response;
}

export async function cancelScan(taskId: string, attemptId: string): Promise<CancelScanResponse> {
  if (!nativeScanAvailable()) {
    return { accepted: false, alreadyTerminal: true, terminal: null };
  }
  if (
    typeof taskId !== "string" ||
    taskId.length === 0 ||
    taskId.length > 128 ||
    !SCAN_TOKEN_PATTERN.test(taskId)
  ) {
    throw new ScanProtocolError("扫描任务标识无效，无法发送取消请求。");
  }
  requireAttemptId(attemptId);
  const parsed = parseCancelScanResponse(
    await invoke<unknown>("cancel_scan", { taskId, attemptId }),
  );
  if (!parsed) return protocolFailure("取消扫描");
  if (parsed.terminal && parsed.terminal.taskId !== taskId) {
    return protocolFailure("取消扫描关联");
  }
  if (parsed.terminal && parsed.terminal.attemptId !== attemptId) {
    return protocolFailure("取消扫描尝试关联");
  }
  return parsed;
}

export async function getScanStatus(attemptId: string): Promise<ScanStatusResponse> {
  if (!nativeScanAvailable()) {
    return {
      active: false,
      taskId: null,
      lastSequence: 0,
      terminal: null,
      cleanupPending: false,
    };
  }
  requireAttemptId(attemptId);
  const parsed = parseScanStatusResponse(await invoke<unknown>("get_scan_status", { attemptId }));
  if (!parsed) return protocolFailure("扫描状态");
  if (parsed.terminal && parsed.terminal.attemptId !== attemptId) {
    return protocolFailure("扫描状态关联");
  }
  if (parsed.taskId && parsed.terminal && parsed.taskId !== parsed.terminal.taskId) {
    return protocolFailure("扫描状态任务");
  }
  return parsed;
}

export interface ScanScopeQueryParams {
  taskId: string;
  nodeId: string;
  offset: number;
  limit: number;
  sort: "size-desc" | "name-asc" | "modified-desc";
  sizeMetric: "logical" | "allocated";
  typeFilter: "all" | "files" | "directories" | "links";
  ageFilter: "all" | "week" | "quarter" | "year" | "unknown";
  nowMs: number;
  includeNestedPreview: boolean;
}

export interface ScanSearchQueryParams {
  taskId: string;
  query: string;
  typeFilter: "all" | "files" | "directories" | "links";
  ageFilter: "all" | "week" | "quarter" | "year" | "unknown";
  nowMs: number;
  limit: number;
}

const isCanonicalNodeId = (value: string): boolean => /^[1-9][0-9]{0,19}$/.test(value);

/** 按需读取 Rust 索引树中某个目录的分页子项、祖先链与嵌套预览（纯内存只读）。 */
export async function getScanScope(params: ScanScopeQueryParams): Promise<ScanScopeResponse> {
  if (
    !nativeScanAvailable() ||
    !SCAN_TOKEN_PATTERN.test(params.taskId) ||
    params.taskId.length > 128 ||
    !isCanonicalNodeId(params.nodeId)
  ) {
    throw new ScanProtocolError("扫描视图查询参数无效。");
  }
  const nowMs = String(Math.max(0, Math.trunc(params.nowMs)));
  const parsed = parseScanScopeResponse(
    await invoke<unknown>("get_scan_scope", {
      request: {
        taskId: params.taskId,
        nodeId: params.nodeId,
        offset: Math.max(0, Math.trunc(params.offset)),
        limit: Math.max(1, Math.min(1_024, Math.trunc(params.limit))),
        sort: params.sort,
        sizeMetric: params.sizeMetric,
        typeFilter: params.typeFilter,
        ageFilter: params.ageFilter,
        nowMs,
        includeNestedPreview: params.includeNestedPreview,
      },
    }),
  );
  if (!parsed || parsed.taskId !== params.taskId || parsed.nodeId !== params.nodeId) {
    return protocolFailure("扫描目录视图");
  }
  return parsed;
}

/** 在 Rust 索引树中执行有界只读搜索（纯内存只读，返回最多 200 项）。 */
export async function searchScanNodes(params: ScanSearchQueryParams): Promise<ScanSearchResponse> {
  if (
    !nativeScanAvailable() ||
    !SCAN_TOKEN_PATTERN.test(params.taskId) ||
    params.taskId.length > 128
  ) {
    throw new ScanProtocolError("扫描搜索参数无效。");
  }
  const nowMs = String(Math.max(0, Math.trunc(params.nowMs)));
  const parsed = parseScanSearchResponse(
    await invoke<unknown>("search_scan_nodes", {
      request: {
        taskId: params.taskId,
        query: params.query.slice(0, 256),
        typeFilter: params.typeFilter,
        ageFilter: params.ageFilter,
        nowMs,
        limit: Math.max(1, Math.min(1_000, Math.trunc(params.limit))),
      },
    }),
  );
  if (!parsed || parsed.taskId !== params.taskId) {
    return protocolFailure("扫描节点搜索");
  }
  return parsed;
}

export async function subscribeScanEvents(
  onEvent: (event: RealScanEventEnvelope) => void,
  onProtocolError: (payload: unknown) => void,
): Promise<UnlistenFn> {
  if (!nativeScanAvailable()) return () => undefined;
  return listen<unknown>(SCAN_EVENT_NAME, ({ payload }) => {
    const parsed = parseRealScanEventEnvelope(payload);
    if (parsed) onEvent(parsed);
    else onProtocolError(payload);
  });
}
