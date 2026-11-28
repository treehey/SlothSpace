import { describe, expect, it } from "vitest";
import type { FileNode } from "@slothspace/shared-types";
import {
  calculateExplorerLayout,
  indexExplorerNodes,
  searchExplorerIndex,
} from "./explorerWorkerProtocol";

const node = (overrides: Partial<FileNode> = {}): FileNode => ({
  id: "root",
  parentId: null,
  name: "root",
  path: "D:\\fixture",
  kind: "directory",
  logicalSize: 0,
  logicalSizeExact: "0",
  allocatedSize: 0,
  allocatedSizeExact: "0",
  fileCount: 0,
  directoryCount: 0,
  modifiedAt: null,
  category: "unknown",
  risk: "high",
  scanState: "complete",
  children: [],
  ...overrides,
});

describe("Space Map Worker protocol", () => {
  it("indexes a deep hierarchy iteratively and returns deterministic, filtered search results", () => {
    const root = node();
    let cursor = root;
    for (let index = 1; index <= 4_000; index += 1) {
      const next = node({
        id: String(index),
        parentId: cursor.id,
        name: index === 4_000 ? "报告-最终.pdf" : `目录-${index}`,
        path: `D:\\fixture\\${index}`,
        kind: index === 4_000 ? "file" : "directory",
        extension: index === 4_000 ? "pdf" : undefined,
        modifiedAt: index === 4_000 ? "2026-07-14T00:00:00.000Z" : null,
      });
      cursor.children = [next];
      cursor = next;
    }

    const index = indexExplorerNodes(root);
    expect(index).toHaveLength(4_001);
    expect(
      searchExplorerIndex(index, {
        query: "报告",
        typeFilter: "files",
        ageFilter: "week",
        nowMs: Date.parse("2026-07-15T00:00:00.000Z"),
        limit: 200,
      }),
    ).toEqual({ matches: [cursor], totalMatches: 1, truncated: false });
  });

  it("keeps the most relevant bounded result set while reporting the complete match count", () => {
    const root = node({
      children: [
        node({
          id: "1",
          parentId: "root",
          name: "archive-notes",
          path: "D:\\fixture\\archive-notes",
        }),
        node({ id: "2", parentId: "root", name: "archive", path: "D:\\fixture\\archive" }),
        node({
          id: "3",
          parentId: "root",
          name: "archive-backup",
          path: "D:\\fixture\\archive-backup",
        }),
      ],
    });
    const result = searchExplorerIndex(indexExplorerNodes(root), {
      query: "archive",
      typeFilter: "all",
      ageFilter: "all",
      nowMs: 0,
      limit: 2,
    });
    expect(result.totalMatches).toBe(3);
    expect(result.truncated).toBe(true);
    expect(result.matches.map((item) => item.id)).toEqual(["2", "3"]);
  });

  it("uses lossless allocated values for layout without adding color or ownership to the cache key", () => {
    const layout = calculateExplorerLayout({
      requestId: 1,
      cacheKey: "fixture:allocated",
      nodes: [
        node({
          id: "small",
          parentId: "root",
          name: "small",
          allocatedSizeExact: "1",
          allocatedSize: 1,
        }),
        node({
          id: "large",
          parentId: "root",
          name: "large",
          allocatedSizeExact: "18446744073709551615",
          allocatedSize: Number.MAX_VALUE,
        }),
      ],
      bounds: { x: 0, y: 0, width: 800, height: 400 },
      minArea: 0,
      gap: 0,
      previousOrder: [],
      sizeMetric: "allocated",
    });
    expect(layout).toHaveLength(2);
    expect(layout.find((item) => item.node.id === "large")!.width).toBeGreaterThan(
      layout.find((item) => item.node.id === "small")!.width,
    );
  });
});
