import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { assetFor, assetUrl, version } from "../lib/binary.js";

test("release files for each computer", () => {
  assert.equal(assetFor("linux", "x64"), "dictz-rs-linux-x86_64.tar.gz");
  assert.equal(assetFor("win32", "x64"), "dictz-rs-windows-x86_64.zip");
  assert.equal(assetFor("darwin", "arm64"), "dictz-rs-macos-arm64.tar.gz");
  assert.equal(assetFor("darwin", "x64"), null);
  assert.equal(assetFor("linux", "arm64"), null);
});

test("downloads come from the release of the package's version", () => {
  assert.equal(
    assetUrl("dictz-rs-linux-x86_64.tar.gz", "1.2.3"),
    "https://github.com/bayramkotan/dictz/releases/download/v1.2.3/dictz-rs-linux-x86_64.tar.gz",
  );
  const pkg = JSON.parse(readFileSync(new URL("../package.json", import.meta.url), "utf8"));
  assert.equal(version, pkg.version);
});
