import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { WindowsAppMapView } from "./AppMapView";
import type { AppMapSummary, AppMapSubjectDetails } from "../lib/applicationCatalogClient";

const client = vi.hoisted(() => ({ summary: vi.fn(), details: vi.fn(), cancel: vi.fn() }));
vi.mock("../lib/applicationCatalogClient", () => ({
  getAppMapSummary: client.summary,
  getAppMapSubjectDetails: client.details,
  cancelAppMapAnalysis: client.cancel,
  AppMapProtocolError: class extends Error {},
}));

const summary = (taskId: string, name = "Fixture App"): AppMapSummary => ({
  schemaVersion: 1,
  experimental: true,
  informationalOnly: true,
  redacted: true,
  scanTaskId: taskId,
  sourceStates: [],
  catalogGeneration: { generation: "7" },
  catalogStatus: "partial",
  totalPathAssignmentCount: 1,
  unknownPathCount: 1,
  conflictingPathCount: 0,
  diagnostics: [],
  unavailableOptionalSources: ["msix"],
  subjects: [
    {
      subjectId: "application:observed:1",
      displayName: name,
      sources: ["HKCU-64"],
      hasStaleInstallation: false,
      isIncomplete: false,
      installLocationCount: 1,
      assignedPathCount: 1,
      sourceCount: 1,
      logicalBytes: "9007199254740993",
    },
  ],
});

const details = (taskId: string): AppMapSubjectDetails => ({
  scanTaskId: taskId,
  catalogGeneration: { generation: "7" },
  subjectId: "application:observed:1",
  displayName: "Fixture App",
  offset: 0,
  limit: 50,
  totalCount: 1,
  hasMore: false,
  assignments: [
    {
      nodeId: "2",
      logicalBytes: "9007199254740993",
      allocatedBytes: null,
      redactedLocation: "FixtureApp",
      contentClass: "unknown",
      attributionState: "attributed",
      isShared: false,
      hasConflict: false,
      isIncomplete: false,
      evidenceStrength: "moderate",
      evidenceCodes: ["registryInstallLocation", "scanFileIdentityVerified"],
    },
  ],
});

