import { useAppStore } from "../store/appStore";
import { createScanAttemptId, rescanCurrentRoot } from "../lib/scanClient";
import { RefreshIcon } from "./Icons";

export function RescanButton() {
  const source = useAppStore((state) => state.dataSource);
  const status = useAppStore((state) => state.realScan.status);
  const taskId = useAppStore((state) => state.realScan.taskId);
  const channel = useAppStore((state) => state.scanChannelState);
  const locale = useAppStore((state) => state.locale);
  if (source !== "real" || status !== "completed" || !taskId) return null;
  const rescan = async () => {
    const state = useAppStore.getState();
    if (state.realScan.taskId !== taskId || state.realScan.status !== "completed") return;
    const attemptId = createScanAttemptId();
    if (!state.beginRealScan("starting", attemptId)) return;
    try {
      const response = await rescanCurrentRoot(taskId, attemptId);
      useAppStore
        .getState()
        .bindRealTask(attemptId, response.taskId, response.rootLabel, response.rootLabelEscaped);
    } catch {
      useAppStore
        .getState()
        .failRealScanStart(
          attemptId,
          locale === "zh"
            ? "无法核实原扫描范围，请返回启动页重新选择文件夹。"
            : "The previous scan range could not be verified. Return to Start and choose a folder.",
        );
    }
  };
  return (
    <button
      type="button"
      className="secondary-button rescan-button"
      disabled={channel !== "ready"}
      onClick={() => void rescan()}
      title={locale === "zh" ? "重新扫描当前扫描根目录" : "Rescan the current scan root"}
    >
      <RefreshIcon size={14} />
      {locale === "zh" ? "重新扫描" : "Rescan"}
    </button>
  );
}
