import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type CleanupPlanStatus =
  | "draft"
  | "previewed"
  | "confirmed"
  | "executing"
  | "completed"
  | "partial"
  | "cancelled"
  | "failed"
  | "unknown"
  | "expired";

export type CleanupItemCategory =
  | "installed-application"
  | "portable-application"
  | "regenerable-cache"
  | "user-data"
  | "suspected-remnant"
  | "system-or-shared"
  | "ordinary"
  | "unknown";

export type CleanupRisk = "blocked" | "high" | "medium" | "low";
export type CleanupRescanStatus = "completed" | "partial" | "cancelled" | "failed";
export type CleanupItemExecutionStatus =
  "pending" | "running" | "succeeded" | "skipped" | "failed" | "cancelled" | "unknown";

export interface CleanupPlanItemDto {
  id: string;
  nodeId: string;
  displayPath: string;
  logicalBytes: string;
  allocatedBytes: string | null;
  category: CleanupItemCategory;
  risk: CleanupRisk;
  selected: boolean;
  userDataAcknowledged: boolean;
}

export interface CleanupPlanDto {
  planId: string;
  taskId: string;
  revision: string;
  status: CleanupPlanStatus;
  items: CleanupPlanItemDto[];
}

export interface CleanupPreviewDto {
  plan: CleanupPlanDto;
  selectedLogicalBytes: string;
  estimatedSourceRemovalBytes: string | null;
  recycleBinItemCount: number;
  executableItemCount: number;
  isConfirmable: boolean;
  challenge: string;
  issues: { itemId: string; code: string; message: string }[];
}

export interface CleanupConfirmationDto {
  plan: CleanupPlanDto;
  confirmationId: string;
}

export interface CleanupExecutionDto {
  plan: CleanupPlanDto;
  succeeded: number;
  skipped: number;
  failed: number;
  cancelled: number;
  unknown: number;
  rescanRequired: boolean;
  rescan: {
    status: CleanupRescanStatus;
    logicalBytes: string;
    allocatedBytes: string | null;
    previousLogicalBytes: string | null;
    previousAllocatedBytes: string | null;
    logicalChangeBytes: string | null;
    allocatedChangeBytes: string | null;
    volumeAvailableChangeBytes: string | null;
    elapsedMs: string;
  } | null;
  persistenceDegraded: boolean;
  items: { itemId: string; status: CleanupItemExecutionStatus }[];
}

const TOKEN = /^[A-Za-z0-9_:-]+$/;
const PLAN_STATUSES = new Set<CleanupPlanStatus>([
  "draft",
  "previewed",
  "confirmed",
  "executing",
  "completed",
  "partial",
  "cancelled",
  "failed",
  "unknown",
  "expired",
]);
const ITEM_CATEGORIES = new Set<CleanupItemCategory>([
  "installed-application",
  "portable-application",
  "regenerable-cache",
  "user-data",
  "suspected-remnant",
  "system-or-shared",
  "ordinary",
  "unknown",
]);
const RISKS = new Set<CleanupRisk>(["blocked", "high", "medium", "low"]);
const RESCAN_STATUSES = new Set<CleanupRescanStatus>([
  "completed",
  "partial",
  "cancelled",
  "failed",
]);
const EXECUTION_STATUSES = new Set<CleanupItemExecutionStatus>([
  "pending",
  "running",
  "succeeded",
  "skipped",
  "failed",
  "cancelled",
  "unknown",
]);

const record = (value: unknown): value is Record<string, unknown> =>
  typeof value === "object" && value !== null && !Array.isArray(value);

const exactKeys = (value: Record<string, unknown>, keys: readonly string[]) =>
  Object.keys(value).length === keys.length && keys.every((key) => Object.hasOwn(value, key));

const token = (value: unknown) =>
  typeof value === "string" && value.length > 0 && value.length <= 128 && TOKEN.test(value);

const decimal = (value: unknown) => typeof value === "string" && /^(0|[1-9]\d*)$/.test(value);
const signedDecimal = (value: unknown) =>
  typeof value === "string" && /^-?(0|[1-9]\d*)$/.test(value);

const parseItem = (value: unknown): CleanupPlanItemDto | null => {
  if (!record(value)) return null;
  if (
    !exactKeys(value, [
      "id",
      "nodeId",
      "displayPath",
      "logicalBytes",
      "allocatedBytes",
      "category",
      "risk",
      "selected",
      "userDataAcknowledged",
    ])
  )
    return null;
  return token(value.id) &&
    token(value.nodeId) &&
    typeof value.displayPath === "string" &&
    value.displayPath.length <= 65_536 &&
    decimal(value.logicalBytes) &&
    (value.allocatedBytes === null || decimal(value.allocatedBytes)) &&
    ITEM_CATEGORIES.has(value.category as CleanupItemCategory) &&
    RISKS.has(value.risk as CleanupRisk) &&
    typeof value.selected === "boolean" &&
    typeof value.userDataAcknowledged === "boolean"
    ? (value as unknown as CleanupPlanItemDto)
    : null;
};

