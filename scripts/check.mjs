// Everything CI checks, runnable locally with `pnpm check`.
import { execSync } from "node:child_process";
import { readFileSync } from "node:fs";

const run = (cmd) => execSync(cmd, { stdio: "inherit" });

// Colours live in packages/tokens only: a raw colour in app styles is a bug.
const styles = readFileSync("apps/web/src/styles.css", "utf8");
const raw = styles
  .split("\n")
  .flatMap((line, i) => (/#[0-9a-f]{3,8}\b|rgb\(\d/i.test(line) ? [`  styles.css:${i + 1} ${line.trim()}`] : []));
if (raw.length) {
  console.error(`Raw colours found; use a token from packages/tokens instead:\n${raw.join("\n")}`);
  process.exit(1);
}

run("node packages/tokens/build.mjs");
run("git diff --exit-code -- apps/web/src/tokens.css apps/tv/app/src/main/kotlin/flux/tv/Tokens.kt");
run("pnpm exec biome check .");
run("pnpm --filter @flux/web typecheck");
run("cargo fmt --check");
run("cargo clippy --all-targets -- -D warnings");
run("cargo test --quiet");
