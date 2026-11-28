import { invoke, isTauri } from "@tauri-apps/api/core";
import { isDecimalString } from "@slothspace/shared-types";

export class AppMapProtocolError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "AppMapProtocolError";
  }
}
export type CatalogStatus = "ready" | "partial" | "unavailable";
export type ContentClass =
  | "program"
  | "cache"
  | "configuration"
  | "userData"
  | "projectData"
  | "dependency"
  | "generatedOutput"
  | "temporary"
  | "sharedComponent"
  | "runtime"
  | "installerPackageCache"
  | "suspectedResidual"
  | "systemComponent"
  | "ordinaryFile"
  | "unknown";
export type AttributionState = "attributed" | "shared" | "conflicting" | "unknown";
export interface CatalogGenerationDto {
  generation: string;
}
export interface AppMapSubjectDto {
  subjectId: string;
  displayName: string;
  sources: string[];
  hasStaleInstallation: boolean;
  isIncomplete: boolean;
  installLocationCount: number;
  assignedPathCount: number;
  sourceCount: number;
  logicalBytes: string | null;
}
export interface AppMapPathAssignmentDto {
  redactedLocation: string;
  contentClass: ContentClass;
  attributionState: AttributionState;
  isShared: boolean;
  hasConflict: boolean;
  isIncomplete: boolean;
  nodeId: string | null;
  logicalBytes: string | null;
  allocatedBytes: string | null;
  evidenceStrength: string;
  evidenceCodes: string[];
}
export interface AppMapDiagnosticDto {
  kind: string;
  subjectId: string | null;
  sourceName: string | null;
}
export interface AppMapSourceState {
  source: string;
  state: string;
  issueCount: number;
}
export interface AppMapSummary {
  schemaVersion: 1;
  experimental: true;
  informationalOnly: true;
  redacted: true;
  scanTaskId: string;
  sourceStates: AppMapSourceState[];
  catalogGeneration: CatalogGenerationDto;
  catalogStatus: CatalogStatus;
  subjects: AppMapSubjectDto[];
  totalPathAssignmentCount: number;
  unknownPathCount: number;
  conflictingPathCount: number;
  diagnostics: AppMapDiagnosticDto[];
  unavailableOptionalSources: string[];
}
export interface AppMapSubjectDetails {
  scanTaskId: string;
  catalogGeneration: CatalogGenerationDto;
  subjectId: string;
  displayName: string;
  assignments: AppMapPathAssignmentDto[];
  offset: number;
  limit: number;
  totalCount: number;
  hasMore: boolean;
}

const record = (v: unknown): v is Record<string, unknown> =>
  typeof v === "object" && v !== null && !Array.isArray(v);
const keys = (v: Record<string, unknown>, allowed: string[]) =>
  Object.keys(v).length === allowed.length && Object.keys(v).every((k) => allowed.includes(k));
const bounded = (v: unknown, max = 512): v is string =>
  typeof v === "string" &&
  v.length <= max &&
  Array.from(v).every((c) => {
    const code = c.codePointAt(0) ?? 0;
    return code >= 32 && (code < 127 || code > 159);
  });
const uint32 = (v: unknown): v is number =>
  typeof v === "number" && Number.isInteger(v) && v >= 0 && v <= 0xffffffff;
const bool = (v: unknown): v is boolean => typeof v === "boolean";
const decimalString = (v: unknown): v is string =>
  typeof v === "string" &&
  v.length <= 20 &&
  isDecimalString(v) &&
  BigInt(v) <= 18446744073709551615n;
const optionalDecimal = (v: unknown) => v === null || decimalString(v);
const validTaskId = (v: unknown): v is string => bounded(v, 64) && /^scan-[0-9]+$/.test(v);
const validSubjectId = (v: unknown): v is string =>
  bounded(v, 256) &&
  /^application:[a-zA-Z0-9:._/-]+$/.test(v) &&
  !v.includes("..") &&
  !v.includes("\\");
