import { beforeEach, describe, expect, it, vi } from "vitest";

const native = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: native.invoke }));

import { cancelAppMapAnalysis } from "./applicationCatalogClient";

describe("App Map cancellation response", () => {
  beforeEach(() => native.invoke.mockReset());

  it.each([true, false])("preserves native result %s", async (result) => {
    native.invoke.mockResolvedValue(result);
    await expect(cancelAppMapAnalysis("scan-00000001")).resolves.toBe(result);
    expect(native.invoke).toHaveBeenCalledWith("cancel_experimental_app_map_v1", {
      scanTaskId: "scan-00000001",
    });
  });

  it("rejects an invalid response instead of claiming cancellation", async () => {
    native.invoke.mockResolvedValue(null);
    await expect(cancelAppMapAnalysis("scan-00000001")).rejects.toThrow();
  });
});
