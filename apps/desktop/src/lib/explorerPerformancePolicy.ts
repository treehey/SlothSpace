/**
 * M2 keeps performance decisions explicit and shared by the renderer,
 * benchmarks, and tests. These limits change visual richness only; the
 * complete node set remains available through search and the paged
 * accessible list.
 */
export const TREEMAP_MIN_VISIBLE_AREA = 420;
export const TREEMAP_RICH_RENDER_LIMIT = 240;
export const TREEMAP_ACCESSIBLE_PAGE_SIZE = 100;

export const usesSimplifiedTreemapRendering = (visibleNodeCount: number) =>
  visibleNodeCount > TREEMAP_RICH_RENDER_LIMIT;
