import { useEffect, useMemo, useState } from "react";
import type { FileNode } from "@slothspace/shared-types";
import { findPathById, findPathByIdFromMap } from "@slothspace/treemap-engine";
import { ChevronIcon, FileIcon, FolderIcon, ShieldIcon } from "./Icons";
import { formatBytes, formatDecimalBytes } from "../lib/format";
import { useI18n } from "../lib/i18n";
import { useAppStore } from "../store/appStore";

interface Props {
  root: FileNode;
  focusId: string;
  selectedIds?: readonly string[];
  /** 来自空间地图或顶部占比条的联动共鸣节点。 */
  highlightedId?: string | null | undefined;
  query: string;
  searchResults?: readonly FileNode[];
  searchTotalMatches?: number;
  searchTruncated?: boolean;
  searchPending?: boolean;
  onFocus: (node: FileNode) => void;
  onSelect: (node: FileNode, mode?: "replace" | "toggle" | "range") => void;
  onReveal?: (node: FileNode) => void;
  /** 指针悬停或键盘聚焦到某一行时回调，让空间地图同步高亮对应区块；离开时传入 null。 */
  onHoverNode?: ((nodeId: string | null) => void) | undefined;
  /** Rust 索引模式下按需展开未加载目录或翻页加载更多直接子项。 */
  onLoadChildren?: ((nodeId: string, offset: number) => void) | undefined;
  /** O(1) 节点索引，用于 O(depth) 展开路径计算。 */
  nodeMap?: ReadonlyMap<string, FileNode> | null | undefined;
  collapsed?: boolean;
  sortLabel?: string;
  mode?: "synthetic" | "m2-readonly" | "m2-preview";
}

const formatNodeBytes = (node: FileNode) =>
  node.logicalSizeExact ? formatDecimalBytes(node.logicalSizeExact) : formatBytes(node.logicalSize);

interface TreeNodeRow {
  type: "node";
  node: FileNode;
  depth: number;
  expanded: boolean;
  share: number;
}

interface TreeMoreRow {
  type: "more";
  nodeId: string;
  depth: number;
  remaining: number;
}

type TreeRow = TreeNodeRow | TreeMoreRow;

export const visibleTreeRows = (
  root: FileNode,
  focusId: string,
  expandedIds: ReadonlySet<string>,
  visibleCounts: ReadonlyMap<string, number>,
): TreeRow[] => {
  const result: TreeRow[] = [];
  const pending: Array<
    | { type: "node"; node: FileNode; depth: number; parentBytes: number }
    | { type: "more"; nodeId: string; depth: number; remaining: number }
  > = [{ type: "node", node: root, depth: 0, parentBytes: Math.max(1, root.logicalSize) }];

  while (pending.length) {
    const entry = pending.pop()!;
    if (entry.type === "more") {
      result.push(entry);
      continue;
    }

    const children = entry.node.children ?? [];
    const totalChildren = Math.max(
      children.length,
      entry.node.totalChildrenCount ?? children.length,
    );
    const expanded = expandedIds.has(entry.node.id) || entry.node.id === focusId;
    const share =
      entry.depth === 0
        ? 1
        : Math.min(1, Math.max(0, entry.node.logicalSize / Math.max(1, entry.parentBytes)));
    result.push({ type: "node", node: entry.node, depth: entry.depth, expanded, share });
    if (!expanded || (!children.length && totalChildren === 0)) continue;

    const visibleCount = visibleCounts.get(entry.node.id) ?? 100;
    if (totalChildren > visibleCount) {
      pending.push({
        type: "more",
        nodeId: entry.node.id,
        depth: entry.depth + 1,
        remaining: totalChildren - visibleCount,
      });
    }
    const currentParentBytes = Math.max(1, entry.node.logicalSize);
    for (let index = Math.min(children.length, visibleCount) - 1; index >= 0; index -= 1) {
      pending.push({
        type: "node",
        node: children[index]!,
        depth: entry.depth + 1,
        parentBytes: currentParentBytes,
      });
    }
  }
  return result;
};

