#!/usr/bin/env node
// Install the packed npm tarballs (from `publish.mjs pack`) into a scratch
// project, like a user's, and check that the installed CLI really works:
// the version, exit-code forwarding, and an offline challenge run.
//
//   node packages/npm/smoke.mjs <pack-dir> <version>
//
// Only the wrapper and this machine's platform package are installed from
// <pack-dir>; the other platform packages are optional dependencies that
// aren't on npm yet, so npm skips them. Nothing here needs the network
// beyond npm itself, or a model: runs use the offline `fake` runner.

import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const [packArg, version] = process.argv.slice(2);
if (!packArg || !version) {
  console.error("usage: smoke.mjs <pack-dir> <version>");
  process.exit(2);
}
const packDir = resolve(packArg);
const isWin = process.platform === "win32";

const manifest = JSON.parse(readFileSync(join(packDir, "manifest.json"), "utf8"));
if (manifest.version !== version) {
  console.error(`${packDir}/manifest.json is for ${manifest.version}, not ${version}`);
  process.exit(1);
}
const wrapper = manifest.packages.find((p) => p.name === "@agentskillspro/skillsarena");
const platform = manifest.packages.find((p) => p.os === process.platform && p.cpu === process.arch);
if (!wrapper || !platform) {
  console.error(`no wrapper or ${process.platform}-${process.arch} package in ${packDir}`);
  process.exit(1);
}

let failures = 0;
function check(what, ok, detail = "") {
  console.log(`${ok ? "ok  " : "FAIL"} ${what}`);
  if (!ok) {
    failures++;
    if (detail) console.log(detail.replace(/^/gm, "     "));
  }
}

const project = mkdtempSync(join(tmpdir(), "skillsarena-npm-smoke-"));
writeFileSync(join(project, "package.json"), JSON.stringify({ name: "smoke", private: true }) + "\n");
console.log(`installing ${wrapper.file} and ${platform.file} into ${project}`);
const install = spawnSync(
  isWin ? "npm.cmd" : "npm",
  ["install", "--no-audit", "--no-fund", "--ignore-scripts", join(packDir, wrapper.file), join(packDir, platform.file)],
  { cwd: project, stdio: "inherit", shell: isWin },
);
if (install.status !== 0) {
  console.error("npm install failed");
  process.exit(1);
}

// A clean environment: no override binary, no saved logins, no model.
const env = { ...process.env, SKILLSARENA_BINARY: "", SKILLSARENA_HOME: join(project, ".skillsarena") };
delete env.SKILLSARENA_LLM;
delete env.SKILLSARENA_URL;

// 1. The bin shim npm created (skillsarena / skillsarena.cmd) runs and reports the version.
const shim = join(project, "node_modules", ".bin", isWin ? "skillsarena.cmd" : "skillsarena");
const v = spawnSync(shim, ["--version"], { cwd: project, encoding: "utf8", shell: isWin, env });
check(`skillsarena --version reports ${version}`, v.status === 0 && v.stdout.includes(version), `${v.stdout}${v.stderr}`);

// The wrapper entry point, run directly so exit codes are exact.
const entry = join(project, "node_modules", "@agentskillspro", "skillsarena", "dist", "index.js");
const sa = (args) => spawnSync(process.execPath, [entry, ...args], { cwd: project, encoding: "utf8", env });

// 2. Exit codes are forwarded: a valid skill lints clean (0), a broken one fails (1).
const good = join(project, "skills", "csv-dates");
mkdirSync(good, { recursive: true });
writeFileSync(
  join(good, "SKILL.md"),
  "---\nname: csv-dates\ndescription: Fix dates in CSV files. Use when the user asks to clean up dates in a CSV.\n---\n\nRewrite every date as YYYY-MM-DD.\n",
);
const bad = join(project, "skills", "broken");
mkdirSync(bad, { recursive: true });
writeFileSync(join(bad, "SKILL.md"), "No frontmatter here.\n");
const pass = sa(["lint", good]);
check("lint on a valid skill exits 0", pass.status === 0, `${pass.status}\n${pass.stdout}${pass.stderr}`);
const fail = sa(["lint", bad]);
check("lint on a broken skill exits 1", fail.status === 1, `${fail.status}\n${fail.stdout}${fail.stderr}`);

// 3. The built-in challenges are in the binary, and a run works offline.
const list = sa(["challenge", "list", "--json"]);
check("challenge list includes core/csv-dates", list.status === 0 && list.stdout.includes("core/csv-dates"), `${list.stdout}${list.stderr}`);
const run = sa(["challenge", "run", "core/csv-dates", "--runner", "fake", "--json"]);
let report = null;
try {
  report = JSON.parse(run.stdout);
} catch {
  // reported below
}
check(
  "challenge run --runner fake produces a scored report",
  report?.challenge_id === "core/csv-dates" && report?.outcome?.status === "scored",
  `${run.status}\n${run.stdout}${run.stderr}`,
);

if (failures) {
  console.error(`${failures} check(s) failed`);
  process.exit(1);
}
console.log("npm packages work");
