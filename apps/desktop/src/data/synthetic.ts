import type {
  ContentCategory,
  FileNode,
  RiskLevel,
  SyntheticDataset,
} from "@slothspace/shared-types";

const GB = 1024 ** 3;
const MB = 1024 ** 2;
type PartialNode = Partial<Omit<FileNode, "id" | "name" | "path" | "logicalSize">> &
  Pick<FileNode, "id" | "name" | "path" | "logicalSize">;

const makeNode = (input: PartialNode): FileNode => {
  const children = input.children ?? [];
  const kind = input.kind ?? (children.length ? "directory" : "file");
  return {
    id: input.id,
    parentId: input.parentId ?? null,
    name: input.name,
    path: input.path,
    kind,
    logicalSize: input.logicalSize,
    allocatedSize:
      input.allocatedSize === undefined
        ? Math.ceil(input.logicalSize / 4096) * 4096
        : input.allocatedSize,
    fileCount:
      input.fileCount ??
      (kind === "file" ? 1 : children.reduce((sum, child) => sum + child.fileCount, 0)),
    directoryCount:
      input.directoryCount ??
      (kind === "directory"
        ? children.reduce(
            (sum, child) => sum + child.directoryCount + (child.kind === "directory" ? 1 : 0),
            0,
          )
        : 0),
    modifiedAt: input.modifiedAt ?? "2026-07-12T08:30:00.000Z",
    extension: input.extension,
    category: input.category ?? "ordinary",
    application: input.application,
    risk: input.risk ?? "low",
    scanState: input.scanState ?? "complete",
    hardLinkGroup: input.hardLinkGroup,
    children,
  };
};

const leaf = (
  id: string,
  parentId: string,
  name: string,
  sizeGb: number,
  category: ContentCategory,
  options: {
    app?: string;
    risk?: RiskLevel;
    age?: string;
    extension?: string;
    files?: number;
    kind?: FileNode["kind"];
    scanState?: FileNode["scanState"];
    hardLinkGroup?: string;
    allocatedSize?: number | null;
    path?: string;
  } = {},
) =>
  makeNode({
    id,
    parentId,
    name,
    path: options.path ?? `C:\\${parentId.replaceAll("/", "\\")}\\${name}`,
    logicalSize: sizeGb * GB,
    category,
    fileCount: options.files ?? Math.max(1, Math.round(sizeGb * 840)),
    ...(options.app ? { application: options.app } : {}),
    ...(options.risk ? { risk: options.risk } : {}),
    ...(options.age ? { modifiedAt: options.age } : {}),
    ...(options.extension ? { extension: options.extension } : {}),
    ...(options.kind ? { kind: options.kind } : {}),
    ...(options.scanState ? { scanState: options.scanState } : {}),
    ...(options.hardLinkGroup ? { hardLinkGroup: options.hardLinkGroup } : {}),
    ...(options.allocatedSize !== undefined ? { allocatedSize: options.allocatedSize } : {}),
  });

const branch = (
  id: string,
  parentId: string | null,
  name: string,
  children: FileNode[],
  category: ContentCategory = "ordinary",
  options: { app?: string; risk?: RiskLevel; path?: string } = {},
) => {
  const logicalSize = children.reduce((sum, child) => sum + child.logicalSize, 0);
  return makeNode({
    id,
    parentId,
    name,
    path: options.path ?? `C:\\${id.replaceAll("/", "\\")}`,
    logicalSize,
    children,
    category,
    ...(options.app ? { application: options.app } : {}),
    ...(options.risk ? { risk: options.risk } : {}),
  });
};

