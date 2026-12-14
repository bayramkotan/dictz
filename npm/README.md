# dictz for Node.js

[dictz](https://github.com/bayramkotan/dictz) — an offline dictionary for StarDict, ABBYY Lingvo DSL, Babylon, MDict, XDXF and DictD files, like GoldenDict — on the command line and in JavaScript.

```sh
npm install -g dictz-js
dictz lookup house
dct suggest hou
dictz voice say house          # read aloud with an AI voice of the word's language
dictz                          # open the window
```

Installing downloads the **Rust edition** of dictz for your computer from the GitHub release of the same version (Linux x86-64, Windows x86-64, macOS Apple Silicon; about 30 MB). On any other computer, install dictz with `cargo install dictz` or `pip install dictz` and set `DICTZ_BINARY` to the program. `DICTZ_SKIP_DOWNLOAD=1` skips the download at install time; the first run then fetches it.

## In JavaScript

```js
import { lookup, suggest, near, dictionaries, add, say } from "dictz-js";

await add("/path/to/dictionaries");                 // a file or a folder
const articles = await lookup("house");             // [{ dictionary, headword, definition (HTML), text }]
const words = await suggest("hou", { limit: 10 });  // [{ word, fuzzy }]
const none = await lookup("fuly");                    // [] — nothing found
const close = await near("fuly");                     // [{ word: "fully", score }, { word: "fly", … }, …]
await say("house", { output: "house.wav" });        // the AI voice, written to a WAV
```

Every function takes `{ env }` too, e.g. `{ env: { DICTZ_DATA_DIR: "/tmp/my-dictz" } }` for a separate set of dictionaries. `run(args)` runs any `dictz` command (see `dictz --help`).

The dictionaries, settings, history and voices are dictz's own: the window, the command line and this package share them.

## License

GPL-3.0-or-later. Made by Kotan Tech.
