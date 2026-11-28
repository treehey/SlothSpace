import { useEffect, useRef, useState } from "react";
import type { FileNode } from "@slothspace/shared-types";
import { useAppStore } from "../store/appStore";
import { openScannedItemLocation } from "../lib/scanClient";
import { ExternalIcon } from "./Icons";

export function RevealScannedItemButton({ node }: { node: FileNode }) {
  const source = useAppStore((state) => state.dataSource);
  const taskId = useAppStore((state) => state.realScan.taskId);
  const scanStatus = useAppStore((state) => state.realScan.status);
  const locale = useAppStore((state) => state.locale);
  const [status, setStatus] = useState<"idle" | "opening" | "opened" | "error">("idle");
  const generation = useRef(0);
  useEffect(() => {
    generation.current += 1;
    setStatus("idle");
    return () => {
      generation.current += 1;
    };
  }, [taskId, node.id]);
  if (source !== "real" || scanStatus !== "completed" || taskId === null) return null;
  const supported =
    node.kind !== "link" && node.kind !== "aggregate" && node.scanState === "complete";
  const reveal = async () => {
    if (status === "opening" || !supported) return;
    const current = generation.current;
    setStatus("opening");
    try {
      await openScannedItemLocation(taskId, node.id);
      if (current === generation.current) setStatus("opened");
    } catch {
      if (current === generation.current) setStatus("error");
    }
  };
  return (
    <>
      <button
        type="button"
        className="secondary-button"
        disabled={!supported || status === "opening"}
        onClick={() => void reveal()}
        title={
          !supported
            ? locale === "zh"
              ? "此项目的位置无法安全核实"
              : "This location cannot be verified"
            : undefined
        }
      >
        <ExternalIcon size={15} />
        {status === "opening"
          ? locale === "zh"
            ? "正在定位…"
            : "Opening…"
          : locale === "zh"
            ? "在资源管理器中显示"
            : "Show in Explorer"}
      </button>
      {status === "error" && (
        <small role="status">
          {locale === "zh"
            ? "无法核实当前位置，请重新扫描后再试。"
            : "Location could not be verified. Rescan and try again."}
        </small>
      )}
      {status === "opened" && (
        <small role="status">
          {locale === "zh"
            ? "已请求资源管理器显示此项目。"
            : "Requested Explorer to show this item."}
        </small>
      )}
    </>
  );
}
