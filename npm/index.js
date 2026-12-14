// dictz for Node.js: the dictz program (Rust edition) with a small API over
// its command line. Dictionaries, settings, history and the AI voices are the
// program's own — the same as the window and `pip install dictz` use.

import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { binaryPath, download, ensureBinary, version } from "./lib/binary.js";

const exec = promisify(execFile);

export { binaryPath, download, ensureBinary, version };

/**
 * Run dictz with arguments; resolves to its output.
 * @param {string[]} args
 * @param {{ env?: Record<string, string> }} [options]
 */
export async function run(args, options = {}) {
  const bin = await ensureBinary({ quiet: true });
  const { stdout, stderr } = await exec(bin, args, {
    maxBuffer: 64 * 1024 * 1024,
    env: { ...process.env, NO_COLOR: "1", ...(options.env ?? {}) },
    windowsHide: true,
  });
  return { stdout, stderr };
}

async function json(args, options) {
  let stdout;
  try {
    ({ stdout } = await run([...args, "--json"], options));
  } catch (err) {
    // "nothing found" ends with code 1 and an empty JSON list (0.4.1)
    if (err?.code !== 1 || typeof err.stdout !== "string") throw err;
    stdout = err.stdout;
  }
  const text = stdout.trim();
  return text ? JSON.parse(text) : [];
}

/**
 * The articles of a word in every enabled dictionary (or in `dict` only).
 * @returns {Promise<Array<{dictionary: string, headword: string, definition: string, text: string}>>}
 */
export function lookup(word, { dict, limit, prefix = false, fuzzy = false, history = false, ...options } = {}) {
  const args = ["lookup", word];
  for (const d of [].concat(dict ?? [])) args.push("--dict", d);
  if (limit) args.push("--limit", String(limit));
  if (prefix) args.push("--prefix");
  if (fuzzy) args.push("--fuzzy");
  if (!history) args.push("--no-history");
  return json(args, options);
}

/**
 * Headwords starting with a prefix (with "did you mean" words after them).
 * @returns {Promise<Array<{word: string, fuzzy: boolean}>>}
 */
export function suggest(prefix, { limit = 30, fuzzy = true, ...options } = {}) {
  const args = ["suggest", prefix, "--limit", String(limit)];
  if (!fuzzy) args.push("--no-fuzzy");
  return json(args, options);
}

/**
 * "Did you mean" words for a word no dictionary has, the likeliest first
 * (fewest typing mistakes, then the closest): `near("fuly")` → fully, fly …
 * @returns {Promise<Array<{word: string, score: number}>>}
 */
export function near(word, { limit = 10, cutoff, ...options } = {}) {
  const args = ["fuzzy", word, "--limit", String(limit)];
  if (cutoff !== undefined) args.push("--cutoff", String(cutoff));
  return json(args, options);
}

/** The dictionaries, in their order. */
export function dictionaries(options) {
  return json(["dicts"], options);
}

/** Add a dictionary file or a folder of them. */
export async function add(path, options) {
  return (await run(["add", path], options)).stdout;
}

/**
 * Read a word aloud with the AI voice of its language (downloaded once);
 * with `output`, write the WAV there instead of playing it.
 */
export async function say(text, { lang, output, speed, ...options } = {}) {
  const args = ["voice", "say", text];
  if (lang) args.push("--lang", lang);
  if (output) args.push("--output", output);
  if (speed) args.push("--speed", String(speed));
  await run(args, options);
}
