import type { FileNode } from "@slothspace/shared-types";
import {
  layoutTreemap,
  type LayoutNode,
  type Rect,
  type SizeMetric,
} from "@slothspace/treemap-engine";

/**
 * The Space Map's worker contract deliberately transfers display-only data. It
 * never includes a filesystem capability, native command, or operation intent.
 */
export type ExplorerTypeFilter = "all" | "files" | "directories" | "links";
export type ExplorerAgeFilter = "all" | "week" | "quarter" | "year" | "unknown";

export interface ExplorerSearchRequest {
  query: string;
  typeFilter: ExplorerTypeFilter;
  ageFilter: ExplorerAgeFilter;
  nowMs: number;
  limit: number;
}

export interface ExplorerSearchResult {
  matches: FileNode[];
  totalMatches: number;
  truncated: boolean;
}

export interface ExplorerLayoutRequest {
  requestId: number;
  cacheKey: string;
  nodes: FileNode[];
  bounds: Rect;
  minArea: number;
  gap: number;
  previousOrder: string[];
  sizeMetric: SizeMetric;
}

export type ExplorerWorkerRequest =
  | { type: "index"; requestId: number; revision: number; root: FileNode }
  | { type: "search"; requestId: number; revision: number; request: ExplorerSearchRequest }
  | { type: "layout"; request: ExplorerLayoutRequest }
  | { type: "cancel"; requestId: number };

export type ExplorerWorkerResponse =
  | { type: "indexed"; requestId: number; revision: number; nodeCount: number }
  | {
      type: "search-result";
      requestId: number;
      revision: number;
      result: ExplorerSearchResult;
    }
  | { type: "layout-result"; requestId: number; cacheKey: string; layout: LayoutNode[] }
  | { type: "cancelled"; requestId: number }
  | { type: "error"; requestId: number | null; message: string };

const exactNodeSize = (node: FileNode, metric: SizeMetric): bigint => {
  if (metric === "allocated") {
    if (node.allocatedSizeExact !== undefined && node.allocatedSizeExact !== null) {
      return BigInt(node.allocatedSizeExact);
    }
    return node.allocatedSize === null ? 0n : BigInt(Math.max(0, Math.trunc(node.allocatedSize)));
  }
  if (node.logicalSizeExact !== undefined) return BigInt(node.logicalSizeExact);
  return BigInt(Math.max(0, Math.trunc(node.logicalSize)));
};

const matchesType = (node: FileNode, filter: ExplorerTypeFilter) =>
  filter === "all" ||
  (filter === "files" && node.kind === "file") ||
  (filter === "directories" && node.kind === "directory") ||
  (filter === "links" && node.kind === "link");

const matchesAge = (node: FileNode, filter: ExplorerAgeFilter, nowMs: number) => {
  if (filter === "all") return true;
  if (filter === "unknown") return node.modifiedAt === null;
  if (node.modifiedAt === null) return false;
  const modifiedAt = Date.parse(node.modifiedAt);
  if (!Number.isFinite(modifiedAt)) return false;
  const age = nowMs - modifiedAt;
  const day = 86_400_000;
  return filter === "week"
    ? age <= 7 * day
    : filter === "quarter"
      ? age <= 90 * day
      : age >= 365 * day;
};

const normalizedNodeText = (node: FileNode) =>
  `${node.name}\n${node.path}\n${node.extension ?? ""}`.toLocaleLowerCase();

interface Candidate {
  node: FileNode;
  score: number;
}

/** A lower score is more relevant; all tie breakers make results reproducible. */
const compareCandidate = (left: Candidate, right: Candidate): number =>
  left.score - right.score ||
  left.node.name.localeCompare(right.node.name, undefined, { sensitivity: "base" }) ||
  left.node.id.localeCompare(right.node.id);

const relevance = (node: FileNode, query: string): number => {
  const name = node.name.toLocaleLowerCase();
  const path = node.path.toLocaleLowerCase();
  if (name === query) return 0;
  if (name.startsWith(query)) return 1;
  if (name.includes(query)) return 2;
  if ((node.extension ?? "").toLocaleLowerCase() === query.replace(/^\./, "")) return 3;
  return path.includes(query) ? 4 : 5;
};

const insertCandidate = (candidates: Candidate[], candidate: Candidate, limit: number) => {
  let low = 0;
  let high = candidates.length;
  while (low < high) {
    const middle = Math.floor((low + high) / 2);
    if (compareCandidate(candidate, candidates[middle]!) < 0) high = middle;
    else low = middle + 1;
  }
  if (low >= limit) return;
  candidates.splice(low, 0, candidate);
  if (candidates.length > limit) candidates.pop();
};

/** Iterative so a deeply nested real folder cannot overflow the UI or worker stack. */
export const indexExplorerNodes = (root: FileNode): FileNode[] => {
  const result: FileNode[] = [];
  const pending = [root];
  while (pending.length > 0) {
    const node = pending.pop()!;
    result.push(node);
    const children = node.children ?? [];
    for (let index = children.length - 1; index >= 0; index -= 1) pending.push(children[index]!);
  }
  return result;
};

export const searchExplorerIndex = (
  index: readonly FileNode[],
  request: ExplorerSearchRequest,
): ExplorerSearchResult => {
  const query = request.query.trim().toLocaleLowerCase();
  if (!query) return { matches: [], totalMatches: 0, truncated: false };
  const limit = Math.max(1, Math.min(1_000, Math.trunc(request.limit)));
  const candidates: Candidate[] = [];
  let totalMatches = 0;
  for (const node of index) {
    if (
      !matchesType(node, request.typeFilter) ||
      !matchesAge(node, request.ageFilter, request.nowMs) ||
      !normalizedNodeText(node).includes(query)
    )
      continue;
    totalMatches += 1;
    insertCandidate(candidates, { node, score: relevance(node, query) }, limit);
  }
  return {
    matches: candidates.map((candidate) => candidate.node),
    totalMatches,
    truncated: totalMatches > candidates.length,
  };
};

export const calculateExplorerLayout = (request: ExplorerLayoutRequest): LayoutNode[] =>
  layoutTreemap(request.nodes, request.bounds, {
    minArea: request.minArea,
    gap: request.gap,
    previousOrder: request.previousOrder,
    sizeMetric: request.sizeMetric,
  });

export const isExplorerWorkerResponse = (value: unknown): value is ExplorerWorkerResponse =>
  typeof value === "object" && value !== null && "type" in value;

export const isExplorerWorkerRequest = (value: unknown): value is ExplorerWorkerRequest =>
  typeof value === "object" && value !== null && "type" in value;

export const explorerExactNodeSize = exactNodeSize;
