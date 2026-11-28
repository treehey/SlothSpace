import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { FileNode, SnapshotDelta, ViewMode } from "@slothspace/shared-types";
import {
  exactSize,
  findSpatialNeighbor,
  hitTestLayout,
  layoutTreemap,
  type LayoutNode,
  type Rect,
  type SizeMetric,
} from "@slothspace/treemap-engine";
import { formatBytes, formatCount, formatDecimalBytes, formatRelativeDate } from "../lib/format";
import { getExplorerWorkerClient } from "../lib/explorerWorkerClient";
import {
  TREEMAP_ACCESSIBLE_PAGE_SIZE,
  TREEMAP_MIN_VISIBLE_AREA,
  usesSimplifiedTreemapRendering,
} from "../lib/explorerPerformancePolicy";
import { useI18n } from "../lib/i18n";
import { spatialColorFor } from "../lib/spatialPalette";
import { useAppStore } from "../store/appStore";

interface Props {
  focus: FileNode;
  nodes?: FileNode[];
  mode: ViewMode;
  sizeMetric?: SizeMetric;
  readOnlyM2?: boolean;
  layoutCacheKey: string;
  selectedId: string | null;
  selectedIds?: readonly string[];
  /** 来自目录树或顶部占比条的悬停联动：与指针悬停同样的聚光效果，但不弹出提示。 */
  highlightId?: string | null;
  /** 画布悬停变化回调：驱动目录树与顶部占比条同步共鸣高亮。 */
  onHoverChange?: ((nodeId: string | null) => void) | undefined;
  reducedMotion: boolean;
  changes?: Map<string, SnapshotDelta>;
  onSelect: (node: FileNode, mode?: "replace" | "toggle") => void;
  onSelectMany?: (nodes: FileNode[], append: boolean) => void;
  onDrill: (node: FileNode) => void;
  onBack?: () => void;
}

interface Size {
  width: number;
  height: number;
}
interface AnimatedRect {
  x: number;
  y: number;
  width: number;
  height: number;
  opacity: number;
}
/** 目录块内部预览：子项相对内部区域的归一化矩形（0..1），随父块动画一起缩放。 */
interface NestedTile {
  fx: number;
  fy: number;
  fw: number;
  fh: number;
  name: string;
  isDirectory: boolean;
}

const BLOCK_PADDING = 11;
const NESTED_INSET = 8;
const NESTED_MAX_BLOCKS = 16;
const NESTED_MAX_CHILDREN = 36;

/** 标题区字号随块面积变化：大块让容量数字成为视觉重心，小块保持克制。 */
const sizeFontFor = (width: number, height: number) =>
  Math.round(Math.min(22, Math.max(11, Math.sqrt(width * height) / 26)));
const headerHeightFor = (width: number, height: number) =>
  BLOCK_PADDING + 17 + sizeFontFor(width, height) + 10;

const formatNodeBytes = (
  node: FileNode,
  metric: SizeMetric = "logical",
  unknownText = "无法确定",
) => {
  if (metric === "allocated") {
    if (node.allocatedSizeExact !== undefined && node.allocatedSizeExact !== null) {
      return formatDecimalBytes(node.allocatedSizeExact);
    }
    return node.allocatedSize === null ? unknownText : formatBytes(node.allocatedSize);
  }
  return node.logicalSizeExact
    ? formatDecimalBytes(node.logicalSizeExact)
    : formatBytes(node.logicalSize);
};

function mix(hex: string, amount: number) {
  const value = Number.parseInt(hex.slice(1), 16);
  const target = amount < 0 ? 0 : 255;
  const factor = Math.abs(amount);
  const r = Math.round(((value >> 16) & 255) * (1 - factor) + target * factor);
  const g = Math.round(((value >> 8) & 255) * (1 - factor) + target * factor);
  const b = Math.round((value & 255) * (1 - factor) + target * factor);
  return `rgb(${r}, ${g}, ${b})`;
}

const easeOut = (value: number) => 1 - (1 - value) ** 4;
const interpolate = (from: AnimatedRect, to: AnimatedRect, progress: number): AnimatedRect => ({
  x: from.x + (to.x - from.x) * progress,
  y: from.y + (to.y - from.y) * progress,
  width: from.width + (to.width - from.width) * progress,
  height: from.height + (to.height - from.height) * progress,
  opacity: from.opacity + (to.opacity - from.opacity) * progress,
});

