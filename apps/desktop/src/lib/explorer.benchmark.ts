import { describe, expect, it } from "vitest";
import type { FileNode } from "@slothspace/shared-types";
import { cullLayout } from "@slothspace/treemap-engine";
import {
  TREEMAP_ACCESSIBLE_PAGE_SIZE,
  TREEMAP_MIN_VISIBLE_AREA,
  TREEMAP_RICH_RENDER_LIMIT,
  usesSimplifiedTreemapRendering,
} from "./explorerPerformancePolicy";
import {
  calculateExplorerLayout,
  indexExplorerNodes,
  searchExplorerIndex,
} from "./explorerWorkerProtocol";

interface SampleSummary {
  p50Ms: number;
  p95Ms: number;
  samplesMs: number[];
}

interface MemorySample {
  rssBytes: number;
  heapUsedBytes: number;
}

const memorySample = (): MemorySample => {
  const sample = process.memoryUsage();
  return { rssBytes: sample.rss, heapUsedBytes: sample.heapUsed };
};

const percentile = (values: number[], ratio: number) => {
  const ordered = [...values].sort((left, right) => left - right);
  return ordered[Math.min(ordered.length - 1, Math.ceil(ordered.length * ratio) - 1)] ?? 0;
};

const measure = (samples: number, run: () => void): SampleSummary => {
  const values: number[] = [];
  for (let index = 0; index < samples; index += 1) {
    const start = performance.now();
    run();
    values.push(Number((performance.now() - start).toFixed(3)));
  }
  return {
    p50Ms: percentile(values, 0.5),
    p95Ms: percentile(values, 0.95),
    samplesMs: values,
  };
};

const node = (id: number): FileNode => ({
  id: String(id),
  parentId: "0",
  name: id % 997 === 0 ? `unicode-空间-${id}.bin` : `item-${id}.bin`,
  path: `D:\\benchmark\\group-${id % 64}\\item-${id}.bin`,
  kind: "file",
  logicalSize: (id % 8192) + 1,
  logicalSizeExact: String((id % 8192) + 1),
  allocatedSize: (id % 8192) + 4096,
  allocatedSizeExact: String((id % 8192) + 4096),
  fileCount: 1,
  directoryCount: 0,
  modifiedAt: id % 13 === 0 ? null : "2026-07-10T00:00:00.000Z",
  extension: "bin",
  category: "unknown",
  risk: "high",
  scanState: "complete",
});

const createFixture = (count: number): FileNode => ({
  id: "0",
  parentId: null,
  name: "benchmark",
  path: "D:\\benchmark",
  kind: "directory",
  logicalSize: count,
  logicalSizeExact: String(count),
  allocatedSize: count,
  allocatedSizeExact: String(count),
  fileCount: count,
  directoryCount: 1,
  modifiedAt: null,
  category: "unknown",
  risk: "high",
  scanState: "complete",
  children: Array.from({ length: count }, (_, index) => node(index + 1)),
});

const benchmarkScenario = (
  count: number,
  options: { label: string; minArea: number; layoutSamples: number },
) => {
  const memory: MemorySample[] = [memorySample()];
  const fixtureStart = performance.now();
  const root = createFixture(count);
  const fixtureMs = Number((performance.now() - fixtureStart).toFixed(3));
  memory.push(memorySample());
  const indexStart = performance.now();
  const index = indexExplorerNodes(root);
  const indexMs = Number((performance.now() - indexStart).toFixed(3));
  memory.push(memorySample());
  let layout = calculateExplorerLayout({
    requestId: 1,
    cacheKey: `${options.label}-warmup`,
    nodes: root.children ?? [],
    bounds: { x: 0, y: 0, width: 1600, height: 900 },
    minArea: options.minArea,
    gap: 2,
    previousOrder: [],
    sizeMetric: "logical",
  });
  memory.push(memorySample());
  const layoutTiming = measure(options.layoutSamples, () => {
    layout = calculateExplorerLayout({
      requestId: 1,
      cacheKey: `${options.label}-layout`,
      nodes: root.children ?? [],
      bounds: { x: 0, y: 0, width: 1600, height: 900 },
      minArea: options.minArea,
      gap: 2,
      previousOrder: [],
      sizeMetric: "logical",
    });
    memory.push(memorySample());
  });
  const searchTiming = measure(20, () => {
    searchExplorerIndex(index, {
      query: "unicode-空间",
      typeFilter: "files",
      ageFilter: "all",
      nowMs: Date.parse("2026-07-14T00:00:00.000Z"),
      limit: 200,
    });
  });
  memory.push(memorySample());
  const cullingTiming = measure(20, () => {
    cullLayout(layout, { x: 400, y: 225, width: 800, height: 450 }, 24);
  });
  const accessiblePageTiming = measure(20, () => {
    index.slice(0, TREEMAP_ACCESSIBLE_PAGE_SIZE);
  });
  memory.push(memorySample());
  return {
    label: options.label,
    fixture: {
      nodes: index.length,
      layoutInputNodes: root.children?.length ?? 0,
      visibleLayoutNodes: layout.length,
      minArea: options.minArea,
      bounds: "1600x900",
      warmups: 1,
    },
    setup: { fixtureMs, indexMs },
    layout: layoutTiming,
    search: searchTiming,
    culling: cullingTiming,
    accessiblePage: accessiblePageTiming,
    renderingPolicy: {
      simplified: usesSimplifiedTreemapRendering(layout.length),
      richRenderLimit: TREEMAP_RICH_RENDER_LIMIT,
    },
    sampledMemory: {
      first: memory[0],
      highWaterRssBytes: Math.max(...memory.map((sample) => sample.rssBytes)),
      highWaterHeapUsedBytes: Math.max(...memory.map((sample) => sample.heapUsedBytes)),
      samples: memory.length,
    },
  };
};

describe.runIf(process.env.M2_BENCHMARK === "1")(
  "M2 explorer benchmark (explicit invocation only)",
  () => {
    it("records deterministic stress and 100k product-degradation timings", () => {
      const detailed = benchmarkScenario(10_000, {
        label: "10k-unaggregated-stress",
        minArea: 0,
        layoutSamples: 5,
      });
      const large = benchmarkScenario(100_000, {
        label: "100k-product-policy",
        minArea: TREEMAP_MIN_VISIBLE_AREA,
        layoutSamples: 5,
      });
      const result = {
        schemaVersion: 2,
        degradationPolicy: {
          minimumVisibleAreaLogicalPixelsSquared: TREEMAP_MIN_VISIBLE_AREA,
          richGradientsAndGeometryMotionMaximumVisibleNodes: TREEMAP_RICH_RENDER_LIMIT,
          accessibleListPageSize: TREEMAP_ACCESSIBLE_PAGE_SIZE,
          preservation:
            "Search and the paged equivalent list retain every indexed node when the map aggregates or simplifies rendering.",
        },
        scenarios: [detailed, large],
      };
      console.warn(`M2_BENCHMARK ${JSON.stringify(result)}`);
      expect(detailed.fixture.visibleLayoutNodes).toBe(10_000);
      expect(large.fixture.nodes).toBe(100_001);
      expect(large.fixture.visibleLayoutNodes).toBeLessThanOrEqual(TREEMAP_RICH_RENDER_LIMIT);
      expect(large.search.samplesMs.every((sample) => Number.isFinite(sample) && sample >= 0)).toBe(
        true,
      );
    });
  },
);
