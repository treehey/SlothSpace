import { readFile, readdir } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import TOML from "@iarna/toml";
import Ajv2020 from "ajv/dist/2020.js";
import { describe, expect, it } from "vitest";

const ruleRoot = join(dirname(fileURLToPath(import.meta.url)), "..");

async function loadExamples(): Promise<Array<{ name: string; value: unknown }>> {
  const exampleDirectory = join(ruleRoot, "examples");
  const names = (await readdir(exampleDirectory)).filter((name) => name.endsWith(".toml"));

  return Promise.all(
    names.map(async (name) => ({
      name,
      value: TOML.parse(await readFile(join(exampleDirectory, name), "utf8")),
    })),
  );
}

describe("cleanup rule examples", () => {
  it("conform to the versioned JSON Schema", async () => {
    const schema = JSON.parse(
      await readFile(join(ruleRoot, "schema", "cleanup-rule.schema.json"), "utf8"),
    ) as object;
    const validate = new Ajv2020({ allErrors: true, strict: true }).compile(schema);
    const examples = await loadExamples();

    expect(examples.length).toBeGreaterThan(0);

    for (const example of examples) {
      expect(validate(example.value), `${example.name}: ${JSON.stringify(validate.errors)}`).toBe(
        true,
      );
    }
  });

  it("keeps every non-protected M0 example in preview-only mode", async () => {
    const examples = await loadExamples();

    for (const example of examples) {
      const rule = example.value as {
        risk: { level: string };
        behavior: { action: string; requires_confirmation: boolean };
      };

      expect(rule.behavior.requires_confirmation, example.name).toBe(true);
      if (rule.risk.level !== "protected") {
        expect(rule.behavior.action, example.name).toBe("preview-only");
      }
    }
  });
});
