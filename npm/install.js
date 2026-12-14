// npm install: fetch the dictz program for this computer. A failure (no
// internet, an unsupported computer) does not stop the install; the first
// `dictz` run tries again and says what is wrong.
import { binaryPath, download } from "./lib/binary.js";

if (!process.env.DICTZ_SKIP_DOWNLOAD && !binaryPath()) {
  try {
    const b = await download();
    process.stderr.write(`dictz: ready (${b})\n`);
  } catch (e) {
    process.stderr.write(`${e.message}\ndictz: the program will be downloaded on first use.\n`);
  }
}
