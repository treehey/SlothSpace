# M2 Visual Specification — Spatial Instrument

**Status:** frozen implementation target for the M2 Space Map; this is not an
M2 acceptance record.
**Reference frame:** the selected combined visual target in the M2 design
review; implementation captures are retained under `output/m2-native-*.png`.
**Product inputs:** `docs/BRAND.md`, `docs/DESIGN.md`, and the native captures
under `output/m2-native-*.png`.

## Intent

The Space Map should feel like a quiet spatial instrument: premium in its
precision, not in ornament. The user sees storage as a tangible composition,
then moves from a rectangle to its path and facts without losing orientation.
The result must be recognisably SlothSpace—not a macOS imitation, a generic
dashboard, or a traditional PC-cleaner.

The visual target combines three reviewed directions:

- **quiet graphite depth:** the dark workspace gives the Treemap a focused
  stage without black-on-black muddiness;
- **editorial hierarchy:** three restrained panes make the map, tree, and
  inspector immediately legible;
- **warm precision:** light mode uses warm paper, graphite text, and the same
  geometry rather than becoming a separate visual product.

## Composition at the primary desktop frame

The review frame is 1440 × 1024. The window has four calm horizontal bands:

1. a 58–64 px global band for identity, the current view, search, and theme;
2. a 42–44 px contextual band for history, path, colour mode, and factual
   filters;
3. the three-pane exploration field; and
4. a 32 px status band that reports local/read-only state rather than a health
   score.

In the exploration field, the central canvas owns the most area. The left
directory rail is a quiet index, not a second dashboard. The right inspector
is factual and vertically scannable: node identity, two size measures, then
metadata. Fine dividers and small surface shifts separate regions; raised
cards are exceptional, not the default.

| Region         | Visual rule                                                                                  | Interaction rule                                                                               |
| -------------- | -------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------- |
| Global band    | One compact search field; selected view is a thin moss underline, not a filled tab.          | `Ctrl/Cmd+K` focuses search; theme retains focus and state.                                    |
| Context band   | Breadcrumb preserves place; controls group by intent and do not look like settings cards.    | History and metric changes are instantaneous and explain disabled values.                      |
| Directory rail | 32 px rows, a quiet size column, nested hierarchy, one clear selected row.                   | Click selects; double-click/Enter focuses; arrow keys expand and collapse.                     |
| Treemap stage  | Large, softly rounded map boundary; muted mineral regions; labels only when legible.         | Hover is a subtle outline; selection uses a higher-contrast outline without changing geometry. |
| Inspector      | Fine factual rhythm; tabular numbers; a single accent marker only where it conveys category. | Updates with selection; read-only explanation is plain and non-alarming.                       |
| Status band    | Low-contrast facts: local-only/read-only state, counts, and scan context.                    | Never advertises unmeasured frame-rate or safety claims.                                       |

## Colour, type, and material

- Dark mode uses graphite base surfaces with a perceptible but restrained
  surface ladder. Light mode uses warm paper with the same contrast hierarchy.
- Moss is reserved for selection, progress, focus, and trustworthy local-only
  state. Mineral violet, sage, slate, clay, and blue distinguish Treemap
  categories; colour never communicates risk on its own.
- UI type stays on the Windows system stack (`Segoe UI Variable`, then
  `Segoe UI`). Headings use tighter tracking and moderate weight; body and
  control text remain at readable desktop sizes. Storage values use tabular
  numerals where they align in columns.
- Borders are hairline and low contrast. Shadows are limited to temporary
  overlays and never used to make every surface look elevated.
- Existing SlothSpace mark remains small and structural. No illustration,
  cute mascot, Apple logo, or borrowed platform chrome is introduced.

## Motion and interaction

Motion explains spatial continuity. It must not be decorative or delay work.

- Hover/focus feedback: 120–160 ms opacity, border, or tint change.
- Treemap geometry changes: one 220–240 ms ease-out interpolation when the
  visible node count is small enough for it to remain responsive; large layouts
  settle immediately.
- View and panel transitions: one short opacity transition; no bouncing,
  parallax, animated gradients, or queued transitions.
- Input focus, click selection, keyboard movement, and drill-in always retain
  a visible target. Search must not make the layout jump.
- Reduced-motion preference and the in-app setting reduce all nonessential
  animation to an effectively immediate state while preserving focus and
  selection feedback.

## Responsive and accessibility requirements

- At wide desktop sizes, use three panes. At medium widths, preserve the map
  and move the inspector below it rather than compressing factual labels into
  unreadable text.
- The layout must remain usable at the project minimum window dimensions and
  at 100%, 125%, 150%, and 200% Windows scaling; this is a release validation
  requirement, not yet evidence of completion.
- Every state shown on canvas has a keyboard-accessible equivalent list.
  Focus indication meets contrast requirements and does not rely on Treemap
  colour alone.
- Long paths truncate visually only with a title/full path affordance; escaped
  invalid UTF-16 remains explicit.

## M2 scope guard

For a real scan, this design may show only local scan facts and read-only
exploration. It must not add ownership claims, cleanup candidates, uninstall,
Recycle Bin, open-location, App Map, Timeline, or destructive controls. The
synthetic M0 surface remains a deterministic test fixture and is explicitly
distinguished from the real M2 view.

## Implementation and review checklist

1. Apply the shared visual tokens and pane rhythm without altering scan data or
   state-changing boundaries.
2. Re-capture native dark, light, reduced-motion, keyboard, and real-scan
   states at the same viewport as the visual target.
3. Compare the native Space Map against this reference, fix material visual
   mismatches, then rerun `slothspace-design-qa`.
4. Keep `docs/M2_DESIGN_QA.md` as the truth for tested combinations and open
   limitations. This specification alone does not pass the M2 gate.
