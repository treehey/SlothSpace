import { useDeferredValue, useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import type { FileNode } from "@slothspace/shared-types";
import {
  findNode,
  findPathById,
  findPathByIdFromMap,
  flattenTree,
} from "@slothspace/treemap-engine";
import { AppMapView } from "./AppMapView";
import { BrandMark } from "./BrandMark";
import { CleanupBasket } from "./CleanupBasket";
import { NativeCleanupBasket } from "./NativeCleanupBasket";
import { DetailsPanel } from "./DetailsPanel";
import { RescanButton } from "./RescanButton";
import { DirectorySidebar } from "./DirectorySidebar";
import {
  AppsIcon,
  ArrowLeftIcon,
  BasketIcon,
  ChevronIcon,
  KeyboardIcon,
  MapIcon,
  MoonIcon,
  SearchIcon,
  SidebarIcon,
  SunIcon,
  TimelineIcon,
  XIcon,
} from "./Icons";
import { TimelineView } from "./TimelineView";
import { TreemapCanvas } from "./TreemapCanvas";
import { formatBytes, formatCount, formatDecimalBytes } from "../lib/format";
import { useI18n } from "../lib/i18n";
import { spatialColorFor } from "../lib/spatialPalette";
import { cancelScan, cleanupAvailable, getScanScope, searchScanNodes } from "../lib/scanClient";
import { scanNodeDtoToFileNode } from "../store/realScan";
import { storageExplanationAvailable } from "../lib/storageExplanationClient";
import { appMapAvailable } from "../lib/applicationCatalogClient";
import { getExplorerWorkerClient } from "../lib/explorerWorkerClient";
import type { ExplorerSearchResult } from "../lib/explorerWorkerProtocol";
import { currentFocus, currentRoot, useAppStore, type WorkspaceView } from "../store/appStore";

const exactNodeSize = (node: FileNode, metric: "logical" | "allocated"): bigint => {
  if (metric === "allocated") {
    if (node.allocatedSizeExact !== undefined && node.allocatedSizeExact !== null) {
      return BigInt(node.allocatedSizeExact);
    }
    return node.allocatedSize === null ? 0n : BigInt(Math.max(0, Math.trunc(node.allocatedSize)));
  }
  if (node.logicalSizeExact !== undefined) return BigInt(node.logicalSizeExact);
  return BigInt(Math.max(0, Math.trunc(node.logicalSize)));
};

const matchesType = (
  node: FileNode,
  filter: ReturnType<typeof useAppStore.getState>["typeFilter"],
) =>
  filter === "all" ||
  (filter === "files" && node.kind === "file") ||
  (filter === "directories" && node.kind === "directory") ||
  (filter === "links" && node.kind === "link");

const matchesAge = (
  node: FileNode,
  filter: ReturnType<typeof useAppStore.getState>["ageFilter"],
) => {
  if (filter === "all") return true;
  if (filter === "unknown") return node.modifiedAt === null;
  if (node.modifiedAt === null) return false;
  const age = Date.now() - new Date(node.modifiedAt).getTime();
  if (!Number.isFinite(age)) return false;
  const day = 86_400_000;
  return filter === "week"
    ? age <= 7 * day
    : filter === "quarter"
      ? age <= 90 * day
      : age >= 365 * day;
};

const sortVisibleNodes = (
  nodes: FileNode[],
  sort: ReturnType<typeof useAppStore.getState>["listSort"],
  metric: "logical" | "allocated",
) =>
  [...nodes].sort((left, right) => {
    if (sort === "name-asc") {
      return (
        left.name.localeCompare(right.name, undefined, { sensitivity: "base" }) ||
        left.id.localeCompare(right.id)
      );
    }
    if (sort === "modified-desc") {
      const difference =
        (Date.parse(right.modifiedAt ?? "") || 0) - (Date.parse(left.modifiedAt ?? "") || 0);
      return difference || left.id.localeCompare(right.id);
    }
    const difference = exactNodeSize(right, metric) - exactNodeSize(left, metric);
    return difference === 0n ? left.id.localeCompare(right.id) : difference > 0n ? 1 : -1;
  });

const nav: { id: WorkspaceView; label: string; icon: typeof MapIcon }[] = [
  { id: "space", label: "Space Map", icon: MapIcon },
  { id: "apps", label: "App Map", icon: AppsIcon },
  { id: "timeline", label: "Timeline", icon: TimelineIcon },
];

export function Workspace() {
  const state = useAppStore();
  const systemReduced = useReducedMotion();
  const realScanBannerRef = useRef<HTMLElement>(null);
  const realWorkspaceFocusedRef = useRef(false);
  const searchInputRef = useRef<HTMLInputElement>(null);
  const shortcutsCloseRef = useRef<HTMLButtonElement>(null);
  const shortcutsTriggerRef = useRef<HTMLButtonElement>(null);
  const wasShortcutsOpenRef = useRef(false);
  const copyToastTimerRef = useRef<number | null>(null);
  const searchRevisionRef = useRef({ key: "", revision: 0 });
  const [modalDismissed, setModalDismissed] = useState(false);
  const [sidebarCollapsed, setSidebarCollapsed] = useState(false);
  const [hoverNodeId, setHoverNodeId] = useState<string | null>(null);
  const [canvasHoverNodeId, setCanvasHoverNodeId] = useState<string | null>(null);
  const [shortcutsOpen, setShortcutsOpen] = useState(false);
  const [pathCopiedToast, setPathCopiedToast] = useState(false);
  const [searchIndexReady, setSearchIndexReady] = useState<number | null>(null);
  const [issueSamplesOpen, setIssueSamplesOpen] = useState(false);
  const [storageExplanationEnabled, setStorageExplanationEnabled] = useState(false);
  const [appMapEnabled, setAppMapEnabled] = useState(false);
  const [cleanupEnabled, setCleanupEnabled] = useState(false);
  const [searchResult, setSearchResult] = useState<ExplorerSearchResult>({
    matches: [],
    totalMatches: 0,
    truncated: false,
  });
  const root = currentRoot(state);
  const isReal = state.dataSource === "real";
  const isIndexedReal =
    isReal &&
    state.realScan.treeMode === "indexed" &&
    state.realScan.taskId !== null &&
    (state.realScan.status === "completed" || state.realScan.status === "partial");
  const activeNodeMap = isReal
    ? state.realScan.projectedRoot
      ? state.realScan.projectedNodeMap
      : state.realScan.livePreviewNodeMap
    : null;
  const focus = activeNodeMap
    ? (activeNodeMap.get(state.focusId) ?? root)
    : currentFocus(root, state.focusId);
  const selected = state.selectedId
    ? (activeNodeMap?.get(state.selectedId) ??
      state.realScan.indexedSearchNodes.get(state.selectedId) ??
      (activeNodeMap ? undefined : findNode(root, state.selectedId)) ??
      focus)
    : focus;
  const breadcrumb = (activeNodeMap
    ? findPathByIdFromMap(activeNodeMap, root.id, focus.id)
    : findPathById(root, focus.id)) ?? [root];
  const inBasket = state.basket.some((item) => item.nodeId === selected.id);
  const deferredQuery = useDeferredValue(state.searchQuery);
  const nativeCleanupReady =
    cleanupEnabled &&
    isReal &&
    state.realScan.taskId !== null &&
    ["completed", "partial"].includes(state.realScan.status) &&
    BigInt(state.realScan.lingeringWorkers) === 0n;
  // 预览阶段仅跟随 livePreviewRevision，满额后不再因后续节点计数变化反复重算 Worker 索引与 Treemap 布局。
  const searchSourceKey = isReal
    ? `${state.realScan.attemptId ?? "pending"}:${
        state.realScan.projectedRoot
          ? `tree:${state.realScan.treeRevision}`
          : state.realScan.livePreviewRoot
            ? `preview:${state.realScan.livePreviewRevision}`
            : "waiting"
      }:${root.id}`
    : `synthetic:${state.datasetId}:${state.timelinePhase}:${root.id}`;
  if (searchRevisionRef.current.key !== searchSourceKey) {
    searchRevisionRef.current = {
      key: searchSourceKey,
      revision: searchRevisionRef.current.revision + 1,
    };
  }
  const searchRevision = searchRevisionRef.current.revision;
  const scopeQueryKey = `${state.listSort}:${state.sizeMetric}:${state.typeFilter}:${state.ageFilter}`;
  const focusScopeMeta = isIndexedReal ? state.realScan.indexedScopeMeta.get(focus.id) : undefined;
  const visibleChildren = useMemo(
    () =>
      sortVisibleNodes(
        (focus.children ?? []).filter(
          (node) => matchesType(node, state.typeFilter) && matchesAge(node, state.ageFilter),
        ),
        state.listSort,
        state.sizeMetric,
      ),
    [focus, state.ageFilter, state.listSort, state.sizeMetric, state.typeFilter],
  );
  // 若超大目录在 Rust 分页后仍有省略子项，向 Treemap 追加一个只读视觉聚合块以保证 100% 容量占比准确。
  const treemapNodes = useMemo(() => {
    const remainder = focusScopeMeta?.remainder;
    if (!isIndexedReal || !remainder || remainder.itemCount <= 0) return visibleChildren;
    const logicalExact = remainder.logicalBytes;
    const allocatedExact = remainder.allocatedBytes;
    const remainderNode: FileNode = {
      id: `indexed-remainder:${focus.id}:${remainder.itemCount}`,
      parentId: focus.id,
      name: `${remainder.itemCount} smaller items`,
      path: focus.path,
      kind: "aggregate",
      logicalSize: Number(logicalExact),
      logicalSizeExact: logicalExact,
      allocatedSize: allocatedExact === null ? null : Number(allocatedExact),
      allocatedSizeExact: allocatedExact,
      fileCount: Math.min(Number(remainder.fileCount), Number.MAX_SAFE_INTEGER),
      directoryCount: Math.min(Number(remainder.directoryCount), Number.MAX_SAFE_INTEGER),
      modifiedAt: null,
      category: "ordinary",
      risk: "medium",
      scanState: "complete",
    };
    return [...visibleChildren, remainderNode];
  }, [focus.id, focus.path, focusScopeMeta?.remainder, isIndexedReal, visibleChildren]);
  const queryMatches = searchResult.matches;
  const reducedMotion = state.reducedMotion || !!systemReduced;
  useEffect(() => setIssueSamplesOpen(false), [state.realScan.attemptId]);
  useEffect(() => {
    if (sidebarCollapsed) setHoverNodeId(null);
  }, [sidebarCollapsed]);
  useEffect(() => {
    setHoverNodeId(null);
    setCanvasHoverNodeId(null);
  }, [focus.id]);
  useEffect(() => {
    if (state.searchQuery.trim() && sidebarCollapsed) {
      setSidebarCollapsed(false);
    }
  }, [sidebarCollapsed, state.searchQuery]);
  useEffect(() => {
    if (shortcutsOpen) {
      shortcutsCloseRef.current?.focus();
    } else if (wasShortcutsOpenRef.current && shortcutsTriggerRef.current?.isConnected) {
      shortcutsTriggerRef.current.focus();
    }
    wasShortcutsOpenRef.current = shortcutsOpen;
  }, [shortcutsOpen]);
  useEffect(
    () => () => {
      if (copyToastTimerRef.current !== null) {
        window.clearTimeout(copyToastTimerRef.current);
      }
    },
    [],
  );
  useEffect(() => {
    let active = true;
    void storageExplanationAvailable()
      .then((available) => active && setStorageExplanationEnabled(available))
      .catch(() => active && setStorageExplanationEnabled(false));
    void appMapAvailable()
      .then((available) => active && setAppMapEnabled(available))
      .catch(() => active && setAppMapEnabled(false));
    void cleanupAvailable()
      .then((available) => active && setCleanupEnabled(available))
      .catch(() => active && setCleanupEnabled(false));
    return () => {
      active = false;
    };
  }, []);
  const isLivePreview = isReal && !state.realScan.projectedRoot && !!state.realScan.livePreviewRoot;
  const realIssueSample = state.realScan.issues.slice(0, 3);

  useEffect(() => {
    if (!isReal) {
      realWorkspaceFocusedRef.current = false;
      return;
    }
    if (!realWorkspaceFocusedRef.current) {
      realScanBannerRef.current?.focus();
      realWorkspaceFocusedRef.current = true;
    }
  }, [isReal]);
  useEffect(() => {
    if (isReal && state.sizeMetric === "allocated" && focus.allocatedSize === null) {
      state.setSizeMetric("logical");
    }
  }, [focus.allocatedSize, isReal, state.setSizeMetric, state.sizeMetric]);
  // Rust 索引模式下按需拉取当前聚焦目录的分页子项与次级预览；普通小目录筛选/排序全部本地零 IPC 完成。
  useEffect(() => {
    const taskId = state.realScan.taskId;
    if (!isIndexedReal || !taskId || focus.kind !== "directory") return;
    const loadedCount = focus.children?.length ?? 0;
    const totalCount = focus.totalChildrenCount ?? loadedCount;
    const needsInitialLoad = focus.childrenLoaded !== true;
    const needsServerRequery =
      focusScopeMeta !== undefined &&
      focusScopeMeta.queryKey !== scopeQueryKey &&
      (focusScopeMeta.hasMore || totalCount > loadedCount);
    if (!needsInitialLoad && !needsServerRequery) return;
    let current = true;
    void getScanScope({
      taskId,
      nodeId: focus.id,
      offset: 0,
      limit: 512,
      sort: state.listSort,
      sizeMetric: state.sizeMetric,
      typeFilter: state.typeFilter,
      ageFilter: state.ageFilter,
      nowMs: Date.now(),
      includeNestedPreview: true,
    })
      .then((scope) => {
        if (current) {
          useAppStore.getState().applyIndexedScanScope(scope, scopeQueryKey, false);
        }
      })
      .catch(() => undefined);
    return () => {
      current = false;
    };
  }, [
    focus.children?.length,
    focus.childrenLoaded,
    focus.id,
    focus.kind,
    focus.totalChildrenCount,
    focusScopeMeta,
    isIndexedReal,
    scopeQueryKey,
    state.ageFilter,
    state.listSort,
    state.realScan.taskId,
    state.sizeMetric,
    state.typeFilter,
  ]);
  useEffect(() => {
    // Rust 索引模式下搜索直接在后端内存树执行，不再把整棵树 structuredClone 到 Web Worker。
    if (isIndexedReal) {
      setSearchIndexReady(searchRevision);
      return;
    }
    let current = true;
    setSearchIndexReady(null);
    void getExplorerWorkerClient()
      .index(root, searchRevision)
      .then((nodeCount) => {
        if (current && nodeCount !== null) setSearchIndexReady(searchRevision);
      })
      .catch(() => {
        if (current) setSearchIndexReady(null);
      });
    return () => {
      current = false;
    };
  }, [isIndexedReal, root, searchRevision]);
  useEffect(() => {
    const query = deferredQuery.trim();
    if (!query) {
      setSearchResult({ matches: [], totalMatches: 0, truncated: false });
      return;
    }
    if (isIndexedReal && state.realScan.taskId) {
      let current = true;
      void searchScanNodes({
        taskId: state.realScan.taskId,
        query,
        typeFilter: state.typeFilter,
        ageFilter: state.ageFilter,
        nowMs: Date.now(),
        limit: 200,
      })
        .then((response) => {
          if (!current) return;
          const matches = response.matches.map(scanNodeDtoToFileNode);
          useAppStore.getState().cacheIndexedSearchNodes(matches);
          setSearchResult({
            matches,
            totalMatches: response.totalMatches,
            truncated: response.truncated,
          });
        })
        .catch(() => {
          if (current) setSearchResult({ matches: [], totalMatches: 0, truncated: false });
        });
      return () => {
        current = false;
      };
    }
    if (searchIndexReady !== searchRevision) {
      setSearchResult({ matches: [], totalMatches: 0, truncated: false });
      return;
    }
    let current = true;
    void getExplorerWorkerClient()
      .search(searchRevision, {
        query,
        typeFilter: state.typeFilter,
        ageFilter: state.ageFilter,
        nowMs: Date.now(),
        limit: 200,
      })
      .then((result) => {
        if (current && result) setSearchResult(result);
      })
      .catch(() => {
        if (current) setSearchResult({ matches: [], totalMatches: 0, truncated: false });
      });
    return () => {
      current = false;
    };
  }, [
    deferredQuery,
    isIndexedReal,
    searchIndexReady,
    searchRevision,
    state.ageFilter,
    state.realScan.taskId,
    state.typeFilter,
  ]);
  useEffect(() => {
    const focusSearch = (event: KeyboardEvent) => {
      if (!(event.ctrlKey || event.metaKey) || event.key.toLocaleLowerCase() !== "k") return;
      event.preventDefault();
      setSidebarCollapsed(false);
      searchInputRef.current?.focus();
      searchInputRef.current?.select();
    };
    window.addEventListener("keydown", focusSearch);
    return () => window.removeEventListener("keydown", focusSearch);
  }, []);
  useEffect(() => {
    const handleShortcuts = (event: KeyboardEvent) => {
      if (event.key === "Escape" && shortcutsOpen) {
        event.preventDefault();
        setShortcutsOpen(false);
        shortcutsTriggerRef.current?.focus();
        return;
      }
      if ((event.ctrlKey || event.metaKey) && event.key.toLocaleLowerCase() === "l") {
        event.preventDefault();
        const write = navigator.clipboard?.writeText(selected.path);
        if (write) {
          void write.then(
            () => {
              if (copyToastTimerRef.current !== null) {
                window.clearTimeout(copyToastTimerRef.current);
              }
              setPathCopiedToast(true);
              copyToastTimerRef.current = window.setTimeout(() => {
                setPathCopiedToast(false);
                copyToastTimerRef.current = null;
              }, 1600);
            },
            () => undefined,
          );
        }
        return;
      }
      const target = event.target as HTMLElement | null;
      const inEditable =
        target?.tagName === "INPUT" ||
        target?.tagName === "TEXTAREA" ||
        target?.tagName === "SELECT" ||
        target?.isContentEditable;
      if (inEditable) return;
      if (event.key === "?" && !event.ctrlKey && !event.metaKey && !event.altKey) {
        event.preventDefault();
        setShortcutsOpen((open) => !open);
        return;
      }
      if (
        event.key === "[" &&
        !event.ctrlKey &&
        !event.metaKey &&
        !event.altKey &&
        state.view === "space"
      ) {
        event.preventDefault();
        setSidebarCollapsed((collapsed) => !collapsed);
      }
    };
    window.addEventListener("keydown", handleShortcuts);
    return () => window.removeEventListener("keydown", handleShortcuts);
  }, [selected.path, shortcutsOpen, state.view]);
  useEffect(() => {
    const navigateHistory = (event: KeyboardEvent) => {
      if (!event.altKey || (event.key !== "ArrowLeft" && event.key !== "ArrowRight")) return;
      event.preventDefault();
      if (event.key === "ArrowLeft") state.goBack();
      else state.goForward();
    };
    window.addEventListener("keydown", navigateHistory);
    return () => window.removeEventListener("keydown", navigateHistory);
  }, [state.goBack, state.goForward]);

  const selectNode = (node: FileNode, mode: "replace" | "toggle" | "range" = "replace") => {
    const aggregateMembers = node.aggregateMemberIds;
    if (aggregateMembers?.length) {
      state.setSelectedIds(aggregateMembers, aggregateMembers[0] ?? null);
      return;
    }
    if (mode === "toggle") {
      state.toggleSelected(node.id);
      return;
    }
    if (mode === "range" && state.selectedId) {
      const nodes = flattenTree(root);
      const start = nodes.findIndex((item) => item.id === state.selectedId);
      const end = nodes.findIndex((item) => item.id === node.id);
      if (start >= 0 && end >= 0) {
        state.setSelectedIds(
          nodes.slice(Math.min(start, end), Math.max(start, end) + 1).map((item) => item.id),
          node.id,
        );
        return;
      }
    }
    state.setSelected(node.id);
  };
  const selectMany = (nodes: FileNode[], append: boolean) => {
    const ids = nodes.flatMap((node) => node.aggregateMemberIds ?? [node.id]);
    state.setSelectedIds(append ? [...state.selectedIds, ...ids] : ids, ids.at(-1) ?? null);
  };
  const loadIndexedChildren = (nodeId: string, offset: number) => {
    const taskId = state.realScan.taskId;
    if (!isIndexedReal || !taskId) return;
    void getScanScope({
      taskId,
      nodeId,
      offset,
      limit: offset === 0 ? 200 : 100,
      sort: "size-desc",
      sizeMetric: "logical",
      typeFilter: "all",
      ageFilter: "all",
      nowMs: Date.now(),
      includeNestedPreview: false,
    })
      .then((scope) => {
        useAppStore
          .getState()
          .applyIndexedScanScope(scope, "size-desc:logical:all:all", offset > 0);
      })
      .catch(() => undefined);
  };
  const revealNode = (node: FileNode) => {
    if (isLivePreview) {
      state.setSelected(node.id);
      return;
    }
    const target = node.kind === "directory" ? node.id : node.parentId;
    if (isIndexedReal && state.realScan.taskId && target && !activeNodeMap?.has(target)) {
      const taskId = state.realScan.taskId;
      state.cacheIndexedSearchNodes([node]);
      state.setSelected(node.id);
      void getScanScope({
        taskId,
        nodeId: target,
        offset: 0,
        limit: 512,
        sort: state.listSort,
        sizeMetric: state.sizeMetric,
        typeFilter: state.typeFilter,
        ageFilter: state.ageFilter,
        nowMs: Date.now(),
        includeNestedPreview: true,
      })
        .then((scope) => {
          useAppStore.getState().applyIndexedScanScope(scope, scopeQueryKey, false);
          useAppStore.getState().setFocus(target);
          useAppStore.getState().setSelected(node.id);
        })
        .catch(() => undefined);
      return;
    }
    if (target) state.setFocus(target);
    state.setSelected(node.id);
  };
  const parentFocus = breadcrumb.at(-2);
  const requestCancellation = async () => {
    const { attemptId, taskId } = state.realScan;
    if (!attemptId || !taskId) return;
    state.requestRealScanCancellation();
    try {
      const response = await cancelScan(taskId, attemptId);
      state.resolveRealScanCancellation(response);
    } catch (error) {
      state.reportRealScanCancellationFailure(
        error instanceof Error ? error.message : "取消请求未能发送。",
      );
    }
  };
  const t = useI18n(state.locale);
  const sortLabel =
    state.listSort === "name-asc"
      ? t.sortName
      : state.listSort === "modified-desc"
        ? t.sortModified
        : t.sortSize;
  const visibleNav = nav.filter(
    ({ id }) =>
      id === "space" ||
      (id === "apps" && isReal && (storageExplanationEnabled || appMapEnabled)) ||
      (id === "timeline" && !isReal && (storageExplanationEnabled || appMapEnabled)),
  );
  const pillTransition = reducedMotion
    ? { duration: 0 }
    : ({ type: "spring", stiffness: 520, damping: 38, mass: 0.65 } as const);
  const focusTotalExact = useMemo(() => {
    const direct = exactNodeSize(focus, state.sizeMetric);
    if (direct > 0n) return direct;
    return treemapNodes.reduce((sum, item) => sum + exactNodeSize(item, state.sizeMetric), 0n);
  }, [focus, state.sizeMetric, treemapNodes]);
  const ribbonSlices = useMemo(() => {
    if (focusTotalExact <= 0n || treemapNodes.length === 0) return [];
    const top = treemapNodes.slice(0, 8);
    return top
      .map((node) => {
        const bytes = exactNodeSize(node, state.sizeMetric);
        const pct = Math.min(100, Math.max(0, Number((bytes * 1000n) / focusTotalExact) / 10));
        return {
          node,
          pct,
          color: spatialColorFor(node, state.viewMode, state.theme === "light", isReal),
        };
      })
      .filter((slice) => slice.pct > 0);
  }, [focusTotalExact, isReal, state.sizeMetric, state.theme, state.viewMode, treemapNodes]);
  const activeResonanceId = hoverNodeId ?? canvasHoverNodeId;
  const activeSlice = useMemo(() => {
    if (!activeResonanceId || focusTotalExact <= 0n) return null;
    const match = treemapNodes.find((item) => item.id === activeResonanceId);
    if (!match) return null;
    const pct = Math.min(
      100,
      Math.max(0, Number((exactNodeSize(match, state.sizeMetric) * 1000n) / focusTotalExact) / 10),
    );
    return {
      node: match,
      pctLabel:
        pct > 0 && pct < 0.1
          ? "<0.1%"
          : pct >= 10 || pct === 0
            ? `${Math.round(pct)}%`
            : `${pct.toFixed(1)}%`,
    };
  }, [activeResonanceId, focusTotalExact, state.sizeMetric, treemapNodes]);

  return (
    <main
      className={`workspace ${state.view === "apps" ? "no-context" : ""} ${isReal ? "has-scan-banner" : ""}`}
      data-view={state.view}
      onMouseUp={(event) => {
        if (event.button === 3 && state.navigationBack.length > 0) {
          event.preventDefault();
          state.goBack();
        } else if (event.button === 4 && state.navigationForward.length > 0) {
          event.preventDefault();
          state.goForward();
        }
      }}
    >
      <header className="workspace-topbar" inert={shortcutsOpen ? true : undefined}>
        <button
          type="button"
          className="workspace-brand"
          onClick={state.goHome}
          aria-label={t.backToStart}
        >
          <BrandMark size={28} />
          <span>{t.brandName}</span>
        </button>
        <nav
          className={`main-nav ${visibleNav.length === 1 ? "is-single" : ""}`}
          aria-label={t.mainNavAria}
        >
          {visibleNav.map(({ id, icon: Icon }) => {
            const isActive = state.view === id;
            return (
              <button
                key={id}
                type="button"
                className={isActive ? "active" : ""}
                aria-current={isActive ? "page" : undefined}
                onClick={() => state.setView(id)}
              >
                {isActive && visibleNav.length > 1 && (
                  <motion.span
                    layoutId="workspace-main-nav-pill"
                    className="seg-active-pill"
                    aria-hidden="true"
                    transition={pillTransition}
                  />
                )}
                <span className="seg-content">
                  <Icon size={15} />
                  {id === "space" ? t.spaceMap : id === "apps" ? t.appMap : t.timeline}
                </span>
              </button>
            );
          })}
        </nav>
        <label className="global-search">
          <SearchIcon size={16} />
          <input
            ref={searchInputRef}
            aria-label={isReal ? t.searchPlaceholderReal : t.searchPlaceholderSynthetic}
            placeholder={isReal ? t.searchPlaceholderReal : t.searchPlaceholderSynthetic}
            value={state.searchQuery}
            onChange={(event) => state.setSearchQuery(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter" && queryMatches[0]) revealNode(queryMatches[0]);
            }}
          />
          {state.searchQuery ? (
            <button
              type="button"
              className="search-clear-btn"
              aria-label={t.clearSearch}
              title={t.clearSearch}
              onClick={() => {
                state.setSearchQuery("");
                searchInputRef.current?.focus();
              }}
            >
              <XIcon size={12} />
            </button>
          ) : (
            <kbd>Ctrl K</kbd>
          )}
        </label>
        <RescanButton />
        <button
          ref={shortcutsTriggerRef}
          className="icon-button shortcuts-toggle"
          type="button"
          aria-label={t.shortcutsTitle}
          title={`${t.shortcutsTitle} (?)`}
          onClick={() => setShortcutsOpen((open) => !open)}
        >
          <KeyboardIcon size={16} />
        </button>
        <button
          className="theme-toggle"
          type="button"
          aria-label={state.theme === "dark" ? t.toggleThemeLight : t.toggleThemeDark}
          onClick={() => state.setTheme(state.theme === "dark" ? "light" : "dark")}
        >
          {state.theme === "dark" ? <SunIcon size={17} /> : <MoonIcon size={17} />}
        </button>
        <button
          className="locale-toggle"
          type="button"
          aria-label="Toggle language"
          onClick={state.toggleLocale}
        >
          {state.locale === "zh" ? "EN" : "中"}
        </button>
      </header>

      {state.view !== "apps" && (
        <div className="context-bar" inert={shortcutsOpen ? true : undefined}>
          <div className="breadcrumb">
            <div className="breadcrumb-nav-group">
              {state.view === "space" && (
                <button
                  type="button"
                  className={`plain-icon sidebar-toggle ${sidebarCollapsed ? "collapsed" : ""}`}
                  aria-label={sidebarCollapsed ? t.toggleSidebarExpand : t.toggleSidebarCollapse}
                  aria-pressed={sidebarCollapsed}
                  title={`${sidebarCollapsed ? t.toggleSidebarExpand : t.toggleSidebarCollapse} ([)`}
                  onClick={() => setSidebarCollapsed((collapsed) => !collapsed)}
                >
                  <SidebarIcon size={15} />
                </button>
              )}
              <button
                type="button"
                className="plain-icon"
                disabled={!parentFocus}
                onClick={() => parentFocus && state.setFocus(parentFocus.id)}
                aria-label={t.goUp}
                title={t.goUp}
              >
                <ArrowLeftIcon size={15} />
              </button>
              <button
                type="button"
                className="plain-icon history-button"
                disabled={state.navigationBack.length === 0}
                onClick={state.goBack}
                aria-label={t.historyBack}
                title={`${t.historyBack} (Alt+←)`}
              >
                <ArrowLeftIcon size={15} />
              </button>
              <button
                type="button"
                className="plain-icon history-button history-forward"
                disabled={state.navigationForward.length === 0}
                onClick={state.goForward}
                aria-label={t.historyForward}
                title={`${t.historyForward} (Alt+→)`}
              >
                <ArrowLeftIcon size={15} />
              </button>
            </div>
            <div className="breadcrumb-trail">
              {breadcrumb.map((node, index) => (
                <span key={node.id}>
                  <button
                    type="button"
                    className={index === breadcrumb.length - 1 ? "current" : undefined}
                    onClick={() => state.setFocus(node.id)}
                    title={node.path || node.name}
                  >
                    {node.name}
                  </button>
                  {index < breadcrumb.length - 1 && <ChevronIcon size={11} />}
                </span>
              ))}
            </div>
          </div>
          {state.view === "space" && (
            <div className="view-mode" role="group" aria-label={t.colorModeAria}>
              {(
                [
                  { id: "type", label: t.colorByType },
                  { id: "age", label: t.colorByAge },
                  ...(!isReal ? [{ id: "owner" as const, label: t.colorByOwner }] : []),
                ] as const
              ).map((option) => {
                const isActive = state.viewMode === option.id;
                return (
                  <button
                    key={option.id}
                    type="button"
                    className={isActive ? "active" : ""}
                    onClick={() => state.setViewMode(option.id)}
                  >
                    {isActive && (
                      <motion.span
                        layoutId="workspace-color-mode-pill"
                        className="seg-active-pill"
                        aria-hidden="true"
                        transition={pillTransition}
                      />
                    )}
                    <span className="seg-content">{option.label}</span>
                  </button>
                );
              })}
            </div>
          )}
          <div className="context-actions">
            {isReal && (
              <>
                <div className="metric-toggle" role="group" aria-label={t.sizeMetricAria}>
                  <button
                    type="button"
                    className={state.sizeMetric === "logical" ? "active" : ""}
                    onClick={() => state.setSizeMetric("logical")}
                  >
                    {state.sizeMetric === "logical" && (
                      <motion.span
                        layoutId="workspace-size-metric-pill"
                        className="seg-active-pill"
                        aria-hidden="true"
                        transition={pillTransition}
                      />
                    )}
                    <span className="seg-content">{t.metricLogical}</span>
                  </button>
                  <button
                    type="button"
                    className={state.sizeMetric === "allocated" ? "active" : ""}
                    disabled={isLivePreview || focus.allocatedSize === null}
                    title={
                      isLivePreview
                        ? t.allocatedPreviewDisabledTitle
                        : focus.allocatedSize === null
                          ? t.allocatedIncompleteTitle
                          : undefined
                    }
                    onClick={() => state.setSizeMetric("allocated")}
                  >
                    {state.sizeMetric === "allocated" && (
                      <motion.span
                        layoutId="workspace-size-metric-pill"
                        className="seg-active-pill"
                        aria-hidden="true"
                        transition={pillTransition}
                      />
                    )}
                    <span className="seg-content">{t.metricAllocated}</span>
                  </button>
                </div>
                <select
                  className={state.typeFilter !== "all" ? "filter-active" : undefined}
                  value={state.typeFilter}
                  onChange={(event) =>
                    state.setTypeFilter(event.target.value as typeof state.typeFilter)
                  }
                  aria-label={t.typeFilterAria}
                >
                  <option value="all">{t.filterAllTypes}</option>
                  <option value="directories">{t.filterDirectories}</option>
                  <option value="files">{t.filterFiles}</option>
                  <option value="links">{t.filterLinks}</option>
                </select>
                <select
                  className={state.ageFilter !== "all" ? "filter-active" : undefined}
                  value={state.ageFilter}
                  onChange={(event) =>
                    state.setAgeFilter(event.target.value as typeof state.ageFilter)
                  }
                  aria-label={t.ageFilterAria}
                >
                  <option value="all">{t.filterAllAge}</option>
                  <option value="week">{t.filterWeek}</option>
                  <option value="quarter">{t.filterQuarter}</option>
                  <option value="year">{t.filterYear}</option>
                  <option value="unknown">{t.filterUnknownAge}</option>
                </select>
                <select
                  value={state.listSort}
                  onChange={(event) =>
                    state.setListSort(event.target.value as typeof state.listSort)
                  }
                  aria-label={t.sortFilterAria}
                >
                  <option value="size-desc">{t.sortSize}</option>
                  <option value="name-asc">{t.sortName}</option>
                  <option value="modified-desc">{t.sortModified}</option>
                </select>
              </>
            )}
            <label className="motion-control">
              <input
                type="checkbox"
                className="apple-switch"
                checked={state.reducedMotion}
                onChange={state.toggleReducedMotion}
              />
              <span>{t.reduceMotion}</span>
            </label>
            {!isReal && (
              <select
                value={state.datasetId}
                onChange={(event) => state.setDataset(event.target.value)}
                aria-label={t.datasetFilterAria}
              >
                <option value="small">Small · 100</option>
                <option value="medium">Medium · 10K</option>
                <option value="large">Large · 100K</option>
                <option value="pathological">Pathological · 1M</option>
              </select>
            )}
          </div>
        </div>
      )}

      {isReal && (
        <section
          ref={realScanBannerRef}
          className={`scan-result-banner scan-result-${state.realScan.status}`}
          tabIndex={-1}
          aria-label={t.scanResultBannerAria}
        >
          {["preparing", "enumerating", "aggregating"].includes(state.realScan.status) && (
            <div className="banner-scan-progress">
              <span className="banner-scan-bar" />
            </div>
          )}
          <div className="scan-result-summary">
            <span className="scan-banner-dot" aria-hidden="true" />
            <strong aria-live="polite" aria-atomic="true">
              {t.scanStatuses[state.realScan.status] ?? t.scanStatuses.idle}
            </strong>
            <span className="scan-result-metrics">
              {t.observedItems(
                BigInt(state.realScan.entriesSeen).toLocaleString(
                  state.locale === "zh" ? "zh-CN" : "en-US",
                ),
                BigInt(state.realScan.issueCount).toLocaleString(
                  state.locale === "zh" ? "zh-CN" : "en-US",
                ),
              )}{" "}
              · {t.elapsedMs(state.realScan.elapsedMs)}
            </span>
            <div className="scan-result-actions">
              {realIssueSample.length > 0 && (
                <button
                  type="button"
                  className={`scan-issue-trigger ${reducedMotion ? "reduced-motion" : ""}`}
                  aria-expanded={issueSamplesOpen}
                  aria-controls="scan-issue-samples"
                  onClick={() => setIssueSamplesOpen((open) => !open)}
                >
                  <ChevronIcon size={11} />
                  {t.viewIssueSamples}
                </button>
              )}
              <span className="scan-readonly-pill">{t.readOnlyMetadataBadge}</span>
            </div>
          </div>
          {(state.realScan.status === "partial" ||
            state.realScan.status === "cancelled" ||
            isLivePreview ||
            state.realScan.protocolError ||
            state.realScan.message ||
            state.realScan.rootLabelEscaped ||
            state.realScan.currentPathEscaped ||
            BigInt(state.realScan.lingeringWorkers) > 0n) && (
            <div className="scan-banner-notes">
              {(state.realScan.status === "partial" || state.realScan.status === "cancelled") && (
                <p>{t.partialScanDisclaimer}</p>
              )}
              {isLivePreview && (
                <p>
                  {t.livePreviewDisclaimer(
                    state.realScan.livePreviewRoot?.children?.length ?? 0,
                    state.realScan.livePreviewOmittedCount,
                  )}
                </p>
              )}
              {(state.realScan.protocolError || state.realScan.message) && (
                <p role={state.realScan.protocolError ? "alert" : "status"}>
                  {(() => {
                    const raw = state.realScan.protocolError ?? state.realScan.message ?? "";
                    if (state.locale !== "en") return raw;
                    if (raw === "部分路径未能完整读取；已保留可用结果和问题明细。") {
                      return "Some paths could not be read completely; readable results and issue details were preserved.";
                    }
                    if (raw === "扫描已取消；未读取部分不会当作零字节或完整结果。") {
                      return "Scan cancelled; unread items are not treated as zero bytes or complete.";
                    }
                    return raw;
                  })()}
                </p>
              )}
              {(state.realScan.rootLabelEscaped || state.realScan.currentPathEscaped) && (
                <p>{t.invalidUtf16Note}</p>
              )}
              {BigInt(state.realScan.lingeringWorkers) > 0n && (
                <p role="alert">
                  {t.lingeringWorkersWarning(String(state.realScan.lingeringWorkers))}
                </p>
              )}
            </div>
          )}
          <AnimatePresence initial={false}>
            {realIssueSample.length > 0 && issueSamplesOpen && (
              <motion.ul
                id="scan-issue-samples"
                className="scan-issue-list"
                initial={reducedMotion ? false : { opacity: 0, y: -4 }}
                animate={{ opacity: 1, y: 0 }}
                exit={reducedMotion ? { opacity: 1, y: 0 } : { opacity: 0, y: -4 }}
                transition={{ duration: reducedMotion ? 0 : 0.14 }}
              >
                {realIssueSample.map((issue, index) => (
                  <li key={`${issue.kind}:${issue.displayPath}:${index}`}>
                    <strong>{t.scanIssues[issue.kind] ?? issue.kind}</strong>
                    <span title={issue.displayPath}>
                      {issue.displayPath || t.scanRootPlaceholder}
                    </span>
                    {issue.platformCode !== null && <code>Win32 {issue.platformCode}</code>}
                  </li>
                ))}
              </motion.ul>
            )}
          </AnimatePresence>
        </section>
      )}

      <AnimatePresence mode="wait" initial={false}>
        {state.view === "space" && (
          <motion.div
            key="space"
            className={`workspace-body space-mode ${sidebarCollapsed ? "sidebar-collapsed" : ""}`}
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: reducedMotion ? 0 : 0.14 }}
          >
            <DirectorySidebar
              root={root}
              focusId={focus.id}
              selectedIds={state.selectedIds}
              highlightedId={activeResonanceId}
              query={state.searchQuery}
              searchResults={queryMatches}
              searchTotalMatches={searchResult.totalMatches}
              searchTruncated={searchResult.truncated}
              searchPending={
                !!deferredQuery.trim() && !isIndexedReal && searchIndexReady !== searchRevision
              }
              collapsed={sidebarCollapsed}
              sortLabel={sortLabel}
              mode={isLivePreview ? "m2-preview" : isReal ? "m2-readonly" : "synthetic"}
              nodeMap={activeNodeMap}
              onLoadChildren={isIndexedReal ? loadIndexedChildren : undefined}
              onFocus={(node) => state.setFocus(node.id)}
              onSelect={selectNode}
              onReveal={revealNode}
              onHoverNode={setHoverNodeId}
            />
            <section className="map-stage" inert={shortcutsOpen ? true : undefined}>
              <div className="map-heading">
                <div className="map-title-group">
                  <h1>{focus.name}</h1>
                  <span className="map-badge">
                    {isLivePreview ? t.livePreviewBadge : isReal ? t.realScanBadge : t.sampleBadge}
                  </span>
                </div>
                {ribbonSlices.length > 1 && (
                  <div
                    className="scope-ribbon-shell"
                    aria-hidden="true"
                    onPointerLeave={() => setHoverNodeId(null)}
                  >
                    <div className="scope-ribbon">
                      {ribbonSlices.map((slice) => {
                        const isSpotlit =
                          activeResonanceId === slice.node.id ||
                          state.selectedIds.includes(slice.node.id);
                        return (
                          <span
                            key={slice.node.id}
                            className={`scope-ribbon-seg ${isSpotlit ? "is-active" : ""} ${activeResonanceId && !isSpotlit ? "is-dim" : ""}`}
                            style={{
                              flexGrow: Math.max(2.2, slice.pct),
                              backgroundColor: slice.color,
                            }}
                            onPointerEnter={() => setHoverNodeId(slice.node.id)}
                            onClick={() => {
                              if (slice.node.kind !== "aggregate") selectNode(slice.node);
                            }}
                            onDoubleClick={() => {
                              if (slice.node.children?.length) state.setFocus(slice.node.id);
                            }}
                          />
                        );
                      })}
                    </div>
                    <span className={`scope-ribbon-caption ${activeSlice ? "is-live" : ""}`}>
                      {activeSlice
                        ? `${activeSlice.node.name} · ${activeSlice.pctLabel}`
                        : state.locale === "zh"
                          ? `前 ${ribbonSlices.length} 项容量构成`
                          : `Top ${ribbonSlices.length} composition`}
                    </span>
                  </div>
                )}
                <div className="map-stat">
                  <span>{state.sizeMetric === "allocated" ? t.allocatedSize : t.logicalSize}</span>
                  <strong>
                    {isReal
                      ? state.sizeMetric === "allocated"
                        ? focus.allocatedSizeExact
                          ? formatDecimalBytes(focus.allocatedSizeExact)
                          : t.cannotDetermine
                        : formatDecimalBytes(focus.logicalSizeExact ?? String(focus.logicalSize))
                      : formatBytes(focus.logicalSize)}
                  </strong>
                </div>
              </div>
              <div className="map-canvas">
                <TreemapCanvas
                  focus={focus}
                  nodes={treemapNodes}
                  mode={state.viewMode}
                  sizeMetric={state.sizeMetric}
                  readOnlyM2={isReal}
                  layoutCacheKey={`${searchSourceKey}:${focus.id}:${state.typeFilter}:${state.ageFilter}:${state.sizeMetric}`}
                  selectedId={selected.id}
                  selectedIds={state.selectedIds}
                  highlightId={hoverNodeId}
                  onHoverChange={setCanvasHoverNodeId}
                  reducedMotion={reducedMotion}
                  onSelect={selectNode}
                  onSelectMany={selectMany}
                  onDrill={(node) => state.setFocus(node.id)}
                  onBack={() => parentFocus && state.setFocus(parentFocus.id)}
                />
                {visibleChildren.length === 0 && (focus.children?.length ?? 0) > 0 && (
                  <div className="map-empty" role="status">
                    <p>{t.mapEmptyFiltered}</p>
                    {(state.typeFilter !== "all" || state.ageFilter !== "all") && (
                      <button
                        type="button"
                        className="quiet-button"
                        onClick={() => {
                          state.setTypeFilter("all");
                          state.setAgeFilter("all");
                        }}
                      >
                        {t.resetFilters}
                      </button>
                    )}
                  </div>
                )}
              </div>
              <div className="map-legend">
                {isReal ? (
                  <>
                    <span>
                      <i className="legend-observed" />
                      {t.legendObserved}
                    </span>
                    <span>
                      <i className="legend-incomplete" />
                      {t.legendIncomplete}
                    </span>
                    <span className="legend-note">
                      {isLivePreview ? t.legendRealPreviewNote : t.legendRealCompleteNote}
                    </span>
                  </>
                ) : (
                  <>
                    <span>
                      <i className="legend-app" />
                      {t.legendApp}
                    </span>
                    <span>
                      <i className="legend-cache" />
                      {t.legendCache}
                    </span>
                    <span>
                      <i className="legend-user" />
                      {t.legendUser}
                    </span>
                    <span>
                      <i className="legend-system" />
                      {t.legendSystem}
                    </span>
                    <span className="legend-note">{t.legendSyntheticNote}</span>
                  </>
                )}
              </div>
            </section>
            <DetailsPanel
              node={selected}
              inBasket={isReal ? state.nativeCleanupNodeIds.includes(selected.id) : inBasket}
              scopeTotalBytes={exactNodeSize(focus, state.sizeMetric)}
              sizeMetric={state.sizeMetric}
              mode={
                !cleanupEnabled
                  ? "m2-readonly"
                  : isReal
                    ? nativeCleanupReady
                      ? "m3-cleanup"
                      : "m2-readonly"
                    : "synthetic"
              }
              onAdd={(node) =>
                isReal ? state.addNativeCleanupNode(node.id, node) : state.addToBasket(node)
              }
            />
          </motion.div>
        )}
        {state.view === "apps" && (
          <motion.div
            key="apps"
            className="workspace-body app-mode"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: reducedMotion ? 0 : 0.14 }}
          >
            <AppMapView
              taskId={isReal ? state.realScan.taskId : null}
              windowsAvailable={appMapEnabled}
              workflowAvailable={storageExplanationEnabled}
            />
          </motion.div>
        )}
        {state.view === "timeline" && (
          <motion.div
            key="timeline"
            className="workspace-body timeline-mode"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: reducedMotion ? 0 : 0.14 }}
          >
            <TimelineView
              root={root}
              focus={focus}
              selectedId={selected.id}
              phase={state.timelinePhase}
              reducedMotion={reducedMotion}
              onPhase={state.setTimelinePhase}
              onSelect={selectNode}
              onDrill={(node) => state.setFocus(node.id)}
            />
            <DetailsPanel node={selected} inBasket={inBasket} onAdd={state.addToBasket} />
          </motion.div>
        )}
      </AnimatePresence>

      <footer className="status-bar" inert={shortcutsOpen ? true : undefined}>
        <div>
          <span className="status-dot" />{" "}
          {isReal
            ? (t.scanStatuses[state.realScan.status] ?? t.scanStatuses.idle)
            : t.statusSampleReady}
        </div>
        <span>
          {pathCopiedToast ? (
            <span className="status-copied-pill" role="status">
              {t.copiedPath}
            </span>
          ) : state.selectedIds.length > 1 ? (
            t.statusSelectedCount(state.selectedIds.length)
          ) : isReal ? (
            t.observedItems(
              BigInt(state.realScan.entriesSeen).toLocaleString(
                state.locale === "zh" ? "zh-CN" : "en-US",
              ),
              BigInt(state.realScan.issueCount).toLocaleString(
                state.locale === "zh" ? "zh-CN" : "en-US",
              ),
            )
          ) : (
            t.statusSyntheticCounts(formatCount(root.fileCount), formatCount(root.directoryCount))
          )}
        </span>
        <span className="status-context">
          <span
            className="status-context-text"
            title={state.realScan.currentDisplayPath ?? undefined}
          >
            {isReal
              ? (state.realScan.currentDisplayPath ??
                (state.realScan.elapsedMs === null
                  ? t.statusWaitingFirstResult
                  : t.statusElapsed(state.realScan.elapsedMs)))
              : t.statusLayoutPending}
          </span>
          <i />{" "}
          <span className="status-context-mode">
            {isReal ? t.statusReadOnlyMode : t.statusSampleMode}
          </span>
        </span>
        {isReal &&
        ["preparing", "enumerating", "aggregating", "cancel-requested"].includes(
          state.realScan.status,
        ) ? (
          <button
            type="button"
            className="basket-status"
            disabled={state.realScan.status === "cancel-requested"}
            onClick={requestCancellation}
          >
            <span>
              {state.realScan.status === "cancel-requested"
                ? t.statusCancellingShort
                : t.cancelScan}
            </span>
          </button>
        ) : cleanupEnabled ? (
          <button
            type="button"
            className="basket-status"
            disabled={isReal && !nativeCleanupReady}
            onClick={() => (isReal ? state.setNativeCleanupOpen(true) : state.setBasketOpen(true))}
          >
            <BasketIcon size={16} />
            <span>
              {isReal
                ? nativeCleanupReady
                  ? t.cleanup.basketButton
                  : t.cleanup.scanNotReady
                : t.cleanup.basketButton}
            </span>
            {isReal && nativeCleanupReady && <strong>{state.nativeCleanupNodeIds.length}</strong>}
            {!isReal && <strong>{state.basket.length}</strong>}
            {!isReal && state.basket.length > 0 && (
              <em>{formatBytes(state.basket.reduce((sum, item) => sum + item.bytes, 0))}</em>
            )}
          </button>
        ) : null}
      </footer>
      {shortcutsOpen && (
        <div
          className="shortcuts-backdrop"
          role="dialog"
          aria-modal="true"
          aria-label={t.shortcutsTitle}
          onClick={(event) => {
            if (event.target === event.currentTarget) {
              setShortcutsOpen(false);
              shortcutsTriggerRef.current?.focus();
            }
          }}
        >
          <div className="shortcuts-modal" tabIndex={-1}>
            <div className="shortcuts-modal-head">
              <div>
                <h2>{t.shortcutsTitle}</h2>
                <p>{t.shortcutsSubtitle}</p>
              </div>
              <button
                ref={shortcutsCloseRef}
                type="button"
                className="icon-button"
                aria-label={t.shortcutsClose}
                onClick={() => {
                  setShortcutsOpen(false);
                  shortcutsTriggerRef.current?.focus();
                }}
              >
                <XIcon size={16} />
              </button>
            </div>
            <ul className="shortcuts-grid">
              {t.shortcutItems.map((item) => (
                <li key={item.label}>
                  <span>{item.label}</span>
                  <span className="shortcut-keys">
                    {item.keys.map((keycap) => (
                      <kbd key={keycap}>{keycap}</kbd>
                    ))}
                  </span>
                </li>
              ))}
            </ul>
          </div>
        </div>
      )}
      {cleanupEnabled && !isReal && <CleanupBasket />}
      {cleanupEnabled && isReal && <NativeCleanupBasket />}

      {isReal &&
        ["starting", "preparing", "enumerating", "aggregating", "cancel-requested"].includes(
          state.realScan.status,
        ) &&
        !modalDismissed && (
          <div
            className="scan-simulation"
            role="dialog"
            aria-modal="true"
            aria-label={t.realScanBadge}
          >
            <div className="scan-modal" tabIndex={-1} aria-describedby="workspace-scan-description">
              <div className="scan-orbit">
                <span className="scan-orbit-ring" aria-hidden="true" />
                <BrandMark size={58} />
              </div>
              <h2 aria-live="polite" aria-atomic="true">
                {t.scanStatuses[state.realScan.status] ?? t.scanStatuses.idle}
              </h2>
              <p id="workspace-scan-description" className="scan-path-capsule">
                {state.realScan.currentDisplayPath ?? state.realScan.rootLabel ?? t.readingMetadata}
              </p>

              <div className="scan-progress real-scan-progress">
                <span
                  className={`scan-progress-bar ${
                    state.realScan.status === "preparing"
                      ? "stage-preparing"
                      : state.realScan.status === "aggregating"
                        ? "stage-aggregating"
                        : "stage-enumerating"
                  }`}
                />
              </div>

              <div className="scan-numbers">
                <strong>
                  {BigInt(state.realScan.entriesSeen).toLocaleString(
                    state.locale === "zh" ? "zh-CN" : "en-US",
                  )}
                </strong>
                <span>
                  {t.observedItems(
                    BigInt(state.realScan.entriesSeen).toLocaleString(
                      state.locale === "zh" ? "zh-CN" : "en-US",
                    ),
                    BigInt(state.realScan.issueCount).toLocaleString(
                      state.locale === "zh" ? "zh-CN" : "en-US",
                    ),
                  )}
                </span>
              </div>

              <div style={{ display: "flex", gap: "10px", justifyContent: "center" }}>
                {state.realScan.taskId && (
                  <button
                    className="quiet-button"
                    type="button"
                    disabled={state.realScan.status === "cancel-requested"}
                    onClick={requestCancellation}
                  >
                    {state.realScan.status === "cancel-requested" ? t.cancelling : t.cancelScan}
                  </button>
                )}
                <button
                  className="quiet-button"
                  type="button"
                  onClick={() => setModalDismissed(true)}
                >
                  {t.continueInBackground}
                </button>
              </div>
            </div>
          </div>
        )}
    </main>
  );
}