const validCatalogStatus = (v: unknown): v is CatalogStatus =>
  v === "ready" || v === "partial" || v === "unavailable";
const validGeneration = (v: unknown): v is CatalogGenerationDto =>
  record(v) && keys(v, ["generation"]) && decimalString(v.generation);
const CONTENT = new Set([
  "program",
  "cache",
  "configuration",
  "userData",
  "projectData",
  "dependency",
  "generatedOutput",
  "temporary",
  "sharedComponent",
  "runtime",
  "installerPackageCache",
  "suspectedResidual",
  "systemComponent",
  "ordinaryFile",
  "unknown",
]);
const safeContentClass = (v: unknown): ContentClass =>
  typeof v === "string" && CONTENT.has(v) ? (v as ContentClass) : "unknown";
const safeAttributionState = (v: unknown): AttributionState =>
  typeof v === "string" && ["attributed", "shared", "conflicting", "unknown"].includes(v)
    ? (v as AttributionState)
    : "unknown";
const sourceList = (v: unknown): v is string[] =>
  Array.isArray(v) && v.length <= 32 && v.every((s) => bounded(s, 64));
const validSubject = (v: unknown): v is AppMapSubjectDto =>
  record(v) &&
  keys(v, [
    "subjectId",
    "displayName",
    "sources",
    "hasStaleInstallation",
    "isIncomplete",
    "installLocationCount",
    "assignedPathCount",
    "sourceCount",
    "logicalBytes",
  ]) &&
  validSubjectId(v.subjectId) &&
  bounded(v.displayName, 256) &&
  sourceList(v.sources) &&
  bool(v.hasStaleInstallation) &&
  bool(v.isIncomplete) &&
  uint32(v.installLocationCount) &&
  uint32(v.assignedPathCount) &&
  uint32(v.sourceCount) &&
  v.sourceCount === v.sources.length &&
  optionalDecimal(v.logicalBytes);
const validDiagnostic = (v: unknown): v is AppMapDiagnosticDto =>
  record(v) &&
  keys(v, ["kind", "subjectId", "sourceName"]) &&
  bounded(v.kind, 64) &&
  (v.subjectId === null || validSubjectId(v.subjectId)) &&
  (v.sourceName === null || bounded(v.sourceName, 64));
const validSourceState = (v: unknown): v is AppMapSourceState =>
  record(v) &&
  keys(v, ["source", "state", "issueCount"]) &&
  bounded(v.source, 64) &&
  bounded(v.state, 64) &&
  v.state.length > 0 &&
  uint32(v.issueCount);

const parseAppMapSummary = (raw: unknown): AppMapSummary | null => {
  if (
    !record(raw) ||
    !keys(raw, [
      "schemaVersion",
      "experimental",
      "informationalOnly",
      "redacted",
      "scanTaskId",
      "sourceStates",
      "catalogGeneration",
      "catalogStatus",
      "subjects",
      "totalPathAssignmentCount",
      "unknownPathCount",
      "conflictingPathCount",
      "diagnostics",
      "unavailableOptionalSources",
    ])
  )
    return null;
  if (
    raw.schemaVersion !== 1 ||
    raw.experimental !== true ||
    raw.informationalOnly !== true ||
    raw.redacted !== true
  )
    return null;
  if (
    !validTaskId(raw.scanTaskId) ||
    !validGeneration(raw.catalogGeneration) ||
    !bounded(raw.catalogStatus, 64) ||
    raw.catalogStatus.length === 0
  )
    return null;
  if (
    !Array.isArray(raw.sourceStates) ||
    raw.sourceStates.length > 32 ||
    !raw.sourceStates.every(validSourceState)
  )
    return null;
  if (
    !Array.isArray(raw.subjects) ||
    raw.subjects.length > 1000 ||
    !raw.subjects.every(validSubject)
  )
    return null;
  if (new Set(raw.subjects.map((s) => s.subjectId)).size !== raw.subjects.length) return null;
  if (![raw.totalPathAssignmentCount, raw.unknownPathCount, raw.conflictingPathCount].every(uint32))
    return null;
  if (
    !Array.isArray(raw.diagnostics) ||
    raw.diagnostics.length > 200 ||
    !raw.diagnostics.every(validDiagnostic) ||
    !sourceList(raw.unavailableOptionalSources)
  )
    return null;
  const sourceStates = raw.sourceStates.map((source) => ({
    ...source,
    state: ["ready", "partial", "unavailable", "cancelled"].includes(source.state)
      ? source.state
      : "unavailable",
  }));
  const unknownSource = raw.sourceStates.some(
    (source) => !["ready", "partial", "unavailable", "cancelled"].includes(source.state),
  );
  const catalogStatus = validCatalogStatus(raw.catalogStatus)
    ? unknownSource && raw.catalogStatus === "ready"
      ? "partial"
      : raw.catalogStatus
    : "unavailable";
  return { ...(raw as unknown as AppMapSummary), sourceStates, catalogStatus };
};

