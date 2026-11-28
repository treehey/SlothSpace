import { describe, expect, it } from "vitest";
import { compareSnapshots, flattenTree } from "@slothspace/treemap-engine";
import {
  snapshotAfter,
  snapshotBefore,
  syntheticDatasets,
  syntheticFixtureFeatures,
} from "./synthetic";

describe("synthetic fixtures", () => {
  it("provides every required scale and timeline pair", () => {
    expect(Object.keys(syntheticDatasets)).toEqual(
      expect.arrayContaining([
        "small",
        "medium",
        "large",
        "pathological",
        "snapshot-before",
        "snapshot-after",
      ]),
    );
    expect(syntheticDatasets.pathological!.logicalNodeCount).toBe(1_000_000);
    expect(syntheticDatasets.small!.root.fileCount).toBe(100);
    expect(syntheticDatasets.medium!.root.fileCount).toBe(10_000);
    expect(syntheticDatasets.large!.root.fileCount).toBe(100_000);
    expect(syntheticDatasets.pathological!.root.fileCount).toBe(1_000_000);
  });

  it("contains concrete protected, unavailable, link, hard-link, Unicode and long-path nodes", () => {
    const nodes = flattenTree(syntheticDatasets.pathological!.root);
    expect(nodes.some((node) => node.risk === "blocked")).toBe(true);
    expect(nodes.some((node) => node.scanState === "unavailable")).toBe(true);
    expect(nodes.some((node) => node.scanState === "link-skipped")).toBe(true);
    const hardLinks = nodes.filter((node) => node.hardLinkGroup === "fixture-physical-file-001");
    expect(hardLinks).toHaveLength(2);
    expect(nodes.some((node) => /[🌿🦥]/u.test(node.name))).toBe(true);
    expect(nodes.some((node) => node.path.length > 260)).toBe(true);
    expect(nodes.some((node) => node.path.includes("TreeHey"))).toBe(false);
    expect(syntheticFixtureFeatures).toEqual(
      expect.arrayContaining(["hard-links", "unicode", "long-paths"]),
    );
  });

  it("represents pathological depth and width with compact aggregate groups", () => {
    const root = syntheticDatasets.pathological!.root;
    const lab = root.children?.find((node) => node.id === "synthetic-lab");
    expect(lab?.children?.length).toBeGreaterThanOrEqual(128);
    const depth = (node: typeof root, level = 1): number =>
      Math.max(level, ...(node.children?.map((child) => depth(child, level + 1)) ?? []));
    expect(depth(root)).toBeGreaterThanOrEqual(50);
    expect(flattenTree(root).some((node) => node.kind === "aggregate")).toBe(true);
  });

  it("creates meaningful snapshot growth and deletion", () => {
    const changes = compareSnapshots(snapshotBefore.root, snapshotAfter.root);
    expect(changes.find((item) => item.nodeId === "appdata/adobe-cache")?.delta).toBeGreaterThan(0);
    expect(changes.find((item) => item.nodeId === "downloads/old-sdk")?.state).toBe("removed");
    expect(changes.find((item) => item.nodeId === "downloads/captures")?.state).toBe("added");
  });
});
