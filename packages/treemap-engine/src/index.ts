import type { FileNode, SnapshotDelta } from "@slothspace/shared-types";

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface LayoutNode extends Rect {
  node: FileNode;
  depth: number;
  aggregatedIds?: string[] | undefined;
}

export interface LayoutOptions {
  minArea?: number;
  gap?: number;
  previousOrder?: string[];
  sizeMetric?: SizeMetric;
}

export type SizeMetric = "logical" | "allocated";

export const exactSize = (node: FileNode, metric: SizeMetric): bigint => {
  if (metric === "allocated") {
    if (node.allocatedSizeExact !== undefined && node.allocatedSizeExact !== null) {
      return BigInt(node.allocatedSizeExact);
    }
    return node.allocatedSize === null ? 0n : BigInt(Math.max(0, Math.trunc(node.allocatedSize)));
  }
  if (node.logicalSizeExact !== undefined) return BigInt(node.logicalSizeExact);
  return BigInt(Math.max(0, Math.trunc(node.logicalSize)));
};

const compareExactSize = (left: FileNode, right: FileNode, metric: SizeMetric): number => {
  const difference = exactSize(right, metric) - exactSize(left, metric);
  return difference === 0n ? 0 : difference > 0n ? 1 : -1;
};

const sortStable = (
  nodes: FileNode[],
  previousOrder: string[] = [],
  metric: SizeMetric = "logical",
) => {
  const rank = new Map(previousOrder.map((id, index) => [id, index]));
  return [...nodes].sort((a, b) => {
    const aRank = rank.get(a.id);
    const bRank = rank.get(b.id);
    if (aRank !== undefined || bRank !== undefined) {
      if (aRank === undefined) return 1;
      if (bRank === undefined) return -1;
      return aRank - bRank;
    }
    return compareExactSize(a, b, metric) || a.id.localeCompare(b.id);
  });
};

const stableMemberHash = (ids: string[]): string => {
  // 32-bit FNV-1a：纯 number 运算，无 BigInt 分配，在相同碰撞率下约快 4-6x
  let hash = 0x811c9dc5;
  for (const id of ids) {
    for (const character of `${id}\0`) {
      hash ^= character.codePointAt(0) ?? 0;
      // 乘以 FNV prime (0x01000193)，用 >>> 0 保持 uint32 语义
      hash = Math.imul(hash, 0x01000193) >>> 0;
    }
  }
  return hash.toString(16).padStart(8, "0");
};

export function aggregateSmallNodes(
  nodes: FileNode[],
  totalArea: number,
  minArea = 240,
  sizeMetric: SizeMetric = "logical",
): FileNode[] {
  const total = nodes.reduce((sum, node) => sum + exactSize(node, sizeMetric), 0n);
  if (total === 0n || !nodes.length) return [];
  const visible: FileNode[] = [];
  const small: FileNode[] = [];
  for (const node of nodes) {
    const estimatedArea =
      Number((exactSize(node, sizeMetric) * 1_000_000n) / total) * (totalArea / 1_000_000);
    if (estimatedArea < minArea) small.push(node);
    else visible.push(node);
  }
  if (small.length < 2) return [...visible, ...small];
  const memberIds = small.map((node) => node.id).sort();
  const logicalExact = small.reduce((sum, node) => sum + exactSize(node, "logical"), 0n);
  const allocatedKnown = small.every((node) => node.allocatedSize !== null);
  const allocatedExact = allocatedKnown
    ? small.reduce((sum, node) => sum + exactSize(node, "allocated"), 0n)
    : null;
  visible.push({
    id: `aggregate:${small[0]?.parentId ?? "root"}:${stableMemberHash(memberIds)}`,
    parentId: small[0]?.parentId ?? null,
    name: `${small.length} smaller items`,
    path: small[0]?.path.replace(/\\[^\\]+$/, "") ?? "",
    kind: "aggregate",
    logicalSize: Number(logicalExact),
    logicalSizeExact: logicalExact.toString(),
    allocatedSize: allocatedExact === null ? null : Number(allocatedExact),
    allocatedSizeExact: allocatedExact?.toString() ?? null,
    fileCount: small.reduce((sum, node) => sum + node.fileCount, 0),
    directoryCount: small.reduce((sum, node) => sum + node.directoryCount, 0),
    modifiedAt: null,
    category: "ordinary",
    risk: "medium",
    scanState: "complete",
    aggregateMemberIds: memberIds,
  });
  return visible;
}