export function TreemapCanvas({
  focus,
  nodes,
  mode,
  sizeMetric = "logical",
  readOnlyM2 = false,
  layoutCacheKey,
  selectedId,
  selectedIds = [],
  highlightId = null,
  onHoverChange,
  reducedMotion,
  changes,
  onSelect,
  onSelectMany,
  onDrill,
  onBack,
}: Props) {
  const hostRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const previousRects = useRef(new Map<string, AnimatedRect>());
  const previousFocusIdRef = useRef<string>(focus.id);
  const previousOrder = useRef<string[]>([]);
  const currentRects = useRef(new Map<string, AnimatedRect>());
  const activeIdRef = useRef<string | null>(null);
  const spotlightRef = useRef(0);
  const theme = useAppStore((state) => state.theme);
  const locale = useAppStore((state) => state.locale);
  const t = useI18n(locale);
  const [size, setSize] = useState<Size>({ width: 900, height: 600 });
  const [hovered, setHovered] = useState<LayoutNode | null>(null);
  const [pointerPos, setPointerPos] = useState<{ x: number; y: number } | null>(null);
  const [pointerSeen, setPointerSeen] = useState(false);
  const [listOpen, setListOpen] = useState(false);
  const [listPage, setListPage] = useState(0);
  const [layout, setLayout] = useState<LayoutNode[]>([]);
  const [selectionBox, setSelectionBox] = useState<Rect | null>(null);
  const selectionStart = useRef<{ x: number; y: number; append: boolean } | null>(null);
  const layoutNodes = nodes ?? (focus.children?.length ? focus.children : [focus]);

  useEffect(() => {
    const host = hostRef.current;
    if (!host) return;
    let frame = 0;
    const observer = new ResizeObserver(([entry]) => {
      if (!entry) return;
      const { width, height } = entry.contentRect;
      if (width <= 0 || height <= 0) return;
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        setSize((current) =>
          Math.abs(current.width - width) < 0.5 && Math.abs(current.height - height) < 0.5
            ? current
            : { width, height },
        );
      });
    });
    observer.observe(host);
    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
    };
  }, []);

  const workerLayoutKey = `${layoutCacheKey}:${Math.round(size.width)}x${Math.round(size.height)}`;
  useEffect(() => {
    let current = true;
    void getExplorerWorkerClient()
      .layout({
        cacheKey: workerLayoutKey,
        nodes: layoutNodes,
        bounds: {
          x: 4,
          y: 4,
          width: Math.max(0, size.width - 8),
          height: Math.max(0, size.height - 8),
        },
        minArea: TREEMAP_MIN_VISIBLE_AREA,
        gap: 4,
        previousOrder: previousOrder.current,
        sizeMetric,
      })
      .then((next) => {
        if (current && next) setLayout(next);
      });
    return () => {
      current = false;
    };
  }, [layoutNodes, size.height, size.width, sizeMetric, workerLayoutKey]);
  const canDrill = layout.some((item) => item.node.children?.length);
  const selectedNode = layout.find((item) => item.node.id === selectedId)?.node ?? layout[0]?.node;

  // 为足够大的目录块预先计算内部子项分布（归一化坐标，仅取体量最大的若干块与子项）。
  // 只做展示：命中测试、选择与钻取仍然以顶层区块为准，保持键盘与读屏行为不变。
  const nestedTiles = useMemo(() => {
    const result = new Map<string, NestedTile[]>();
    if (usesSimplifiedTreemapRendering(layout.length)) return result;
    const candidates = layout
      .filter((item) => {
        const children = item.node.children;
        if (!children?.length || item.node.aggregateMemberIds?.length) return false;
        const header = headerHeightFor(item.width, item.height);
        return item.width >= 170 && item.height >= header + 70;
      })
      .sort((a, b) => b.width * b.height - a.width * a.height)
      .slice(0, NESTED_MAX_BLOCKS);
    for (const item of candidates) {
      const header = headerHeightFor(item.width, item.height);
      const iw = item.width - NESTED_INSET * 2;
      const ih = item.height - header - NESTED_INSET - 16;
      if (iw <= 40 || ih <= 30) continue;
      // 单子项链（如 Users → 当前用户）没有信息量，向下穿透到真正出现分叉的那一层。
      let kids = item.node.children ?? [];
      for (let depth = 0; depth < 3 && kids.length === 1 && kids[0]?.children?.length; depth += 1) {
        kids = kids[0].children;
      }
      const children = kids
        .filter((child) => exactSize(child, sizeMetric) > 0n)
        .sort((left, right) => {
          const diff = exactSize(right, sizeMetric) - exactSize(left, sizeMetric);
          return diff === 0n ? left.id.localeCompare(right.id) : diff > 0n ? 1 : -1;
        })
        .slice(0, NESTED_MAX_CHILDREN);
      if (children.length < 2) continue;
      const inner = layoutTreemap(
        children,
        { x: 0, y: 0, width: iw, height: ih },
        {
          gap: 2,
          minArea: 36,
          sizeMetric,
        },
      );
      result.set(
        item.node.id,
        inner.map((tile) => ({
          fx: tile.x / iw,
          fy: tile.y / ih,
          fw: tile.width / iw,
          fh: tile.height / ih,
          name: tile.node.name,
          isDirectory: tile.node.kind === "directory",
        })),
      );
    }
    return result;
  }, [layout, sizeMetric]);

  useEffect(() => {
    previousOrder.current = layout.map((item) => item.node.id);
  }, [layout]);

  const scopeTotalExact = useMemo(() => {
    const focusSize = exactSize(focus, sizeMetric);
    if (focusSize > 0n) return focusSize;
    return layout.reduce((sum, item) => sum + exactSize(item.node, sizeMetric), 0n);
  }, [focus, layout, sizeMetric]);

  useEffect(() => {
    onHoverChange?.(hovered?.node.id ?? null);
  }, [hovered, onHoverChange]);
  useEffect(() => () => onHoverChange?.(null), [onHoverChange]);

  const draw = useCallback(
    (ctx: CanvasRenderingContext2D, frame: Map<string, AnimatedRect>) => {
      const light = theme === "light";
      const simplified = usesSimplifiedTreemapRendering(layout.length);
      const activeId = activeIdRef.current;
      const spotlight = spotlightRef.current;
      ctx.clearRect(0, 0, size.width, size.height);
      ctx.fillStyle = light ? "#ecf0ee" : "#090c0e";
      ctx.fillRect(0, 0, size.width, size.height);
      for (const item of layout) {
        const rect = frame.get(item.node.id);
        if (!rect || rect.width < 1 || rect.height < 1 || rect.opacity <= 0) continue;
        const isSelected =
          selectedIds.includes(item.node.id) ||
          item.aggregatedIds?.some((memberId) => selectedIds.includes(memberId)) === true;
        const isActive = activeId === item.node.id;
        const base = spatialColorFor(item.node, mode, light, readOnlyM2);
        const delta = changes?.get(item.node.id);
        const cornerRadius = Math.min(9.5, rect.width / 6.5, rect.height / 6.5);
        // 聚光：非当前项在悬停期间平滑退居次席，已选项维持清晰可读性。
        const dim = activeId && !isActive && !isSelected ? 1 - 0.44 * spotlight : 1;
        ctx.save();
        ctx.globalAlpha = rect.opacity * dim;

        if (!simplified && rect.height >= 16) {
          const surfaceGrad = ctx.createLinearGradient(
            rect.x,
            rect.y,
            rect.x,
            rect.y + rect.height,
          );
          if (light) {
            surfaceGrad.addColorStop(0, mix(base, isActive ? 0.08 : 0.14));
            surfaceGrad.addColorStop(1, mix(base, isActive ? -0.06 : -0.02));
          } else {
            surfaceGrad.addColorStop(0, mix(base, isActive ? 0.15 : 0.07));
            surfaceGrad.addColorStop(1, mix(base, isActive ? 0.02 : -0.07));
          }
          ctx.fillStyle = surfaceGrad;
        } else {
          ctx.fillStyle = mix(base, isActive ? (light ? -0.04 : 0.1) : 0);
        }

        ctx.beginPath();
        ctx.roundRect(rect.x, rect.y, rect.width, rect.height, cornerRadius);
        ctx.fill();

        // 不完整读取或跳过链接：叠加精细 45° 斜向纹理，确保非颜色通道可辨识。
        if (
          !simplified &&
          item.node.scanState !== "complete" &&
          rect.width > 20 &&
          rect.height > 20
        ) {
          ctx.save();
          ctx.beginPath();
          ctx.roundRect(rect.x, rect.y, rect.width, rect.height, cornerRadius);
          ctx.clip();
          ctx.strokeStyle = light ? "rgba(18, 28, 22, 0.075)" : "rgba(255, 255, 255, 0.065)";
          ctx.lineWidth = 1;
          const span = rect.width + rect.height;
          ctx.beginPath();
          for (let offset = -rect.height; offset < span; offset += 11) {
            ctx.moveTo(rect.x + offset, rect.y);
            ctx.lineTo(rect.x + offset - rect.height, rect.y + rect.height);
          }
          ctx.stroke();
          ctx.restore();
        }

        // 光学微内沿描边：塑造 Apple Bento 金属/陶瓷块体边界感。
        if (!simplified && rect.width > 12 && rect.height > 12) {
          ctx.beginPath();
          ctx.roundRect(
            rect.x + 0.5,
            rect.y + 0.5,
            rect.width - 1,
            rect.height - 1,
            Math.max(0, cornerRadius - 0.5),
          );
          ctx.strokeStyle = light ? "rgba(255, 255, 255, 0.46)" : "rgba(255, 255, 255, 0.12)";
          ctx.lineWidth = 1;
          ctx.stroke();
        }

        // 目录内部预览：在凹陷托盘中露出下一层的体量分布。
        const nested = simplified ? undefined : nestedTiles.get(item.node.id);
        if (nested) {
          const header = headerHeightFor(rect.width, rect.height);
          const ix = rect.x + NESTED_INSET;
          const iy = rect.y + header;
          const iw = rect.width - NESTED_INSET * 2;
          const ih = rect.height - header - NESTED_INSET - 16;
          if (iw > 40 && ih > 30) {
            ctx.fillStyle = light ? "rgba(18, 28, 22, 0.055)" : "rgba(0, 0, 0, 0.2)";
            ctx.beginPath();
            ctx.roundRect(ix - 3, iy - 3, iw + 6, ih + 6, 6);
            ctx.fill();

            ctx.font = '500 10.5px "Segoe UI Variable Text", -apple-system, "Segoe UI", sans-serif';
            ctx.textBaseline = "top";
            nested.forEach((tile, index) => {
              const tx = ix + tile.fx * iw;
              const ty = iy + tile.fy * ih;
              const tw = tile.fw * iw;
              const th = tile.fh * ih;
              if (tw < 3 || th < 3) return;
              ctx.fillStyle = light
                ? mix(base, (tile.isDirectory ? 0.24 : 0.16) + (index % 2) * 0.04)
                : mix(base, (tile.isDirectory ? -0.15 : -0.08) - (index % 2) * 0.04);
              ctx.beginPath();
              ctx.roundRect(tx, ty, tw, th, Math.min(4, tw / 4, th / 4));
              ctx.fill();
              if (tw > 14 && th > 14) {
                ctx.strokeStyle = light ? "rgba(255, 255, 255, 0.35)" : "rgba(255, 255, 255, 0.09)";
                ctx.lineWidth = 0.75;
                ctx.stroke();
              }
              if (tw > 78 && th > 24) {
                ctx.fillStyle = light ? "rgba(16, 23, 18, 0.76)" : "rgba(248, 251, 249, 0.78)";
                let name = tile.name;
                while (ctx.measureText(name).width > tw - 12 && name.length > 4)
                  name = `${name.slice(0, -2)}…`;
                ctx.fillText(name, tx + 6, ty + 5, tw - 12);
              }
            });
          }
        }

        if (delta && delta.state !== "unchanged") {
          ctx.beginPath();
          ctx.roundRect(rect.x, rect.y, rect.width, rect.height, cornerRadius);
          ctx.strokeStyle =
            delta.delta > 0 ? (light ? "#a45b31" : "#f3b479") : light ? "#4d7884" : "#86bdc7";
          ctx.lineWidth = isSelected ? 3 : 1.75;
          ctx.setLineDash(delta.state === "removed" ? [6, 4] : []);
          ctx.stroke();
        } else if (isSelected || isActive) {
          // 描边内缩半个线宽，保证不被相邻块或画布边缘裁掉。
          const lw = isSelected ? 2.25 : 1.5;
          ctx.beginPath();
          ctx.roundRect(
            rect.x + lw / 2,
            rect.y + lw / 2,
            rect.width - lw,
            rect.height - lw,
            Math.max(0, cornerRadius - lw / 2),
          );
          ctx.strokeStyle = isSelected
            ? light
              ? "#143d29"
              : "#e8f7ef"
            : light
              ? "rgba(20, 61, 41, 0.62)"
              : "rgba(232, 247, 239, 0.74)";
          ctx.lineWidth = lw;
          ctx.stroke();
        }

        const canLabel = rect.width > 88 && rect.height > 44;
        if (canLabel) {
          const shareValue =
            scopeTotalExact > 0n
              ? Math.min(
                  100,
                  Math.max(
                    0,
                    Number((exactSize(item.node, sizeMetric) * 1000n) / scopeTotalExact) / 10,
                  ),
                )
              : 0;
          const sharePct = Math.round(shareValue);
          const showShareBadge = rect.width >= 156 && rect.height >= 72 && sharePct >= 1;
          const badgeReserve = showShareBadge ? 42 : 0;
          const maxWidth = Math.max(0, rect.width - BLOCK_PADDING * 2);
          const titleMaxWidth = Math.max(0, maxWidth - badgeReserve);
          ctx.fillStyle = light ? "rgba(16, 23, 18, 0.92)" : "rgba(248, 251, 249, 0.95)";
          ctx.font = `600 ${rect.width > 200 ? 12.5 : 11.5}px "Segoe UI Variable Text", -apple-system, "Segoe UI", sans-serif`;
          ctx.textBaseline = "top";
          let label = item.node.name;
          while (ctx.measureText(label).width > titleMaxWidth && label.length > 5)
            label = `${label.slice(0, -2)}…`;
          ctx.fillText(label, rect.x + BLOCK_PADDING, rect.y + BLOCK_PADDING, titleMaxWidth);

          if (showShareBadge) {
            const shareText = `${sharePct}%`;
            ctx.font = '600 10px "Segoe UI Variable Text", -apple-system, "Segoe UI", sans-serif';
            const badgeW = Math.ceil(ctx.measureText(shareText).width) + 12;
            const badgeX = rect.x + rect.width - BLOCK_PADDING - badgeW;
            const badgeY = rect.y + BLOCK_PADDING - 1;
            ctx.fillStyle = light ? "rgba(16, 23, 18, 0.08)" : "rgba(255, 255, 255, 0.12)";
            ctx.beginPath();
            ctx.roundRect(badgeX, badgeY, badgeW, 17, 8.5);
            ctx.fill();
            ctx.fillStyle = light ? "rgba(16, 23, 18, 0.72)" : "rgba(248, 251, 249, 0.8)";
            ctx.fillText(shareText, badgeX + 6, badgeY + 3);
          }

          if (rect.height > 66) {
            const sizeFont = sizeFontFor(rect.width, rect.height);
            ctx.fillStyle = light ? "rgba(16, 23, 18, 0.72)" : "rgba(248, 251, 249, 0.78)";
            ctx.font = `${sizeFont > 14 ? 600 : 500} ${sizeFont}px "Segoe UI Variable Display", "Segoe UI Variable Text", -apple-system, "Segoe UI", sans-serif`;
            const sub =
              delta && delta.state !== "unchanged"
                ? `${formatBytes(delta.delta, true)} · ${delta.state}`
                : formatNodeBytes(item.node, sizeMetric, t.cannotDetermine);
            ctx.fillText(sub, rect.x + BLOCK_PADDING, rect.y + BLOCK_PADDING + 17, maxWidth);
          }
          if (rect.width > 150 && rect.height > 96 && item.node.kind === "directory") {
            ctx.fillStyle = light ? "rgba(16, 23, 18, 0.5)" : "rgba(248, 251, 249, 0.52)";
            ctx.font = '500 10px "Segoe UI Variable Text", -apple-system, "Segoe UI", sans-serif';
            ctx.fillText(
              t.tileItemsCount(formatCount(item.node.fileCount)),
              rect.x + BLOCK_PADDING,
              rect.y + rect.height - BLOCK_PADDING - 11,
              maxWidth,
            );
          }
        }
        ctx.restore();
      }
    },
    [
      changes,
      layout,
      mode,
      nestedTiles,
      readOnlyM2,
      scopeTotalExact,
      selectedIds,
      size.height,
      size.width,
      sizeMetric,
      t,
      theme,
    ],
  );
  const drawRef = useRef(draw);
  drawRef.current = draw;

  // 聚光过渡：悬停对象变化时，其余色块用 140ms 平滑让位/恢复，而不是瞬间闪变。
  const activeId = hovered?.node.id ?? highlightId;
  useEffect(() => {
    activeIdRef.current = activeId;
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) return;
    const target = activeId ? 1 : 0;
    const from = spotlightRef.current;
    const skip = reducedMotion || usesSimplifiedTreemapRendering(layout.length);
    if (skip || from === target) {
      spotlightRef.current = target;
      drawRef.current(ctx, currentRects.current);
      return;
    }
    const start = performance.now();
    let frameId = 0;
    const step = (time: number) => {
      const progress = Math.min(1, (time - start) / 140);
      spotlightRef.current = from + (target - from) * easeOut(progress);
      drawRef.current(ctx, currentRects.current);
      if (progress < 1) frameId = requestAnimationFrame(step);
    };
    frameId = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frameId);
  }, [activeId, layout.length, reducedMotion]);

  useEffect(() => {
    setListPage(0);
  }, [focus.id, layoutNodes, sizeMetric]);
  useEffect(() => {
    setHovered(null);
    setPointerPos(null);
  }, [focus.id]);

  useEffect(() => {
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) return;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    canvas.width = Math.round(size.width * dpr);
    canvas.height = Math.round(size.height * dpr);
    canvas.style.width = `${size.width}px`;
    canvas.style.height = `${size.height}px`;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

    const targets = new Map(
      layout.map((item) => [
        item.node.id,
        { x: item.x, y: item.y, width: item.width, height: item.height, opacity: 1 },
      ]),
    );
    const prevFocusId = previousFocusIdRef.current;
    const drillOriginRect =
      prevFocusId !== focus.id ? previousRects.current.get(focus.id) : undefined;
    const isBackingOut = prevFocusId !== focus.id && targets.has(prevFocusId);
    previousFocusIdRef.current = focus.id;

    const starts = new Map<string, AnimatedRect>();
    for (const item of layout) {
      const target = targets.get(item.node.id)!;
      const existing =
        currentRects.current.get(item.node.id) ?? previousRects.current.get(item.node.id);
      if (existing) {
        starts.set(item.node.id, existing);
      } else if (drillOriginRect && size.width > 0 && size.height > 0) {
        // 钻取进入子目录：从被点击的父节点矩形边界按比例连续展开到全画布
        const scaleX = drillOriginRect.width / size.width;
        const scaleY = drillOriginRect.height / size.height;
        starts.set(item.node.id, {
          x: drillOriginRect.x + target.x * scaleX,
          y: drillOriginRect.y + target.y * scaleY,
          width: Math.max(2, target.width * scaleX),
          height: Math.max(2, target.height * scaleY),
          opacity: 0.4,
        });
      } else if (isBackingOut && item.node.id === prevFocusId) {
        // 返回上级目录：刚才聚焦的子目录从全画布平滑收缩回父级中的对应矩形块
        starts.set(item.node.id, {
          x: 0,
          y: 0,
          width: size.width,
          height: size.height,
          opacity: 0.85,
        });
      } else {
        starts.set(item.node.id, {
          x: target.x + target.width * 0.04,
          y: target.y + target.height * 0.04,
          width: target.width * 0.92,
          height: target.height * 0.92,
          opacity: 0,
        });
      }
    }
    const duration = reducedMotion || usesSimplifiedTreemapRendering(layout.length) ? 0 : 220;
    const startTime = performance.now();
    let frameId = 0;
    const render = (time: number) => {
      const progress = duration === 0 ? 1 : Math.min(1, (time - startTime) / duration);
      const eased = easeOut(progress);
      const frame = new Map<string, AnimatedRect>();
      for (const [id, target] of targets)
        frame.set(id, interpolate(starts.get(id)!, target, eased));
      currentRects.current = frame;
      draw(ctx, frame);
      if (progress < 1) frameId = requestAnimationFrame(render);
      else previousRects.current = targets;
    };
    frameId = requestAnimationFrame(render);
    return () => {
      cancelAnimationFrame(frameId);
      if (currentRects.current.size > 0) {
        previousRects.current = new Map(currentRects.current);
      }
    };
  }, [draw, layout, reducedMotion, size]);

  const locate = (event: {
    currentTarget: HTMLCanvasElement;
    clientX: number;
    clientY: number;
  }) => {
    const bounds = event.currentTarget.getBoundingClientRect();
    const x = event.clientX - bounds.left;
    const y = event.clientY - bounds.top;
    return hitTestLayout(
      layout.map((item) => ({
        ...item,
        ...(currentRects.current.get(item.node.id) ?? item),
      })),
      x,
      y,
    );
  };

  const selectionBounds = (start: { x: number; y: number }, x: number, y: number): Rect => ({
    x: Math.min(start.x, x),
    y: Math.min(start.y, y),
    width: Math.abs(x - start.x),
    height: Math.abs(y - start.y),
  });

  const isInside = (item: LayoutNode, bounds: Rect) =>
    item.x + item.width >= bounds.x &&
    item.x <= bounds.x + bounds.width &&
    item.y + item.height >= bounds.y &&
    item.y <= bounds.y + bounds.height;

  const moveSelection = (key: "ArrowLeft" | "ArrowRight" | "ArrowUp" | "ArrowDown") => {
    if (!layout.length) return;
    const current = layout.find((item) => item.node.id === selectedId) ?? layout[0]!;
    const direction =
      key === "ArrowLeft"
        ? "left"
        : key === "ArrowRight"
          ? "right"
          : key === "ArrowUp"
            ? "up"
            : "down";
    const next = findSpatialNeighbor(layout, current.node.id, direction);
    if (next) onSelect(next.node);
  };
  const pageSize = TREEMAP_ACCESSIBLE_PAGE_SIZE;
  const pageCount = Math.max(1, Math.ceil(layoutNodes.length / pageSize));
  const listItems = layoutNodes.slice(listPage * pageSize, (listPage + 1) * pageSize);
  const hoveredShare =
    hovered && scopeTotalExact > 0n
      ? Math.min(
          100,
          Math.max(0, Number((exactSize(hovered.node, sizeMetric) * 1000n) / scopeTotalExact) / 10),
        )
      : null;
  const hoveredShareLabel =
    hoveredShare === null
      ? null
      : hoveredShare > 0 && hoveredShare < 0.1
        ? "<0.1%"
        : hoveredShare >= 1 || hoveredShare === 0
          ? `${Math.round(hoveredShare)}%`
          : `${hoveredShare.toFixed(1)}%`;
  const tooltipStyle = (() => {
    if (!pointerPos) return undefined;
    const tooltipW = 248;
    const tooltipH = hovered?.node.children?.length ? 132 : 114;
    const left =
      pointerPos.x + tooltipW + 24 > size.width
        ? Math.max(12, pointerPos.x - tooltipW - 14)
        : pointerPos.x + 16;
    const top =
      pointerPos.y + tooltipH + 24 > size.height
        ? Math.max(12, pointerPos.y - tooltipH - 14)
        : pointerPos.y + 16;
    return { left: `${left}px`, top: `${top}px`, right: "auto" };
  })();

  return (
    <div className="treemap-host" ref={hostRef} data-testid="treemap-canvas">
      <canvas
        ref={canvasRef}
        style={{
          cursor: selectionBox
            ? "crosshair"
            : hovered?.node.children?.length
              ? "pointer"
              : "default",
        }}
        aria-label={t.treemapAriaLabel(
          focus.name,
          layout.length,
          selectedNode?.name ?? t.cannotDetermine,
          canDrill,
        )}
        tabIndex={0}
        onPointerDown={(event) => {
          const bounds = event.currentTarget.getBoundingClientRect();
          const start = {
            x: event.clientX - bounds.left,
            y: event.clientY - bounds.top,
            append: event.ctrlKey || event.metaKey,
          };
          selectionStart.current = start;
          event.currentTarget.setPointerCapture?.(event.pointerId);
        }}
        onPointerMove={(event) => {
          const bounds = event.currentTarget.getBoundingClientRect();
          const x = event.clientX - bounds.left;
          const y = event.clientY - bounds.top;
          const start = selectionStart.current;
          if (!start) {
            setPointerSeen(true);
            setPointerPos({ x, y });
            setHovered(locate(event));
            return;
          }
          setSelectionBox(selectionBounds(start, x, y));
        }}
        onPointerUp={(event) => {
          const start = selectionStart.current;
          selectionStart.current = null;
          if (!start) return;
          const bounds = event.currentTarget.getBoundingClientRect();
          const box = selectionBounds(
            start,
            event.clientX - bounds.left,
            event.clientY - bounds.top,
          );
          setSelectionBox(null);
          event.currentTarget.releasePointerCapture?.(event.pointerId);
          if (box.width < 5 && box.height < 5) {
            const item = hitTestLayout(layout, box.x, box.y);
            if (item) onSelect(item.node, start.append ? "toggle" : "replace");
            return;
          }
          const selectedNodes = layout
            .filter((item) => isInside(item, box))
            .map((item) => item.node);
          if (selectedNodes.length) onSelectMany?.(selectedNodes, start.append);
        }}
        onPointerLeave={() => {
          if (!selectionStart.current) {
            setHovered(null);
            setPointerPos(null);
          }
        }}
        onDoubleClick={(event) => {
          const item = locate(event);
          if (item?.node.children?.length) onDrill(item.node);
        }}
        onKeyDown={(event) => {
          if (
            event.key === "ArrowLeft" ||
            event.key === "ArrowRight" ||
            event.key === "ArrowUp" ||
            event.key === "ArrowDown"
          ) {
            event.preventDefault();
            moveSelection(event.key);
            return;
          }
          const current = layout.find((item) => item.node.id === selectedId) ?? layout[0];
          if (event.key === "Enter" && current?.node.children?.length) {
            event.preventDefault();
            onDrill(current.node);
          } else if (event.key === " " && current) {
            event.preventDefault();
            onSelect(current.node);
          } else if (event.key === "Backspace" && onBack) {
            event.preventDefault();
            onBack();
          }
        }}
      />
      <div className={`canvas-guide ${pointerSeen ? "is-quiet" : ""}`} aria-hidden="true">
        <span>{canDrill ? t.guideDrillHint : t.guideSelectHint}</span>
        <span className="guide-dot" />{" "}
        <span>{t.guideFilesCount(formatCount(focus.fileCount))}</span>
      </div>
      <button
        type="button"
        className="treemap-list-toggle"
        aria-expanded={listOpen}
        onClick={() => setListOpen((open) => !open)}
      >
        {listOpen ? t.closeAccessibleList : t.openAccessibleList(layoutNodes.length)}
      </button>
      {listOpen && (
        <section className="treemap-accessible-list" aria-label={t.accessibleListAria(focus.name)}>
          <header>
            <strong>{t.accessibleListTitle}</strong>
            <span>{t.accessibleListPage(listPage + 1, pageCount)}</span>
          </header>
          <ul>
            {listItems.map((node) => (
              <li key={node.id}>
                <button
                  type="button"
                  className={selectedId === node.id ? "selected" : ""}
                  onClick={(event) =>
                    onSelect(node, event.ctrlKey || event.metaKey ? "toggle" : "replace")
                  }
                  onDoubleClick={() => node.children?.length && onDrill(node)}
                >
                  <span>{node.name}</span>
                  <small>{formatNodeBytes(node, sizeMetric, t.cannotDetermine)}</small>
                </button>
              </li>
            ))}
          </ul>
          <footer>
            <button
              type="button"
              disabled={listPage === 0}
              onClick={() => setListPage((page) => Math.max(0, page - 1))}
            >
              {t.prevPage}
            </button>
            <button
              type="button"
              disabled={listPage + 1 >= pageCount}
              onClick={() => setListPage((page) => Math.min(pageCount - 1, page + 1))}
            >
              {t.nextPage}
            </button>
          </footer>
        </section>
      )}
      {hovered && (
        <div className="treemap-tooltip" role="status" style={tooltipStyle}>
          <div className="tooltip-head">
            <span className="tooltip-meta-pill">
              {readOnlyM2
                ? hovered.node.kind === "directory"
                  ? t.tooltipMetaDir
                  : hovered.node.kind === "link"
                    ? t.tooltipMetaLink
                    : t.tooltipMetaFile
                : (hovered.node.application ??
                  t.categories[hovered.node.category]?.label ??
                  hovered.node.category)}
            </span>
            {hoveredShareLabel !== null && <em className="tooltip-share">{hoveredShareLabel}</em>}
          </div>
          <strong>{hovered.node.name}</strong>
          <span>
            {formatNodeBytes(hovered.node, sizeMetric, t.cannotDetermine)} ·{" "}
            {t.guideFilesCount(formatCount(hovered.node.fileCount))}
          </span>
          {hoveredShare !== null && (
            <div className="tooltip-share-bar" aria-hidden="true">
              <span style={{ width: `${Math.max(hoveredShare > 0 ? 3 : 0, hoveredShare)}%` }} />
            </div>
          )}
          <div className="tooltip-foot">
            <span>
              {t.tooltipLastModified(formatRelativeDate(hovered.node.modifiedAt, locale))}
            </span>
            {hovered.node.children?.length ? (
              <span className="tooltip-cue">{t.tooltipDrillHint}</span>
            ) : null}
          </div>
        </div>
      )}
      {selectionBox && (
        <div
          className="treemap-selection-box"
          aria-hidden="true"
          style={{
            left: selectionBox.x,
            top: selectionBox.y,
            width: selectionBox.width,
            height: selectionBox.height,
          }}
        />
      )}
    </div>
  );
}