function TreeItem({
  row,
  focusId,
  selectedIds = [],
  highlightedId = null,
  onFocus,
  onSelect,
  onToggle,
  onHoverNode,
}: Pick<
  Props,
  "focusId" | "selectedIds" | "highlightedId" | "onFocus" | "onSelect" | "onHoverNode"
> & {
  row: TreeNodeRow;
  onToggle: (nodeId: string, open: boolean) => void;
}) {
  const { node, depth, expanded, share } = row;
  const children = node.children ?? [];
  const hasChildren =
    children.length > 0 ||
    (node.totalChildrenCount ?? 0) > 0 ||
    (node.kind === "directory" &&
      node.childrenLoaded === false &&
      node.fileCount + node.directoryCount > 0);
  const isFocusedScope = node.id === focusId;
  const isSelected = selectedIds.includes(node.id);
  const isResonant = !isSelected && highlightedId === node.id;
  return (
    <li>
      <button
        type="button"
        className={`tree-row ${isSelected ? "selected" : ""} ${isFocusedScope ? "focused-scope" : ""} ${isResonant ? "is-resonant" : ""}`}
        style={{ paddingInlineStart: `${10 + depth * 14}px` }}
        onClick={(event) =>
          onSelect(
            node,
            event.shiftKey ? "range" : event.ctrlKey || event.metaKey ? "toggle" : "replace",
          )
        }
        onDoubleClick={() => hasChildren && onFocus(node)}
        onPointerEnter={() => onHoverNode?.(node.id)}
        onPointerLeave={() => onHoverNode?.(null)}
        onFocus={() => onHoverNode?.(node.id)}
        onBlur={() => onHoverNode?.(null)}
        onKeyDown={(event) => {
          if (event.key === "Enter" && hasChildren) {
            event.preventDefault();
            onFocus(node);
          } else if (event.key === "ArrowRight" && hasChildren) {
            event.preventDefault();
            onToggle(node.id, true);
          } else if (event.key === "ArrowLeft" && hasChildren) {
            event.preventDefault();
            onToggle(node.id, false);
          }
        }}
        aria-expanded={hasChildren ? expanded : undefined}
      >
        <span className={`tree-chevron ${hasChildren ? (expanded ? "expanded" : "") : "empty"}`}>
          <ChevronIcon size={12} />
        </span>
        <span className={`tree-icon ${node.kind === "directory" ? "is-dir" : "is-file"}`}>
          {node.kind === "directory" ? <FolderIcon size={14} /> : <FileIcon size={14} />}
        </span>
        <span className="tree-name">{node.name}</span>
        <span className="tree-metric">
          <span className="tree-size">{formatNodeBytes(node)}</span>
          {depth > 0 && (
            <span className="tree-sparkbar" aria-hidden="true">
              <i style={{ width: `${Math.max(4, Math.round(share * 100))}%` }} />
            </span>
          )}
        </span>
      </button>
    </li>
  );
}

