#!/usr/bin/env node
// Pack and publish @agentskillspro/skillsarena and its per-platform binary
// packages. Packing and publishing are separate steps, with smoke.mjs in
// between, so the exact tarballs that were tested are the ones that get published.
//
//   node packages/npm/publish.mjs pack <artifacts-dir> <version> <out-dir>
//   node packages/npm/smoke.mjs <out-dir> <version>
//   node packages/npm/publish.mjs publish <out-dir> <version> [--dry-run] [--provenance]
//
// <artifacts-dir> holds the release archives (skillsarena-linux-x86_64.tar.gz, ...).
// `pack` writes one .tgz per package plus manifest.json (publish order) to <out-dir>.
// `publish` skips versions already on npm, so re-running is safe.

import { execFileSync } from "node:child_process";
import { chmodSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const USAGE = `usage:
  publish.mjs pack <artifacts-dir> <version> <out-dir>
  publish.mjs publish <out-dir> <version> [--dry-run] [--provenance]`;

const [mode, ...rest] = process.argv.slice(2);
const here = dirname(fileURLToPath(import.meta.url));
const isWin = process.platform === "win32";

// release archive name -> npm os/cpu
const PLATFORMS = [
  { archive: "linux-x86_64", os: "linux", cpu: "x64", ext: "tar.gz" },
  { archive: "linux-arm64", os: "linux", cpu: "arm64", ext: "tar.gz" },
  { archive: "darwin-x86_64", os: "darwin", cpu: "x64", ext: "tar.gz" },
  { archive: "darwin-arm64", os: "darwin", cpu: "arm64", ext: "tar.gz" },
  { archive: "windows-x86_64", os: "win32", cpu: "x64", ext: "zip" },
];
const WRAPPER = "@agentskillspro/skillsarena";
const platformPackage = (p) => `${WRAPPER}-${p.os}-${p.cpu}`;

// npm is npm.cmd on Windows, which execFile can only start through a shell.
const npm = (args, opts = {}) =>
  execFileSync(isWin ? "npm.cmd" : "npm", args, { stdio: "inherit", shell: isWin, ...opts });
const run = (cmd, args, opts = {}) => execFileSync(cmd, args, { stdio: "inherit", ...opts });

function die(msg) {
  console.error(msg);
  process.exit(1);
}

/** `npm pack` <dir> into <out>; returns the tarball's file name. */
function pack(dir, out) {
  const json = npm(["pack", "--json", "--ignore-scripts", "--pack-destination", out], {
    cwd: dir,
    stdio: ["ignore", "pipe", "inherit"],
  });
  return JSON.parse(json.toString())[0].filename;
}

function packAll(artifacts, version, out) {
  mkdirSync(out, { recursive: true });
  const manifest = [];
  const optionalDependencies = {};

  for (const p of PLATFORMS) {
    const name = platformPackage(p);
    optionalDependencies[name] = version;

    const dir = mkdtempSync(join(tmpdir(), `skillsarena-npm-${p.os}-${p.cpu}-`));
    const bin = join(dir, "bin");
    mkdirSync(bin);
    const archive = resolve(artifacts, `skillsarena-${p.archive}.${p.ext}`);
    if (!existsSync(archive)) die(`missing release archive ${archive}`);
    const exeName = p.os === "win32" ? "skillsarena.exe" : "skillsarena";
    // Extract only the executable.
    if (p.ext === "zip") run("unzip", ["-q", "-o", archive, exeName, "-d", bin]);
    else run("tar", ["-xzf", archive, "-C", bin, exeName]);
    const exe = join(bin, exeName);
    if (!existsSync(exe)) die(`${archive} has no ${exeName}`);
    chmodSync(exe, 0o755);

    writeFileSync(
      join(dir, "package.json"),
      JSON.stringify(
        {
          name,
          version,
          description: `skillsarena binary for ${p.os}-${p.cpu}. Install ${WRAPPER} instead.`,
          homepage: "https://skillsarena.agentskillspro.com",
          repository: { type: "git", url: "git+https://github.com/agentskillspro/skillsarena.git" },
          license: "MIT",
          os: [p.os],
          cpu: [p.cpu],
          files: ["bin"],
          preferUnplugged: true,
        },
        null,
        2,
      ),
    );
    manifest.push({ name, file: pack(dir, out), os: p.os, cpu: p.cpu });
  }

  // Wrapper: build from the lockfile, then stamp the version and pin the
  // platform packages in a copy (so the source package.json stays untouched).
  const wrapperSrc = join(here, "skillsarena");
  npm(["ci", "--ignore-scripts", "--no-audit", "--no-fund"], { cwd: wrapperSrc });
  npm(["run", "build"], { cwd: wrapperSrc });
  const wrapper = mkdtempSync(join(tmpdir(), "skillsarena-npm-wrapper-"));
  for (const f of ["package.json", "README.md", "dist"]) {
    cpSync(join(wrapperSrc, f), join(wrapper, f), { recursive: true });
  }
  const pkgPath = join(wrapper, "package.json");
  const pkg = JSON.parse(readFileSync(pkgPath, "utf8"));
  pkg.version = version;
  pkg.optionalDependencies = optionalDependencies;
  delete pkg.scripts?.prepublishOnly; // already built; the tarball is published as is
  writeFileSync(pkgPath, JSON.stringify(pkg, null, 2) + "\n");
  manifest.push({ name: pkg.name, file: pack(wrapper, out) });

  writeFileSync(join(out, "manifest.json"), JSON.stringify({ version, packages: manifest }, null, 2) + "\n");
  console.log(`packed ${manifest.length} packages into ${out}`);
}

function readManifest(out, version) {
  const m = JSON.parse(readFileSync(join(out, "manifest.json"), "utf8"));
  if (m.version !== version) die(`${out}/manifest.json is for ${m.version}, not ${version}`);
  return m.packages;
}

function published(name, version) {
  try {
    npm(["view", `${name}@${version}`, "version"], { stdio: "pipe" });
    return true;
  } catch {
    return false;
  }
}

function publishAll(out, version, flags) {
  const extra = [];
  if (flags.includes("--dry-run")) extra.push("--dry-run");
  if (flags.includes("--provenance")) extra.push("--provenance");
  if (version.includes("-")) extra.push("--tag", "next"); // npm requires a tag for prereleases
  // Platform packages first, the wrapper (which depends on them) last.
  for (const p of readManifest(out, version)) {
    if (published(p.name, version)) {
      console.log(`${p.name}@${version} already published, skipping`);
      continue;
    }
    npm(["publish", resolve(out, p.file), "--access", "public", "--ignore-scripts", ...extra]);
  }
}

switch (mode) {
  case "pack": {
    const [artifacts, version, out] = rest;
    if (!artifacts || !version || !out) die(USAGE);
    packAll(artifacts, version, resolve(out));
    break;
  }
  case "publish": {
    const [out, version, ...flags] = rest;
    if (!out || !version) die(USAGE);
    publishAll(resolve(out), version, flags);
    break;
  }
  default:
    die(USAGE);
}
