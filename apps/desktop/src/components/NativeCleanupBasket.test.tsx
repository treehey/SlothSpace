import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { FileNode } from "@slothspace/shared-types";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { NativeCleanupBasket } from "./NativeCleanupBasket";
import { useAppStore } from "../store/appStore";
import { emptyRealScanSession } from "../store/realScan";
import type {
  CleanupConfirmationDto,
  CleanupExecutionDto,
  CleanupPlanDto,
  CleanupPreviewDto,
} from "../lib/cleanupClient";

const cleanupMocks = vi.hoisted(() => ({
  createCleanupDraft: vi.fn(),
  previewCleanupPlan: vi.fn(),
  reviseCleanupPlan: vi.fn(),
  confirmCleanupPlan: vi.fn(),
  executeCleanupPlan: vi.fn(),
  cancelCleanupExecution: vi.fn(),
  openCleanupItemLocation: vi.fn(),
  listCleanupDraftInbox: vi.fn(),
  importCleanupDraftProposal: vi.fn(),
  dismissCleanupDraftProposal: vi.fn(),
  subscribeCleanupProgress: vi.fn(),
}));

vi.mock("../lib/cleanupClient", () => cleanupMocks);

const child: FileNode = {
  id: "2",
  parentId: "1",
  name: "disposable.txt",
  path: String.raw`D:\fixture\disposable.txt`,
  kind: "file",
  logicalSize: 4_096,
  logicalSizeExact: "4096",
  allocatedSize: 4_096,
  allocatedSizeExact: "4096",
  fileCount: 1,
  directoryCount: 0,
  modifiedAt: null,
  category: "unknown",
  risk: "high",
  scanState: "complete",
  sourceScanState: "complete",
};

const root: FileNode = {
  ...child,
  id: "1",
  parentId: null,
  name: "fixture",
  path: String.raw`D:\fixture`,
  kind: "directory",
  children: [child],
};

const draft: CleanupPlanDto = {
  planId: "cleanup-plan-00000001",
  taskId: "scan-cleanup-ui",
  revision: "1",
  status: "draft",
  items: [
    {
      id: "item-0000",
      nodeId: child.id,
      displayPath: child.path,
      logicalBytes: "4096",
      allocatedBytes: "4096",
      category: "ordinary",
      risk: "low",
      selected: true,
      userDataAcknowledged: false,
    },
  ],
};

const preview: CleanupPreviewDto = {
  plan: { ...draft, status: "previewed" },
  selectedLogicalBytes: "4096",
  estimatedSourceRemovalBytes: "4096",
  recycleBinItemCount: 1,
  executableItemCount: 1,
  isConfirmable: true,
  challenge: "cleanup-confirm-00000001",
  issues: [],
};

const confirmation: CleanupConfirmationDto = {
  plan: { ...preview.plan, status: "confirmed" },
  confirmationId: "cleanup-confirmation-00000001",
};

const completed: CleanupExecutionDto = {
  plan: { ...confirmation.plan, status: "completed" },
  succeeded: 1,
  skipped: 0,
  failed: 0,
  cancelled: 0,
  unknown: 0,
  rescanRequired: false,
  rescan: {
    status: "completed",
    logicalBytes: "0",
    allocatedBytes: "0",
    previousLogicalBytes: "4096",
    previousAllocatedBytes: "4096",
    logicalChangeBytes: "-4096",
    allocatedChangeBytes: "-4096",
    volumeAvailableChangeBytes: "0",
    elapsedMs: "12",
  },
  persistenceDegraded: false,
  items: [{ itemId: "item-0000", status: "succeeded" }],
};

const partial: CleanupExecutionDto = {
  ...completed,
  plan: { ...confirmation.plan, status: "partial" },
  succeeded: 1,
  failed: 1,
  cancelled: 1,
  unknown: 1,
  rescanRequired: true,
  rescan: null,
  persistenceDegraded: true,
  items: [
    { itemId: "item-0000", status: "succeeded" },
    { itemId: "item-0001", status: "failed" },
    { itemId: "item-0002", status: "cancelled" },
    { itemId: "item-0003", status: "unknown" },
  ],
};

async function reachLockedPlan() {
  fireEvent.click(screen.getByRole("button", { name: "检查预演" }));
  expect(await screen.findByText("已完成路径、身份与 Space Guard 预演。")).toBeInTheDocument();
  fireEvent.click(
    screen.getByRole("checkbox", {
      name: "我已核对每项影响，并理解它们将移入 Windows 回收站。",
    }),
  );
  fireEvent.click(screen.getByRole("button", { name: "锁定此计划" }));
  expect(await screen.findByRole("button", { name: "移入 Windows 回收站" })).toBeInTheDocument();
}

