"use strict";

const assert = require("node:assert/strict");
const crypto = require("node:crypto");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const test = require("node:test");
const { resolveTarget, sha256File } = require("../bin/codegraph.js");

test("resolveTarget returns a valid release triple for the current host", () => {
  const resolved = resolveTarget();
  assert.match(resolved.target, /^(aarch64|x86_64)-(apple-darwin|unknown-linux-gnu|pc-windows-msvc)$/);
  assert.ok(resolved.ext === "tar.gz" || resolved.ext === "zip");
  assert.ok(resolved.bin === "codegraph" || resolved.bin === "codegraph.exe");
});

test("sha256File computes the exact lowercase hex digest", async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "codegraph-npm-cli-"));
  try {
    const file = path.join(dir, "sample.bin");
    const payload = Buffer.from("codegraph-release-checksum-test\n");
    fs.writeFileSync(file, payload);
    const expected = crypto.createHash("sha256").update(payload).digest("hex");
    assert.equal(await sha256File(file), expected);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
