import { create } from "zustand";
import type {
  CancelScanResponse,
  CleanupItem,
  FileNode,
  LocalVolumeDto,
  RealScanEventEnvelope,
  ScanScopeResponse,
  ScanStatusResponse,
  ViewMode,
} from "@slothspace/shared-types";
import { findNode, type SizeMetric } from "@slothspace/treemap-engine";
import { syntheticDatasets } from "../data/synthetic";
import {
  bindRealScanTask,
  cacheIndexedSearchNodes as cacheSearchNodes,
  emptyRealScanSession,
  failRealScanProtocol,
  isRealScanTerminalStatus,
  mergeIndexedScanScope,
  prepareRealScan,
  reconcileRealScanStatus,
  reduceRealScanEvent,
  reportRealScanCancellationFailure as reportCancellationFailure,
  reportRealScanStatusFailure as reportStatusFailure,
  requestRealScanCancellation as requestCancellation,
  resolveRealScanCancellation as resolveCancellation,
  type RealScanSession,
} from "./realScan";

import type { Locale } from "../lib/i18n";

export type WorkspaceView = "space" | "apps" | "timeline";
export type Theme = "dark" | "light";
export type TypeFilter = "all" | "files" | "directories" | "links";
export type AgeFilter = "all" | "week" | "quarter" | "year" | "unknown";
export type ListSort = "size-desc" | "name-asc" | "modified-desc";

interface AppState {
  screen: "start" | "workspace";
  dataSource: "synthetic" | "real";
  view: WorkspaceView;
  theme: Theme;
  locale: Locale;
  reducedMotion: boolean;
  datasetId: string;
  timelinePhase: "before" | "after";
  focusId: string;
  selectedId: string | null;
  selectedIds: string[];
  navigationBack: string[];
  navigationForward: string[];
  viewMode: ViewMode;
  sizeMetric: SizeMetric;
  typeFilter: TypeFilter;
  ageFilter: AgeFilter;
  listSort: ListSort;
  searchQuery: string;
  basket: CleanupItem[];
  basketOpen: boolean;
  nativeCleanupNodeIds: string[];
  nativeCleanupSnapshots: Record<string, FileNode>;
  nativeCleanupOpen: boolean;
  scanning: boolean;
  scanProgress: number;
  realScan: RealScanSession;
  scanChannelState: "connecting" | "ready" | "failed";
  scanChannelMessage: string | null;
  volumes: LocalVolumeDto[];
  volumeLoadState: "idle" | "loading" | "ready" | "failed" | "unavailable";
  volumeLoadMessage: string | null;
  enterWorkspace: () => void;
  goHome: () => void;
  setView: (view: WorkspaceView) => void;
  setTheme: (theme: Theme) => void;
  setLocale: (locale: Locale) => void;
  toggleLocale: () => void;
  toggleReducedMotion: () => void;
  setDataset: (datasetId: string) => void;
  setTimelinePhase: (phase: "before" | "after") => void;
  setFocus: (id: string) => void;
  setSelected: (id: string | null) => void;
  toggleSelected: (id: string) => void;
  setSelectedIds: (ids: string[], primaryId?: string | null) => void;
  goBack: () => void;
  goForward: () => void;
  setViewMode: (mode: ViewMode) => void;
  setSizeMetric: (metric: SizeMetric) => void;
  setTypeFilter: (filter: TypeFilter) => void;
  setAgeFilter: (filter: AgeFilter) => void;
  setListSort: (sort: ListSort) => void;
  setSearchQuery: (query: string) => void;
  addToBasket: (node: FileNode) => void;
  removeFromBasket: (id: string) => void;
  clearBasket: () => void;
  setBasketOpen: (open: boolean) => void;
  addNativeCleanupNode: (nodeId: string, snapshot?: FileNode) => void;
  removeNativeCleanupNode: (nodeId: string) => void;
  clearNativeCleanupNodes: () => void;
  setNativeCleanupOpen: (open: boolean) => void;
  beginScanSimulation: () => void;
  setScanProgress: (progress: number) => void;
  finishScanSimulation: () => void;
  markScanChannelReady: () => void;
  failScanChannel: (message: string) => void;
  beginRealScan: (mode: "picking" | "starting", attemptId: string) => boolean;
  bindRealTask: (
    attemptId: string,
    taskId: string,
    rootLabel: string,
    rootLabelEscaped: boolean,
  ) => void;
  applyRealScanEvent: (event: RealScanEventEnvelope) => void;
  applyIndexedScanScope: (scope: ScanScopeResponse, queryKey: string, append?: boolean) => void;
  cacheIndexedSearchNodes: (nodes: readonly FileNode[]) => void;
  failRealScanProtocol: (message: string) => void;
  requestRealScanCancellation: () => void;
  resolveRealScanCancellation: (response: CancelScanResponse) => void;
  reportRealScanCancellationFailure: (message: string) => void;
  reconcileRealScanStatus: (attemptId: string, response: ScanStatusResponse) => void;
  reportRealScanStatusFailure: (attemptId: string, message: string) => void;
  failRealScanStart: (attemptId: string, message: string) => void;
  cancelRealScanSelection: (attemptId: string) => void;
  setVolumesLoading: () => void;
  setVolumes: (volumes: LocalVolumeDto[]) => void;
  setVolumesUnavailable: (message: string | null) => void;
  setVolumesFailed: (message: string) => void;
}

