#!/usr/bin/env node
"use strict";

const { spawn, spawnSync } = require("node:child_process");
const crypto = require("node:crypto");
const fs = require("node:fs");
const https = require("node:https");
const os = require("node:os");
const path = require("node:path");
const { pipeline } = require("node:stream/promises");
const pkg = require("../package.json");

const REPO = "y-wenbin/the-cartographer";
const VERSION = `v${pkg.version}`;
const MAX_REDIRECTS = 5;
const STALL_TIMEOUT_MS = 30_000;

function resolveTarget() {
  const platform = process.platform;
  const arch = process.arch;
  if (platform === "darwin" && arch === "arm64") return { target: "aarch64-apple-darwin", ext: "tar.gz", bin: "the-cartographer" };
  if (platform === "darwin" && arch === "x64") return { target: "x86_64-apple-darwin", ext: "tar.gz", bin: "the-cartographer" };
  if (platform === "linux" && arch === "x64") return { target: "x86_64-unknown-linux-gnu", ext: "tar.gz", bin: "the-cartographer" };
  if (platform === "linux" && arch === "arm64") return { target: "aarch64-unknown-linux-gnu", ext: "tar.gz", bin: "the-cartographer" };
  if (platform === "win32" && arch === "x64") return { target: "x86_64-pc-windows-msvc", ext: "zip", bin: "the-cartographer.exe" };
  if (platform === "win32" && arch === "arm64") return { target: "aarch64-pc-windows-msvc", ext: "zip", bin: "the-cartographer.exe" };
  throw new Error(`Unsupported platform/arch: ${platform}/${arch}`);
}

function openUrl(url, redirectsLeft = MAX_REDIRECTS) {
  return new Promise((resolve, reject) => {
    const req = https.get(url, { headers: { "User-Agent": "cartographer-npm-wrapper" } }, (res) => {
      if (res.statusCode >= 300 && res.statusCode < 400 && res.headers.location) {
        res.resume();
        if (redirectsLeft === 0) return reject(new Error(`Too many redirects: ${url}`));
        const next = new URL(res.headers.location, url).href;
        return resolve(openUrl(next, redirectsLeft - 1));
      }
      if (res.statusCode !== 200) {
        res.resume();
        return reject(new Error(`Download failed (${res.statusCode}): ${url}`));
      }
      resolve(res);
    });
    req.setTimeout(STALL_TIMEOUT_MS, () => req.destroy(new Error(`Download stalled: ${url}`)));
    req.on("error", reject);
  });
}

async function downloadToFile(url, dest) {
  await pipeline(await openUrl(url), fs.createWriteStream(dest));
}

async function downloadText(url) {
  const chunks = [];
  for await (const chunk of await openUrl(url)) chunks.push(chunk);
  return Buffer.concat(chunks).toString("utf8");
}

function sha256File(filePath) {
  return new Promise((resolve, reject) => {
    const hash = crypto.createHash("sha256");
    const stream = fs.createReadStream(filePath);
    stream.on("data", (chunk) => hash.update(chunk));
    stream.on("end", () => resolve(hash.digest("hex")));
    stream.on("error", reject);
  });
}

async function verifyChecksum(archivePath, checksumUrl, assetName) {
  const checksumBody = (await downloadText(checksumUrl)).trim();
  const expected = (checksumBody.split(/\s+/)[0] || "").trim().toLowerCase();
  if (!/^[0-9a-f]{64}$/.test(expected)) {
    throw new Error(`Invalid SHA-256 checksum payload from ${checksumUrl}`);
  }
  const actual = await sha256File(archivePath);
  if (actual !== expected) {
    fs.rmSync(archivePath, { force: true });
    throw new Error(
      `SHA-256 checksum mismatch for ${assetName}: expected ${expected}, got ${actual}`
    );
  }
}

async function fetchRelease(assetName, archive) {
  const url = `https://github.com/${REPO}/releases/download/${VERSION}/${assetName}`;
  console.error(`[the-cartographer] Downloading ${VERSION} (first run only)...`);
  await downloadToFile(url, archive);
  await verifyChecksum(archive, `${url}.sha256`, assetName);
}

function extract(archive, ext, dir) {
  // The harness talks to the MCP server over our stdin and stdout, so the extractor must not read the
  // one or write to the other. Its messages go to stderr.
  const stdio = ["ignore", 2, 2];
  let r;
  if (ext === "tar.gz") {
    r = spawnSync("tar", ["-xzf", archive, "-C", dir], { stdio });
  } else {
    const quote = (p) => `'${p.replace(/'/g, "''")}'`;
    const script =
      "$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'; " +
      `Expand-Archive -LiteralPath ${quote(archive)} -DestinationPath ${quote(dir)} -Force`;
    r = spawnSync("powershell", ["-NoProfile", "-NonInteractive", "-Command", script], { stdio });
  }
  if (r.status !== 0) {
    throw new Error(`Failed to extract ${path.basename(archive)}${r.error ? `: ${r.error.message}` : ""}`);
  }
}

/** The folder that the program itself uses: the one from before the rename only where the new one is missing. */
function sharedFolder(home) {
  const [current, old] = [".cartographer", ".codegraph"].map((name) => path.join(home, name));
  return !fs.existsSync(current) && fs.existsSync(old) ? old : current;
}

async function ensureBinary({ home = os.homedir(), fetchArchive = fetchRelease } = {}) {
  const { target, ext, bin } = resolveTarget();
  const cacheDir = path.join(sharedFolder(home), "bin", VERSION, target);
  const binPath = path.join(cacheDir, bin);
  if (fs.existsSync(binPath)) return binPath;

  // Several harnesses can start us at once. Each prepares its own copy and moves it into place in one
  // step, so nobody ever runs a half-written binary.
  fs.mkdirSync(cacheDir, { recursive: true });
  const workDir = fs.mkdtempSync(path.join(cacheDir, ".install-"));
  try {
    const assetName = `the-cartographer-${target}.${ext}`;
    const archive = path.join(workDir, assetName);
    await fetchArchive(assetName, archive);
    extract(archive, ext, workDir);
    const extracted = path.join(workDir, bin);
    fs.chmodSync(extracted, 0o755);
    try {
      fs.renameSync(extracted, binPath);
    } catch (err) {
      // Windows refuses to replace a running executable: another process installed it first
      if (!fs.existsSync(binPath)) throw err;
    }
  } finally {
    fs.rmSync(workDir, { recursive: true, force: true });
  }
  return binPath;
}

async function main(options) {
  try {
    const binPath = await ensureBinary(options);
    const child = spawn(binPath, process.argv.slice(2), { stdio: "inherit" });
    const signals = ["SIGINT", "SIGTERM", "SIGHUP"];
    const forward = (signal) => child.kill(signal);
    for (const signal of signals) process.on(signal, forward);
    child.on("error", (err) => {
      console.error(`[the-cartographer] Could not start ${binPath}: ${err.message}`);
      process.exit(1);
    });
    child.on("exit", (code, signal) => {
      if (!signal) process.exit(code);
      // End the same way the child did, so that callers see the signal
      for (const s of signals) process.removeListener(s, forward);
      process.kill(process.pid, signal);
    });
  } catch (err) {
    console.error(`[the-cartographer] ${err.message}`);
    process.exit(1);
  }
}

if (require.main === module) {
  main();
} else {
  module.exports = { resolveTarget, sha256File, verifyChecksum, ensureBinary, main };
}