describe("M3 native Cleanup Basket execution states", () => {
  beforeEach(() => {
    for (const mock of Object.values(cleanupMocks)) mock.mockReset();
    cleanupMocks.createCleanupDraft.mockResolvedValue(draft);
    cleanupMocks.previewCleanupPlan.mockResolvedValue(preview);
    cleanupMocks.confirmCleanupPlan.mockResolvedValue(confirmation);
    cleanupMocks.cancelCleanupExecution.mockResolvedValue(undefined);
    cleanupMocks.openCleanupItemLocation.mockResolvedValue(undefined);
    cleanupMocks.listCleanupDraftInbox.mockResolvedValue([]);
    cleanupMocks.importCleanupDraftProposal.mockReset();
    cleanupMocks.dismissCleanupDraftProposal.mockResolvedValue(undefined);
    cleanupMocks.subscribeCleanupProgress.mockResolvedValue(() => undefined);
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText: vi.fn().mockResolvedValue(undefined) },
    });
    useAppStore.setState({
      screen: "workspace",
      locale: "zh",
      dataSource: "real",
      focusId: root.id,
      selectedId: child.id,
      selectedIds: [child.id],
      nativeCleanupNodeIds: [child.id],
      nativeCleanupSnapshots: {},
      nativeCleanupOpen: true,
      realScan: {
        ...emptyRealScanSession(),
        status: "completed",
        attemptId: "attempt-cleanup-ui",
        taskId: "scan-cleanup-ui",
        rootLabel: root.path,
        rootId: root.id,
        projectedRoot: root,
      },
    });
  });

  it("renders a completed result and measured post-operation rescan", async () => {
    cleanupMocks.executeCleanupPlan.mockResolvedValue(completed);
    render(<NativeCleanupBasket />);
    await reachLockedPlan();

    fireEvent.click(screen.getByRole("button", { name: "移入 Windows 回收站" }));

    expect(await screen.findByRole("heading", { name: "回收结果" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "已完成回收站操作" })).toBeInTheDocument();
    expect(
      screen.getByText(/成功 1 项，跳过 0 项，失败 0 项，取消 0 项，待核对 0 项/),
    ).toBeInTheDocument();
    expect(screen.getByText("复扫状态")).toBeInTheDocument();
    expect(screen.getByText("完整")).toBeInTheDocument();
    expect(screen.getAllByText("−4 KiB")).toHaveLength(2);
    expect(screen.getByText(/回收站通常仍占用同一卷空间/)).toBeInTheDocument();
    expect(cleanupMocks.executeCleanupPlan).toHaveBeenCalledWith(confirmation);
  });

  it("filters presentation without changing the plan and keeps path actions opaque", async () => {
    render(<NativeCleanupBasket />);
    fireEvent.click(screen.getByRole("button", { name: "检查预演" }));
    expect(await screen.findByText("已完成路径、身份与 Space Guard 预演。")).toBeInTheDocument();

    fireEvent.change(screen.getByRole("combobox", { name: "按风险和状态筛选" }), {
      target: { value: "high" },
    });
    expect(screen.getByRole("heading", { name: "当前筛选没有项目" })).toBeInTheDocument();
    expect(screen.getByText("显示 0 / 1")).toBeInTheDocument();
    fireEvent.change(screen.getByRole("combobox", { name: "按风险和状态筛选" }), {
      target: { value: "all" },
    });

    fireEvent.click(screen.getByRole("button", { name: "展开" }));
    expect(screen.getByText("实际占用估算")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "复制路径" }));
    await waitFor(() => expect(navigator.clipboard.writeText).toHaveBeenCalledWith(child.path));
    fireEvent.click(screen.getByRole("button", { name: /打开位置/ }));
    await waitFor(() =>
      expect(cleanupMocks.openCleanupItemLocation).toHaveBeenCalledWith(draft.planId, "item-0000"),
    );
    expect(cleanupMocks.reviseCleanupPlan).not.toHaveBeenCalled();
  });

  it("creates a fresh preview only for retryable non-success outcomes", async () => {
    const retryExecution: CleanupExecutionDto = {
      ...completed,
      plan: {
        ...confirmation.plan,
        status: "partial",
        items: [
          confirmation.plan.items[0]!,
          { ...confirmation.plan.items[0]!, id: "item-0001", nodeId: "3" },
          { ...confirmation.plan.items[0]!, id: "item-0002", nodeId: "4" },
        ],
      },
      succeeded: 1,
      failed: 1,
      cancelled: 1,
      unknown: 0,
      items: [
        { itemId: "item-0000", status: "succeeded" },
        { itemId: "item-0001", status: "failed" },
        { itemId: "item-0002", status: "cancelled" },
      ],
    };
    cleanupMocks.executeCleanupPlan.mockResolvedValue(retryExecution);
    render(<NativeCleanupBasket />);
    await reachLockedPlan();
    fireEvent.click(screen.getByRole("button", { name: "移入 Windows 回收站" }));
    expect(await screen.findByRole("button", { name: "为 2 项重新预演" })).toBeEnabled();

    fireEvent.click(screen.getByRole("button", { name: "为 2 项重新预演" }));

    await waitFor(() =>
      expect(cleanupMocks.createCleanupDraft).toHaveBeenLastCalledWith(draft.taskId, ["3", "4"]),
    );
    expect(await screen.findByText(/成功和待核对项目没有加入/)).toBeInTheDocument();
  });

  it("cancels only remaining work and renders every partial-result category", async () => {
    let resolveExecution: (value: CleanupExecutionDto) => void = () => undefined;
    cleanupMocks.executeCleanupPlan.mockReturnValue(
      new Promise<CleanupExecutionDto>((resolve) => {
        resolveExecution = resolve;
      }),
    );
    render(<NativeCleanupBasket />);
    await reachLockedPlan();

    fireEvent.click(screen.getByRole("button", { name: "移入 Windows 回收站" }));
    fireEvent.click(await screen.findByRole("button", { name: "停止剩余项目" }));
    await waitFor(() =>
      expect(cleanupMocks.cancelCleanupExecution).toHaveBeenCalledWith(draft.planId),
    );
    expect(
      screen.getByText(/已请求停止尚未开始的项目；正在执行的 Shell 操作会先返回结果/),
    ).toBeInTheDocument();

    await act(async () => resolveExecution(partial));

    expect(
      await screen.findByRole("heading", { name: "操作已结束，需要核对" }),
    ).toBeInTheDocument();
    expect(
      screen.getByText(/成功 1 项，跳过 0 项，失败 1 项，取消 1 项，待核对 1 项/),
    ).toBeInTheDocument();
    expect(screen.getByText(/审计日志未完整写入/)).toBeInTheDocument();
    expect(screen.getByText(/结果仅表示 Shell 的本次反馈/)).toBeInTheDocument();
  });

  it("keeps the frozen plan available when execution fails before a result", async () => {
    cleanupMocks.executeCleanupPlan.mockRejectedValue(
      new Error("回收站暂时不可用；未执行任何文件操作。"),
    );
    render(<NativeCleanupBasket />);
    await reachLockedPlan();

    fireEvent.click(screen.getByRole("button", { name: "移入 Windows 回收站" }));

    expect(await screen.findByText("回收站暂时不可用；未执行任何文件操作。")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "移入 Windows 回收站" })).toBeEnabled();
    expect(screen.getByRole("heading", { name: "准备移入回收站" })).toBeInTheDocument();
  });

  it("retains search-selected and off-page nodes via snapshots in indexed scan mode", async () => {
    const deepSearchNode: FileNode = {
      ...child,
      id: "9999",
      parentId: "8888",
      name: "deep-cache.bin",
      path: String.raw`D:\fixture\nested\deep-cache.bin`,
      logicalSize: 8_192,
      logicalSizeExact: "8192",
    };
    useAppStore.setState({
      nativeCleanupNodeIds: [deepSearchNode.id],
      nativeCleanupSnapshots: { [deepSearchNode.id]: deepSearchNode },
      realScan: {
        ...useAppStore.getState().realScan,
        treeMode: "indexed",
        projectedRoot: { ...root, children: [] },
        indexedSearchNodes: new Map(),
      },
    });
    render(<NativeCleanupBasket />);

    expect(screen.getByRole("heading", { name: "deep-cache.bin" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "检查预演" }));
    await waitFor(() =>
      expect(cleanupMocks.createCleanupDraft).toHaveBeenCalledWith("scan-cleanup-ui", ["9999"]),
    );
  });

  it("renders full English cleanup basket copy and supports external draft inbox review", async () => {
    cleanupMocks.listCleanupDraftInbox.mockResolvedValue([
      {
        draftId: "mcp-draft-42",
        sourceAgent: "codex-local",
        createdAtUnixMs: "1766000000000",
        rootDisplayLabel: String.raw`D:\fixture`,
        title: "Review build target",
        summary: "Cargo target folder",
        status: "pending-user-review",
        itemCount: 1,
        items: [
          {
            proposedItemId: "p1",
            targetPath: child.path,
            reason: "Regenerable build output",
            evidenceTags: ["cargo-target"],
          },
        ],
      },
    ]);
    cleanupMocks.importCleanupDraftProposal.mockResolvedValue({
      draftId: "mcp-draft-42",
      sourceAgent: "codex-local",
      title: "Review build target",
      summary: "Cargo target folder",
      plan: draft,
      itemNotes: [
        {
          nodeId: child.id,
          reason: "Regenerable build output",
          evidenceTags: ["cargo-target"],
        },
      ],
      skippedItems: [],
    });
    useAppStore.setState({
      locale: "en",
      nativeCleanupNodeIds: [],
      nativeCleanupSnapshots: {},
    });

    render(<NativeCleanupBasket />);
    expect(
      await screen.findByText("Pending External Cleanup Drafts (Not Executed)"),
    ).toBeInTheDocument();
    expect(screen.getByText("External Agent Suggestion")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Verify & Import to Preview" }));
    expect(await screen.findByText(/Agent note: Regenerable build output/)).toBeInTheDocument();
    expect(cleanupMocks.importCleanupDraftProposal).toHaveBeenCalledWith("mcp-draft-42");
    expect(cleanupMocks.executeCleanupPlan).not.toHaveBeenCalled();
  });
});