export const parseCleanupPlan = (value: unknown): CleanupPlanDto | null => {
  if (!record(value)) return null;
  if (!exactKeys(value, ["planId", "taskId", "revision", "status", "items"])) return null;
  return token(value.planId) &&
    token(value.taskId) &&
    decimal(value.revision) &&
    typeof value.status === "string" &&
    PLAN_STATUSES.has(value.status as CleanupPlanStatus) &&
    Array.isArray(value.items) &&
    value.items.length <= 512 &&
    value.items.every((item) => parseItem(item) !== null)
    ? (value as unknown as CleanupPlanDto)
    : null;
};

const protocolFailure = (boundary: string): never => {
  throw new Error(`${boundary} 返回了无法验证的数据；未执行任何文件操作。`);
};

const requireNative = () => {
  if (!isTauri()) throw new Error("Cleanup Basket 仅可在 SlothSpace 桌面应用中使用。");
};

export async function createCleanupDraft(
  taskId: string,
  nodeIds: string[],
): Promise<CleanupPlanDto> {
  requireNative();
  if (!token(taskId) || nodeIds.length === 0 || nodeIds.length > 512 || !nodeIds.every(token)) {
    throw new Error("清理预演选择无效；未执行任何文件操作。");
  }
  const plan = parseCleanupPlan(
    await invoke<unknown>("create_cleanup_draft", { request: { taskId, nodeIds } }),
  );
  return plan ?? protocolFailure("清理计划");
}

export async function previewCleanupPlan(plan: CleanupPlanDto): Promise<CleanupPreviewDto> {
  requireNative();
  const value = await invoke<unknown>("preview_cleanup_plan", {
    request: { planId: plan.planId, expectedRevision: plan.revision },
  });
  if (!record(value)) return protocolFailure("清理预演");
  if (
    !exactKeys(value, [
      "plan",
      "selectedLogicalBytes",
      "estimatedSourceRemovalBytes",
      "recycleBinItemCount",
      "executableItemCount",
      "isConfirmable",
      "challenge",
      "issues",
    ])
  )
    return protocolFailure("清理预演");
  const parsedPlan = parseCleanupPlan(value.plan);
  const issues = value.issues;
  if (
    !parsedPlan ||
    !decimal(value.selectedLogicalBytes) ||
    !(value.estimatedSourceRemovalBytes === null || decimal(value.estimatedSourceRemovalBytes)) ||
    !Number.isSafeInteger(value.recycleBinItemCount) ||
    !Number.isSafeInteger(value.executableItemCount) ||
    typeof value.isConfirmable !== "boolean" ||
    !token(value.challenge) ||
    !Array.isArray(issues) ||
    !issues.every(
      (issue) =>
        record(issue) &&
        exactKeys(issue, ["itemId", "code", "message"]) &&
        token(issue.itemId) &&
        typeof issue.code === "string" &&
        typeof issue.message === "string",
    )
  )
    return protocolFailure("清理预演");
  return value as unknown as CleanupPreviewDto;
}

export async function reviseCleanupPlan(
  plan: CleanupPlanDto,
  change:
    | { type: "set-selected"; itemId: string; selected: boolean }
    | { type: "set-user-data-acknowledged"; itemId: string; acknowledged: boolean },
): Promise<CleanupPlanDto> {
  requireNative();
  const result = parseCleanupPlan(
    await invoke<unknown>("revise_cleanup_draft", {
      request: { planId: plan.planId, expectedRevision: plan.revision, change },
    }),
  );
  return result ?? protocolFailure("清理计划更新");
}

export async function confirmCleanupPlan(
  preview: CleanupPreviewDto,
): Promise<CleanupConfirmationDto> {
  requireNative();
  const value = await invoke<unknown>("confirm_cleanup_plan", {
    request: {
      planId: preview.plan.planId,
      expectedRevision: preview.plan.revision,
      challenge: preview.challenge,
    },
  });
  if (!record(value) || !exactKeys(value, ["plan", "confirmationId"])) {
    return protocolFailure("清理确认");
  }
  const plan = parseCleanupPlan(value.plan);
  if (!plan || !token(value.confirmationId)) return protocolFailure("清理确认");
  return { plan, confirmationId: value.confirmationId as string };
}

