const tauriMocks = vi.hoisted(() => ({
  invoke: vi.fn<typeof import("@tauri-apps/api/core").invoke>(),
  isTauri: vi.fn<typeof import("@tauri-apps/api/core").isTauri>(),
  listen: vi.fn<typeof import("@tauri-apps/api/event").listen>(),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: tauriMocks.invoke,
  isTauri: tauriMocks.isTauri,
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: tauriMocks.listen,
}));

import {
  createCleanupDraft,
  dismissCleanupDraftProposal,
  executeCleanupPlan,
  importCleanupDraftProposal,
  listCleanupDraftInbox,
  openCleanupItemLocation,
  previewCleanupPlan,
  reviseCleanupPlan,
  type CleanupPlanDto,
} from "./cleanupClient";

const plan: CleanupPlanDto = {
  planId: "cleanup-plan-00000001",
  taskId: "scan-00000001",
  revision: "1",
  status: "draft",
  items: [
    {
      id: "item-0000",
      nodeId: "42",
      displayPath: "C:\\Fixture\\reviewed.txt",
      logicalBytes: "4096",
      allocatedBytes: "4096",
      category: "ordinary",
      risk: "low",
      selected: true,
      userDataAcknowledged: false,
    },
  ],
};

describe("Cleanup Basket IPC boundary", () => {
  beforeEach(() => {
    tauriMocks.invoke.mockReset();
    tauriMocks.isTauri.mockReset();
    tauriMocks.isTauri.mockReturnValue(true);
  });

  it("sends only a task and opaque node IDs when requesting a native draft", async () => {
    tauriMocks.invoke.mockResolvedValueOnce(plan);

    await expect(createCleanupDraft("scan-00000001", ["42"])).resolves.toEqual(plan);
    expect(tauriMocks.invoke).toHaveBeenCalledWith("create_cleanup_draft", {
      request: { taskId: "scan-00000001", nodeIds: ["42"] },
    });
  });

  it("rejects an extra or path-bearing preview response before it can affect the UI", async () => {
    tauriMocks.invoke.mockResolvedValueOnce({
      plan: { ...plan, status: "previewed" },
      selectedLogicalBytes: "4096",
      estimatedSourceRemovalBytes: "4096",
      recycleBinItemCount: 1,
      executableItemCount: 1,
      isConfirmable: true,
      challenge: "cleanup-confirm-00000001",
      issues: [],
      rawPath: "C:\\should-never-cross-ipc",
    });

    await expect(previewCleanupPlan(plan)).rejects.toThrow("无法验证的数据");
  });

  it("keeps nested plan changes camel-cased and path-free", async () => {
    const revisedPlan = {
      ...plan,
      revision: "2",
      items: [{ ...plan.items[0], userDataAcknowledged: true }],
    };
    tauriMocks.invoke.mockResolvedValueOnce(revisedPlan);

    await expect(
      reviseCleanupPlan(plan, {
        type: "set-user-data-acknowledged",
        itemId: "item-0000",
        acknowledged: true,
      }),
    ).resolves.toEqual(revisedPlan);
    expect(tauriMocks.invoke).toHaveBeenCalledWith("revise_cleanup_draft", {
      request: {
        planId: "cleanup-plan-00000001",
        expectedRevision: "1",
        change: {
          type: "set-user-data-acknowledged",
          itemId: "item-0000",
          acknowledged: true,
        },
      },
    });
  });

  it("opens only a reviewed plan item and never accepts a renderer path", async () => {
    tauriMocks.invoke.mockResolvedValueOnce(undefined);

    await expect(
      openCleanupItemLocation("cleanup-plan-00000001", "item-0000"),
    ).resolves.toBeUndefined();
    expect(tauriMocks.invoke).toHaveBeenCalledWith("open_cleanup_item_location", {
      request: {
        planId: "cleanup-plan-00000001",
        itemId: "item-0000",
      },
    });
  });

  it("accepts measured signed deltas but rejects invented execution states", async () => {
    const confirmation = {
      plan: { ...plan, status: "confirmed" as const },
      confirmationId: "cleanup-confirmation-00000001",
    };
    const execution = {
      plan: { ...plan, status: "completed" },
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
    tauriMocks.invoke.mockResolvedValueOnce(execution);

    await expect(executeCleanupPlan(confirmation)).resolves.toEqual(execution);

    tauriMocks.invoke.mockResolvedValueOnce({
      ...execution,
      items: [{ itemId: "item-0000", status: "assumed-success" }],
    });
    await expect(executeCleanupPlan(confirmation)).rejects.toThrow("无法验证的数据");
  });

  it("validates external draft inbox proposals strictly and rejects path-like draft IDs", async () => {
    tauriMocks.invoke.mockResolvedValueOnce([
      {
        draftId: "mcp-draft-001",
        sourceAgent: "codex-local",
        createdAtUnixMs: "1766000000000",
        rootDisplayLabel: "D:\\Fixture",
        title: "Clean temp",
        summary: "Temp files",
        status: "pending-user-review",
        itemCount: 1,
        items: [
          {
            proposedItemId: "p1",
            targetPath: "D:\\Fixture\\temp.log",
            reason: "Old log",
            evidenceTags: ["log"],
          },
        ],
      },
    ]);
    await expect(listCleanupDraftInbox()).resolves.toHaveLength(1);
    await expect(importCleanupDraftProposal("..\\bad")).rejects.toThrow("标识无效");
    await expect(dismissCleanupDraftProposal("C:\\bad")).rejects.toThrow("标识无效");
  });
});
import { beforeEach, describe, expect, it, vi } from "vitest";