export const cleanupItemFromNode = (node: FileNode): CleanupItem | null => {
  if (
    node.parentId === null ||
    node.risk === "blocked" ||
    node.scanState !== "complete" ||
    node.kind === "aggregate" ||
    node.category === "user-data" ||
    node.category === "system" ||
    node.category === "unknown"
  )
    return null;
  const action: CleanupItem["action"] =
    node.category === "application"
      ? "official-uninstall"
      : node.category === "cache"
        ? "clear-cache"
        : "recycle";
  return {
    id: `cleanup:${node.id}`,
    nodeId: node.id,
    name: node.name,
    path: node.path,
    bytes: node.logicalSize,
    action,
    category: node.category,
    risk: node.risk,
    recoverable: action !== "official-uninstall",
    requiresAppClosed: node.category === "cache" || node.category === "application",
    requiresElevation: false,
    application: node.application,
    preserved:
      node.category === "application"
        ? ["用户配置", "项目文件与存档"]
        : node.category === "cache"
          ? ["应用设置", "用户项目"]
          : [],
  };
};

export const calculateBasketBytes = (items: CleanupItem[]) =>
  items.reduce((sum, item) => sum + item.bytes, 0);

const realScanStoreUpdate = (
  state: AppState,
  realScan: RealScanSession,
): AppState | Partial<AppState> => {
  if (realScan === state.realScan) return state;
  const root = realScan.projectedRoot ?? realScan.livePreviewRoot;
  const nodeMap = realScan.projectedRoot ? realScan.projectedNodeMap : realScan.livePreviewNodeMap;
  // 优先使用 O(1) 节点索引 Map，避免大目录树下每条扫描事件重复线性扫描整棵树。
  const hasNode = (id: string): boolean => {
    if (!root) return false;
    if (nodeMap) return nodeMap.has(id);
    return findNode(root, id) !== undefined;
  };
  const hasSelectableNode = (id: string): boolean =>
    hasNode(id) || realScan.indexedSearchNodes.has(id);
  const focusId = root ? (hasNode(state.focusId) ? state.focusId : root.id) : state.focusId;
  const selectedId = root
    ? state.selectedId && hasSelectableNode(state.selectedId)
      ? state.selectedId
      : root.id
    : state.selectedId;
  const selectedIds = root
    ? state.selectedIds.filter((id) => hasSelectableNode(id))
    : state.selectedIds;
  return {
    realScan,
    dataSource: "real",
    screen: root ? "workspace" : state.screen,
    view: "space",
    focusId,
    selectedId,
    selectedIds: selectedIds.length ? selectedIds : selectedId ? [selectedId] : [],
    navigationBack: root ? state.navigationBack.filter((id) => hasNode(id)) : state.navigationBack,
    navigationForward: root
      ? state.navigationForward.filter((id) => hasNode(id))
      : state.navigationForward,
  };
};