export async function executeCleanupPlan(
  confirmation: CleanupConfirmationDto,
): Promise<CleanupExecutionDto> {
  requireNative();
  const value = await invoke<unknown>("execute_cleanup_plan", {
    request: { planId: confirmation.plan.planId, confirmationId: confirmation.confirmationId },
  });
  if (!record(value)) return protocolFailure("回收站操作");
  const keys = [
    "plan",
    "succeeded",
    "skipped",
    "failed",
    "cancelled",
    "unknown",
    "rescanRequired",
    "rescan",
    "persistenceDegraded",
    "items",
  ];
  if (!exactKeys(value, keys)) return protocolFailure("回收站操作");
  const plan = parseCleanupPlan(value.plan);
  const counts = [value.succeeded, value.skipped, value.failed, value.cancelled, value.unknown];
  if (
    !plan ||
    !counts.every((count) => Number.isSafeInteger(count) && (count as number) >= 0) ||
    typeof value.rescanRequired !== "boolean" ||
    !(
      value.rescan === null ||
      (record(value.rescan) &&
        exactKeys(value.rescan, [
          "status",
          "logicalBytes",
          "allocatedBytes",
          "previousLogicalBytes",
          "previousAllocatedBytes",
          "logicalChangeBytes",
          "allocatedChangeBytes",
          "volumeAvailableChangeBytes",
          "elapsedMs",
        ]) &&
        RESCAN_STATUSES.has(value.rescan.status as CleanupRescanStatus) &&
        decimal(value.rescan.logicalBytes) &&
        (value.rescan.allocatedBytes === null || decimal(value.rescan.allocatedBytes)) &&
        (value.rescan.previousLogicalBytes === null ||
          decimal(value.rescan.previousLogicalBytes)) &&
        (value.rescan.previousAllocatedBytes === null ||
          decimal(value.rescan.previousAllocatedBytes)) &&
        (value.rescan.logicalChangeBytes === null ||
          signedDecimal(value.rescan.logicalChangeBytes)) &&
        (value.rescan.allocatedChangeBytes === null ||
          signedDecimal(value.rescan.allocatedChangeBytes)) &&
        (value.rescan.volumeAvailableChangeBytes === null ||
          signedDecimal(value.rescan.volumeAvailableChangeBytes)) &&
        decimal(value.rescan.elapsedMs))
    ) ||
    typeof value.persistenceDegraded !== "boolean" ||
    !Array.isArray(value.items) ||
    !value.items.every(
      (item) =>
        record(item) &&
        exactKeys(item, ["itemId", "status"]) &&
        token(item.itemId) &&
        EXECUTION_STATUSES.has(item.status as CleanupItemExecutionStatus),
    )
  )
    return protocolFailure("回收站操作");
  return value as unknown as CleanupExecutionDto;
}

export async function cancelCleanupExecution(planId: string): Promise<void> {
  requireNative();
  if (!token(planId)) throw new Error("清理计划标识无效。");
  await invoke<unknown>("cancel_cleanup_execution", { request: { planId } });
}

export interface CleanupProgressEvent {
  planId: string;
  itemId: string;
  status: CleanupItemExecutionStatus;
}

export interface CleanupDraftProposalItemDto {
  proposedItemId: string;
  targetPath: string;
  reason: string;
  evidenceTags: string[];
}

export interface CleanupDraftProposalDto {
  draftId: string;
  sourceAgent: string;
  createdAtUnixMs: string;
  rootDisplayLabel: string;
  title: string;
  summary: string;
  status: "pending-user-review" | "imported" | "dismissed" | "expired";
  itemCount: number;
  items: CleanupDraftProposalItemDto[];
}

export interface ImportedDraftItemNoteDto {
  nodeId: string;
  reason: string;
  evidenceTags: string[];
}

export interface ImportedDraftSkippedItemDto {
  proposedItemId: string;
  targetPath: string;
  code: string;
}

export interface ImportCleanupDraftResponseDto {
  draftId: string;
  sourceAgent: string;
  title: string;
  summary: string;
  plan: CleanupPlanDto;
  itemNotes: ImportedDraftItemNoteDto[];
  skippedItems: ImportedDraftSkippedItemDto[];
}

const DRAFT_STATUSES = new Set(["pending-user-review", "imported", "dismissed", "expired"]);