export function DirectorySidebar({
  root,
  focusId,
  selectedIds = [],
  highlightedId = null,
  query,
  searchResults = [],
  searchTotalMatches = 0,
  searchTruncated = false,
  searchPending = false,
  onFocus,
  onSelect,
  onReveal,
  onHoverNode,
  onLoadChildren,
  nodeMap = null,
  collapsed = false,
  sortLabel,
  mode = "synthetic",
}: Props) {
  const locale = useAppStore((state) => state.locale);
  const t = useI18n(locale);
  const [expandedIds, setExpandedIds] = useState<Set<string>>(() => new Set([root.id]));
  const [visibleCounts, setVisibleCounts] = useState<Map<string, number>>(() => new Map());
  useEffect(() => {
    setExpandedIds(new Set([root.id]));
    setVisibleCounts(new Map());
  }, [root.id]);
  useEffect(() => {
    const path = nodeMap
      ? findPathByIdFromMap(nodeMap, root.id, focusId)
      : findPathById(root, focusId);
    if (!path) return;
    setExpandedIds((current) => new Set([...current, ...path.map((node) => node.id)]));
  }, [focusId, nodeMap, root]);
  const results = useMemo(() => searchResults.slice(0, 200), [searchResults]);
  const treeRows = useMemo(
    () => visibleTreeRows(root, focusId, expandedIds, visibleCounts),
    [expandedIds, focusId, root, visibleCounts],
  );
  return (
    <aside
      className="directory-sidebar"
      inert={collapsed ? true : undefined}
      aria-hidden={collapsed ? true : undefined}
    >
      <div className="panel-label">
        <span>{t.sidebarTitle}</span>
        <span>
          {query
            ? searchPending
              ? t.searchingShort
              : t.searchResultsCount(searchTotalMatches)
            : (sortLabel ?? t.sortSize)}
        </span>
      </div>
      <div className="tree-scroll" onPointerLeave={() => onHoverNode?.(null)}>
        {query ? (
          <ul className="search-results">
            {results.map((node) => (
              <li key={node.id}>
                <button
                  type="button"
                  className={`tree-row ${selectedIds.includes(node.id) ? "selected" : ""} ${!selectedIds.includes(node.id) && highlightedId === node.id ? "is-resonant" : ""}`}
                  onPointerEnter={() => onHoverNode?.(node.id)}
                  onPointerLeave={() => onHoverNode?.(null)}
                  onFocus={() => onHoverNode?.(node.id)}
                  onBlur={() => onHoverNode?.(null)}
                  onClick={(event) => {
                    const mode = event.shiftKey
                      ? "range"
                      : event.ctrlKey || event.metaKey
                        ? "toggle"
                        : "replace";
                    if (mode === "replace" && onReveal) onReveal(node);
                    else onSelect(node, mode);
                  }}
                >
                  {node.risk === "blocked" ? (
                    <ShieldIcon size={14} />
                  ) : node.kind === "directory" ? (
                    <FolderIcon size={14} />
                  ) : (
                    <FileIcon size={14} />
                  )}
                  <span className="tree-name">
                    <strong>{node.name}</strong>
                    <small>{node.path}</small>
                  </span>
                  <span className="tree-size">{formatNodeBytes(node)}</span>
                </button>
              </li>
            ))}
            {searchPending && <li className="small-empty">{t.searchPendingNote}</li>}
            {!searchPending && !results.length && (
              <li className="small-empty">{t.searchNoMatches}</li>
            )}
            {searchTruncated && <li className="small-empty">{t.searchTruncatedNote}</li>}
          </ul>
        ) : (
          <ul className="directory-tree">
            {treeRows.map((row) =>
              row.type === "node" ? (
                <TreeItem
                  key={row.node.id}
                  row={row}
                  focusId={focusId}
                  selectedIds={selectedIds}
                  highlightedId={highlightedId}
                  onFocus={onFocus}
                  onSelect={onSelect}
                  onHoverNode={onHoverNode}
                  onToggle={(nodeId, open) => {
                    if (open && onLoadChildren && row.node.childrenLoaded === false) {
                      onLoadChildren(nodeId, 0);
                    }
                    setExpandedIds((current) => {
                      const next = new Set(current);
                      if (open) next.add(nodeId);
                      else next.delete(nodeId);
                      return next;
                    });
                  }}
                />
              ) : (
                <li key={`more:${row.nodeId}`}>
                  <button
                    type="button"
                    className="tree-more"
                    style={{ paddingInlineStart: `${10 + row.depth * 14}px` }}
                    onClick={() => {
                      const nextVisible = (visibleCounts.get(row.nodeId) ?? 100) + 100;
                      const target = nodeMap?.get(row.nodeId);
                      const loaded = target?.children?.length ?? 0;
                      const total = target?.totalChildrenCount ?? loaded;
                      if (onLoadChildren && nextVisible > loaded && loaded < total) {
                        onLoadChildren(row.nodeId, loaded);
                      }
                      setVisibleCounts((current) => {
                        const next = new Map(current);
                        next.set(row.nodeId, nextVisible);
                        return next;
                      });
                    }}
                  >
                    {t.showMoreItems(Math.min(100, row.remaining), row.remaining)}
                  </button>
                </li>
              ),
            )}
          </ul>
        )}
      </div>
      <div className="sidebar-note">
        <ShieldIcon size={14} />
        <span>
          <strong>
            {mode === "m2-readonly"
              ? t.fullScanHierarchy
              : mode === "m2-preview"
                ? t.previewHierarchy
                : t.spaceGuardActive}
          </strong>
          <br />
          {mode === "m2-readonly"
            ? t.fullScanHierarchyDesc
            : mode === "m2-preview"
              ? t.previewHierarchyDesc
              : t.spaceGuardDesc}
        </span>
      </div>
    </aside>
  );
}
