import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

const errors = [];

const readJson = (relPath) => JSON.parse(fs.readFileSync(path.join(repoRoot, relPath), "utf8"));

// 1. 核对 Cargo / npm / Tauri 版本号一致性
const rootPkg = readJson("package.json");
const desktopPkg = readJson("apps/desktop/package.json");
const tauriConf = readJson("apps/desktop/src-tauri/tauri.conf.json");
const cargoToml = fs.readFileSync(path.join(repoRoot, "Cargo.toml"), "utf8");
const cargoVersionMatch = cargoToml.match(
  /\[workspace\.package\][\s\S]*?^version\s*=\s*"([^"]+)"/m,
);
const cargoVersion = cargoVersionMatch?.[1] ?? null;

const versions = {
  "package.json": rootPkg.version,
  "apps/desktop/package.json": desktopPkg.version,
  "apps/desktop/src-tauri/tauri.conf.json": tauriConf.version,
  "Cargo.toml [workspace.package]": cargoVersion,
};

const uniqueVersions = new Set(Object.values(versions));
if (uniqueVersions.size !== 1) {
  errors.push(`Version mismatch across manifests: ${JSON.stringify(versions)}`);
}

// 2. 核对 Tauri 默认构建仅启用已验收的 cleanup-basket，绝不把 experimental-* 编入默认发行
const desktopCargo = fs.readFileSync(
  path.join(repoRoot, "apps/desktop/src-tauri/Cargo.toml"),
  "utf8",
);
if (!/^default\s*=\s*\[\s*"cleanup-basket"\s*\]/m.test(desktopCargo)) {
  errors.push(
    'apps/desktop/src-tauri/Cargo.toml must set `default = ["cleanup-basket"]` (and exclude all experimental-* features) for 0.2.0 Preview.',
  );
}

// 2b. 核对本地安全 MCP Server 编译期零写隔离（ADR-009 D02）
const mcpCargo = fs.readFileSync(path.join(repoRoot, "apps/mcp-server/Cargo.toml"), "utf8");
const mcpActiveLines = mcpCargo
  .split(/\r?\n/)
  .filter((line) => !line.trimStart().startsWith("#"))
  .join("\n");
if (/\bcleanup-engine\b/.test(mcpActiveLines) || /\btauri\b/.test(mcpActiveLines)) {
  errors.push(
    "apps/mcp-server/Cargo.toml must not depend on cleanup-engine or tauri (ADR-009 zero-write isolation).",
  );
}
if (!/windows-integration\s*=\s*\{[^}]*default-features\s*=\s*false/.test(mcpActiveLines)) {
  errors.push(
    "apps/mcp-server/Cargo.toml must disable windows-integration default features to exclude Recycle Bin adapters.",
  );
}

// 3. 核对 Git 跟踪文件不含数据库、构建产物、密钥或忽略目录泄漏
const trackedFiles = execFileSync("git", ["ls-files"], {
  cwd: repoRoot,
  encoding: "utf8",
})
  .split(/\r?\n/)
  .filter(Boolean);

const forbiddenPattern = /\.(db|db-shm|db-wal|sqlite|sqlite3|pdb|exe|zip|vhd|vhdx|log)$/i;
const textCheckExt = /\.(ts|tsx|js|mjs|cjs|json|rs|toml|yml|yaml|ps1|md|txt|css|html)$/i;
const hostPathLeakRegex = /[A-Za-z]:[\\/]+Users[\\/]+TreeHey\b/i;
const toolBranchLeakRegex = /\bcodex\//i;
const personalEmailLeakRegex = /2472336312@qq\.com/i;

for (const file of trackedFiles) {
  if (forbiddenPattern.test(file)) {
    errors.push(`Forbidden binary/state artifact tracked in Git: ${file}`);
  }
  if (
    file.startsWith("output/release/") ||
    file.startsWith("output/playwright/") ||
    file === ".env" ||
    file.startsWith(".env.") ||
    file === "AGENTS.md" ||
    file.startsWith(".agents/")
  ) {
    if (file !== ".env.example") {
      errors.push(`Forbidden local/internal file tracked in Git: ${file}`);
    }
  }
  if (textCheckExt.test(file) && file !== "scripts/check-repo-hygiene.mjs") {
    const text = fs.readFileSync(path.join(repoRoot, file), "utf8");
    if (hostPathLeakRegex.test(text)) {
      errors.push(`Hardcoded host user path detected in tracked file: ${file}`);
    }
    if (toolBranchLeakRegex.test(text)) {
      errors.push(`Non-standard tool branch prefix detected in tracked file: ${file}`);
    }
    if (personalEmailLeakRegex.test(text)) {
      errors.push(`Personal email address detected in tracked file: ${file}`);
    }
  }
}

// 4. 核对核心开源文档完整性与相对链接有效性（禁止引用 gitignored 的 output/ 目录）
const requiredDocs = [
  "README.md",
  "README.zh-CN.md",
  "LICENSE",
  "CONTRIBUTING.md",
  "SECURITY.md",
  "CODE_OF_CONDUCT.md",
  "PRIVACY.md",
  "CHANGELOG.md",
  "docs/README.md",
  "docs/i18n/CONTRIBUTING.zh-CN.md",
  "docs/i18n/SECURITY.zh-CN.md",
  "docs/i18n/CODE_OF_CONDUCT.zh-CN.md",
  "crates/README.md",
  "packages/README.md",
  "apps/desktop/README.md",
  "scripts/README.md",
];

const mdLinkRegex = /!?\[[^\]]*\]\(([^)]+)\)/g;
const htmlAttrRegex = /(?:href|src|srcset)="([^"]+)"/g;

let checkedLinks = 0;
for (const relDoc of requiredDocs) {
  const absDoc = path.join(repoRoot, relDoc);
  if (!fs.existsSync(absDoc)) {
    errors.push(`Missing required repository document: ${relDoc}`);
    continue;
  }
  const content = fs.readFileSync(absDoc, "utf8");
  const refs = [
    ...[...content.matchAll(mdLinkRegex)].map((m) => m[1]),
    ...[...content.matchAll(htmlAttrRegex)].map((m) => m[1]),
  ];
  for (const raw of refs) {
    const clean = raw.trim().split("#")[0];
    if (!clean || /^(https?:|mailto:|data:)/.test(clean)) continue;
    checkedLinks += 1;
    const resolved = path.resolve(path.dirname(absDoc), clean);
    if (!fs.existsSync(resolved)) {
      errors.push(`Broken relative link in ${relDoc}: ${raw}`);
      continue;
    }
    const relTarget = path.relative(repoRoot, resolved).replace(/\\/g, "/");
    if (relTarget.startsWith("output/")) {
      errors.push(`Document ${relDoc} links to gitignored path: ${raw}`);
    }
  }
}

if (errors.length > 0) {
  console.error("Repository hygiene check failed:");
  for (const err of errors) console.error(`  - ${err}`);
  process.exit(1);
}

console.warn(
  `Repository hygiene check passed: version ${rootPkg.version}, ${trackedFiles.length} tracked files, ${checkedLinks} doc links verified.`,
);
