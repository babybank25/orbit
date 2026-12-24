// Release build without an installer bundle.
//
// rustc embeds absolute source paths (cargo registry, repo folder) in panic
// messages, which would publish the builder's Windows user name inside the exe.
// Remap those prefixes.
import { spawnSync } from "node:child_process";
import { homedir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const repo = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const cargoHome = process.env.CARGO_HOME ?? join(homedir(), ".cargo");

// rustc applies the last matching remap, so the more specific prefixes come last.
const pathFlags = [
  `--remap-path-prefix=${homedir()}=~`,
  `--remap-path-prefix=${cargoHome}=cargo`,
  `--remap-path-prefix=${repo}=orbit`,
];
// Cargo ignores RUSTFLAGS once the encoded form is set, so carry it over.
const inherited =
  process.env.CARGO_ENCODED_RUSTFLAGS?.split("\x1f") ??
  process.env.RUSTFLAGS?.split(" ") ??
  [];

const result = spawnSync(
  process.execPath,
  [join(repo, "node_modules/@tauri-apps/cli/tauri.js"), "build", "--no-bundle", ...process.argv.slice(2)],
  {
    cwd: repo,
    stdio: "inherit",
    env: {
      ...process.env,
      CARGO_ENCODED_RUSTFLAGS: [...inherited.filter(Boolean), ...pathFlags].join("\x1f"),
    },
  },
);

if (result.error) console.error(result.error.message);
process.exit(result.status ?? 1);
