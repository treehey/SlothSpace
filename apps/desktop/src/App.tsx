import { useEffect } from "react";
import { StartScreen } from "./components/StartScreen";
import { Workspace } from "./components/Workspace";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { cancelScan, getScanScope, getScanStatus, subscribeScanEvents } from "./lib/scanClient";
import { useAppStore } from "./store/appStore";

export const DEFAULT_INDEXED_SCOPE_QUERY_KEY = "size-desc:logical:all:all";

const errorMessage = (error: unknown, fallback: string): string => {
  if (error instanceof Error) return error.message;
  if (typeof error === "object" && error !== null && "message" in error) {
    const message = (error as { message?: unknown }).message;
    if (typeof message === "string") return message;
  }
  return fallback;
};

const isPollingStatus = (
  status: ReturnType<typeof useAppStore.getState>["realScan"]["status"],
): boolean => !["idle", "completed", "partial", "cancelled", "failed"].includes(status);

export function App() {
  const screen = useAppStore((state) => state.screen);
  const theme = useAppStore((state) => state.theme);
  const reducedMotion = useAppStore((state) => state.reducedMotion);
  const applyRealScanEvent = useAppStore((state) => state.applyRealScanEvent);
  const markScanChannelReady = useAppStore((state) => state.markScanChannelReady);
  const failScanChannel = useAppStore((state) => state.failScanChannel);
  const activeAttemptId = useAppStore((state) =>
    state.realScan.attemptId && state.realScan.taskId && isPollingStatus(state.realScan.status)
      ? state.realScan.attemptId
      : null,
  );
  const indexedBootstrapTaskId = useAppStore((state) =>
    state.realScan.treeMode === "indexed" &&
    (state.realScan.status === "completed" || state.realScan.status === "partial") &&
    state.realScan.projectedRoot === null &&
    state.realScan.taskId !== null &&
    state.realScan.rootId !== null
      ? state.realScan.taskId
      : null,
  );
  const indexedBootstrapRootId = useAppStore((state) =>
    state.realScan.treeMode === "indexed" &&
    (state.realScan.status === "completed" || state.realScan.status === "partial") &&
    state.realScan.projectedRoot === null
      ? state.realScan.rootId
      : null,
  );
  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    document.documentElement.classList.toggle("reduce-motion", reducedMotion);
  }, [reducedMotion, theme]);
  useEffect(() => {
    // Ctrl+K 搜索聚焦由 Workspace.tsx 处理（包含更完整的 select() 实现）
    const handleKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        useAppStore.getState().setBasketOpen(false);
        useAppStore.getState().setNativeCleanupOpen(false);
      }
    };
    window.addEventListener("keydown", handleKey);
    return () => window.removeEventListener("keydown", handleKey);
  }, []);
  useEffect(() => {
    let disposed = false;
    let unlisten: () => void = () => undefined;
    void subscribeScanEvents(applyRealScanEvent, () => {
      const { attemptId, taskId } = useAppStore.getState().realScan;
      if (attemptId && taskId) {
        // The UI must fail closed, but the native scanner must also stop. Otherwise an invalid
        // payload could leave invisible work running and block the next authorized scan.
        void cancelScan(taskId, attemptId).catch(() => undefined);
      }
      failScanChannel("扫描器发送了无法验证的事件，已停止显示并请求取消。请重新启动 SlothSpace。");
    }).then(
      (dispose) => {
        if (disposed) dispose();
        else {
          unlisten = dispose;
          markScanChannelReady();
        }
      },
      (error: unknown) => {
        if (!disposed) {
          failScanChannel(errorMessage(error, "无法连接扫描事件通道。请重新启动 SlothSpace。"));
        }
      },
    );
    return () => {
      disposed = true;
      unlisten();
    };
  }, [applyRealScanEvent, failScanChannel, markScanChannelReady]);
  useEffect(() => {
    if (!activeAttemptId) return;
    let disposed = false;
    let requestInFlight = false;
    const timer = window.setInterval(() => {
      if (requestInFlight) return;
      requestInFlight = true;
      void getScanStatus(activeAttemptId)
        .then((response) => {
          if (!disposed) {
            useAppStore.getState().reconcileRealScanStatus(activeAttemptId, response);
          }
        })
        .catch((error: unknown) => {
          if (!disposed) {
            useAppStore
              .getState()
              .reportRealScanStatusFailure(
                activeAttemptId,
                errorMessage(error, "暂时无法核对扫描状态。"),
              );
          }
        })
        .finally(() => {
          requestInFlight = false;
        });
    }, 1_000);
    return () => {
      disposed = true;
      window.clearInterval(timer);
    };
  }, [activeAttemptId]);
  // Rust 索引模式下，终态到达后立即按需拉取根目录视图与顶层嵌套预览，无需全量流式推送节点。
  useEffect(() => {
    if (!indexedBootstrapTaskId || !indexedBootstrapRootId) return;
    let disposed = false;
    void getScanScope({
      taskId: indexedBootstrapTaskId,
      nodeId: indexedBootstrapRootId,
      offset: 0,
      limit: 512,
      sort: "size-desc",
      sizeMetric: "logical",
      typeFilter: "all",
      ageFilter: "all",
      nowMs: Date.now(),
      includeNestedPreview: true,
    })
      .then((scope) => {
        if (!disposed) {
          useAppStore
            .getState()
            .applyIndexedScanScope(scope, DEFAULT_INDEXED_SCOPE_QUERY_KEY, false);
        }
      })
      .catch((error: unknown) => {
        if (!disposed) {
          useAppStore
            .getState()
            .failRealScanProtocol(
              errorMessage(error, "无法读取已完成的扫描目录索引，请重新扫描。"),
            );
        }
      });
    return () => {
      disposed = true;
    };
  }, [indexedBootstrapRootId, indexedBootstrapTaskId]);
  return <ErrorBoundary>{screen === "start" ? <StartScreen /> : <Workspace />}</ErrorBoundary>;
}