export const useAppStore = create<AppState>((set, get) => ({
  screen: "start",
  dataSource: "synthetic",
  view: "space",
  theme: "dark",
  locale: "zh",
  reducedMotion: false,
  datasetId: "medium",
  timelinePhase: "after",
  focusId: "root",
  selectedId: "appdata/adobe-cache",
  selectedIds: ["appdata/adobe-cache"],
  navigationBack: [],
  navigationForward: [],
  viewMode: "type",
  sizeMetric: "logical",
  typeFilter: "all",
  ageFilter: "all",
  listSort: "size-desc",
  searchQuery: "",
  basket: [],
  basketOpen: false,
  nativeCleanupNodeIds: [],
  nativeCleanupSnapshots: {},
  nativeCleanupOpen: false,
  scanning: false,
  scanProgress: 0,
  realScan: emptyRealScanSession(),
  scanChannelState: "connecting",
  scanChannelMessage: null,
  volumes: [],
  volumeLoadState: "idle",
  volumeLoadMessage: null,
  enterWorkspace: () =>
    set({
      screen: "workspace",
      dataSource: "synthetic",
      view: "space",
      selectedId: "appdata/adobe-cache",
      selectedIds: ["appdata/adobe-cache"],
      navigationBack: [],
      navigationForward: [],
    }),
  goHome: () => set({ screen: "start" }),
  setLocale: (locale) => set({ locale }),
  toggleLocale: () => set((state) => ({ locale: state.locale === "zh" ? "en" : "zh" })),
  setView: (view) => {
    // The experimental App Map is read-only and scan-bound; Timeline remains synthetic until M5.
    if (get().dataSource === "real" && view === "timeline") return;
    set({
      view,
      focusId: "root",
      selectedId: view === "space" ? "appdata/adobe-cache" : null,
      selectedIds: view === "space" ? ["appdata/adobe-cache"] : [],
      navigationBack: [],
      navigationForward: [],
      searchQuery: "",
    });
  },
  setTheme: (theme) => set({ theme }),
  toggleReducedMotion: () => set((state) => ({ reducedMotion: !state.reducedMotion })),
  setDataset: (datasetId) =>
    set({
      datasetId,
      dataSource: "synthetic",
      focusId: "root",
      selectedId: null,
      selectedIds: [],
      navigationBack: [],
      navigationForward: [],
    }),
  setTimelinePhase: (timelinePhase) => set({ timelinePhase }),
  setFocus: (focusId) =>
    set((state) => {
      if (focusId === state.focusId) return { selectedId: focusId, selectedIds: [focusId] };
      return {
        focusId,
        selectedId: focusId,
        selectedIds: [focusId],
        navigationBack: [...state.navigationBack, state.focusId].slice(-100),
        navigationForward: [],
      };
    }),
  setSelected: (selectedId) => set({ selectedId, selectedIds: selectedId ? [selectedId] : [] }),
  toggleSelected: (id) =>
    set((state) => {
      const exists = state.selectedIds.includes(id);
      const selectedIds = exists
        ? state.selectedIds.filter((selectedId) => selectedId !== id)
        : [...state.selectedIds, id];
      const selectedId = exists
        ? state.selectedId === id
          ? (selectedIds.at(-1) ?? null)
          : state.selectedId
        : id;
      return { selectedId, selectedIds };
    }),
  setSelectedIds: (ids, primaryId) => {
    const selectedIds = [...new Set(ids)];
    set({
      selectedIds,
      selectedId:
        primaryId && selectedIds.includes(primaryId) ? primaryId : (selectedIds.at(-1) ?? null),
    });
  },
  goBack: () =>
    set((state) => {
      const focusId = state.navigationBack.at(-1);
      if (!focusId) return state;
      return {
        focusId,
        selectedId: focusId,
        selectedIds: [focusId],
        navigationBack: state.navigationBack.slice(0, -1),
        navigationForward: [state.focusId, ...state.navigationForward].slice(0, 100),
      };
    }),
  goForward: () =>
    set((state) => {
      const focusId = state.navigationForward[0];
      if (!focusId) return state;
      return {
        focusId,
        selectedId: focusId,
        selectedIds: [focusId],
        navigationBack: [...state.navigationBack, state.focusId].slice(-100),
        navigationForward: state.navigationForward.slice(1),
      };
    }),
  setViewMode: (viewMode) => set({ viewMode }),
  setSizeMetric: (sizeMetric) => set({ sizeMetric }),
  setTypeFilter: (typeFilter) => set({ typeFilter }),
  setAgeFilter: (ageFilter) => set({ ageFilter }),
  setListSort: (listSort) => set({ listSort }),
  setSearchQuery: (searchQuery) => set({ searchQuery }),
  addToBasket: (node) => {
    const item = cleanupItemFromNode(node);
    if (!item || get().basket.some((existing) => existing.nodeId === node.id)) return;
    set((state) => ({ basket: [...state.basket, item], basketOpen: true }));
  },
  removeFromBasket: (id) =>
    set((state) => ({ basket: state.basket.filter((item) => item.id !== id) })),
  clearBasket: () => set({ basket: [] }),
  setBasketOpen: (basketOpen) => set({ basketOpen }),
  addNativeCleanupNode: (nodeId, snapshot) =>
    set((state) => {
      const nextSnapshots = snapshot
        ? { ...state.nativeCleanupSnapshots, [nodeId]: snapshot }
        : state.nativeCleanupSnapshots;
      if (state.nativeCleanupNodeIds.includes(nodeId)) {
        return snapshot ? { nativeCleanupSnapshots: nextSnapshots } : state;
      }
      const nextIds = [...state.nativeCleanupNodeIds, nodeId].slice(0, 512);
      return {
        nativeCleanupNodeIds: nextIds,
        nativeCleanupSnapshots: nextSnapshots,
      };
    }),
  removeNativeCleanupNode: (nodeId) =>
    set((state) => {
      const nextSnapshots = { ...state.nativeCleanupSnapshots };
      delete nextSnapshots[nodeId];
      return {
        nativeCleanupNodeIds: state.nativeCleanupNodeIds.filter((existing) => existing !== nodeId),
        nativeCleanupSnapshots: nextSnapshots,
      };
    }),
  clearNativeCleanupNodes: () => set({ nativeCleanupNodeIds: [], nativeCleanupSnapshots: {} }),
  setNativeCleanupOpen: (nativeCleanupOpen) => set({ nativeCleanupOpen }),
  beginScanSimulation: () => set({ scanning: true, scanProgress: 0, dataSource: "synthetic" }),
  setScanProgress: (scanProgress) => set({ scanProgress }),
  finishScanSimulation: () =>
    set({
      scanning: false,
      scanProgress: 100,
      screen: "workspace",
      dataSource: "synthetic",
      datasetId: "medium",
      focusId: "root",
    }),
  markScanChannelReady: () =>
    set((state) =>
      state.scanChannelState === "connecting"
        ? { scanChannelState: "ready", scanChannelMessage: null }
        : state,
    ),
  failScanChannel: (message) =>
    set((state) => ({
      scanChannelState: "failed",
      scanChannelMessage: message,
      realScan: failRealScanProtocol(state.realScan, message),
    })),
  beginRealScan: (mode, attemptId) => {
    const state = get();
    if (
      state.scanChannelState !== "ready" ||
      (state.realScan.status !== "idle" && !isRealScanTerminalStatus(state.realScan.status))
    )
      return false;
    set({
      realScan: prepareRealScan(mode, attemptId),
      dataSource: "real",
      view: "space",
      basket: [],
      basketOpen: false,
      nativeCleanupNodeIds: [],
      nativeCleanupSnapshots: {},
      nativeCleanupOpen: false,
      searchQuery: "",
      sizeMetric: "logical",
      typeFilter: "all",
      ageFilter: "all",
      listSort: "size-desc",
      focusId: "real-scan-pending",
      selectedId: null,
      selectedIds: [],
      navigationBack: [],
      navigationForward: [],
    });
    return true;
  },
  bindRealTask: (attemptId, taskId, rootLabel, rootLabelEscaped) =>
    set((state) => ({
      realScan: bindRealScanTask(state.realScan, attemptId, taskId, rootLabel, rootLabelEscaped),
    })),
  applyRealScanEvent: (event) =>
    set((state) => realScanStoreUpdate(state, reduceRealScanEvent(state.realScan, event))),
  applyIndexedScanScope: (scope, queryKey, append = false) =>
    set((state) =>
      realScanStoreUpdate(state, mergeIndexedScanScope(state.realScan, scope, queryKey, append)),
    ),
  cacheIndexedSearchNodes: (nodes) =>
    set((state) => ({ realScan: cacheSearchNodes(state.realScan, nodes) })),
  failRealScanProtocol: (message) =>
    set((state) => ({ realScan: failRealScanProtocol(state.realScan, message) })),
  requestRealScanCancellation: () =>
    set((state) => ({
      realScan: requestCancellation(state.realScan),
    })),
  resolveRealScanCancellation: (response) =>
    set((state) => realScanStoreUpdate(state, resolveCancellation(state.realScan, response))),
  reportRealScanCancellationFailure: (message) =>
    set((state) => ({ realScan: reportCancellationFailure(state.realScan, message) })),
  reconcileRealScanStatus: (attemptId, response) =>
    set((state) =>
      realScanStoreUpdate(state, reconcileRealScanStatus(state.realScan, attemptId, response)),
    ),
  reportRealScanStatusFailure: (attemptId, message) =>
    set((state) => ({ realScan: reportStatusFailure(state.realScan, attemptId, message) })),
  failRealScanStart: (attemptId, message) =>
    set((state) => {
      if (
        state.realScan.attemptId !== attemptId ||
        state.realScan.status === "idle" ||
        isRealScanTerminalStatus(state.realScan.status)
      )
        return state;
      return {
        realScan: {
          ...state.realScan,
          status: "failed",
          currentDisplayPath: null,
          currentPathEscaped: false,
          message,
          pendingTerminal: null,
          pendingTerminalObservedAfterSequence: null,
          pendingTerminalGapObservations: 0,
        },
      };
    }),
  cancelRealScanSelection: (attemptId) =>
    set((state) =>
      state.realScan.attemptId === attemptId
        ? { realScan: emptyRealScanSession(), dataSource: "synthetic" }
        : state,
    ),
  setVolumesLoading: () => set({ volumeLoadState: "loading", volumeLoadMessage: null }),
  setVolumes: (volumes) => set({ volumes, volumeLoadState: "ready", volumeLoadMessage: null }),
  setVolumesUnavailable: (volumeLoadMessage) =>
    set({ volumes: [], volumeLoadState: "unavailable", volumeLoadMessage }),
  setVolumesFailed: (volumeLoadMessage) =>
    set({ volumes: [], volumeLoadState: "failed", volumeLoadMessage }),
}));

export function currentRoot(
  state: Pick<AppState, "dataSource" | "datasetId" | "view" | "timelinePhase" | "realScan">,
): FileNode {
  if (state.dataSource === "real") {
    return state.realScan.projectedRoot ?? state.realScan.livePreviewRoot ?? realScanPlaceholder;
  }
  if (state.view === "timeline") return syntheticDatasets[`snapshot-${state.timelinePhase}`]!.root;
  return (syntheticDatasets[state.datasetId] ?? syntheticDatasets.medium)!.root;
}

export function currentFocus(root: FileNode, id: string): FileNode {
  return findNode(root, id) ?? root;
}

const realScanPlaceholder: FileNode = {
  id: "real-scan-pending",
  parentId: null,
  name: "正在准备扫描",
  path: "",
  kind: "directory",
  logicalSize: 0,
  logicalSizeExact: "0",
  allocatedSize: null,
  allocatedSizeExact: null,
  fileCount: 0,
  directoryCount: 0,
  modifiedAt: null,
  category: "unknown",
  risk: "high",
  scanState: "unavailable",
  children: [],
};