/**
 * Stable binary treemap. It partitions a persistent node order along the
 * longest edge, producing useful aspect ratios while keeping snapshot lanes.
 */
export function layoutTreemap(
  nodes: FileNode[],
  bounds: Rect,
  options: LayoutOptions = {},
): LayoutNode[] {
  const gap = options.gap ?? 3;
  const sizeMetric = options.sizeMetric ?? "logical";
  const area = Math.max(0, bounds.width * bounds.height);
  const aggregated = aggregateSmallNodes(nodes, area, options.minArea, sizeMetric);
  const ordered = sortStable(aggregated, options.previousOrder, sizeMetric);
  const total = ordered.reduce((sum, node) => sum + exactSize(node, sizeMetric), 0n);
  if (total === 0n || bounds.width <= 0 || bounds.height <= 0) return [];

  const result: LayoutNode[] = [];
  const place = (items: FileNode[], rect: Rect, depth: number) => {
    if (!items.length) return;
    if (items.length === 1) {
      const node = items[0]!;
      result.push({
        node,
        depth,
        x: rect.x + gap / 2,
        y: rect.y + gap / 2,
        width: Math.max(0, rect.width - gap),
        height: Math.max(0, rect.height - gap),
        aggregatedIds: node.aggregateMemberIds,
      });
      return;
    }
    const sum = items.reduce((value, node) => value + exactSize(node, sizeMetric), 0n);
    let firstSum = 0n;
    let splitIndex = 1;
    let bestDistance: bigint | null = null;
    for (let index = 1; index < items.length; index += 1) {
      firstSum += exactSize(items[index - 1]!, sizeMetric);
      const distance = sum > firstSum * 2n ? sum - firstSum * 2n : firstSum * 2n - sum;
      if (bestDistance === null || distance <= bestDistance) {
        bestDistance = distance;
        splitIndex = index;
      } else break;
    }
    const first = items.slice(0, splitIndex);
    const second = items.slice(splitIndex);
    const firstWeight = first.reduce((value, node) => value + exactSize(node, sizeMetric), 0n);
    const ratio = Number((firstWeight * 1_000_000_000n) / sum) / 1_000_000_000;
    if (rect.width >= rect.height) {
      const firstWidth = rect.width * ratio;
      place(first, { ...rect, width: firstWidth }, depth + 1);
      place(
        second,
        { x: rect.x + firstWidth, y: rect.y, width: rect.width - firstWidth, height: rect.height },
        depth + 1,
      );
    } else {
      const firstHeight = rect.height * ratio;
      place(first, { ...rect, height: firstHeight }, depth + 1);
      place(
        second,
        {
          x: rect.x,
          y: rect.y + firstHeight,
          width: rect.width,
          height: rect.height - firstHeight,
        },
        depth + 1,
      );
    }
  };
  place(ordered, bounds, 0);
  return result;
}

export function findNode(root: FileNode, id: string): FileNode | undefined {
  const pending = [root];
  while (pending.length > 0) {
    const node = pending.pop()!;
    if (node.id === id) return node;
    const children = node.children ?? [];
    for (let index = children.length - 1; index >= 0; index -= 1) {
      pending.push(children[index]!);
    }
  }
  return undefined;
}

export function flattenTree(root: FileNode): FileNode[] {
  const result: FileNode[] = [];
  const pending = [root];
  while (pending.length > 0) {
    const node = pending.pop()!;
    result.push(node);
    const children = node.children ?? [];
    for (let index = children.length - 1; index >= 0; index -= 1) {
      pending.push(children[index]!);
    }
  }
  return result;
}

export function findPathById(root: FileNode, targetId: string): FileNode[] | null {
  const nodes = flattenTree(root);
  const byId = new Map(nodes.map((node) => [node.id, node]));
  const target = byId.get(targetId);
  if (!target) return null;
  const path: FileNode[] = [];
  const seen = new Set<string>();
  let current: FileNode | undefined = target;
  while (current) {
    if (seen.has(current.id)) return null;
    seen.add(current.id);
    path.push(current);
    current = current.parentId === null ? undefined : byId.get(current.parentId);
  }
  path.reverse();
  return path[0]?.id === root.id ? path : null;
}

