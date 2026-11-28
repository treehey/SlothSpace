/**
 * applicationCatalogClient.test.ts — M4B WP8
 *
 * Vitest 测试：验证 applicationCatalogClient 的运行时校验逻辑。
 * 测试范围：parse/validate 函数，不涉及 Tauri invoke（无 mock 依赖）。
 */

import { describe, expect, it } from "vitest";
import { _test } from "./applicationCatalogClient";

const {
  parseAppMapSummary,
  parseAppMapSubjectDetails,
  validSubjectId,
  validCatalogStatus,
  safeContentClass,
  safeAttributionState,
} = _test;

// ── validSubjectId ─────────────────────────────────────────────────────────────

describe("validSubjectId", () => {
  it("接受 application: 命名空间的 ID", () => {
    expect(validSubjectId("application:registry:hklm-64/chrome")).toBe(true);
    expect(validSubjectId("application:msix:Google.Chrome_8wekyb3d8bbwe")).toBe(true);
    expect(validSubjectId("application:composite:chrome-v2")).toBe(true);
  });

  it("拒绝非 application: 命名空间", () => {
    expect(validSubjectId("toolchain.pnpm")).toBe(false);
    expect(validSubjectId("install:msix:foo")).toBe(false);
    expect(validSubjectId("")).toBe(false);
  });

  it("拒绝包含 .. 的 ID", () => {
    expect(validSubjectId("application:msix:../etc/passwd")).toBe(false);
    expect(validSubjectId("application:registry:hklm/../..")).toBe(false);
  });

  it("拒绝包含反斜杠的 ID", () => {
    expect(validSubjectId("application:msix:foo\\bar")).toBe(false);
  });

  it("拒绝超长 ID", () => {
    expect(validSubjectId(`application:msix:${"a".repeat(300)}`)).toBe(false);
  });
});

// ── validCatalogStatus ─────────────────────────────────────────────────────────

describe("validCatalogStatus", () => {
  it("接受合法状态", () => {
    expect(validCatalogStatus("ready")).toBe(true);
    expect(validCatalogStatus("partial")).toBe(true);
    expect(validCatalogStatus("unavailable")).toBe(true);
  });

  it("拒绝未知状态", () => {
    expect(validCatalogStatus("Ready")).toBe(false);
    expect(validCatalogStatus("")).toBe(false);
    expect(validCatalogStatus(null)).toBe(false);
  });
});

// ── safeContentClass ───────────────────────────────────────────────────────────

describe("safeContentClass", () => {
  it("识别已知 content class", () => {
    expect(safeContentClass("cache")).toBe("cache");
    expect(safeContentClass("userData")).toBe("userData");
    expect(safeContentClass("program")).toBe("program");
  });

  it("将未知值降级为 unknown", () => {
    expect(safeContentClass("futureClass")).toBe("unknown");
    expect(safeContentClass(null)).toBe("unknown");
    expect(safeContentClass(42)).toBe("unknown");
  });
});

// ── safeAttributionState ───────────────────────────────────────────────────────

describe("safeAttributionState", () => {
  it("识别已知归属状态", () => {
    expect(safeAttributionState("attributed")).toBe("attributed");
    expect(safeAttributionState("shared")).toBe("shared");
    expect(safeAttributionState("conflicting")).toBe("conflicting");
    expect(safeAttributionState("unknown")).toBe("unknown");
  });

  it("将未知值降级为 unknown", () => {
    expect(safeAttributionState("future")).toBe("unknown");
    expect(safeAttributionState(null)).toBe("unknown");
  });
});

// ── parseAppMapSummary ─────────────────────────────────────────────────────────

/** 构造一个最小合法 subject */
const minSubject = (id = "application:msix:Chrome") => ({
  logicalBytes: "9007199254740993",
  subjectId: id,
  displayName: "Google Chrome",
  sources: ["registry"],
  hasStaleInstallation: false,
  isIncomplete: false,
  installLocationCount: 1,
  assignedPathCount: 3,
  sourceCount: 1,
});

/** 构造一个最小合法 summary */
const minSummary = () => ({
  schemaVersion: 1,
  experimental: true,
  informationalOnly: true,
  redacted: true,
  scanTaskId: "scan-00000001",
  sourceStates: [],
  catalogGeneration: { generation: "1" },
  catalogStatus: "ready",
  subjects: [minSubject()],
  totalPathAssignmentCount: 3,
  unknownPathCount: 0,
  conflictingPathCount: 0,
  diagnostics: [],
  unavailableOptionalSources: [],
});

