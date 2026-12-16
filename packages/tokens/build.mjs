// Turns tokens.json, the single source of the Signal look, into one file per
// front end. Run `pnpm tokens` after editing it; CI fails if the outputs are stale.
import { readFileSync, writeFileSync } from "node:fs";

const here = (path) => new URL(path, import.meta.url);
const tokens = JSON.parse(readFileSync(here("./tokens.json"), "utf8"));

const lines = [
  ...Object.entries(tokens.color).map(([name, value]) => `  --${name}: ${value};`),
  ...Object.entries(tokens.font).map(([name, value]) => `  --${name}: "${value} Variable", system-ui, sans-serif;`),
  ...Object.entries(tokens.radius).map(([name, value]) => `  --radius-${name}: ${value}px;`),
];

writeFileSync(
  here("../../apps/web/src/tokens.css"),
  `/* Generated from packages/tokens/tokens.json. Do not edit. */\n:root {\n${lines.join("\n")}\n}\n`,
);

// Android has no CSS: the same values as Kotlin constants for the television app.
const pascal = (name) => name.replace(/(^|-)(\w)/g, (_, _dash, letter) => letter.toUpperCase());
const kotlin = [
  ...Object.entries(tokens.color).map(
    ([name, value]) => `    val ${pascal(name)} = Color(0xFF${value.slice(1).toUpperCase()})`,
  ),
  ...Object.entries(tokens.radius).map(([name, value]) => `    val Radius${pascal(name)} = ${value}.dp`),
];

writeFileSync(
  here("../../apps/tv/app/src/main/kotlin/flux/tv/Tokens.kt"),
  `// Generated from packages/tokens/tokens.json. Do not edit.\npackage flux.tv\n\nimport androidx.compose.ui.graphics.Color\nimport androidx.compose.ui.unit.dp\n\nobject Tokens {\n${kotlin.join("\n")}\n}\n`,
);