function buildSnapshot(after: boolean): FileNode {
  const windows = branch(
    "windows",
    "root",
    "Windows",
    [
      leaf("windows/winsxs", "Windows", "WinSxS", 18.6, "system", {
        risk: "blocked",
        files: 72_410,
        age: "2026-07-10T04:20:00.000Z",
      }),
      leaf("windows/system32", "Windows", "System32", 11.8, "system", {
        risk: "blocked",
        files: 24_832,
      }),
      leaf("windows/installer", "Windows", "Installer", 9.2, "system", {
        risk: "blocked",
        files: 3_116,
        age: "2026-06-28T08:00:00.000Z",
      }),
      leaf("windows/driverstore", "Windows", "System32\\DriverStore", 6.4, "system", {
        risk: "blocked",
        files: 8_406,
      }),
    ],
    "system",
    { risk: "blocked", path: "C:\\Windows" },
  );

  const programFiles = branch(
    "program-files",
    "root",
    "Program Files",
    [
      branch(
        "program-files/adobe",
        "program-files",
        "Adobe",
        [
          leaf(
            "program-files/adobe/premiere",
            "Program Files/Adobe",
            "Adobe Premiere Pro",
            5.9,
            "application",
            { app: "Adobe Premiere Pro", risk: "high", files: 4_812 },
          ),
          leaf("program-files/adobe/common", "Program Files/Adobe", "Common", 3.1, "application", {
            app: "Adobe Creative Cloud",
            risk: "high",
            files: 2_106,
          }),
        ],
        "application",
        { app: "Adobe Creative Cloud", risk: "high" },
      ),
      leaf("program-files/blender", "Program Files", "Blender Foundation", 1.2, "application", {
        app: "Blender",
        risk: "high",
        files: 1_930,
      }),
      leaf("program-files/steam", "Program Files", "Steam", after ? 69.6 : 62.2, "application", {
        app: "Steam",
        risk: "high",
        files: after ? 44_328 : 40_018,
      }),
      leaf("program-files/devtools", "Program Files", "Developer Tools", 18.4, "application", {
        app: "Developer tools",
        risk: "high",
        files: 18_201,
      }),
    ],
    "application",
    { risk: "high", path: "C:\\Program Files" },
  );

  const appData = branch(
    "users/sample-user/appdata",
    "users/sample-user",
    "AppData",
    [
      leaf(
        "appdata/adobe-cache",
        "Users/SampleUser/AppData/Roaming/Adobe/Common",
        "Media Cache Files",
        after ? 25.8 : 17.4,
        "cache",
        {
          app: "Adobe Premiere Pro",
          files: after ? 56_492 : 38_291,
          age: "2026-07-13T03:10:00.000Z",
        },
      ),
      leaf(
        "appdata/npm-cache",
        "Users/SampleUser/AppData/Local/npm-cache",
        "_cacache",
        after ? 5.7 : 2.6,
        "cache",
        { app: "Node.js", files: after ? 28_115 : 13_401 },
      ),
      leaf("appdata/browser", "Users/SampleUser/AppData/Local", "Browser Cache", 4.8, "cache", {
        app: "Microsoft Edge",
        files: 21_840,
      }),
      leaf(
        "appdata/settings",
        "Users/SampleUser/AppData/Roaming",
        "Application Settings",
        3.2,
        "user-data",
        { risk: "high", files: 8_460 },
      ),
      leaf("appdata/temp", "Users/SampleUser/AppData/Local", "Temp", after ? 1.8 : 3.9, "cache", {
        files: 6_201,
      }),
    ],
    "user-data",
    { risk: "high", path: "C:\\Users\\SampleUser\\AppData" },
  );

  const users = branch(
    "users",
    "root",
    "Users",
    [
      branch(
        "users/sample-user",
        "users",
        "Sample User",
        [
          appData,
          leaf(
            "users/projects",
            "Users/SampleUser",
            "Creative Projects",
            after ? 91.2 : 87.4,
            "user-data",
            { app: "Adobe Premiere Pro", risk: "high", files: 812, extension: ".prproj" },
          ),
          leaf("users/photos", "Users/SampleUser", "Pictures", 76.3, "user-data", {
            risk: "high",
            files: 11_804,
            extension: ".raw",
          }),
          leaf("users/documents", "Users/SampleUser", "Documents", 18.7, "user-data", {
            risk: "high",
            files: 22_019,
          }),
          leaf("users/saves", "Users/SampleUser", "Saved Games", 6.6, "user-data", {
            app: "Various games",
            risk: "high",
            files: 3_409,
          }),
        ],
        "user-data",
        { risk: "high", path: "C:\\Users\\SampleUser" },
      ),
    ],
    "user-data",
    { risk: "high", path: "C:\\Users" },
  );

  const programData = branch(
    "program-data",
    "root",
    "ProgramData",
    [
      leaf("program-data/package-cache", "ProgramData", "Package Cache", 14.8, "system", {
        risk: "blocked",
        files: 2_392,
        age: "2026-05-19T11:00:00.000Z",
      }),
      leaf("program-data/shared", "ProgramData", "Shared Components", 8.2, "system", {
        risk: "blocked",
        files: 5_781,
      }),
      leaf("program-data/game-cache", "ProgramData", "Shader Cache", 5.4, "cache", {
        app: "Games",
        files: 34_512,
      }),
    ],
    "system",
    { risk: "blocked", path: "C:\\ProgramData" },
  );

  const downloadsChildren = [
    leaf("downloads/iso", "Users/SampleUser/Downloads", "Windows_Dev.iso", 5.6, "ordinary", {
      extension: ".iso",
      files: 1,
      age: "2026-03-11T09:00:00.000Z",
    }),
    leaf(
      "downloads/installers",
      "Users/SampleUser/Downloads",
      "Installers",
      after ? 7.1 : 10.4,
      "ordinary",
      { extension: ".exe", files: 94, age: "2026-04-01T09:00:00.000Z" },
    ),
    leaf("downloads/archives", "Users/SampleUser/Downloads", "Archives", 8.9, "ordinary", {
      extension: ".zip",
      files: 212,
      age: "2025-12-02T09:00:00.000Z",
    }),
    leaf("downloads/small", "Users/SampleUser/Downloads", "2,418 smaller files", 2.1, "ordinary", {
      files: 2_418,
      age: "2026-07-08T09:00:00.000Z",
    }),
    leaf("downloads/unicode", "Users/SampleUser/Downloads", "项目备份 🌿.zip", 0.65, "ordinary", {
      extension: ".zip",
      files: 1,
    }),
    leaf(
      "downloads/hard-link-a",
      "Users/SampleUser/Downloads",
      "shared-model-a.bin",
      0.3,
      "ordinary",
      {
        extension: ".bin",
        files: 1,
        hardLinkGroup: "fixture-physical-file-001",
      },
    ),
    leaf(
      "downloads/hard-link-b",
      "Users/SampleUser/Downloads",
      "shared-model-b.bin",
      0.3,
      "ordinary",
      {
        extension: ".bin",
        files: 1,
        hardLinkGroup: "fixture-physical-file-001",
      },
    ),
    leaf("downloads/long-path", "Users/SampleUser/Downloads", "payload.bin", 0.1, "ordinary", {
      extension: ".bin",
      files: 1,
      path:
        "C:\\Users\\SampleUser\\Downloads\\Long Path Fixture\\" +
        "nested-folder-with-a-descriptive-name\\".repeat(8) +
        "payload.bin",
    }),
  ];
  if (!after)
    downloadsChildren.push(
      leaf("downloads/old-sdk", "Users/SampleUser/Downloads", "Old SDK", 4.3, "ordinary", {
        files: 1_203,
        age: "2025-08-10T09:00:00.000Z",
      }),
    );
  if (after)
    downloadsChildren.push(
      leaf("downloads/captures", "Users/SampleUser/Downloads", "Screen Captures", 6.8, "ordinary", {
        files: 128,
        age: "2026-07-13T01:00:00.000Z",
      }),
    );
  const downloads = branch("downloads", "root", "Downloads", downloadsChildren, "ordinary", {
    path: "C:\\Users\\SampleUser\\Downloads",
  });

  const reparse = makeNode({
    id: "junction",
    parentId: "root",
    name: "Legacy Documents",
    path: "C:\\Documents and Settings",
    logicalSize: 0,
    kind: "link",
    category: "system",
    risk: "blocked",
    scanState: "link-skipped",
    fileCount: 0,
    allocatedSize: 0,
  });
  const unavailable = makeNode({
    id: "unavailable",
    parentId: "root",
    name: "System Volume Information",
    path: "C:\\System Volume Information",
    logicalSize: 1.4 * GB,
    kind: "unavailable",
    category: "system",
    risk: "blocked",
    scanState: "unavailable",
    fileCount: 0,
    allocatedSize: null,
  });
  return branch(
    "root",
    null,
    "Local Disk (C:)",
    [windows, programFiles, users, programData, downloads, unavailable, reparse],
    "ordinary",
    { path: "C:\\", risk: "blocked" },
  );
}

