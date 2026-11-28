# M2 Design Direction — Quiet Studio

## Purpose

M2 makes the real Space Map the primary way to understand storage. The visual
language must feel calm and deliberate: a focused instrument for orientation,
not a traditional "PC cleaner" dashboard or a decorative mascot experience.

## Decisions

- Use graphite in dark mode and warm paper in light mode. Moss is reserved for
  purposeful selection, progress, and safe/positive states; it is never used as
  a blanket decorative accent.
- Give the Treemap the largest uninterrupted area. Supporting navigation and
  details use quieter surfaces, clear borders, and an explicit reading order.
- Keep labels and secondary metadata readable at ordinary desktop sizes. Dense
  data may be compact, but it must not depend on tiny text to fit.
- Treat selection as a spatial relationship: outlines and the details panel
  reinforce the selected rectangle without obscuring its size or neighbours.
- Use restrained 180–280 ms transitions for navigation and state changes.
  Reduced-motion mode removes scaling and prolonged transforms while preserving
  clear focus and selection changes.
- Preserve rendering headroom: the canvas uses flat fills for large layouts,
  limits more nuanced shading to small layouts, and batches resize updates per
  animation frame.

## Explicit non-goals

This direction does not add cleanup, uninstall, ownership, snapshot, cloud, or
AI capabilities. It does not alter the established SlothSpace brand or make the
mascot the primary visual element.

## Validation evidence

The initial native dark-mode review is retained in:

- `output/m2-native-start-dark-before.png`
- `output/m2-native-space-map-before.png`

The post-change native QA matrix, screenshots, remaining limitations, and
result are recorded in `docs/M2_DESIGN_QA.md` once the rebuilt application has
been exercised.
