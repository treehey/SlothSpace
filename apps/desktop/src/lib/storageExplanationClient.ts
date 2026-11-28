import { invoke, isTauri } from "@tauri-apps/api/core";
import { isDecimalString, type DecimalString } from "@slothspace/shared-types";

const MAX_IDENTIFIER_LENGTH = 128;
export type StorageExplanationState = "ready" | "unavailable" | "failed";

export interface StorageSubjectSummary {
  id: string;
  displayName: string;
  kind: string;
  associatedLogicalBytes: DecimalString;
  itemCount: DecimalString;
  unknownCount: DecimalString;
  sharedItemCount: DecimalString;
  evidenceStatus: { relation: string; dataType: string; consequence: string };
  hasUserData: boolean;
  hasConflict: boolean;
  hasIncomplete: boolean;
}

export interface StorageExplanationSummary {
  schemaVersion: 1;
  featureStatus: "experimental";
  accessMode: "inform_only";
  privacyMode: "redacted";
  scanId: string;
  rulesetVersion: string | null;
  collectorSchemaVersion: string | null;
  state: StorageExplanationState;
  payload: Record<string, unknown>;
}
export interface StorageExplanationDetails extends Omit<StorageExplanationSummary, "payload"> {
  payload: Record<string, unknown>;
}
export class StorageExplanationProtocolError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "StorageExplanationProtocolError";
  }
}

const record = (value: unknown): value is Record<string, unknown> =>
  typeof value === "object" && value !== null && !Array.isArray(value);
const bounded = (value: unknown, maximum = 4_096): value is string =>
  typeof value === "string" && value.length <= maximum;
const identifier = (value: unknown): value is string =>
  bounded(value, MAX_IDENTIFIER_LENGTH) && /^[A-Za-z0-9_:-]+$/.test(value);
const subjectIdentifier = (value: unknown): value is string =>
  bounded(value, MAX_IDENTIFIER_LENGTH) && /^[a-z0-9_.]+$/.test(value);
const state = (value: unknown): StorageExplanationState | null =>
  value === "ready" || value === "unavailable" || value === "failed" ? value : null;

const base = (value: unknown): StorageExplanationSummary | null => {
  if (!record(value) || value.schemaVersion !== 1 || !record(value.payload)) return null;
  const responseState = state(value.state);
  if (
    value.featureStatus !== "experimental" ||
    value.accessMode !== "inform_only" ||
    value.privacyMode !== "redacted" ||
    !identifier(value.scanId) ||
    responseState === null ||
    !(value.rulesetVersion === null || bounded(value.rulesetVersion)) ||
    !(value.collectorSchemaVersion === null || bounded(value.collectorSchemaVersion))
  )
    return null;
  return value as unknown as StorageExplanationSummary;
};

const validSubject = (value: unknown): value is StorageSubjectSummary =>
  record(value) &&
  subjectIdentifier(value.id) &&
  bounded(value.displayName) &&
  bounded(value.kind, 64) &&
  isDecimalString(value.associatedLogicalBytes) &&
  isDecimalString(value.itemCount) &&
  isDecimalString(value.unknownCount) &&
  isDecimalString(value.sharedItemCount) &&
  record(value.evidenceStatus) &&
  bounded(value.evidenceStatus.relation, 64) &&
  bounded(value.evidenceStatus.dataType, 64) &&
  bounded(value.evidenceStatus.consequence, 64) &&
  typeof value.hasUserData === "boolean" &&
  typeof value.hasConflict === "boolean" &&
  typeof value.hasIncomplete === "boolean";

const readySummary = (payload: Record<string, unknown>) =>
  isDecimalString(payload.analysisDurationMs) &&
  isDecimalString(payload.analyzedNodeCount) &&
  isDecimalString(payload.totalSubjectCount) &&
  isDecimalString(payload.semanticItemCount) &&
  isDecimalString(payload.unknownCount) &&
  isDecimalString(payload.sharedCount) &&
  isDecimalString(payload.conflictCount) &&
  isDecimalString(payload.incompleteCount) &&
  isDecimalString(payload.issueCount) &&
  Array.isArray(payload.subjectGroups) &&
  payload.subjectGroups.length <= 256 &&
  payload.subjectGroups.every(validSubject);
const informationalState = (payload: Record<string, unknown>) =>
  bounded(payload.message) && isDecimalString(payload.issueCount);

export const parseStorageExplanationSummary = (
  value: unknown,
): StorageExplanationSummary | null => {
  const parsed = base(value);
  if (!parsed) return null;
  if (parsed.state === "ready" && !readySummary(parsed.payload)) return null;
  if (parsed.state !== "ready" && !informationalState(parsed.payload)) return null;
  return parsed;
};
export const parseStorageExplanationDetails = (
  value: unknown,
): StorageExplanationDetails | null => {
  const parsed = base(value);
  if (!parsed) return null;
  if (parsed.state === "ready") {
    if (
      !validSubject(parsed.payload.subject) ||
      !Array.isArray(parsed.payload.items) ||
      parsed.payload.items.length > 200 ||
      !isDecimalString(parsed.payload.totalCount) ||
      !isDecimalString(parsed.payload.offset) ||
      !isDecimalString(parsed.payload.limit) ||
      typeof parsed.payload.hasMore !== "boolean"
    )
      return null;
  } else if (!informationalState(parsed.payload)) return null;
  return parsed as StorageExplanationDetails;
};

const protocolFailure = (boundary: string): never => {
  throw new StorageExplanationProtocolError(`${boundary} 返回了无法验证的数据。`);
};
export async function storageExplanationAvailable(): Promise<boolean> {
  if (!isTauri()) return false;
  const value = await invoke<unknown>("get_app_info");
  return record(value) && value.experimentalStorageExplanationAvailable === true;
}
export async function getStorageExplanationSummary(taskId: string) {
  if (!identifier(taskId)) throw new StorageExplanationProtocolError("扫描任务标识无效。");
  const parsed = parseStorageExplanationSummary(
    await invoke<unknown>("get_experimental_storage_explanation_summary_v1", { taskId }),
  );
  if (!parsed || parsed.scanId !== taskId) return protocolFailure("Storage Explanation 概览");
  return parsed;
}
export async function getStorageExplanationDetails(
  taskId: string,
  subjectId: string,
  offset = 0,
  limit = 50,
) {
  if (!identifier(taskId) || !subjectIdentifier(subjectId))
    throw new StorageExplanationProtocolError("Storage Explanation 请求标识无效。");
  const parsed = parseStorageExplanationDetails(
    await invoke<unknown>("get_experimental_storage_explanation_subject_details_v1", {
      taskId,
      subjectId,
      offset,
      limit,
    }),
  );
  if (
    !parsed ||
    parsed.scanId !== taskId ||
    (parsed.state === "ready" && (parsed.payload.subject as StorageSubjectSummary).id !== subjectId)
  )
    return protocolFailure("Storage Explanation 详情");
  return parsed;
}
