import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { FileNode } from "@slothspace/shared-types";
import { describe, expect, it, vi } from "vitest";
import { DirectorySidebar, visibleTreeRows } from "./DirectorySidebar";

const node = (overrides: Partial<FileNode> = {}): FileNode => ({
  id: "root",
  parentId: null,
  name: "root",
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
  ...overrides,
});

describe("DirectorySidebar", () => {
  it("flattens a pathological deep focus path iteratively", () => {
    const root = node();
    let cursor = root;
    const expandedIds = new Set([root.id]);
    for (let index = 1; index <= 10_000; index += 1) {
      const next = node({
        id: `node-${index}`,
        parentId: cursor.id,
        name: index === 10_000 ? "deep-leaf.txt" : `folder-${index}`,
        path: `D:\\fixture\\${index}`,
        kind: index === 10_000 ? "file" : "directory",
      });
      cursor.children = [next];
      cursor = next;
      expandedIds.add(next.id);
    }

    const rows = visibleTreeRows(root, cursor.id, expandedIds, new Map());

    expect(rows).toHaveLength(10_001);
    expect(rows.at(-1)).toMatchObject({ type: "node", node: { id: cursor.id }, depth: 10_000 });
  });

  it("reveals the focused leaf across an expanded component path", async () => {
    const root = node();
    let cursor = root;
    for (let index = 1; index <= 256; index += 1) {
      const next = node({
        id: `node-${index}`,
        parentId: cursor.id,
        name: index === 256 ? "deep-leaf.txt" : `folder-${index}`,
        path: `D:\\fixture\\${index}`,
        kind: index === 256 ? "file" : "directory",
      });
      cursor.children = [next];
      cursor = next;
    }

    render(
      <DirectorySidebar
        root={root}
        focusId={cursor.id}
        selectedIds={[cursor.id]}
        query=""
        onFocus={vi.fn()}
        onSelect={vi.fn()}
        mode="m2-readonly"
      />,
    );

    await waitFor(() => expect(screen.getByText("deep-leaf.txt")).toBeInTheDocument());
  });

  it("keeps Ctrl search-result clicks as a selection toggle instead of forcing reveal", () => {
    const child = node({
      id: "child",
      parentId: "root",
      name: "目标文件.txt",
      path: "D:\\fixture\\目标文件.txt",
      kind: "file",
      children: undefined,
    });
    const onSelect = vi.fn();
    const onReveal = vi.fn();
    render(
      <DirectorySidebar
        root={node({ children: [child] })}
        focusId="root"
        selectedIds={[]}
        query="目标"
        searchResults={[child]}
        searchTotalMatches={1}
        onFocus={vi.fn()}
        onSelect={onSelect}
        onReveal={onReveal}
        mode="m2-readonly"
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: /目标文件.txt/ }), { ctrlKey: true });
    expect(onSelect).toHaveBeenCalledWith(child, "toggle");
    expect(onReveal).not.toHaveBeenCalled();
  });

  it("forwards hover callbacks and marks collapsed sidebar inert", () => {
    const child = node({
      id: "child",
      parentId: "root",
      name: "hover-target.txt",
      path: "D:\\fixture\\hover-target.txt",
      kind: "file",
      logicalSize: 512,
      children: undefined,
    });
    const onHoverNode = vi.fn();
    const { container, rerender } = render(
      <DirectorySidebar
        root={node({ logicalSize: 1024, children: [child] })}
        focusId="root"
        selectedIds={[]}
        query=""
        onFocus={vi.fn()}
        onSelect={vi.fn()}
        onHoverNode={onHoverNode}
        mode="m2-readonly"
      />,
    );

    const row = screen.getByRole("button", { name: /hover-target\.txt/ });
    fireEvent.pointerEnter(row);
    expect(onHoverNode).toHaveBeenCalledWith("child");
    fireEvent.pointerLeave(row);
    expect(onHoverNode).toHaveBeenCalledWith(null);

    rerender(
      <DirectorySidebar
        root={node({ logicalSize: 1024, children: [child] })}
        focusId="root"
        selectedIds={[]}
        query=""
        collapsed
        onFocus={vi.fn()}
        onSelect={vi.fn()}
        onHoverNode={onHoverNode}
        mode="m2-readonly"
      />,
    );

    const aside = container.querySelector("aside.directory-sidebar");
    expect(aside).toHaveAttribute("inert");
    expect(aside).toHaveAttribute("aria-hidden", "true");
  });
});
