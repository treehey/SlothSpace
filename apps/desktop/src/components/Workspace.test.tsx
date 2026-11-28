import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { FileNode } from "@slothspace/shared-types";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { Workspace } from "./Workspace";
import { useAppStore } from "../store/appStore";
import { emptyRealScanSession } from "../store/realScan";
import * as scanClient from "../lib/scanClient";

const { explorerWorkerClient } = vi.hoisted(() => ({
  explorerWorkerClient: {
    index: vi.fn(),
    search: vi.fn(),
    layout: vi.fn(),
  },
}));

vi.mock("../lib/explorerWorkerClient", () => ({
  getExplorerWorkerClient: () => explorerWorkerClient,
}));

const realRoot: FileNode = {
  id: "1",
  parentId: null,
  name: "fixture",
  path: "D:\\fixture",
  kind: "directory",
  logicalSize: 1_024,
  logicalSizeExact: "1024",
  allocatedSize: 4_096,
  allocatedSizeExact: "4096",
  fileCount: 1,
  directoryCount: 1,
  modifiedAt: null,
  category: "unknown",
  risk: "high",
  scanState: "unavailable",
  sourceScanState: "metadata-unavailable",
  children: [],
};

describe("M2 real scan workspace", () => {
  beforeEach(() => {
    vi.spyOn(scanClient, "cleanupAvailable").mockResolvedValue(false);
    explorerWorkerClient.index.mockReset();
    explorerWorkerClient.search.mockReset();
    explorerWorkerClient.layout.mockReset();
    explorerWorkerClient.index.mockResolvedValue(2);
    explorerWorkerClient.search.mockResolvedValue({
      matches: [],
      totalMatches: 0,
      truncated: false,
    });
    explorerWorkerClient.layout.mockResolvedValue(null);
    useAppStore.setState({
      screen: "workspace",
      locale: "zh",
      dataSource: "real",
      view: "space",
      viewMode: "type",
      sizeMetric: "logical",
      typeFilter: "all",
      ageFilter: "all",
      listSort: "size-desc",
      focusId: realRoot.id,
      selectedId: realRoot.id,
      searchQuery: "",
      basket: [],
      basketOpen: false,
      nativeCleanupOpen: false,
      nativeCleanupNodeIds: [],
      realScan: {
        ...emptyRealScanSession(),
        status: "partial",
        attemptId: "attempt-workspace-test",
        taskId: "scan-workspace-test",
        rootLabel: realRoot.path,
        rootId: realRoot.id,
        projectedRoot: realRoot,
        entriesSeen: "2",
        directoriesSeen: "1",
        logicalBytesSeen: "1024",
        allocatedBytesSeen: "4096",
        issueCount: "1",
        lingeringWorkers: "1",
        currentDisplayPath: String.raw`D:\fixture\层级一\层级二\非常长的 Unicode 目录名称\最终文件.bin`,
        elapsedMs: 12,
        message: "部分路径未能完整读取。",
        issues: [
          {
            kind: "access-denied",
            displayPath: "D:\\fixture\\private",
            displayPathEscaped: false,
            platformCode: 5,
            detail: "access denied",
          },
        ],
      },
    });
  });

  it("keeps M2 read-only and exposes complete exploration controls without fake later views", async () => {
    render(<Workspace />);

    expect(screen.getByLabelText("真实扫描结果状态")).toHaveFocus();
    expect(screen.getAllByText("部分扫描完成")).toHaveLength(2);
    expect(screen.getByText(/当前视图不是完整磁盘结果/)).toBeInTheDocument();
    expect(screen.getByText("完整扫描层级")).toBeInTheDocument();
    const issueDisclosure = screen.getByRole("button", {
      name: "查看问题样例（最多 3 项）",
    });
    expect(issueDisclosure).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByText("Win32 5")).not.toBeInTheDocument();
    fireEvent.click(issueDisclosure);
    expect(issueDisclosure).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByText("Win32 5")).toBeInTheDocument();
    expect(screen.getByText(/请重新启动 SlothSpace 后再扫描/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "App Map" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Timeline" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "应用归属" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "类型" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "时间" })).toBeInTheDocument();
    expect(screen.getByRole("group", { name: "面积大小指标" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "内容类型筛选" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Cleanup Basket" })).not.toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "搜索扫描范围内的文件或目录" })).toBeInTheDocument();
    expect(screen.getByText("元数据已读取")).toBeInTheDocument();
    expect(screen.getByText("读取不完整或未跟随")).toBeInTheDocument();
    expect(screen.getByText("单击项目查看详情")).toBeInTheDocument();
    expect(screen.getByText(/非常长的 Unicode 目录名称/)).toHaveAttribute(
      "title",
      String.raw`D:\fixture\层级一\层级二\非常长的 Unicode 目录名称\最终文件.bin`,
    );

    fireEvent.change(screen.getByRole("textbox", { name: "搜索扫描范围内的文件或目录" }), {
      target: { value: "不会匹配" },
    });
    await waitFor(() =>
      expect(screen.getByText("没有匹配项。换一个文件或目录名称试试。")).toBeInTheDocument(),
    );
    expect(screen.queryByText(/换一个名称或应用试试/)).not.toBeInTheDocument();
  });

  it("labels a bounded discovery preview as incomplete and keeps allocated size unavailable", () => {
    const previewChild: FileNode = {
      ...realRoot,
      id: "preview-file",
      parentId: "scan-preview:attempt-workspace-test",
      name: "刚发现的文件.bin",
      kind: "file",
      logicalSize: 512,
      logicalSizeExact: "512",
      allocatedSize: null,
      allocatedSizeExact: null,
      fileCount: 1,
      directoryCount: 0,
      children: undefined,
    };
    const previewRoot: FileNode = {
      ...realRoot,
      id: "scan-preview:attempt-workspace-test",
      name: "正在发现文件",
      allocatedSize: null,
      allocatedSizeExact: null,
      children: [previewChild],
    };
    useAppStore.setState({
      focusId: previewRoot.id,
      selectedId: previewChild.id,
      selectedIds: [previewChild.id],
      realScan: {
        ...emptyRealScanSession(),
        status: "enumerating",
        attemptId: "attempt-workspace-test",
        taskId: "scan-workspace-test",
        nodeRevision: 7,
        livePreviewRoot: previewRoot,
        livePreviewOmittedCount: 12,
      },
    });

    render(<Workspace />);

    expect(screen.getByText(/有界预览/)).toBeInTheDocument();
    expect(screen.getByText(/另有 12 个已发现项目等待完整层级/)).toBeInTheDocument();
    expect(screen.getByText("扫描中预览")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "实际占用" })).toBeDisabled();
    expect(screen.getByText(/分析结果仅用于浏览和定位/)).toBeInTheDocument();
  });

  it("keeps search-result activation on one file identity across map focus, map selection, and details", async () => {
    const searchHit: FileNode = {
      ...realRoot,
      id: "search-hit",
      parentId: realRoot.id,
      name: "命中结果.md",
      path: "D:\\fixture\\命中结果.md",
      kind: "file",
      logicalSize: 512,
      logicalSizeExact: "512",
      allocatedSize: 4_096,
      allocatedSizeExact: "4096",
      fileCount: 1,
      directoryCount: 0,
      children: undefined,
    };
    const searchableRoot: FileNode = {
      ...realRoot,
      fileCount: 2,
      children: [searchHit],
    };
    explorerWorkerClient.search.mockResolvedValue({
      matches: [searchHit],
      totalMatches: 1,
      truncated: false,
    });
    explorerWorkerClient.layout.mockImplementation(async ({ nodes }: { nodes: FileNode[] }) =>
      nodes.map((node, index) => ({
        node,
        depth: 0,
        x: index * 100,
        y: 0,
        width: 100,
        height: 100,
      })),
    );
    useAppStore.setState({
      focusId: searchableRoot.id,
      selectedId: searchableRoot.id,
      selectedIds: [searchableRoot.id],
      realScan: {
        ...useAppStore.getState().realScan,
        projectedRoot: searchableRoot,
      },
    });

    render(<Workspace />);
    fireEvent.change(screen.getByRole("textbox", { name: "搜索扫描范围内的文件或目录" }), {
      target: { value: "命中" },
    });

    const resultButton = await screen.findByRole("button", { name: /命中结果.md/ });
    fireEvent.click(resultButton);

    await waitFor(() => expect(useAppStore.getState().selectedId).toBe(searchHit.id));
    expect(useAppStore.getState().focusId).toBe(searchableRoot.id);
    expect(screen.getByRole("heading", { name: "命中结果.md" })).toBeInTheDocument();
    expect(
      screen.getByLabelText(/fixture 的空间地图，1 个可见区域。当前选择 命中结果.md。/),
    ).toBeInTheDocument();
  });

  it("keeps a completed scan read-only when the native build excludes cleanup", async () => {
    useAppStore.setState({
      nativeCleanupOpen: true,
      realScan: {
        ...emptyRealScanSession(),
        status: "completed",
        taskId: "scan-readonly",
        projectedRoot: { ...realRoot, scanState: "complete", sourceScanState: "complete" },
      },
    });
    render(<Workspace />);
    expect(await screen.findByText("只读分析")).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: /Cleanup Basket|加入安全预演/ }),
    ).not.toBeInTheDocument();
    expect(screen.queryByRole("dialog", { name: /Cleanup Basket/ })).not.toBeInTheDocument();
  });

  it("moves focus into the native basket and restores it to the trigger", async () => {
    vi.mocked(scanClient.cleanupAvailable).mockResolvedValue(true);
    useAppStore.setState({
      nativeCleanupNodeIds: [],
      nativeCleanupOpen: false,
      realScan: {
        ...emptyRealScanSession(),
        status: "completed",
        attemptId: "attempt-cleanup-focus",
        taskId: "scan-cleanup-focus",
        rootLabel: realRoot.path,
        rootId: realRoot.id,
        projectedRoot: { ...realRoot, scanState: "complete", sourceScanState: "complete" },
      },
    });

    render(<Workspace />);
    const trigger = await screen.findByRole("button", { name: /Cleanup Basket/ });
    trigger.focus();
    fireEvent.click(trigger);

    expect(
      await screen.findByRole("dialog", { name: "Cleanup Basket 安全预演" }),
    ).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("button", { name: "关闭" })).toHaveFocus());

    act(() => useAppStore.getState().setNativeCleanupOpen(false));
    await waitFor(() => expect(trigger).toHaveFocus());
  });

  it("collapses sidebar inertly, auto-expands on search, supports shortcuts modal and English locale", async () => {
    render(<Workspace />);

    const toggle = screen.getByRole("button", { name: "收起目录栏" });
    fireEvent.click(toggle);
    const sidebar = document.querySelector("aside.directory-sidebar");
    expect(sidebar).toHaveAttribute("inert");
    expect(screen.getByRole("button", { name: "展开目录栏" })).toHaveAttribute(
      "aria-pressed",
      "true",
    );

    const searchInput = screen.getByRole("textbox", { name: "搜索扫描范围内的文件或目录" });
    fireEvent.change(searchInput, { target: { value: "src" } });
    await waitFor(() => expect(sidebar).not.toHaveAttribute("inert"));

    const clearSearch = screen.getByRole("button", { name: "清除搜索" });
    fireEvent.click(clearSearch);
    expect(searchInput).toHaveValue("");

    const shortcutsBtn = screen.getByRole("button", { name: "键盘快捷键" });
    fireEvent.click(shortcutsBtn);
    expect(await screen.findByRole("dialog", { name: "键盘快捷键" })).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "键盘快捷键" })).not.toBeInTheDocument(),
    );
    expect(shortcutsBtn).toHaveFocus();

    fireEvent.click(screen.getByRole("button", { name: "Toggle language" }));
    expect(screen.getByText("Full Scan Hierarchy")).toBeInTheDocument();
    expect(screen.getByText("Details")).toBeInTheDocument();
    expect(screen.getByText("Metadata observed")).toBeInTheDocument();
  });
});
