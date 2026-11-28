import { describe, expect, it } from "vitest";
import type { FileNode } from "@slothspace/shared-types";
import {
  aggregateSmallNodes,
  compareSnapshots,
  cullLayout,
  findNode,
  findSpatialNeighbor,
  flattenTree,
  hitTestLayout,
  layoutTreemap,
} from "./index";

const node = (id: string, size: number): FileNode => ({
  id,
  parentId: "root",
  name: id,
  path: `C:\\${id}`,
  kind: "directory",
  logicalSize: size,
  allocatedSize: size,
  fileCount: 1,
  directoryCount: 0,
  modifiedAt: "2026-07-01T00:00:00.000Z",
  category: "ordinary",
  risk: "low",
  scanState: "complete",
});

describe("treemap layout", () => {
  it("covers the usable lane without overlap", () => {
    const result = layoutTreemap(
      [node("a", 60), node("b", 40)],
      { x: 0, y: 0, width: 1000, height: 500 },
      { minArea: 0, gap: 0 },
    );
    expect(result).toHaveLength(2);
    expect(result[0].width + result[1].width).toBeCloseTo(1000);
    expect(result[0].x + result[0].width).toBeCloseTo(result[1].x);
  });

  it("keeps a previous order across size changes", () => {
    const result = layoutTreemap(
      [node("a", 10), node("b", 90)],
      { x: 0, y: 0, width: 100, height: 100 },
      { minArea: 0, previousOrder: ["a", "b"] },
    );
    expect(result.map((item) => item.node.id)).toEqual(["a", "b"]);
  });

  it("aggregates tiny nodes into one inspectable item", () => {
    const result = aggregateSmallNodes(
      [node("large", 98), node("tiny-a", 1), node("tiny-b", 1)],
      1_000,
      20,
    );
    expect(result).toHaveLength(2);
    const aggregate = result.find((item) => item.kind === "aggregate");
    expect(aggregate?.logicalSize).toBe(2);
    expect(aggregate?.aggregateMemberIds).toEqual(["tiny-a", "tiny-b"]);
    expect(aggregate?.id).not.toContain("tiny-a");
  });

  it("uses lossless allocated values for geometry beyond safe integer precision", () => {
    const left = {
      ...node("left", 1),
      logicalSizeExact: "1",
      allocatedSize: Number.MAX_SAFE_INTEGER,
      allocatedSizeExact: "9007199254740993",
    };
    const right = {
      ...node("right", 1),
      logicalSizeExact: "1",
      allocatedSize: Number.MAX_SAFE_INTEGER,
      allocatedSizeExact: "9007199254740992",
    };
    const layout = layoutTreemap(
      [right, left],
      { x: 0, y: 0, width: 1000, height: 100 },
      { minArea: 0, gap: 0, sizeMetric: "allocated" },
    );
    expect(layout[0]?.node.id).toBe("left");
    expect(layout.every((item) => Number.isFinite(item.x + item.width))).toBe(true);
  });

  it("produces the same aggregate identity for every input permutation", () => {
    const first = aggregateSmallNodes(
      [node("large", 98), node("tiny-b", 1), node("tiny-a", 1)],
      1_000,
      20,
    );
    const second = aggregateSmallNodes(
      [node("tiny-a", 1), node("large", 98), node("tiny-b", 1)],
      1_000,
      20,
    );
    expect(first.find((item) => item.kind === "aggregate")?.id).toBe(
      second.find((item) => item.kind === "aggregate")?.id,
    );
  });

  it("culls, hit-tests, and navigates using stable geometry", () => {
    const layout = layoutTreemap(
      [node("a", 50), node("b", 30), node("c", 20)],
      { x: 0, y: 0, width: 100, height: 100 },
      { minArea: 0, gap: 0 },
    );
    expect(cullLayout(layout, { x: 0, y: 0, width: 55, height: 100 }).length).toBeGreaterThan(0);
    expect(hitTestLayout(layout, 10, 10)?.node.id).toBe("a");
    expect(findSpatialNeighbor(layout, "a", "right")?.node.id).not.toBe("a");
  });

  it("walks a deep hierarchy iteratively", () => {
    const root = { ...node("root", 1), parentId: null, children: [] as FileNode[] };
    let cursor = root;
    for (let index = 0; index < 10_000; index += 1) {
      const child = {
        ...node(`node-${index}`, 1),
        parentId: cursor.id,
        children: [] as FileNode[],
      };
      cursor.children = [child];
      cursor = child;
    }
    expect(flattenTree(root)).toHaveLength(10_001);
    expect(findNode(root, "node-9999")?.id).toBe("node-9999");
  });
});

describe("snapshot comparison", () => {
  it("classifies growth, deletion and addition by stable id", () => {
    const before = {
      ...node("root", 15),
      parentId: null,
      children: [node("a", 10), node("gone", 5)],
    };
    const after = {
      ...node("root", 22),
      parentId: null,
      children: [node("a", 20), node("new", 2)],
    };
    const changes = compareSnapshots(before, after);
    expect(changes.find((item) => item.nodeId === "a")?.state).toBe("grown");
    expect(changes.find((item) => item.nodeId === "gone")?.state).toBe("removed");
    expect(changes.find((item) => item.nodeId === "new")?.state).toBe("added");
  });
});