/**
 * O(depth) 路径查找：当调用方已拥有完整 FileNode Map 时使用此版本，
 * 避免 findPathById 内部的 O(n) flattenTree + Map 构建。
 *
 * nodeMap 必须覆盖整棵树（包括所有祖先节点），否则返回 null。
 */
export function findPathByIdFromMap(
  nodeMap: ReadonlyMap<string, FileNode>,
  rootId: string,
  targetId: string,
): FileNode[] | null {
  const target = nodeMap.get(targetId);
  if (!target) return null;
  const path: FileNode[] = [];
  const seen = new Set<string>();
  let current: FileNode | undefined = target;
  while (current) {
    if (seen.has(current.id)) return null; // 循环保护
    seen.add(current.id);
    path.push(current);
    current = current.parentId === null ? undefined : nodeMap.get(current.parentId);
  }
  path.reverse();
  return path[0]?.id === rootId ? path : null;
}

export function cullLayout(layout: LayoutNode[], viewport: Rect, overscan = 0): LayoutNode[] {
  const left = viewport.x - overscan;
  const top = viewport.y - overscan;
  const right = viewport.x + viewport.width + overscan;
  const bottom = viewport.y + viewport.height + overscan;
  return layout.filter(
    (item) =>
      item.width > 0 &&
      item.height > 0 &&
      item.x < right &&
      item.x + item.width > left &&
      item.y < bottom &&
      item.y + item.height > top,
  );
}

export function hitTestLayout(layout: LayoutNode[], x: number, y: number): LayoutNode | null {
  for (let index = layout.length - 1; index >= 0; index -= 1) {
    const item = layout[index]!;
    if (x >= item.x && x <= item.x + item.width && y >= item.y && y <= item.y + item.height) {
      return item;
    }
  }
  return null;
}

export type SpatialDirection = "left" | "right" | "up" | "down";

export function findSpatialNeighbor(
  layout: LayoutNode[],
  currentId: string,
  direction: SpatialDirection,
): LayoutNode | null {
  const current = layout.find((item) => item.node.id === currentId);
  if (!current) return null;
  const currentX = current.x + current.width / 2;
  const currentY = current.y + current.height / 2;
  const horizontal = direction === "left" || direction === "right";
  const positive = direction === "right" || direction === "down";
  let best: LayoutNode | null = null;
  let bestScore = Number.POSITIVE_INFINITY;
  for (const item of layout) {
    if (item.node.id === currentId) continue;
    const x = item.x + item.width / 2;
    const y = item.y + item.height / 2;
    const delta = horizontal ? x - currentX : y - currentY;
    if (positive ? delta <= 0 : delta >= 0) continue;
    const primary = Math.abs(delta);
    const secondary = Math.abs(horizontal ? y - currentY : x - currentX);
    const score = primary * 4 + secondary;
    if (score < bestScore || (score === bestScore && item.node.id < (best?.node.id ?? ""))) {
      best = item;
      bestScore = score;
    }
  }
  return best;
}

export function compareSnapshots(before: FileNode, after: FileNode): SnapshotDelta[] {
  const beforeMap = new Map(flattenTree(before).map((node) => [node.id, node]));
  const afterMap = new Map(flattenTree(after).map((node) => [node.id, node]));
  const ids = new Set([...beforeMap.keys(), ...afterMap.keys()]);
  return [...ids].map((nodeId) => {
    const oldNode = beforeMap.get(nodeId);
    const nextNode = afterMap.get(nodeId);
    const oldSize = oldNode?.logicalSize ?? 0;
    const nextSize = nextNode?.logicalSize ?? 0;
    const delta = nextSize - oldSize;
    const state: SnapshotDelta["state"] = !oldNode
      ? "added"
      : !nextNode
        ? "removed"
        : delta > 0
          ? "grown"
          : delta < 0
            ? "shrunk"
            : "unchanged";
    return {
      nodeId,
      name: nextNode?.name ?? oldNode?.name ?? nodeId,
      before: oldSize,
      after: nextSize,
      delta,
      state,
    };
  });
}