export async function subscribeCleanupProgress(
  onProgress: (event: CleanupProgressEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauri()) return () => undefined;
  return listen<unknown>("cleanup-progress", ({ payload }) => {
    if (!record(payload) || !exactKeys(payload, ["planId", "itemId", "status"])) return;
    if (
      token(payload.planId) &&
      token(payload.itemId) &&
      EXECUTION_STATUSES.has(payload.status as CleanupItemExecutionStatus)
    ) {
      onProgress(payload as unknown as CleanupProgressEvent);
    }
  });
}

const parseDraftProposal = (value: unknown): CleanupDraftProposalDto | null => {
  if (!record(value)) return null;
  if (
    !exactKeys(value, [
      "draftId",
      "sourceAgent",
      "createdAtUnixMs",
      "rootDisplayLabel",
      "title",
      "summary",
      "status",
      "itemCount",
      "items",
    ])
  )
    return null;
  if (
    !token(value.draftId) ||
    typeof value.sourceAgent !== "string" ||
    !decimal(value.createdAtUnixMs) ||
    typeof value.rootDisplayLabel !== "string" ||
    typeof value.title !== "string" ||
    typeof value.summary !== "string" ||
    typeof value.status !== "string" ||
    !DRAFT_STATUSES.has(value.status) ||
    !Number.isSafeInteger(value.itemCount) ||
    !Array.isArray(value.items) ||
    value.items.length > 64
  )
    return null;
  const itemsValid = value.items.every(
    (item) =>
      record(item) &&
      exactKeys(item, ["proposedItemId", "targetPath", "reason", "evidenceTags"]) &&
      token(item.proposedItemId) &&
      typeof item.targetPath === "string" &&
      typeof item.reason === "string" &&
      Array.isArray(item.evidenceTags) &&
      item.evidenceTags.every((tag) => typeof tag === "string"),
  );
  return itemsValid ? (value as unknown as CleanupDraftProposalDto) : null;
};

export async function listCleanupDraftInbox(): Promise<CleanupDraftProposalDto[]> {
  if (!isTauri()) return [];
  const value = await invoke<unknown>("list_cleanup_draft_inbox");
  if (!Array.isArray(value)) return protocolFailure("外部清理草案队列");
  const parsed: CleanupDraftProposalDto[] = [];
  for (const entry of value) {
    const item = parseDraftProposal(entry);
    if (!item) return protocolFailure("外部清理草案队列");
    parsed.push(item);
  }
  return parsed;
}

export async function importCleanupDraftProposal(
  draftId: string,
): Promise<ImportCleanupDraftResponseDto> {
  requireNative();
  if (!token(draftId)) throw new Error("外部清理草案标识无效。");
  const value = await invoke<unknown>("import_cleanup_draft_proposal", {
    request: { draftId },
  });
  if (
    !record(value) ||
    !exactKeys(value, [
      "draftId",
      "sourceAgent",
      "title",
      "summary",
      "plan",
      "itemNotes",
      "skippedItems",
    ])
  ) {
    return protocolFailure("外部清理草案导入");
  }
  const plan = parseCleanupPlan(value.plan);
  if (
    !plan ||
    !token(value.draftId) ||
    typeof value.sourceAgent !== "string" ||
    typeof value.title !== "string" ||
    typeof value.summary !== "string" ||
    !Array.isArray(value.itemNotes) ||
    !Array.isArray(value.skippedItems) ||
    !value.itemNotes.every(
      (note) =>
        record(note) &&
        exactKeys(note, ["nodeId", "reason", "evidenceTags"]) &&
        token(note.nodeId) &&
        typeof note.reason === "string" &&
        Array.isArray(note.evidenceTags) &&
        note.evidenceTags.every((tag) => typeof tag === "string"),
    ) ||
    !value.skippedItems.every(
      (skipped) =>
        record(skipped) &&
        exactKeys(skipped, ["proposedItemId", "targetPath", "code"]) &&
        token(skipped.proposedItemId) &&
        typeof skipped.targetPath === "string" &&
        typeof skipped.code === "string",
    )
  ) {
    return protocolFailure("外部清理草案导入");
  }
  return value as unknown as ImportCleanupDraftResponseDto;
}

export async function dismissCleanupDraftProposal(draftId: string): Promise<void> {
  requireNative();
  if (!token(draftId)) throw new Error("外部清理草案标识无效。");
  await invoke<unknown>("dismiss_cleanup_draft_proposal", { request: { draftId } });
}

export async function openCleanupItemLocation(planId: string, itemId: string): Promise<void> {
  requireNative();
  if (!token(planId) || !token(itemId)) throw new Error("清理项目标识无效。");
  await invoke<unknown>("open_cleanup_item_location", { request: { planId, itemId } });
}
