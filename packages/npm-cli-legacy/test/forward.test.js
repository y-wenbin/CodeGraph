"use strict";

const assert = require("node:assert/strict");
const { spawnSync } = require("node:child_process");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const test = require("node:test");

test("the old command starts the new package, and says so on stderr only", (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "cartographer-legacy-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  // As npm lays both packages out
  const scope = path.join(dir, "node_modules", "@y-wenbin");
  for (const [name, source] of [["codegraph", ".."], ["the-cartographer", "../../npm-cli"]]) {
    fs.cpSync(path.resolve(__dirname, source), path.join(scope, name), { recursive: true });
  }
  // The program that the launcher would have downloaded
  const { resolveTarget } = require("../../npm-cli/bin/the-cartographer.js");
  const { target, bin } = resolveTarget();
  const { version } = require("../../npm-cli/package.json");
  const cache = path.join(dir, "home", ".codegraph", "bin", `v${version}`, target);
  fs.mkdirSync(cache, { recursive: true });
  fs.symlinkSync(process.execPath, path.join(cache, bin));

  const script = "process.stdin.pipe(process.stdout); process.stdout.write(process.argv.slice(1).join(' ') + '\\n')";
  const { status, stdout, stderr } = spawnSync(process.execPath, [path.join(scope, "codegraph/bin/codegraph.js"), "-e", script, "mcp"], {
    encoding: "utf8",
    input: "request\n",
    env: { ...process.env, HOME: path.join(dir, "home"), USERPROFILE: path.join(dir, "home") },
  });
  assert.deepEqual({ status, stdout }, { status: 0, stdout: "mcp\nrequest\n" }, stderr);
  assert.match(stderr, /^\[codegraph\] CodeGraph is now The Cartographer\..*the-cartographer.*\n$/);
});
