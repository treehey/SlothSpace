import type { FileNode } from "@slothspace/shared-types";
import { describe, expect, it } from "vitest";
import { spatialColorFor } from "./spatialPalette";

const makeNode = (overrides: Partial<FileNode> = {}): FileNode => ({
  id: "1",
  parentId: "root",
  name: "Projects",
  path: "D:\\Workspace\\Projects",
  kind: "directory",
  logicalSize: 1024,
  allocatedSize: 1024,
  fileCount: 10,
  directoryCount: 2,
  modifiedAt: "2026-11-20T00:00:00.000Z",
  category: "ordinary",
  risk: "low",
  scanState: "complete",
  ...overrides,
});

describe("spatialPalette", () => {
  it("assigns deterministic calm tones across distinct directory names in read-only mode", () => {
    const githubDark = spatialColorFor(makeNode({ name: "GitHub" }), "type", false, true);
    const gamesDark = spatialColorFor(makeNode({ name: "Games" }), "type", false, true);
    const githubRepeat = spatialColorFor(makeNode({ name: "GitHub" }), "type", false, true);

    expect(githubDark).toBe(githubRepeat);
    expect(githubDark).toMatch(/^#[0-9a-f]{6}$/i);
    expect(gamesDark).toMatch(/^#[0-9a-f]{6}$/i);
  });

  it("keeps incomplete or skipped scan items strictly neutral regardless of mode", () => {
    const incompleteDark = spatialColorFor(
      makeNode({ scanState: "unavailable", category: "cache" }),
      "type",
      false,
      false,
    );
    const incompleteLight = spatialColorFor(
      makeNode({ scanState: "link-skipped", category: "application" }),
      "age",
      true,
      true,
    );

    expect(incompleteDark).toBe("#4a4f4d");
    expect(incompleteLight).toBe("#a3a8a5");
  });

  it("differentiates archive and video extension groups in read-only file mode", () => {
    const archive = spatialColorFor(
      makeNode({ kind: "file", name: "backup.zip", extension: "zip" }),
      "type",
      false,
      true,
    );
    const video = spatialColorFor(
      makeNode({ kind: "file", name: "demo.mp4", extension: "mp4" }),
      "type",
      false,
      true,
    );

    expect(archive).not.toBe(video);
  });
});
