import { describe, expect, it } from "vitest";
import { formatSignedDecimalBytes } from "./format";

describe("formatSignedDecimalBytes", () => {
  it("keeps signed u64-scale deltas lossless", () => {
    expect(formatSignedDecimalBytes("0")).toBe("0 B");
    expect(formatSignedDecimalBytes("3072")).toBe("+3 KiB");
    expect(formatSignedDecimalBytes("-3072")).toBe("−3 KiB");
    expect(formatSignedDecimalBytes("-18446744073709551615")).toBe("−15.99 EiB");
    expect(formatSignedDecimalBytes(null)).toBe("无法核对");
  });
});
