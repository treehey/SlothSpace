import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { FileNode } from "@slothspace/shared-types";
import { DetailsPanel } from "./DetailsPanel";
import { useAppStore } from "../store/appStore";

const realNode: FileNode = {
  id: "42",
  parentId: "1",
  name: String.raw`bad\u{D800}.bin`,
  path: String.raw`D:\fixture\bad\u{D800}.bin`,
  displayPathEscaped: true,
  kind: "file",
  logicalSize: 9_007_199_254_740_992,
  logicalSizeExact: "9007199254740993",
  allocatedSize: null,
  allocatedSizeExact: null,
  fileCount: 1,
  directoryCount: 0,
  modifiedAt: null,
  category: "unknown",
  risk: "high",
  scanState: "unavailable",
  sourceScanState: "access-denied",
};

describe("M2 read-only details", () => {
  it("shows exact scan evidence without inventing ownership or cleanup actions", () => {
    useAppStore.setState({ locale: "zh" });
    render(
      <DetailsPanel
        node={realNode}
        inBasket={false}
        onAdd={vi.fn()}
        mode="m2-readonly"
        scopeTotalBytes={18_014_398_509_481_986n}
      />,
    );

    expect(screen.getByText("详情")).toBeInTheDocument();
    expect(screen.getByText("8 PiB")).toBeInTheDocument();
    expect(screen.getByText("50%")).toBeInTheDocument();
    expect(screen.getByText("访问被拒绝")).toBeInTheDocument();
    expect(screen.getByText(/明确转义显示/)).toBeInTheDocument();
    expect(screen.getByText(/分析结果仅用于浏览和定位/)).toBeInTheDocument();
    expect(screen.queryByText("归属判断")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /清理|打开位置/ })).not.toBeInTheDocument();
  });

  it("copies the full path and updates button feedback", async () => {
    useAppStore.setState({ locale: "zh" });
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    render(<DetailsPanel node={realNode} inBasket={false} onAdd={vi.fn()} mode="m2-readonly" />);

    fireEvent.click(screen.getByRole("button", { name: "复制路径" }));
    expect(writeText).toHaveBeenCalledWith(realNode.path);
    await waitFor(() => expect(screen.getByRole("button", { name: "已复制" })).toBeInTheDocument());
  });

  it("formats large file counts with locale-aware thousands separators", () => {
    useAppStore.setState({ locale: "zh" });
    render(
      <DetailsPanel
        node={{ ...realNode, kind: "directory", fileCount: 2_057_056 }}
        inBasket={false}
        onAdd={vi.fn()}
        mode="m2-readonly"
      />,
    );
    expect(screen.getByText("2,057,056 个")).toBeInTheDocument();
  });
});
