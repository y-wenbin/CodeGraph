"use strict";

const assert = require("node:assert/strict");
const { spawn, spawnSync } = require("node:child_process");
const crypto = require("node:crypto");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const test = require("node:test");
const { resolveTarget, sha256File } = require("../bin/the-cartographer.js");

test("resolveTarget returns a valid release triple for the current host", () => {
  const resolved = resolveTarget();
  assert.match(resolved.target, /^(aarch64|x86_64)-(apple-darwin|unknown-linux-gnu|pc-windows-msvc)$/);
  assert.ok(resolved.ext === "tar.gz" || resolved.ext === "zip");
  assert.ok(resolved.bin === "the-cartographer" || resolved.bin === "the-cartographer.exe");
});

test("sha256File computes the exact lowercase hex digest", async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "cartographer-npm-cli-"));
  try {
    const file = path.join(dir, "sample.bin");
    const payload = Buffer.from("cartographer-release-checksum-test\n");
    fs.writeFileSync(file, payload);
    const expected = crypto.createHash("sha256").update(payload).digest("hex");
    assert.equal(await sha256File(file), expected);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("the package is a complete Qwen Code extension", () => {
  const root = path.resolve(__dirname, "..");
  const packed = spawnSync("npm", ["pack", "--dry-run", "--json"], {
    cwd: root,
    encoding: "utf8",
    shell: process.platform === "win32",
  });
  assert.equal(packed.status, 0, packed.stderr);
  const files = JSON.parse(packed.stdout)[0].files.map((f) => f.path).sort();
  assert.deepEqual(files, [
    "README.md",
    "bin/the-cartographer.js",
    "mcp.json",
    "package.json",
    "plugin.json",
    "skills/cartographer-orient/SKILL.md",
    "skills/cartographer-product/SKILL.md",
    "skills/cartographer-safe-edit/SKILL.md",
  ]);
  const server = require("../mcp.json").mcpServers["the-cartographer"];
  assert.ok(files.includes(server.args[0].replace("${PLUGIN_ROOT}/", "")));
});

// The remaining tests install a fake release: a shell script that answers over stdio like the server.
const FAKE_SERVER = `#!/bin/sh
[ "$1" = wait ] && { trap 'echo stopped; exit 7' TERM; echo ready; while :; do sleep 0.05; done; }
echo "args:$*"
cat
`;

function sandbox(t) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "the-cartographer npm cli "));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const release = path.join(dir, "release");
  fs.mkdirSync(release);
  fs.writeFileSync(path.join(release, "the-cartographer"), FAKE_SERVER, { mode: 0o755 });
  const archive = path.join(dir, "release.tar.gz");
  assert.equal(spawnSync("tar", ["-czf", archive, "-C", release, "the-cartographer"]).status, 0);

  // An extractor that is as badly behaved as possible: it reads stdin and prints to stdout
  const fakeBin = path.join(dir, "fake-bin");
  fs.mkdirSync(fakeBin);
  const realTar = spawnSync("sh", ["-c", "command -v tar"]).stdout.toString().trim();
  fs.writeFileSync(path.join(fakeBin, "tar"), `#!/bin/sh\ncat\necho noise\nexec ${realTar} "$@"\n`, { mode: 0o755 });

  const runner = path.join(dir, "run.js");
  fs.writeFileSync(
    runner,
    `require(${JSON.stringify(path.resolve(__dirname, "../bin/the-cartographer.js"))}).main({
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
  const cache = path.join(box.dir, "home", ".cartographer", "bin");
  const files = fs.readdirSync(cache, { recursive: true }).filter((f) => path.basename(f).startsWith(".install-"));
  assert.deepEqual(files, [], "no temporary folders are left behind");
});

test("the program is kept in the home folder from before the rename while that is in use", posix, async (t) => {
  const box = sandbox(t);
  const [current, old] = [".cartographer", ".codegraph"].map((name) => path.join(box.dir, "home", name));
  fs.mkdirSync(old, { recursive: true });
  await finish(box.start("mcp"), REQUEST);
  assert.ok(fs.existsSync(path.join(old, "bin")) && !fs.existsSync(current));

  fs.renameSync(old, current);
  await finish(box.start("mcp"), REQUEST);
  assert.equal(box.downloads(), 1, "`migrate --home` keeps the downloaded program");
  assert.ok(!fs.existsSync(old));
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
