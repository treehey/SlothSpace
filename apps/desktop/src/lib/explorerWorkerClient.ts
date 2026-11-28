import type { FileNode } from "@slothspace/shared-types";
import type { LayoutNode } from "@slothspace/treemap-engine";
import {
  calculateExplorerLayout,
  indexExplorerNodes,
  isExplorerWorkerResponse,
  searchExplorerIndex,
  type ExplorerLayoutRequest,
  type ExplorerSearchRequest,
  type ExplorerSearchResult,
  type ExplorerWorkerResponse,
} from "./explorerWorkerProtocol";

type PendingKind = "index" | "search" | "layout";

interface Pending {
  kind: PendingKind;
  resolve: (value: unknown | null) => void;
}

/**
 * A single local Worker is shared by search and layout. Requests carry an ID;
 * a newer request cancels and supersedes its predecessor before it can update UI.
 */
export class ExplorerWorkerClient {
  private worker: Worker | null = null;
  private nextRequestId = 1;
  private readonly pending = new Map<number, Pending>();
  private readonly activeByKind = new Map<PendingKind, number>();
  private readonly fallbackIndexes = new Map<number, FileNode[]>();

  constructor() {
    if (typeof Worker !== "undefined") {
      this.worker = new Worker(new URL("../workers/explorer.worker.ts", import.meta.url), {
        type: "module",
        name: "slothspace-space-map",
      });
      this.worker.onmessage = (event: MessageEvent<unknown>) => this.handle(event.data);
      this.worker.onerror = () => this.failAll();
    }
  }

  private id() {
    const id = this.nextRequestId;
    this.nextRequestId += 1;
    return id;
  }

  private supersede(kind: PendingKind) {
    const previousId = this.activeByKind.get(kind);
    if (!previousId) return;
    this.worker?.postMessage({ type: "cancel", requestId: previousId });
    const previous = this.pending.get(previousId);
    if (previous) {
      this.pending.delete(previousId);
      previous.resolve(null);
    }
  }

  private createPending<T>(kind: PendingKind, id: number) {
    this.supersede(kind);
    this.activeByKind.set(kind, id);
    return new Promise<T | null>((resolve) =>
      this.pending.set(id, { kind, resolve: (value) => resolve(value as T | null) }),
    );
  }

  private complete<T>(id: number, value: T | null) {
    const pending = this.pending.get(id);
    if (!pending) return;
    this.pending.delete(id);
    if (this.activeByKind.get(pending.kind) === id) this.activeByKind.delete(pending.kind);
    pending.resolve(value);
  }

  private handle(value: unknown) {
    if (!isExplorerWorkerResponse(value)) return;
    const message: ExplorerWorkerResponse = value;
    switch (message.type) {
      case "indexed":
        this.complete(message.requestId, message.nodeCount);
        return;
      case "search-result":
        this.complete(message.requestId, message.result);
        return;
      case "layout-result":
        this.complete(message.requestId, message.layout);
        return;
      case "cancelled":
        this.complete(message.requestId, null);
        return;
      case "error":
        if (message.requestId !== null) this.complete(message.requestId, null);
    }
  }

  private failAll() {
    for (const [id] of this.pending) this.complete(id, null);
    this.worker?.terminate();
    this.worker = null;
  }

  index(root: FileNode, revision: number): Promise<number | null> {
    const requestId = this.id();
    if (!this.worker) {
      this.supersede("index");
      const index = indexExplorerNodes(root);
      this.fallbackIndexes.clear();
      this.fallbackIndexes.set(revision, index);
      return Promise.resolve(index.length);
    }
    const pending = this.createPending<number>("index", requestId);
    this.worker.postMessage({ type: "index", requestId, revision, root });
    return pending;
  }

  search(revision: number, request: ExplorerSearchRequest): Promise<ExplorerSearchResult | null> {
    const requestId = this.id();
    if (!this.worker) {
      const index = this.fallbackIndexes.get(revision);
      return Promise.resolve(index ? searchExplorerIndex(index, request) : null);
    }
    const pending = this.createPending<ExplorerSearchResult>("search", requestId);
    this.worker.postMessage({ type: "search", requestId, revision, request });
    return pending;
  }

  layout(request: Omit<ExplorerLayoutRequest, "requestId">): Promise<LayoutNode[] | null> {
    const requestId = this.id();
    if (!this.worker) return Promise.resolve(calculateExplorerLayout({ ...request, requestId }));
    const pending = this.createPending<LayoutNode[]>("layout", requestId);
    this.worker.postMessage({ type: "layout", request: { ...request, requestId } });
    return pending;
  }

  dispose() {
    this.failAll();
  }
}

let client: ExplorerWorkerClient | null = null;

export const getExplorerWorkerClient = () => {
  client ??= new ExplorerWorkerClient();
  return client;
};
