/// <reference lib="webworker" />

import {
  calculateExplorerLayout,
  indexExplorerNodes,
  isExplorerWorkerRequest,
  searchExplorerIndex,
  type ExplorerWorkerResponse,
} from "../lib/explorerWorkerProtocol";

declare const self: DedicatedWorkerGlobalScope;

const searchIndexes = new Map<number, ReturnType<typeof indexExplorerNodes>>();
const layoutCache = new Map<string, ReturnType<typeof calculateExplorerLayout>>();
const cancelled = new Set<number>();

const cache = <T>(entries: Map<string, T>, key: string, value: T): T => {
  entries.delete(key);
  entries.set(key, value);
  while (entries.size > 12) entries.delete(entries.keys().next().value!);
  return value;
};

const send = (message: ExplorerWorkerResponse) => self.postMessage(message);

self.onmessage = (event: MessageEvent<unknown>) => {
  const message = event.data;
  if (!isExplorerWorkerRequest(message)) return;
  try {
    switch (message.type) {
      case "cancel":
        cancelled.add(message.requestId);
        send({ type: "cancelled", requestId: message.requestId });
        return;
      case "index": {
        const index = indexExplorerNodes(message.root);
        searchIndexes.clear();
        searchIndexes.set(message.revision, index);
        send({
          type: "indexed",
          requestId: message.requestId,
          revision: message.revision,
          nodeCount: index.length,
        });
        return;
      }
      case "search": {
        const index = searchIndexes.get(message.revision);
        if (!index) {
          send({
            type: "error",
            requestId: message.requestId,
            message: "搜索索引尚未准备好。",
          });
          return;
        }
        if (cancelled.delete(message.requestId)) {
          send({ type: "cancelled", requestId: message.requestId });
          return;
        }
        const result = searchExplorerIndex(index, message.request);
        if (cancelled.delete(message.requestId)) {
          send({ type: "cancelled", requestId: message.requestId });
          return;
        }
        send({
          type: "search-result",
          requestId: message.requestId,
          revision: message.revision,
          result,
        });
        return;
      }
      case "layout": {
        if (cancelled.delete(message.request.requestId)) {
          send({ type: "cancelled", requestId: message.request.requestId });
          return;
        }
        const layout =
          layoutCache.get(message.request.cacheKey) ??
          cache(layoutCache, message.request.cacheKey, calculateExplorerLayout(message.request));
        if (cancelled.delete(message.request.requestId)) {
          send({ type: "cancelled", requestId: message.request.requestId });
          return;
        }
        send({
          type: "layout-result",
          requestId: message.request.requestId,
          cacheKey: message.request.cacheKey,
          layout,
        });
      }
    }
  } catch (error) {
    const requestId =
      message.type === "index"
        ? message.requestId
        : message.type === "search"
          ? message.requestId
          : message.type === "layout"
            ? message.request.requestId
            : null;
    send({
      type: "error",
      requestId,
      message: error instanceof Error ? error.message : "Space Map Worker 发生未知错误。",
    });
  }
};
