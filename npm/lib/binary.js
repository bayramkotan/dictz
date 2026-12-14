// Where the dictz program for this computer comes from: the Rust edition's
// standalone build in the GitHub release of the package's own version
// (dictz-rs-<platform>.tar.gz / .zip), unpacked once into vendor/.
// DICTZ_BINARY points at a dictz you already have instead.

import { createWriteStream, existsSync, mkdirSync, readFileSync, renameSync, rmSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { spawnSync } from "node:child_process";
import { pipeline } from "node:stream/promises";
import { Readable } from "node:stream";

const here = dirname(fileURLToPath(import.meta.url));
export const root = join(here, "..");
export const version = JSON.parse(readFileSync(join(root, "package.json"), "utf8")).version;
export const repository = "https://github.com/bayramkotan/dictz";

/** The release file for a platform and processor, or null when there is none. */
export function assetFor(platform = process.platform, arch = process.arch) {
  if (platform === "linux" && arch === "x64") return "dictz-rs-linux-x86_64.tar.gz";
  if (platform === "win32" && arch === "x64") return "dictz-rs-windows-x86_64.zip";
  if (platform === "darwin" && arch === "arm64") return "dictz-rs-macos-arm64.tar.gz";
  return null;
}

/** Where a release file is downloaded from. */
export function assetUrl(asset, v = version) {
  return `${repository}/releases/download/v${v}/${asset}`;
}

/** The program's path inside vendor/ (it may not be there yet). */
export function vendorBinary(platform = process.platform) {
  return join(root, "vendor", "dictz-rs", platform === "win32" ? "dictz.exe" : "dictz");
}

/** The dictz program to run: DICTZ_BINARY, else the downloaded one (or null). */
export function binaryPath() {
  const own = process.env.DICTZ_BINARY;
  if (own) return own;
  const b = vendorBinary();
  return existsSync(b) ? b : null;
}

function unsupported() {
  return new Error(
    `dictz: no ready-made build for ${process.platform}-${process.arch}. ` +
      "Install it with Rust (cargo install dictz) or Python (pip install dictz) " +
      "and set DICTZ_BINARY to the program.",
  );
}

/** Download and unpack the program for this computer; returns its path. */
export async function download({ quiet = false } = {}) {
  const asset = assetFor();
  if (!asset) throw unsupported();
  const vendor = join(root, "vendor");
  const tmp = join(root, `vendor.part-${process.pid}`);
  rmSync(tmp, { recursive: true, force: true });
  mkdirSync(tmp, { recursive: true });
  const file = join(tmp, asset);
  const url = assetUrl(asset);
  if (!quiet) process.stderr.write(`dictz: downloading ${url}\n`);
  const res = await fetch(url, { redirect: "follow", headers: { "User-Agent": `dictz-npm/${version}` } });
  if (!res.ok || !res.body) {
    rmSync(tmp, { recursive: true, force: true });
    throw new Error(`dictz: ${url} answered ${res.status} ${res.statusText}`);
  }
  await pipeline(Readable.fromWeb(res.body), createWriteStream(file));
  // tar unpacks both: GNU tar / bsdtar on Linux and macOS, tar.exe (bsdtar) on Windows 10+
  const r = spawnSync("tar", ["-xf", file, "-C", tmp], { stdio: quiet ? "ignore" : "inherit" });
  if (r.status !== 0) {
    rmSync(tmp, { recursive: true, force: true });
    throw new Error(`dictz: could not unpack ${asset} (tar: ${r.error ? r.error.message : r.status})`);
  }
  rmSync(file, { force: true });
  rmSync(vendor, { recursive: true, force: true });
  renameSync(tmp, vendor);
  const b = vendorBinary();
  if (!existsSync(b)) throw new Error(`dictz: ${asset} has no ${b}`);
  return b;
}

/** The program's path, downloading it first when it is not here yet. */
export async function ensureBinary(options) {
  return binaryPath() ?? (await download(options));
}
