import { invoke } from "@tauri-apps/api/core";
import type { CatalogGenerationDto } from "./applicationCatalogClient";

export const signatureStatuses = [
  "acceptedLocalPolicy",
  "noEmbeddedSignature",
  "digestMismatch",
  "expired",
  "untrustedChain",
  "rejected",
  "indeterminate",
  "cancelled",
  "budget",
  "changed",
  "unavailable",
  "ineligible",
] as const;
export type SignatureStatus = (typeof signatureStatuses)[number];
export interface SignatureFile {
  nodeId: string;
  fileName: string;
  logicalBytes: string;
}
export interface SignatureScope {
  scanTaskId: string;
  subjectId: string;
  catalogGeneration: CatalogGenerationDto;
}
export interface SignatureFiles extends SignatureScope {
  files: SignatureFile[];
  hasMore: boolean;
}
export interface SignatureResult extends SignatureScope {
  publisherOrganization: string | null;
  nodeId: string;
  requestId: string;
  status: SignatureStatus;
}
const record = (v: unknown): v is Record<string, unknown> =>
  typeof v === "object" && v !== null && !Array.isArray(v);
const exact = (v: Record<string, unknown>, keys: string[]) =>
  Object.keys(v).length === keys.length && Object.keys(v).every((k) => keys.includes(k));
const decimal = (v: unknown): v is string =>
  typeof v === "string" && /^(0|[1-9][0-9]{0,19})$/.test(v) && BigInt(v) <= 18446744073709551615n;
const validScope = (s: SignatureScope) =>
  /^scan-[0-9]{1,59}$/.test(s.scanTaskId) &&
  s.subjectId.startsWith("application:") &&
  s.subjectId.length <= 128 &&
  decimal(s.catalogGeneration.generation);
const matches = (v: Record<string, unknown>, s: SignatureScope) =>
  v.scanTaskId === s.scanTaskId &&
  v.subjectId === s.subjectId &&
  record(v.catalogGeneration) &&
  exact(v.catalogGeneration, ["generation"]) &&
  v.catalogGeneration.generation === s.catalogGeneration.generation;
function fail(): never {
  throw new Error("签名查询结果已过期或无法验证，请重新读取应用详情。");
}
const args = (s: SignatureScope) => ({
  scanTaskId: s.scanTaskId,
  subjectId: s.subjectId,
  generation: s.catalogGeneration,
});
export async function listSignatureFiles(s: SignatureScope): Promise<SignatureFiles> {
  if (!validScope(s)) return fail();
  const raw = await invoke<unknown>("list_experimental_app_signatures_v1", args(s));
  if (
    !record(raw) ||
    !exact(raw, ["scanTaskId", "subjectId", "catalogGeneration", "files", "hasMore"]) ||
    !matches(raw, s) ||
    !Array.isArray(raw.files) ||
    raw.files.length > 20 ||
    typeof raw.hasMore !== "boolean"
  )
    return fail();
  const seen = new Set<string>();
  for (const f of raw.files) {
    if (
      !record(f) ||
      !exact(f, ["nodeId", "fileName", "logicalBytes"]) ||
      !decimal(f.nodeId) ||
      !decimal(f.logicalBytes) ||
      typeof f.fileName !== "string" ||
      !f.fileName ||
      f.fileName.length > 256 ||
      /[\\/\p{Cc}]/u.test(f.fileName) ||
      seen.has(f.nodeId)
    )
      return fail();
    seen.add(f.nodeId);
  }
  return raw as unknown as SignatureFiles;
}
export async function probeSignature(
  s: SignatureScope,
  nodeId: string,
  requestId: string,
): Promise<SignatureResult> {
  if (!validScope(s) || !decimal(nodeId) || !/^[a-zA-Z0-9-]{1,64}$/.test(requestId)) return fail();
  const raw = await invoke<unknown>("get_experimental_app_signature_v1", {
    ...args(s),
    nodeId,
    requestId,
  });
  if (
    !record(raw) ||
    !exact(raw, [
      "scanTaskId",
      "subjectId",
      "catalogGeneration",
      "nodeId",
      "requestId",
      "status",
      "publisherOrganization",
    ]) ||
    !matches(raw, s) ||
    raw.nodeId !== nodeId ||
    raw.requestId !== requestId ||
    !signatureStatuses.includes(raw.status as SignatureStatus) ||
    !(
      raw.publisherOrganization === null ||
      (raw.status === "acceptedLocalPolicy" &&
        typeof raw.publisherOrganization === "string" &&
        raw.publisherOrganization.length > 0 &&
        raw.publisherOrganization.length <= 128 &&
        raw.publisherOrganization.trim() === raw.publisherOrganization &&
        !/[\\/:@%<>|?\p{Cc}\u061c\u200b-\u200f\u202a-\u202e\u2060-\u206f\ufeff]/u.test(
          raw.publisherOrganization,
        ))
    )
  )
    return fail();
  return raw as unknown as SignatureResult;
}
export async function cancelSignature(s: SignatureScope, requestId: string): Promise<void> {
  if (!validScope(s) || !/^[a-zA-Z0-9-]{1,64}$/.test(requestId)) return;
  await invoke<unknown>("cancel_experimental_app_signature_v1", {
    scanTaskId: s.scanTaskId,
    generation: s.catalogGeneration,
    requestId,
  });
}