function withScale(
  id: string,
  label: string,
  logicalNodeCount: number,
  description: string,
): SyntheticDataset {
  const base = buildSnapshot(false);
  const lab = buildScaleTopology(logicalNodeCount, id === "pathological");
  const rootWithLab = branch(
    "root",
    null,
    base.name,
    [...(base.children ?? []), lab],
    base.category,
    { path: base.path, risk: base.risk },
  );
  return {
    id,
    label,
    generatedAt: "2026-07-13T05:20:00.000Z",
    root: rescaleFileCounts(rootWithLab, logicalNodeCount),
    logicalNodeCount,
    description,
  };
}

function buildScaleTopology(targetCount: number, pathological: boolean): FileNode {
  const width = pathological ? 128 : targetCount >= 100_000 ? 48 : targetCount >= 10_000 ? 16 : 4;
  const buckets = Array.from({ length: width }, (_, index) =>
    leaf(
      `synthetic-lab/bucket-${index}`,
      "Synthetic Scale Lab",
      `Small file group ${String(index + 1).padStart(3, "0")}`,
      Math.max(0.000_01, targetCount / width / 4_000_000),
      "ordinary",
      { kind: "aggregate", files: Math.max(1, Math.floor(targetCount / width)) },
    ),
  );

  if (pathological) {
    let deep: FileNode = leaf(
      "synthetic-lab/deep/leaf",
      "Synthetic Scale Lab/Deep",
      "终点文件 🦥.dat",
      0.001,
      "ordinary",
      { extension: ".dat", files: 1 },
    );
    for (let depth = 48; depth >= 1; depth -= 1) {
      deep = branch(
        `synthetic-lab/deep/level-${depth}`,
        depth === 1 ? "synthetic-lab" : `synthetic-lab/deep/level-${depth - 1}`,
        `Depth ${String(depth).padStart(2, "0")}`,
        [deep],
      );
    }
    buckets.push(deep);
  }

  return branch("synthetic-lab", "root", "Synthetic Scale Lab", buckets, "ordinary", {
    path: "C:\\SyntheticFixture",
  });
}

