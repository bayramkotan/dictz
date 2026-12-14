// The `dictz` and `dct` commands: run the program with the same arguments.
import { spawnSync } from "node:child_process";
import { ensureBinary } from "./binary.js";

export async function main(args) {
  let bin;
  try {
    bin = await ensureBinary();
  } catch (e) {
    process.stderr.write(`${e.message}\n`);
    process.exit(1);
  }
  const r = spawnSync(bin, args, { stdio: "inherit" });
  if (r.error) {
    process.stderr.write(`dictz: ${r.error.message}\n`);
    process.exit(1);
  }
  process.exit(r.status ?? 1);
}