const parseAppMapSubjectDetails = (raw: unknown): AppMapSubjectDetails | null => {
  if (
    !record(raw) ||
    !keys(raw, [
      "scanTaskId",
      "catalogGeneration",
      "subjectId",
      "displayName",
      "assignments",
      "offset",
      "limit",
      "totalCount",
      "hasMore",
    ])
  )
    return null;
  if (
    !validTaskId(raw.scanTaskId) ||
    !validGeneration(raw.catalogGeneration) ||
    !validSubjectId(raw.subjectId) ||
    !bounded(raw.displayName, 256)
  )
    return null;
  if (
    !uint32(raw.offset) ||
    !uint32(raw.limit) ||
    raw.limit < 1 ||
    raw.limit > 200 ||
    !uint32(raw.totalCount) ||
    !bool(raw.hasMore)
  )
    return null;
  if (
    !Array.isArray(raw.assignments) ||
    raw.assignments.length > raw.limit ||
    raw.assignments.length > 200
  )
    return null;
  const parsed: AppMapPathAssignmentDto[] = [];
  for (const a of raw.assignments) {
    if (
      !record(a) ||
      !keys(a, [
        "redactedLocation",
        "contentClass",
        "attributionState",
        "isShared",
        "hasConflict",
        "isIncomplete",
        "nodeId",
        "logicalBytes",
        "allocatedBytes",
        "evidenceStrength",
        "evidenceCodes",
      ])
    )
      return null;
    if (
      !bounded(a.redactedLocation) ||
      !bool(a.isShared) ||
      !bool(a.hasConflict) ||
      !bool(a.isIncomplete) ||
      !optionalDecimal(a.nodeId) ||
      !optionalDecimal(a.logicalBytes) ||
      !optionalDecimal(a.allocatedBytes)
    )
      return null;
    if (
      !bounded(a.evidenceStrength, 32) ||
      !Array.isArray(a.evidenceCodes) ||
      a.evidenceCodes.length > 8 ||
      !a.evidenceCodes.every((c) => bounded(c, 64))
    )
      return null;
    parsed.push({
      redactedLocation: a.redactedLocation,
      nodeId: a.nodeId as string | null,
      logicalBytes: a.logicalBytes as string | null,
      allocatedBytes: a.allocatedBytes as string | null,
      evidenceStrength: ["moderate", "weak", "unknown"].includes(a.evidenceStrength)
        ? a.evidenceStrength
        : "unknown",
      evidenceCodes: a.evidenceCodes as string[],
      contentClass: safeContentClass(a.contentClass),
      attributionState: safeAttributionState(a.attributionState),
      isShared: a.isShared,
      hasConflict: a.hasConflict,
      isIncomplete: a.isIncomplete,
    });
  }
  if (raw.hasMore !== raw.offset + parsed.length < raw.totalCount) return null;
  return { ...(raw as unknown as AppMapSubjectDetails), assignments: parsed };
};

