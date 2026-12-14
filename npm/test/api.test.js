// Runs against a real dictz when DICTZ_BINARY is set (CI sets it to the
// freshly built one); skipped otherwise.
import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { add, dictionaries, lookup, near, suggest } from "../index.js";

const skip = !process.env.DICTZ_BINARY;
const sample = new URL("../../tests/data/parity/stardict/sample.ifo", import.meta.url).pathname;

test("lookup, suggest and the dictionaries through the program", { skip }, async () => {
  const env = { DICTZ_DATA_DIR: mkdtempSync(join(tmpdir(), "dictz-npm-")) };
  await add(sample, { env });
  const dicts = await dictionaries({ env });
  assert.equal(dicts.length, 1);
  const arts = await lookup("go", { env });
  assert.equal(arts[0].headword, "go");
  assert.equal(arts[0].text, "gitmek");
  const words = (await suggest("go", { env, fuzzy: false })).map((s) => s.word);
  assert.deepEqual(words.slice(0, 2), ["go", "gone"]);
  // 0.4.1: nothing found is an empty list (not an error), and near() helps
  assert.deepEqual(await lookup("gosoe", { env }), []);
  const close = (await near("gosoe", { env })).map((s) => s.word);
  assert.equal(close[0], "goose");
});
