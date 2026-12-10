import { execFileSync, execSync } from "node:child_process";

/** Builds once up front, so that no test spends its time compiling. */
export default function buildBridge() {
  for (const [crate, example] of [
    ["nomoji-desktop", "e2e-bridge"],
    ["nomoji-turn", "agent-turn"],
  ] as const) {
    execFileSync("cargo", ["build", "-q", "-p", crate, "--example", example], { stdio: "inherit" });
  }
  execSync("pnpm --filter @nomoji/plugin-word-count build", { stdio: "inherit" });
}
