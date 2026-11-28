import { afterEach, describe, expect, it, vi } from "vitest";
import type { FileNode } from "@slothspace/shared-types";
import type { ExplorerWorkerRequest, ExplorerWorkerResponse } from "./explorerWorkerProtocol";
import { ExplorerWorkerClient } from "./explorerWorkerClient";

const root: FileNode = {
  id: "root",
  parentId: null,
  name: "fixture",
  path: "D:\\fixture",
  kind: "directory",
  logicalSize: 1,
  logicalSizeExact: "1",
  allocatedSize: 1,
  allocatedSizeExact: "1",
  fileCount: 1,
  directoryCount: 1,
  modifiedAt: null,
  category: "unknown",
  risk: "high",
  scanState: "complete",
  children: [],
};

class FakeWorker {
  static instances: FakeWorker[] = [];

  onmessage: ((event: MessageEvent<unknown>) => void) | null = null;
  onerror: (() => void) | null = null;
  readonly messages: ExplorerWorkerRequest[] = [];
  terminated = false;

  constructor() {
    FakeWorker.instances.push(this);
  }

  postMessage(message: ExplorerWorkerRequest) {
    this.messages.push(message);
  }

  terminate() {
    this.terminated = true;
  }

  respond(message: ExplorerWorkerResponse) {
    this.onmessage?.({ data: message } as MessageEvent<unknown>);
  }
}

afterEach(() => {
  FakeWorker.instances = [];
  vi.unstubAllGlobals();
});

describe("ExplorerWorkerClient", () => {
  it("keeps index, layout, and superseded layout responses correlated by unique request IDs", async () => {
    vi.stubGlobal("Worker", FakeWorker);
    const client = new ExplorerWorkerClient();
    const worker = FakeWorker.instances[0]!;

    const indexed = client.index(root, 7);
    const firstLayout = client.layout({
      cacheKey: "first",
      nodes: [root],
      bounds: { x: 0, y: 0, width: 100, height: 100 },
      minArea: 0,
      gap: 0,
      previousOrder: [],
      sizeMetric: "logical",
    });

    const indexMessage = worker.messages[0]!;
    const firstLayoutMessage = worker.messages[1]!;
    expect(indexMessage).toMatchObject({ type: "index", revision: 7 });
    expect(firstLayoutMessage.type).toBe("layout");
    expect(firstLayoutMessage.type === "layout" && firstLayoutMessage.request.requestId).not.toBe(
      indexMessage.type === "index" ? indexMessage.requestId : -1,
    );

    const secondLayout = client.layout({
      cacheKey: "second",
      nodes: [root],
      bounds: { x: 0, y: 0, width: 200, height: 100 },
      minArea: 0,
      gap: 0,
      previousOrder: [],
      sizeMetric: "logical",
    });
    const cancellation = worker.messages[2]!;
    const secondLayoutMessage = worker.messages[3]!;
    expect(cancellation).toEqual({
      type: "cancel",
      requestId: (firstLayoutMessage as Extract<ExplorerWorkerRequest, { type: "layout" }>).request
        .requestId,
    });
    expect(await firstLayout).toBeNull();

    worker.respond({
      type: "layout-result",
      requestId: (firstLayoutMessage as Extract<ExplorerWorkerRequest, { type: "layout" }>).request
        .requestId,
      cacheKey: "first",
      layout: [],
    });
    worker.respond({
      type: "indexed",
      requestId: (indexMessage as Extract<ExplorerWorkerRequest, { type: "index" }>).requestId,
      revision: 7,
      nodeCount: 1,
    });
    worker.respond({
      type: "layout-result",
      requestId: (secondLayoutMessage as Extract<ExplorerWorkerRequest, { type: "layout" }>).request
        .requestId,
      cacheKey: "second",
      layout: [],
    });

    await expect(indexed).resolves.toBe(1);
    await expect(secondLayout).resolves.toEqual([]);
    client.dispose();
    expect(worker.terminated).toBe(true);
  });
});
