#!/usr/bin/env node
"use strict";

const { spawnSync } = require("node:child_process");
const crypto = require("node:crypto");
const fs = require("node:fs");
const https = require("node:https");
const os = require("node:os");
const path = require("node:path");
const pkg = require("../package.json");

const REPO = "y-wenbin/CodeGraph";
const VERSION = `v${pkg.version}`;

function resolveTarget() {
  const platform = process.platform;
  const arch = process.arch;
  if (platform === "darwin" && arch === "arm64") return { target: "aarch64-apple-darwin", ext: "tar.gz", bin: "codegraph" };
  if (platform === "darwin" && arch === "x64") return { target: "x86_64-apple-darwin", ext: "tar.gz", bin: "codegraph" };
  if (platform === "linux" && arch === "x64") return { target: "x86_64-unknown-linux-gnu", ext: "tar.gz", bin: "codegraph" };
  if (platform === "linux" && arch === "arm64") return { target: "aarch64-unknown-linux-gnu", ext: "tar.gz", bin: "codegraph" };
  if (platform === "win32" && arch === "x64") return { target: "x86_64-pc-windows-msvc", ext: "zip", bin: "codegraph.exe" };
  if (platform === "win32" && arch === "arm64") return { target: "aarch64-pc-windows-msvc", ext: "zip", bin: "codegraph.exe" };
  throw new Error(`Unsupported platform/arch: ${platform}/${arch}`);
}

function downloadToFile(url, dest) {
  return new Promise((resolve, reject) => {
    https
      .get(url, { headers: { "User-Agent": "codegraph-npm-wrapper" } }, (res) => {
        if (res.statusCode >= 300 && res.statusCode < 400 && res.headers.location) {
          return resolve(downloadToFile(res.headers.location, dest));
        }
        if (res.statusCode !== 200) {
          return reject(new Error(`Download failed (${res.statusCode}): ${url}`));
        }
        const out = fs.createWriteStream(dest);
        res.pipe(out);
        out.on("finish", () => out.close(resolve));
        out.on("error", reject);
      })
      .on("error", reject);
  });
}

function downloadText(url) {
  return new Promise((resolve, reject) => {
    https
      .get(url, { headers: { "User-Agent": "codegraph-npm-wrapper" } }, (res) => {
        if (res.statusCode >= 300 && res.statusCode < 400 && res.headers.location) {
          return resolve(downloadText(res.headers.location));
        }
        if (res.statusCode !== 200) {
          return reject(new Error(`Checksum download failed (${res.statusCode}): ${url}`));
        }
        const chunks = [];
        res.on("data", (c) => chunks.push(c));
        res.on("end", () => resolve(Buffer.concat(chunks).toString("utf8")));
        res.on("error", reject);
      })
      .on("error", reject);
  });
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

async function ensureBinary() {
  const { target, ext, bin } = resolveTarget();
  const cacheDir = path.join(os.homedir(), ".codegraph", "bin", VERSION, target);
  const binPath = path.join(cacheDir, bin);
  if (fs.existsSync(binPath)) return binPath;

  fs.mkdirSync(cacheDir, { recursive: true });
  const assetName = `codegraph-${target}.${ext}`;
  const archive = path.join(cacheDir, assetName);
  const url = `https://github.com/${REPO}/releases/download/${VERSION}/${assetName}`;

  try {
    await downloadToFile(url, archive);
    await verifyChecksum(archive, `${url}.sha256`, assetName);

    if (ext === "tar.gz") {
      const r = spawnSync("tar", ["-xzf", archive, "-C", cacheDir], { stdio: "inherit" });
      if (r.status !== 0) throw new Error("Failed to extract tar.gz release archive");
      fs.chmodSync(binPath, 0o755);
    } else {
      const r = spawnSync(
        "powershell",
        ["-NoProfile", "-Command", `Expand-Archive -Path '${archive}' -DestinationPath '${cacheDir}' -Force`],
        { stdio: "inherit" }
      );
      if (r.status !== 0) throw new Error("Failed to extract zip release archive");
    }
  } finally {
    fs.rmSync(archive, { force: true });
  }
  return binPath;
}

if (require.main === module) {
  (async () => {
    try {
      const binPath = await ensureBinary();
      const res = spawnSync(binPath, process.argv.slice(2), { stdio: "inherit" });
      process.exit(res.status ?? 1);
    } catch (err) {
      console.error(`[codegraph] ${err.message}`);
      process.exit(1);
    }
  })();
} else {
  module.exports = { resolveTarget, sha256File, verifyChecksum };
}
