"use strict";

const assert = require("node:assert/strict");
const { spawn, spawnSync } = require("node:child_process");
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

// The remaining tests install a fake release: a shell script that answers over stdio like the server.
const FAKE_SERVER = `#!/bin/sh
[ "$1" = wait ] && { trap 'echo stopped; exit 7' TERM; echo ready; while :; do sleep 0.05; done; }
echo "args:$*"
cat
`;

function sandbox(t) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "codegraph npm cli "));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const release = path.join(dir, "release");
  fs.mkdirSync(release);
  fs.writeFileSync(path.join(release, "codegraph"), FAKE_SERVER, { mode: 0o755 });
  const archive = path.join(dir, "release.tar.gz");
  assert.equal(spawnSync("tar", ["-czf", archive, "-C", release, "codegraph"]).status, 0);

  // An extractor that is as badly behaved as possible: it reads stdin and prints to stdout
  const fakeBin = path.join(dir, "fake-bin");
  fs.mkdirSync(fakeBin);
  const realTar = spawnSync("sh", ["-c", "command -v tar"]).stdout.toString().trim();
  fs.writeFileSync(path.join(fakeBin, "tar"), `#!/bin/sh\ncat\necho noise\nexec ${realTar} "$@"\n`, { mode: 0o755 });

  const runner = path.join(dir, "run.js");
  fs.writeFileSync(
    runner,
    `require(${JSON.stringify(path.resolve(__dirname, "../bin/codegraph.js"))}).main({
      home: ${JSON.stringify(path.join(dir, "home"))},
      fetchArchive: async (_name, dest) => {
        require("node:fs").appendFileSync(${JSON.stringify(path.join(dir, "downloads"))}, "x");
        await new Promise((r) => setTimeout(r, 100));
        require("node:fs").copyFileSync(${JSON.stringify(archive)}, dest);
      },
    });`
  );
  const start = (...args) => {
    const child = spawn(process.execPath, [runner, ...args], {
      env: { ...process.env, PATH: `${fakeBin}${path.delimiter}${process.env.PATH}` },
    });
    t.after(() => {
      child.stdin.destroy();
      child.kill("SIGKILL");
    });
    return child;
  };
  return { dir, start, downloads: () => fs.readFileSync(path.join(dir, "downloads"), "utf8").length };
}

function finish(child, input) {
  return new Promise((resolve) => {
    let out = "";
    child.stdout.on("data", (d) => (out += d));
    child.on("close", (code, signal) => resolve({ out, code, signal }));
    if (input !== undefined) child.stdin.end(input);
  });
}

const posix = { timeout: 15_000, skip: process.platform === "win32" && "needs a POSIX shell" };
const REQUEST = '{"jsonrpc":"2.0","id":1,"method":"initialize"}\n';

test("first run passes stdin through and prints nothing of its own on stdout", posix, async (t) => {
  const box = sandbox(t);
  const first = await finish(box.start("mcp"), REQUEST);
  assert.deepEqual(first, { out: `args:mcp\n${REQUEST}`, code: 0, signal: null });
  await finish(box.start("mcp"), REQUEST);
  assert.equal(box.downloads(), 1, "the second run uses the cached binary");
});

test("harnesses starting at the same time all get a working server", posix, async (t) => {
  const box = sandbox(t);
  const runs = await Promise.all(Array.from({ length: 5 }, () => finish(box.start("mcp"), REQUEST)));
  for (const run of runs) assert.equal(run.out, `args:mcp\n${REQUEST}`);
  const cache = path.join(box.dir, "home", ".codegraph", "bin");
  const files = fs.readdirSync(cache, { recursive: true }).filter((f) => path.basename(f).startsWith(".install-"));
  assert.deepEqual(files, [], "no temporary folders are left behind");
});

test("stopping the launcher stops the server and keeps its exit code", posix, async (t) => {
  const child = sandbox(t).start("wait");
  const done = finish(child);
  await new Promise((resolve) => child.stdout.once("data", resolve));
  child.kill("SIGTERM");
  const { out, code } = await done;
  assert.equal(out, "ready\nstopped\n");
  assert.equal(code, 7);
});
