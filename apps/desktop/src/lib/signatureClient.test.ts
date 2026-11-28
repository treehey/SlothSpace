import { beforeEach, expect, it, vi } from "vitest";
import { listSignatureFiles, probeSignature } from "./signatureClient";
const bridge = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: bridge.invoke }));
const scope = {
  scanTaskId: "scan-1",
  subjectId: "application:1",
  catalogGeneration: { generation: "7" },
};
beforeEach(() => vi.clearAllMocks());
it("accepts exact scoped file and result DTOs without accepting raw paths", async () => {
  bridge.invoke.mockResolvedValueOnce({
    ...scope,
    files: [{ nodeId: "2", fileName: "app.exe", logicalBytes: "123" }],
    hasMore: false,
  });
  expect((await listSignatureFiles(scope)).files[0]?.nodeId).toBe("2");
  bridge.invoke.mockResolvedValueOnce({
    ...scope,
    nodeId: "2",
    requestId: "request",
    status: "acceptedLocalPolicy",
    publisherOrganization: "Example Software Ltd.",
  });
  expect((await probeSignature(scope, "2", "request")).status).toBe("acceptedLocalPolicy");
  for (const changed of [
    { scanTaskId: "scan-2" },
    { nodeId: "3" },
    { requestId: "old" },
    { status: "trusted" },
    { path: "C:\\private" },
  ]) {
    bridge.invoke.mockResolvedValueOnce({
      ...scope,
      nodeId: "2",
      requestId: "request",
      status: "acceptedLocalPolicy",
      publisherOrganization: null,
      ...changed,
    });
    await expect(probeSignature(scope, "2", "request")).rejects.toThrow();
  }
});
it("accepts optional organization metadata only for accepted local-policy results", async () => {
  for (const publisherOrganization of [null, "Example Software Ltd.", "示例科技有限公司"]) {
    bridge.invoke.mockResolvedValueOnce({
      ...scope,
      nodeId: "2",
      requestId: "request",
      status: "acceptedLocalPolicy",
      publisherOrganization,
    });
    expect((await probeSignature(scope, "2", "request")).publisherOrganization).toBe(
      publisherOrganization,
    );
  }
  for (const changed of [
    { publisherOrganization: "person@example.org" },
    { publisherOrganization: "C:\\private" },
    { publisherOrganization: "name\u202eexe" },
    { publisherOrganization: " " + "Name" },
    { publisherOrganization: "x".repeat(129) },
    { status: "digestMismatch", publisherOrganization: "Example Organization" },
  ]) {
    bridge.invoke.mockResolvedValueOnce({
      ...scope,
      nodeId: "2",
      requestId: "request",
      status: "acceptedLocalPolicy",
      ...changed,
    });
    await expect(probeSignature(scope, "2", "request")).rejects.toThrow();
  }
});
it("rejects malformed file names, duplicate nodes, extra keys and invalid request input", async () => {
  for (const files of [
    [{ nodeId: "2", fileName: "C:\\private\\app.exe", logicalBytes: "1" }],
    [{ nodeId: "02", fileName: "app.exe", logicalBytes: "1" }],
    [
      { nodeId: "2", fileName: "app.exe", logicalBytes: "1" },
      { nodeId: "2", fileName: "other.exe", logicalBytes: "1" },
    ],
  ]) {
    bridge.invoke.mockResolvedValueOnce({ ...scope, files, hasMore: false });
    await expect(listSignatureFiles(scope)).rejects.toThrow();
  }
  vi.clearAllMocks();
  await expect(probeSignature(scope, "C:\\app.exe", "request")).rejects.toThrow();
  expect(bridge.invoke).not.toHaveBeenCalled();
});