describe("scan-bound Windows App Map", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    client.cancel.mockResolvedValue(true);
  });

  it("does not query a catalog before a completed real scan is selected", () => {
    render(<WindowsAppMapView taskId={null} />);
    expect(client.summary).not.toHaveBeenCalled();
    expect(screen.getByRole("status")).toHaveTextContent("完成一次真实扫描");
  });

  it("shows an unknown source state as unavailable without losing verified records", async () => {
    const actual = await vi.importActual<typeof import("../lib/applicationCatalogClient")>(
      "../lib/applicationCatalogClient",
    );
    const raw = {
      ...summary("scan-00000001"),
      catalogStatus: "ready",
      sourceStates: [{ source: "fixture-source", state: "future-state", issueCount: 0 }],
    };
    const parsed = actual._test.parseAppMapSummary(raw);
    expect(parsed).not.toBeNull();
    client.summary.mockResolvedValue(parsed);
    client.details.mockResolvedValue(details("scan-00000001"));
    render(<WindowsAppMapView taskId="scan-00000001" />);
    await screen.findByRole("button", { name: "Fixture App" });
    expect(screen.getByText("部分来源")).toBeInTheDocument();
    fireEvent.click(screen.getByText("判断依据与来源状态"));
    expect(screen.getByText(/fixture-source：暂不可用/)).toBeInTheDocument();
  });

  it("discards a delayed response from an earlier scan", async () => {
    let resolveOld!: (value: AppMapSummary) => void;
    client.summary.mockImplementation((taskId: string) =>
      taskId === "scan-00000001"
        ? new Promise<AppMapSummary>((resolve) => {
            resolveOld = resolve;
          })
        : Promise.resolve(summary(taskId, "Current App")),
    );
    client.details.mockResolvedValue(details("scan-00000002"));
    const view = render(<WindowsAppMapView taskId="scan-00000001" />);
    view.rerender(<WindowsAppMapView taskId="scan-00000002" />);
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Current App" })).toBeInTheDocument(),
    );
    await act(async () => resolveOld(summary("scan-00000001", "Old App")));
    expect(screen.queryByRole("button", { name: "Old App" })).not.toBeInTheDocument();
    expect(client.details).toHaveBeenCalledWith(
      "scan-00000002",
      "application:observed:1",
      { generation: "7" },
      0,
      50,
    );
  });

  it("shows measured bytes and uncertainty without cleanup authority", async () => {
    client.summary.mockResolvedValue(summary("scan-00000001"));
    client.details.mockResolvedValue(details("scan-00000001"));
    render(<WindowsAppMapView taskId="scan-00000001" />);
    await screen.findByText("FixtureApp");
    expect(screen.getByText(/尚未推断缓存/)).toBeInTheDocument();
    expect(screen.getByText(/关联大小不是可释放空间/, { selector: "p" })).toBeInTheDocument();
    for (const name of [/加入清理/, /卸载/, /删除/]) {
      expect(screen.queryByRole("button", { name })).not.toBeInTheDocument();
    }
  });

  it("exposes incomplete source and limited evidence in the subject and details", async () => {
    const response = summary("scan-00000001");
    const subject = response.subjects[0];
    if (!subject) throw new Error("Fixture subject is required");
    subject.isIncomplete = true;
    const subjectDetails = details("scan-00000001");
    const assignment = subjectDetails.assignments[0];
    if (!assignment) throw new Error("Fixture assignment is required");
    assignment.isIncomplete = true;
    assignment.evidenceStrength = "weak";
    client.summary.mockResolvedValue(response);
    client.details.mockResolvedValue(subjectDetails);
    render(<WindowsAppMapView taskId="scan-00000001" />);
    expect(
      await screen.findByRole("button", { name: "Fixture App（信息不完整）" }),
    ).toBeInTheDocument();
    expect(await screen.findByText("来源信息不完整。")).toBeInTheDocument();
    expect(await screen.findByText("证据：有限")).toBeInTheDocument();
  });

  it("shows an absent installation record without claiming ownership or removable space", async () => {
    const response = summary("scan-00000001");
    const subject = response.subjects[0];
    if (!subject) throw new Error("Fixture subject is required");
    subject.hasStaleInstallation = true;
    subject.assignedPathCount = 0;
    subject.logicalBytes = null;
    response.totalPathAssignmentCount = 0;
    const absent = details("scan-00000001");
    absent.assignments = [];
    absent.totalCount = 0;
    client.summary.mockResolvedValue(response);
    client.details.mockResolvedValue(absent);
    render(<WindowsAppMapView taskId="scan-00000001" />);
    expect(
      await screen.findByRole("button", { name: "Fixture App（安装位置未找到）" }),
    ).toBeInTheDocument();
    expect(await screen.findByText(/注册表中的安装位置在本次复核时未找到/)).toBeInTheDocument();
    expect(screen.getByText("未建立路径归属")).toBeInTheDocument();
    expect(screen.queryByText(/文件身份与本次扫描一致/)).not.toBeInTheDocument();
    expect(screen.queryByRole("region", { name: /文件签名/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /卸载|删除|加入清理/ })).not.toBeInTheDocument();
  });

  it("cancels only the selected analysis task", async () => {
    let resolveSummary!: (value: AppMapSummary) => void;
    client.summary.mockReturnValue(
      new Promise<AppMapSummary>((resolve) => {
        resolveSummary = resolve;
      }),
    );
    render(<WindowsAppMapView taskId="scan-00000001" />);
    fireEvent.click(await screen.findByRole("button", { name: "停止分析" }));
    expect(client.cancel).toHaveBeenCalledWith("scan-00000001");
    expect(
      await screen.findByText(/已请求停止分析；正在进行的系统读取可能需要一段时间才能结束/),
    ).toBeInTheDocument();
    await act(async () => resolveSummary(summary("scan-00000001")));
    expect(screen.queryByRole("button", { name: "Fixture App" })).not.toBeInTheDocument();
    expect(client.details).not.toHaveBeenCalled();
  });

  it("reports an unconfirmed stop request", async () => {
    client.summary.mockReturnValue(new Promise(() => undefined));
    client.cancel.mockRejectedValue(new Error("unavailable"));
    render(<WindowsAppMapView taskId="scan-00000001" />);
    fireEvent.click(await screen.findByRole("button", { name: "停止分析" }));
    expect(await screen.findByText(/未能确认停止请求，后台分析可能仍在运行/)).toBeInTheDocument();
  });

  it("reports when the selected analysis has already finished", async () => {
    client.summary.mockReturnValue(new Promise(() => undefined));
    client.cancel.mockResolvedValue(false);
    render(<WindowsAppMapView taskId="scan-00000001" />);
    fireEvent.click(await screen.findByRole("button", { name: "停止分析" }));
    expect(await screen.findByText(/当前扫描没有正在运行的应用分析/)).toBeInTheDocument();
  });

  it("keeps analysis scope visible and puts load failures in the main reading area", async () => {
    client.summary.mockRejectedValue(new Error("unavailable"));
    render(<WindowsAppMapView taskId="scan-00000001" />);
    const alert = await screen.findByRole("alert");
    expect(alert.closest(".app-map-stage")).not.toBeNull();
    expect(screen.getByRole("heading", { name: "暂时无法显示应用关联" })).toBeInTheDocument();
    expect(screen.getByText("实验功能 · 只读 · 路径已隐藏")).toBeInTheDocument();
    expect(screen.getByText("来源状态")).toBeInTheDocument();
    expect(screen.getAllByRole("alert")).toHaveLength(1);
    const region = screen.getByRole("region", { name: "应用关联详情" });
    expect(region).toHaveAttribute("tabindex", "0");
    expect(region.parentElement).not.toHaveAttribute("aria-live");
  });

  it("distinguishes verified App Paths evidence from source availability", async () => {
    const response = summary("scan-00000001");
    response.sourceStates = [{ source: "appPaths", state: "ready", issueCount: 0 }];
    client.summary.mockResolvedValue(response);
    client.details.mockResolvedValue(details("scan-00000001"));
    const view = render(<WindowsAppMapView taskId="scan-00000001" />);
    await screen.findByText("FixtureApp");
    expect(screen.queryByText(/App Paths 还指向/)).not.toBeInTheDocument();
    const corroborated = details("scan-00000002");
    const assignment = corroborated.assignments[0];
    if (!assignment) throw new Error("Fixture assignment is required");
    assignment.evidenceCodes.push("appPathsScannedExecutableVerified");
    client.summary.mockResolvedValue(summary("scan-00000002"));
    client.details.mockResolvedValue(corroborated);
    view.rerender(<WindowsAppMapView taskId="scan-00000002" />);
    await screen.findByText(/App Paths 还指向/);
    expect(screen.getByText(/这不代表独占归属或可安全删除/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /卸载|删除|加入清理/ })).not.toBeInTheDocument();
  });

  it("only explains cached shortcut targets when their scanned identity was verified", async () => {
    const response = summary("scan-00000001");
    response.sourceStates = [{ source: "shortcuts", state: "partial", issueCount: 1 }];
    client.summary.mockResolvedValue(response);
    client.details.mockResolvedValue(details("scan-00000001"));
    const view = render(<WindowsAppMapView taskId="scan-00000001" />);
    await screen.findByText("FixtureApp");
    expect(screen.queryByText(/开始菜单快捷方式保存的目标/)).not.toBeInTheDocument();
    const corroborated = details("scan-00000002");
    const assignment = corroborated.assignments[0];
    if (!assignment) throw new Error("Fixture assignment is required");
    assignment.evidenceCodes.push("shortcutCachedTargetScannedIdentityVerified");
    client.summary.mockResolvedValue(summary("scan-00000002"));
    client.details.mockResolvedValue(corroborated);
    view.rerender(<WindowsAppMapView taskId="scan-00000002" />);
    await screen.findByText(/开始菜单快捷方式保存的目标/);
    expect(screen.getByText(/未启动或修复快捷方式/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /卸载|删除|加入清理/ })).not.toBeInTheDocument();
  });

  it("explains package install evidence without claiming registry evidence or counting user data", async () => {
    const response = summary("scan-00000001");
    const subject = response.subjects[0];
    if (!subject) throw new Error("Fixture subject is required");
    subject.sources = ["msix-current-user"];
    response.sourceStates = [{ source: "msix", state: "partial", issueCount: 1 }];
    client.summary.mockResolvedValue(response);
    const packageDetails = details("scan-00000001");
    const assignment = packageDetails.assignments[0];
    if (!assignment) throw new Error("Fixture assignment is required");
    assignment.redactedLocation = "包安装目录";
    assignment.evidenceCodes = [
      "msixCurrentUserPackageIdentity",
      "msixInstalledPath",
      "scanFileIdentityVerified",
    ];
    client.details.mockResolvedValue(packageDetails);
    render(<WindowsAppMapView taskId="scan-00000001" />);
    await screen.findByText(/当前用户的包记录提供了此安装目录/);
    expect(screen.getByText(/尚未单独关联可变安装目录或用户数据/)).toBeInTheDocument();
    expect(screen.queryByText(/注册表记录了此安装位置/)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /卸载|删除|加入清理/ })).not.toBeInTheDocument();
  });

  it("only explains process snapshots when they corroborate a scanned path and never shows a live running badge", async () => {
    const response = summary("scan-00000001");
    response.sourceStates = [{ source: "processes", state: "ready", issueCount: 0 }];
    client.summary.mockResolvedValue(response);
    client.details.mockResolvedValue(details("scan-00000001"));
    const view = render(<WindowsAppMapView taskId="scan-00000001" />);
    await screen.findByText("FixtureApp");
    expect(screen.queryByText(/本次分析时的进程快照/)).not.toBeInTheDocument();
    const corroborated = details("scan-00000002");
    const assignment = corroborated.assignments[0];
    if (!assignment) throw new Error("Fixture assignment is required");
    assignment.evidenceCodes.push("processSnapshotPathScannedIdentityVerified");
    client.summary.mockResolvedValue(summary("scan-00000002"));
    client.details.mockResolvedValue(corroborated);
    view.rerender(<WindowsAppMapView taskId="scan-00000002" />);
    await screen.findByText(/本次分析时的进程快照/);
    expect(screen.getByText(/这不是实时运行状态/)).toBeInTheDocument();
    expect(screen.queryByText("正在运行")).not.toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: /结束进程|卸载|删除|加入清理/ }),
    ).not.toBeInTheDocument();
  });
});
