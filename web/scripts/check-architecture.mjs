// Enforces the dependency rules between crates and packages. Run with `pnpm check:architecture`.
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

process.chdir(fileURLToPath(new URL("../..", import.meta.url)));

const errors = [];

// The workspace crates each crate may depend on.
const CRATES = {
  vault: [],
  markdown: ["vault"],
  index: ["vault", "markdown"],
  turn: ["vault"],
  agents: ["turn", "index"],
  bindings: ["vault", "markdown", "index", "turn", "agents"],
  desktop: ["vault", "markdown", "index", "turn", "agents", "bindings"],
};

const metadata = JSON.parse(
  execFileSync("cargo", ["metadata", "--no-deps", "--format-version", "1"], {
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
  }),
);
for (const crate of metadata.packages) {
  const name = crate.name.replace(/^nomoji-/, "");
  const allowed = CRATES[name];
  if (!allowed) {
    errors.push(`crate ${crate.name} is not in the agreed layout`);
    continue;
  }
  for (const dependency of crate.dependencies) {
    const local = dependency.name.match(/^nomoji-(.+)$/)?.[1];
    if (local && !allowed.includes(local)) errors.push(`crate ${name} must not depend on ${local}`);
    if (name !== "desktop" && /^tauri(-|$)/.test(dependency.name)) {
      errors.push(`crate ${name} must not depend on ${dependency.name}`);
    }
  }
}

// The dependencies, of any kind, each package may declare.
const PACKAGES = {
  web: /./,
  "web/app": /./,
  "web/editor": /^(@codemirror\/|@lezer\/|@nomoji\/ipc$|vitest$)/,
  "web/ipc": /^@tauri-apps\/api$/,
  "web/plugin-api": /^$/,
  "web/plugins/word-count": /^@nomoji\/plugin-api$/,
};

// All TypeScript and its tooling lives in `web/`: docs/decisions/0004-web-directory.md.
const tracked = execFileSync("git", ["ls-files", "-co", "--exclude-standard"], {
  encoding: "utf8",
  maxBuffer: 64 * 1024 * 1024,
}).split("\n");
for (const file of tracked) {
  if (file.startsWith("web/") || !existsSync(file)) continue;
  if (
    /\.([cm]?[jt]sx?|svelte|css|html)$|(^|\/)(package\.json|pnpm-[^/]*\.yaml|biome\.json)$/.test(
      file,
    )
  )
    errors.push(`${file} must live in web/`);
}

for (const file of tracked) {
  if (!file.startsWith("web/") || !file.endsWith("/package.json") || !existsSync(file)) continue;
  const dir = file.slice(0, -"/package.json".length);
  const allowed = PACKAGES[dir];
  if (!allowed) {
    errors.push(`package ${dir} is not in the agreed layout`);
    continue;
  }
  const manifest = JSON.parse(readFileSync(file, "utf8"));
  const dependencies = {
    ...manifest.dependencies,
    ...manifest.peerDependencies,
    ...manifest.devDependencies,
  };
  for (const name of Object.keys(dependencies)) {
    if (!allowed.test(name)) errors.push(`package ${dir} must not depend on ${name}`);
  }
}

// Only `turn` may call the vault write functions: docs/decisions/0002-vault-write-boundary.md.
for (const file of tracked.filter((path) => path.endsWith(".rs"))) {
  if (/^crates\/(turn|vault)\//.test(file) || !existsSync(file)) continue;
  if (readFileSync(file, "utf8").includes("disallowed_methods")) {
    errors.push(`${file} must not override clippy::disallowed_methods`);
  }
}

for (const error of errors) console.error(`architecture: ${error}`);
process.exitCode = errors.length ? 1 : 0;
