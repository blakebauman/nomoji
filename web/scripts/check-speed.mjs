// Fails if the core is too slow, or much slower than an earlier commit. Run with
// `pnpm check:speed [commit]`.
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

/** The most each measurement may take on 10,000 notes, in milliseconds. */
const LIMITS = {
  "open a new vault": 2000,
  "open it again": 2000,
  "search (95th percentile)": 100,
};
/** How much slower than the earlier commit is too slow. */
const SLOWDOWN = 1.2;
/** Differences smaller than this, in milliseconds, are noise. */
const NOISE = 2;
const ROUNDS = 7;

const root = fileURLToPath(new URL("../..", import.meta.url));
const temp = mkdtempSync(join(tmpdir(), "nomoji-speed-"));
const run = (command, args, options = {}) =>
  execFileSync(command, args, {
    cwd: root,
    encoding: "utf8",
    stdio: ["ignore", "pipe", "inherit"],
    ...options,
  });

/** Builds the benchmark in `source`. Returns the program, or `null` if it has none. */
function build(source) {
  if (!existsSync(join(source, "crates/bindings/examples/speed.rs"))) return null;
  const target = join(source, "target");
  run("cargo", ["build", "-q", "--release", "-p", "nomoji-bindings", "--example", "speed"], {
    cwd: source,
    env: { ...process.env, CARGO_TARGET_DIR: target },
  });
  return join(target, "release/examples", process.platform === "win32" ? "speed.exe" : "speed");
}

const earlier = process.argv[2];
const checkout = join(temp, "earlier");
let failed = false;
try {
  const now = build(root);
  let before = null;
  if (earlier) {
    run("git", ["worktree", "add", "--detach", checkout, earlier]);
    before = build(checkout);
    if (!before) console.log(`${earlier} has no speed check to compare with.`);
  }

  const vault = join(temp, "vault");
  run(now, ["generate", vault]);
  const programs = before ? { before, now } : { now };
  const best = { before: {}, now: {} };
  // Taking turns spreads any change in how busy the machine is over both.
  for (let round = 0; round < ROUNDS; round++) {
    for (const [name, program] of Object.entries(programs)) {
      const results = JSON.parse(run(program, ["measure", vault]));
      for (const [what, ms] of Object.entries(results)) {
        best[name][what] = Math.min(ms, best[name][what] ?? Number.POSITIVE_INFINITY);
      }
    }
  }

  for (const [what, ms] of Object.entries(best.now)) {
    const old = best.before[what];
    const limit = LIMITS[what];
    const problems = [];
    if (limit !== undefined && ms > limit) problems.push(`over the limit of ${limit} ms`);
    if (old !== undefined && ms > old * SLOWDOWN && ms - old > NOISE) {
      problems.push(`${Math.round((ms / old - 1) * 100)}% slower`);
    }
    const was = old === undefined ? "" : ` (was ${old.toFixed(1)} ms)`;
    const line = `${what}: ${ms.toFixed(1)} ms${was}`;
    if (problems.length) failed = true;
    console.log(problems.length ? `${line}: TOO SLOW, ${problems.join(" and ")}` : line);
  }
} finally {
  if (existsSync(checkout)) run("git", ["worktree", "remove", "--force", checkout]);
  rmSync(temp, { recursive: true, force: true });
}
process.exitCode = failed ? 1 : 0;
