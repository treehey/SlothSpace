import { describe, expect, it } from "vitest";
import {
  parseStorageExplanationDetails,
  parseStorageExplanationSummary,
} from "./storageExplanationClient";

const summary = {
  schemaVersion: 1,
  featureStatus: "experimental",
  accessMode: "inform_only",
  privacyMode: "redacted",
  scanId: "scan-00000001",
  rulesetVersion: "dev-workflows-v1",
  collectorSchemaVersion: "scan-tree-context-v1",
  state: "ready",
  payload: {
    analysisDurationMs: "10",
    analyzedNodeCount: "4",
    totalSubjectCount: "1",
    semanticItemCount: "2",
    unknownCount: "1",
    sharedCount: "0",
    conflictCount: "0",
    incompleteCount: "0",
    issueCount: "0",
    subjectGroups: [
      {
        id: "toolchain.pnpm",
        displayName: "pnpm",
        kind: "toolchain",
        associatedLogicalBytes: "1024",
        itemCount: "2",
        unknownCount: "1",
        sharedItemCount: "0",
        evidenceStatus: { relation: "moderate", dataType: "moderate", consequence: "moderate" },
        hasUserData: false,
        hasConflict: false,
        hasIncomplete: false,
      },
    ],
  },
};

describe("Storage Explanation runtime validation", () => {
  it("accepts only the experimental, inform-only, redacted summary contract", () => {
    expect(parseStorageExplanationSummary(summary)).not.toBeNull();
    expect(parseStorageExplanationSummary({ ...summary, accessMode: "delete" })).toBeNull();
    expect(parseStorageExplanationSummary({ ...summary, schemaVersion: 2 })).toBeNull();
  });

  it("rejects malformed details before App Map can render them", () => {
    expect(
      parseStorageExplanationDetails({
        ...summary,
        payload: {
          subject: summary.payload.subjectGroups[0],
          items: [],
          totalCount: "0",
          offset: "0",
          limit: "50",
          hasMore: false,
        },
      }),
    ).not.toBeNull();
    expect(
      parseStorageExplanationDetails({ ...summary, payload: { items: "not-an-array" } }),
    ).toBeNull();
  });
});
