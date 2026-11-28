import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { getAppMapSubjectDetails, getAppMapSummary } from "./applicationCatalogClient";

const mock = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mock.invoke, isTauri: () => true }));

const detail = {
  scanTaskId: "scan-00000001",
  catalogGeneration: { generation: "8" },
  subjectId: "application:observed:1",
  displayName: "Fixture App",
  assignments: [],
  offset: 0,
  limit: 50,
  totalCount: 0,
  hasMore: false,
};

describe("application IPC task and generation isolation", () => {
  beforeEach(() => vi.clearAllMocks());
  afterEach(() => vi.useRealTimers());

  it("aborts a busy retry promptly without issuing another request", async () => {
    vi.useFakeTimers();
    mock.invoke.mockRejectedValue({ code: "app-map-busy" });
    const controller = new AbortController();
    const pending = getAppMapSummary("scan-00000001", controller.signal);
    const rejected = expect(pending).rejects.toMatchObject({ name: "AbortError" });
    await vi.advanceTimersByTimeAsync(0);
    controller.abort();
    await rejected;
    await vi.advanceTimersByTimeAsync(200);
    expect(mock.invoke).toHaveBeenCalledTimes(1);
    expect(vi.getTimerCount()).toBe(0);
  });

  it("reports cancellation even during the final busy retry", async () => {
    vi.useFakeTimers();
    mock.invoke.mockRejectedValue({ code: "app-map-busy" });
    const controller = new AbortController();
    const pending = getAppMapSummary("scan-00000001", controller.signal);
    const rejected = expect(pending).rejects.toMatchObject({ name: "AbortError" });
    await vi.advanceTimersByTimeAsync(9900);
    expect(mock.invoke).toHaveBeenCalledTimes(100);
    controller.abort();
    await rejected;
    expect(vi.getTimerCount()).toBe(0);
  });

  it("reports cancellation if the outstanding IPC request subsequently rejects", async () => {
    let rejectInvoke: (reason: unknown) => void = () => {};
    mock.invoke.mockImplementationOnce(
      () =>
        new Promise((_, reject) => {
          rejectInvoke = reject;
        }),
    );
    const controller = new AbortController();
    const pending = getAppMapSummary("scan-00000001", controller.signal);
    const rejected = expect(pending).rejects.toMatchObject({ name: "AbortError" });
    controller.abort();
    rejectInvoke({ code: "app-map-busy" });
    await rejected;
    expect(mock.invoke).toHaveBeenCalledTimes(1);
  });

  it("still reports the bounded busy timeout when not cancelled", async () => {
    vi.useFakeTimers();
    mock.invoke.mockRejectedValue({ code: "app-map-busy" });
    const pending = getAppMapSummary("scan-00000001");
    const rejected = expect(pending).rejects.toThrow("应用观察仍在退出");
    await vi.advanceTimersByTimeAsync(10000);
    await rejected;
    expect(mock.invoke).toHaveBeenCalledTimes(100);
  });

  it("rejects a stale generation even when the subject ID matches", async () => {
    mock.invoke.mockResolvedValue(detail);
    await expect(
      getAppMapSubjectDetails("scan-00000001", "application:observed:1", { generation: "7" }),
    ).rejects.toThrow("无法验证");
  });

  it("rejects a different scan and arbitrary renderer paths", async () => {
    mock.invoke.mockResolvedValue(detail);
    await expect(
      getAppMapSubjectDetails("scan-00000002", "application:observed:1", { generation: "8" }),
    ).rejects.toThrow("无法验证");
    mock.invoke.mockClear();
    await expect(getAppMapSummary("C:\\private")).rejects.toThrow();
    expect(mock.invoke).not.toHaveBeenCalled();
  });

  it("sends only the scan identity and pagination to the read command", async () => {
    mock.invoke.mockResolvedValue(detail);
    await getAppMapSubjectDetails("scan-00000001", "application:observed:1", { generation: "8" });
    expect(mock.invoke).toHaveBeenCalledWith("get_experimental_app_map_subject_details_v1", {
      scanTaskId: "scan-00000001",
      subjectId: "application:observed:1",
      generation: { generation: "8" },
      offset: 0,
      limit: 50,
    });
  });
});
