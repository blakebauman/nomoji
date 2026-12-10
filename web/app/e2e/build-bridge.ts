import { execFileSync } from "node:child_process";

/** Builds once up front, so that no test spends its timeout compiling. */
export default function buildBridge() {
  execFileSync("cargo", ["build", "-q", "-p", "nomoji-desktop", "--example", "e2e-bridge"], {
    stdio: "inherit",
  });
}