function rescaleFileCounts(root: FileNode, targetCount: number): FileNode {
  const leaves: FileNode[] = [];
  const collectLeaves = (node: FileNode) => {
    if (!node.children?.length) leaves.push(node);
    else node.children.forEach(collectLeaves);
  };
  collectLeaves(root);

  const weightTotal = leaves.reduce((sum, node) => sum + Math.max(1, node.fileCount), 0);
  const counts = new Map<string, number>();
  let assigned = 0;
  leaves.forEach((node, index) => {
    const remaining = leaves.length - index - 1;
    const available = targetCount - assigned - remaining;
    const count =
      index === leaves.length - 1
        ? targetCount - assigned
        : Math.max(
            1,
            Math.min(available, Math.floor((targetCount * node.fileCount) / weightTotal)),
          );
    counts.set(node.id, count);
    assigned += count;
  });

  const rebuild = (node: FileNode): FileNode => {
    if (!node.children?.length)
      return { ...node, fileCount: counts.get(node.id) ?? node.fileCount };
    const children = node.children.map(rebuild);
    return {
      ...node,
      children,
      fileCount: children.reduce((sum, child) => sum + child.fileCount, 0),
      directoryCount: children.reduce(
        (sum, child) => sum + child.directoryCount + (child.kind === "directory" ? 1 : 0),
        0,
      ),
    };
  };
  return rebuild(root);
}

export const snapshotBefore: SyntheticDataset = {
  id: "snapshot-before",
  label: "July 06 snapshot",
  generatedAt: "2026-07-06T18:40:00.000Z",
  root: rescaleFileCounts(buildSnapshot(false), 100_000),
  logicalNodeCount: 100_000,
  description:
    "Stable-id baseline with applications, cache, user data, protected paths and skipped links.",
};

export const snapshotAfter: SyntheticDataset = {
  id: "snapshot-after",
  label: "Today · 12:42",
  generatedAt: "2026-07-13T04:42:00.000Z",
  root: rescaleFileCounts(buildSnapshot(true), 112_840),
  logicalNodeCount: 112_840,
  description: "Adobe and npm caches grew; old SDK was removed; captures were added.",
};

export const syntheticDatasets: Record<string, SyntheticDataset> = {
  small: withScale("small", "Small · 100", 100, "Compact fixture for interaction tests."),
  medium: withScale("medium", "Medium · 10K", 10_000, "Default realistic development fixture."),
  large: withScale(
    "large",
    "Large · 100K",
    100_000,
    "Large logical hierarchy with visual aggregation.",
  ),
  pathological: withScale(
    "pathological",
    "Pathological · 1M",
    1_000_000,
    "Deep, wide, Unicode, unavailable and link-heavy logical fixture.",
  ),
  "snapshot-before": snapshotBefore,
  "snapshot-after": snapshotAfter,
};

export const syntheticFixtureFeatures = [
  "directories",
  "files",
  "large-files",
  "many-small-files",
  "applications",
  "cache",
  "user-data",
  "system",
  "unavailable",
  "links",
  "hard-links",
  "unicode",
  "long-paths",
  "snapshot-growth",
  "snapshot-deletion",
] as const;

export const fixtureBytes = { GB, MB };