const protocolFailure = (boundary: string): never => {
  throw new AppMapProtocolError(boundary + " 返回了无法验证的数据。");
};
const waitForRetry = (signal?: AbortSignal): Promise<void> =>
  new Promise((resolve, reject) => {
    if (signal?.aborted) {
      reject(new DOMException("Aborted", "AbortError"));
      return;
    }
    const onAbort = () => {
      clearTimeout(timer);
      signal?.removeEventListener("abort", onAbort);
      reject(new DOMException("Aborted", "AbortError"));
    };
    const timer = setTimeout(() => {
      signal?.removeEventListener("abort", onAbort);
      resolve();
    }, 100);
    signal?.addEventListener("abort", onAbort, { once: true });
  });
export async function appMapAvailable(): Promise<boolean> {
  if (!isTauri()) return false;
  try {
    const value = await invoke<unknown>("get_app_info");
    return record(value) && value.experimentalAppMapAvailable === true;
  } catch {
    return false;
  }
}
export async function getAppMapSummary(
  taskId: string,
  signal?: AbortSignal,
): Promise<AppMapSummary> {
  if (!validTaskId(taskId)) return protocolFailure("扫描任务");
  for (let attempt = 0; attempt < 100; attempt += 1) {
    if (signal?.aborted) throw new DOMException("Aborted", "AbortError");
    try {
      const raw = await invoke<unknown>("get_experimental_app_map_summary_v1", {
        scanTaskId: taskId,
      });
      if (signal?.aborted) throw new DOMException("Aborted", "AbortError");
      const parsed = parseAppMapSummary(raw);
      if (!parsed || parsed.scanTaskId !== taskId) return protocolFailure("App Map 摘要");
      return parsed;
    } catch (error) {
      if (signal?.aborted) throw new DOMException("Aborted", "AbortError");
      if (!record(error) || error.code !== "app-map-busy") throw error;
      await waitForRetry(signal);
    }
  }
  throw new AppMapProtocolError("应用观察仍在退出，请稍后重试。");
}
export async function getAppMapSubjectDetails(
  taskId: string,
  subjectId: string,
  generation: CatalogGenerationDto,
  offset = 0,
  limit = 50,
): Promise<AppMapSubjectDetails> {
  if (
    !validTaskId(taskId) ||
    !validSubjectId(subjectId) ||
    !validGeneration(generation) ||
    !uint32(offset) ||
    !uint32(limit) ||
    limit < 1 ||
    limit > 200
  )
    return protocolFailure("App Map 请求");
  const raw = await invoke<unknown>("get_experimental_app_map_subject_details_v1", {
    scanTaskId: taskId,
    subjectId,
    generation,
    offset,
    limit,
  });
  const parsed = parseAppMapSubjectDetails(raw);
  if (
    !parsed ||
    parsed.scanTaskId !== taskId ||
    parsed.subjectId !== subjectId ||
    parsed.catalogGeneration.generation !== generation.generation ||
    parsed.offset !== offset ||
    parsed.limit !== limit
  )
    return protocolFailure("App Map 详情");
  return parsed;
}
export async function cancelAppMapAnalysis(taskId: string): Promise<boolean> {
  if (!validTaskId(taskId)) return protocolFailure("停止 App Map 分析");
  const stopped = await invoke<unknown>("cancel_experimental_app_map_v1", { scanTaskId: taskId });
  if (typeof stopped !== "boolean") return protocolFailure("停止 App Map 分析");
  return stopped;
}
export const _test = {
  parseAppMapSummary,
  parseAppMapSubjectDetails,
  validSubjectId,
  validCatalogStatus,
  safeContentClass,
  safeAttributionState,
};
