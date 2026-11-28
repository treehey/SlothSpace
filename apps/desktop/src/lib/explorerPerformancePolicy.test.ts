import { describe, expect, it } from "vitest";
import {
  TREEMAP_ACCESSIBLE_PAGE_SIZE,
  TREEMAP_RICH_RENDER_LIMIT,
  usesSimplifiedTreemapRendering,
} from "./explorerPerformancePolicy";

describe("M2 Space Map performance policy", () => {
  it("keeps the rich-render boundary deterministic", () => {
    expect(usesSimplifiedTreemapRendering(TREEMAP_RICH_RENDER_LIMIT)).toBe(false);
    expect(usesSimplifiedTreemapRendering(TREEMAP_RICH_RENDER_LIMIT + 1)).toBe(true);
  });

  it("keeps the equivalent list page bounded", () => {
    expect(TREEMAP_ACCESSIBLE_PAGE_SIZE).toBe(100);
  });
});