describe("parseAppMapSummary", () => {
  it("拒绝缺少只读脱敏标记、未知权限字段和小数计数", () => {
    expect(parseAppMapSummary({ ...minSummary(), informationalOnly: false })).toBeNull();
    expect(parseAppMapSummary({ ...minSummary(), rawPath: "C:\\private" })).toBeNull();
    expect(parseAppMapSummary({ ...minSummary(), unknownPathCount: 0.5 })).toBeNull();
    expect(
      parseAppMapSummary({ ...minSummary(), subjects: [minSubject(), minSubject()] }),
    ).toBeNull();
  });
  it("解析合法 summary", () => {
    expect(parseAppMapSummary(minSummary())).not.toBeNull();
  });

  it("拒绝 null", () => {
    expect(parseAppMapSummary(null)).toBeNull();
  });

  it("拒绝缺少 catalogGeneration 的 summary", () => {
    const rest: Record<string, unknown> = minSummary();
    delete rest.catalogGeneration;
    expect(parseAppMapSummary(rest)).toBeNull();
  });

  it("将未知状态保守降级，拒绝非字符串或畸形状态", () => {
    expect(parseAppMapSummary({ ...minSummary(), catalogStatus: "future" })?.catalogStatus).toBe(
      "unavailable",
    );
    for (const value of [null, 1, {}, "", "bad\nstate", "x".repeat(65)]) {
      expect(parseAppMapSummary({ ...minSummary(), catalogStatus: value })).toBeNull();
    }
  });

  it("将未知来源状态降级并避免把整体状态报告为已读取", () => {
    const raw = {
      ...minSummary(),
      sourceStates: [{ source: "registry", state: "future", issueCount: 0 }],
    };
    const result = parseAppMapSummary(raw);
    expect(result?.catalogStatus).toBe("partial");
    expect(result?.sourceStates[0]?.state).toBe("unavailable");
    expect(raw.sourceStates[0]?.state).toBe("future");
    for (const state of [null, 1, {}, "", "bad\nstate", "x".repeat(65)]) {
      expect(
        parseAppMapSummary({
          ...raw,
          sourceStates: [{ source: "registry", state, issueCount: 0 }],
        }),
      ).toBeNull();
    }
    expect(parseAppMapSummary({ ...raw, catalogStatus: "unavailable" })?.catalogStatus).toBe(
      "unavailable",
    );
  });

  it("拒绝包含非法 subjectId 的 subject", () => {
    const summary = {
      ...minSummary(),
      subjects: [{ ...minSubject(), subjectId: "toolchain.pnpm" }],
    };
    expect(parseAppMapSummary(summary)).toBeNull();
  });

  it("拒绝超出数量限制的 subjects", () => {
    const summary = {
      ...minSummary(),
      subjects: Array.from({ length: 10_001 }, (_, i) =>
        minSubject(`application:registry:app-${i}`),
      ),
    };
    expect(parseAppMapSummary(summary)).toBeNull();
  });

  it("接受 partial 状态", () => {
    expect(parseAppMapSummary({ ...minSummary(), catalogStatus: "partial" })).not.toBeNull();
  });

  it("接受 unavailableOptionalSources 列表", () => {
    expect(
      parseAppMapSummary({
        ...minSummary(),
        unavailableOptionalSources: ["winget"],
      }),
    ).not.toBeNull();
  });
});

// ── parseAppMapSubjectDetails ──────────────────────────────────────────────────

/** 构造一个最小合法 detail 记录 */
const minDetail = (subjectId = "application:msix:Chrome") => ({
  scanTaskId: "scan-00000001",
  catalogGeneration: { generation: "1" },
  subjectId,
  displayName: "Google Chrome",
  assignments: [
    {
      nodeId: "1",
      logicalBytes: "9007199254740993",
      allocatedBytes: null,
      evidenceStrength: "moderate",
      evidenceCodes: ["registryInstallLocation", "scanFileIdentityVerified"],
      redactedLocation: "Chrome / ...",
      contentClass: "cache",
      attributionState: "attributed",
      isShared: false,
      hasConflict: false,
      isIncomplete: false,
    },
  ],
  offset: 0,
  limit: 50,
  totalCount: 1,
  hasMore: false,
});

describe("parseAppMapSubjectDetails", () => {
  it("保持超出 JS 安全整数的字节精度，拒绝额外命令字段", () => {
    expect(parseAppMapSubjectDetails(minDetail())?.assignments[0]?.logicalBytes).toBe(
      "9007199254740993",
    );
    expect(parseAppMapSubjectDetails({ ...minDetail(), command: "untrusted" })).toBeNull();
    expect(parseAppMapSubjectDetails({ ...minDetail(), limit: 0 })).toBeNull();
    expect(parseAppMapSubjectDetails({ ...minDetail(), offset: 0.5 })).toBeNull();
  });
  it("解析合法 detail", () => {
    expect(parseAppMapSubjectDetails(minDetail())).not.toBeNull();
  });

  it("拒绝 null", () => {
    expect(parseAppMapSubjectDetails(null)).toBeNull();
  });

  it("拒绝非法 subjectId", () => {
    expect(parseAppMapSubjectDetails({ ...minDetail(), subjectId: "" })).toBeNull();
  });

  it("将未知 contentClass 降级为 unknown", () => {
    const raw = {
      ...minDetail(),
      assignments: [
        {
          ...minDetail().assignments[0],
          contentClass: "futureClass",
        },
      ],
    };
    const parsed = parseAppMapSubjectDetails(raw);
    expect(parsed).not.toBeNull();
    expect(parsed?.assignments[0]?.contentClass).toBe("unknown");
  });

  it("将未知 attributionState 降级为 unknown", () => {
    const raw = {
      ...minDetail(),
      assignments: [
        {
          ...minDetail().assignments[0],
          attributionState: "newState",
        },
      ],
    };
    const parsed = parseAppMapSubjectDetails(raw);
    expect(parsed).not.toBeNull();
    expect(parsed?.assignments[0]?.attributionState).toBe("unknown");
  });

  it("拒绝超出数量限制的 assignments", () => {
    const raw = {
      ...minDetail(),
      assignments: Array.from({ length: 201 }, (_, i) => ({
        ...minDetail().assignments[0],
        redactedLocation: `dir-${i} / ...`,
      })),
    };
    expect(parseAppMapSubjectDetails(raw)).toBeNull();
  });

  it("拒绝 hasMore 非 boolean", () => {
    expect(parseAppMapSubjectDetails({ ...minDetail(), hasMore: "yes" })).toBeNull();
  });
});
