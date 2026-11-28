import { readFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import TOML from "@iarna/toml";
import Ajv from "ajv";
import { describe, expect, it } from "vitest";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "application");

describe("application rule structural schema", () => {
  it("accepts the synthetic contract fixture and rejects missing, unknown and action fields", async () => {
    const schema = JSON.parse(await readFile(join(root, "schema.json"), "utf8")) as object;
    const fixture = TOML.parse(
      await readFile(join(root, "fixtures", "contract-only.toml"), "utf8"),
    );
    const ajv = new Ajv({ allErrors: true });
    ajv.addFormat("uint32", {
      type: "number",
      validate: (value: number) => Number.isInteger(value) && value >= 0 && value <= 0xffff_ffff,
    });
    const validate = ajv.compile(schema);
    expect(validate(fixture), JSON.stringify(validate.errors)).toBe(true);
    const missing: Record<string, unknown> = { ...fixture };
    delete missing.schema_version;
    expect(validate(missing)).toBe(false);
    const missingScope: Record<string, unknown> = { ...fixture };
    delete missingScope.include_scope;
    expect(validate(missingScope)).toBe(false);
    expect(validate({ ...fixture, include_scope: "Exact" })).toBe(true);
    expect(validate({ ...fixture, include_scope: "Guess" })).toBe(false);
    expect(validate({ ...fixture, exclude: [] })).toBe(false);
    expect(validate({ ...fixture, include_scope: "Exact", exclude: [] })).toBe(false);
    expect(validate({ ...fixture, action: "delete" })).toBe(false);
    expect(validate({ ...fixture, content_class: "SafeToDelete" })).toBe(false);
    const review = fixture.review_metadata;
    if (typeof review !== "object" || review === null || Array.isArray(review)) {
      throw new Error("fixture review metadata must be a table");
    }
    expect(validate({ ...fixture, review_metadata: { ...review, command: "fixture" } })).toBe(
      false,
    );
    expect(validate({ ...fixture, schema_version: 0x1_0000_0000 })).toBe(false);
  });
});
