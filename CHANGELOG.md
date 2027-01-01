# Changelog

All notable changes to dictz are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.4.7] — 2027-01-01

### Learning words on the computer (both editions)
His words (2027-01-01): "ikisi de aynı şey değil mi? Ve içerikleri hala çok eksik. Sana söylediğim etkinlikleri nereye koydun?"

- **The two toolbar buttons are two things now:** the cap opens *Öğren* (learn), the flame opens *Serim* (days in a row).
- **Öğren opens on *Kelimeler*.** The next five words and the old ones whose time has come, one button. A new word is taught with your own dictionaries: picture, pronunciation, meaning, sentences that have the word in them, all its meanings, its forms, related words; then it is asked three times, each time harder. *Dersler* stays beside it.
- **Six exercises for every group of words:** Anlam, Kelime, Dinle, Harfler, Cümle, Yaz. Groups: favourites, words you looked up, the hard ones (kept by themselves), the topics, the most frequent words, HSK, JLPT, TOPIK, academic lists.
- **Bigger topics:** 27 topics with about 1850 words for English and Turkish (they had 8 to 10 each): animals 117, food 101, home 90, verbs 176, adjectives 148 …; new ones are time, school, health, sports, art and music, work and money, society, adjectives. The other 26 languages keep their 19 picture topics.
- A tap on a word shows all about it and opens it in the dictionary.

## [0.4.6] — 2027-01-01

### Your days in a row, much bigger
His words (2026-12-31): "Çok detaylı çalış ve serileri geliştir. Çok basit duruyor."

- **The flame grows** with the row: spark, flame (7 days), blue (30), purple (100), golden (365); dictz's own drawings, also in the toolbar.
- **The road to the next mark:** 3, 7, 14, 30, 50, 100, 180, 365, 500 and 1000 days.
- **A month at a time:** the days of a row hold hands, whole days are golden, savers are blue; back up to a year. **A medal every month:** 10, 15 and 20 days.
- **Whole days:** all of the day's tasks done; the present at the end of the task bar becomes a star.
- **This week beside the last one**, day by day.
- **Six awards in steps:** longest row, days, words learned, learned from look-ups, words answered, whole days; and the medals of the last twelve months.
- **A broken row can come back:** three days or longer, broken at most three days ago: 25 words on the day of the return.
- **The celebration** shows what the day brought: the flame that grew, a whole day, awards, savers, a row that came back.
- Rows made before go on; what was already reached is there without a celebration.
- **`dct streak`** shows the flame, the next mark, the month, the weeks and the awards; `--json` has them too.

## [0.4.5] — 2026-12-29

### Your days in a row (both editions and the terminal)
His words (2026-12-29): "dictz'i ve dictz mobile'ı Duolingo'daki gibi seriler yapmak istiyorum … gizli kalmış gibi. Bunu düzeni bozmadan belirtmemiz gerekiyor."

- **A flame with the number of days in the toolbar**, grey until today counts; a click opens today's lesson. Before, the number stood only inside the lessons' window.
- **Bugünün dersi:** one button plays what is left for today: old words whose time has come, **words you looked up in your dictionaries**, a new lesson when that was short.
- **A day counts** when a lesson or a round of cards ends, or after ten answers (before: after any single answer).
- **A missed day is covered** by a streak saver: one is earned every 7 days, two at most are kept.
- **Serim:** the last five weeks, the longest streak, savers, badges for 3, 7, 30, 100 and 365 days. A day just done is celebrated once.
- **`dct streak`** shows it in the terminal (`--json` too), **`dct cards --looked`** asks the words you looked up.
- Streaks made with earlier versions go on.

### Fixed
- Rust edition: the buttons of the picture lessons were written backwards in Arabic, Persian and Urdu.

His words (2026-12-26): "yapabildiklerinin hepsini yap. CLI'yi çok geliştir."

### The terminal (both editions, the same screen and output)
- **`dct tui`** — the whole dictionary in the terminal, full screen: search as you type, words on the left, the article on the right; favourites, history and dictionaries (switch them on and off) with Tab; keep (Ctrl+D), hear (Ctrl+P), a word by chance (Ctrl+R), back and forward; F1 shows the keys. One pane on narrow terminals. Linux, macOS and Windows.
- **Articles in colour**, wrapped to the terminal's width, page by page when they do not fit (`--plain`, `--no-pager`). What goes into a file or another program stays as it was.
- **`dct lookup` for lists:** `--file words.txt` (or `-` = the input), `--brief` (one line per word), `--format csv | tsv | md | html | json`.
- **New commands:** `spell` (which words of a text does no dictionary know?), `cards` (repeat the favourites; the same boxes as in the window), `rhyme`, `anagram` (`?` = any letter, `--short`), `examples` (60 ready-made commands by topic), `online`.
- **`dct online`** — Wikipedia, Wiktionary, DICT servers, Lingua Libre, Forvo, programs, websites: `for en tr` adds Wikipedia and Wiktionary, `test` asks them all, `ask WORD`; `dct lookup --online`.
- **`dct catalog preview ID [WORD]`** — a few articles before installing.
- **`dct shell`** takes every command (`:stats`, `:gloss …`); Tab completes words and commands; the Rust edition has line editing and the earlier lines.
- **Completion** of the shells completes the words of your dictionaries too. A mistyped command gets "A command? dct lookup".

### The window (both editions)
- **Örnek maddeler** in *Sözlükler → Katalog*: a few articles of a dictionary before it is installed.
- **The same dictionary of several sources is listed once** (the newest); `dct catalog --every` lists all.
- **Tercihler → Ek kaynaklar:** *Wikipedia ve Vikisözlük'ü ekle* with one click, *Kaynakları dene* says which one answers.
- **Read the selected text aloud** from any program: Ctrl+Shift+F12 (Windows and macOS: copy it first). The language is found by the letters and by your dictionaries.

### Security (both editions)
- **`GITHUB_TOKEN` goes to `https://api.github.com` only.** Before, any address with that name somewhere in it got the token.
- **A source's sign-in stays with its server:** when a download is redirected to another server, the password, token or key is not sent along.
- The kind of a pasted address, and Wikipedia addresses, go by the host, not by a name somewhere in the address.
- Scripts and styles are also removed from articles when their end tag is written unusually (`</script foo>`).
- Rust libraries with known holes replaced: zip 9, SQLite (rusqlite 0.44), ruzstd 0.9, zbus 6 (ksni 0.4, rfd 0.17), url, serde_json; the unused glib / GTK are gone (tray-icon 0.24).

## [0.4.4] — 2026-12-26

His words (2026-12-26): "dictz'i çok çok daha geliştir lütfen ve yeni versiyonu çıkaralım ama lütfen sürekli göçmesin."

### Stays up (both editions)
- **Closing no longer ends in "stopped working"** (Python): a check for updates, an online source or any other work still running in the background when the window was closed made Qt abort the whole program — on a slow network at every quick close.
- **A damaged index or history no longer keeps dictz from starting**, for example after a power cut. The file is put aside as `….broken`; the index is built again, favourites and history are copied over as far as they can be read. Before, dictz did not open any more until the file was deleted by hand.
- **An error in the window loses that moment, not the program:** it goes to `crash/errors.log`, the status bar says so, dictz keeps running.
- **After a crash** the next start brings the tabs back, says what happened and leaves out the part that caused it (graphics acceleration, web view, AI voice) until *Yeniden dene* or the next version.
- **Open tabs are saved every 20 seconds**; closing while the dictionaries still load no longer forgets the tabs of the last time.
- **The window does not open** (graphics driver): dictz tries once more without the driver, then says what helps instead of ending silently (Rust).
- **Very long pages** (over 2 MB) are shown instead of staying empty; an article view whose browser process died is drawn again (Python).
- *Sınama* of a dictionary source no longer freezes the window (Python).
- `dct report` and *Sorun bildir…* add the kind and place of the last errors — never a word, a path or a name.

### A sentence word by word (both editions)
- Search or select a whole sentence: when no dictionary has it, each word is listed **with its meaning**, idioms ("look up") kept together, inflected words found by their base form (kitaplarımızdan → kitap).
- **`dct gloss "The books at home"`** — the same in the terminal; `--json`, `-d NAME`, `-` reads the input.

His words (2026-12-25): "Şimdi senden çok detaylı bir çalışma istiyorum. Todo'daki her şeyi bitir. Desktop ve mobile için her şeyi bitir."

### Added (both editions, the same files and results)
- **Kiwix files (`.zim`)** — offline Wikipedia, Wiktionary and more: zstd, xz, bz2 or plain, pictures included, articles read from the file when shown. The Kiwix library is a source in *Sözlükler → Katalog*.
- **First start** — "Hangi dillerde kelime arayacaksın?": tap the flags, dictz offers the best free dictionaries for them, ticked, with their size. Later: *Sözlükler → Dillerimi seç, sözlükleri kur…*, `dct install --starter de fr`.
- **Nothing found** — the page says which of your switched-off (or filtered-out) dictionaries have the word; one click searches there too.
- **Word of the day** on the welcome page; `dct random --day`.
- **Favourites in folders** — right click → *Klasöre taşı*; `dct favorites --folder NAME`, `folders`; kept in JSON / CSV exports and in the setup archive.
- **Cards from your favourites** in *Resimli dersler*: the word, *Göster*, *Bildim* / *Bilmedim*; known ones come back later and later.
- **The pronunciation on the Anki card** (Tercihler → Anki).
- **Settings of one dictionary** — right click → *Sözlük ayarları…* or `dct view`: start folded, hide pictures, right to left, text size, font, your note, leave it out of the search inside articles.
- **Article styles** — Standart, Sıkışık, Ferah, Kitap; a font per script (Arabic, Chinese / Japanese / Korean, Cyrillic and Greek, Indian, Hebrew); article, headword, link and example colours; your own `article.css` (Python).
- **Word list** — *Sözlükler → Kelime listesi…*: every headword of a dictionary, filter by part, wildcard or `/regex/`, export.
- **Regular expressions inside the articles**; dictionaries can be left out of that search.
- **DICT server** — `dct serve --dict-port 2628` answers `dict`, GNOME Dictionary, Emacs and others (RFC 2229).
- **Groups** — chooser in the scan popup; Alt+0 = every dictionary, Alt+1 … 9 = the groups.
- **Simplified ↔ traditional Chinese** — 漢語 finds 汉语 and the other way round.
- **Report a problem** — *Yardım → Sorun bildir…*, `dct report`: a text about this computer without any looked-up word, path or dictionary name; you see it before it goes.
- **The same dictionary twice** is found by *Sorunları bul ve onar…* and `dct doctor --fix`.
- **C library** (`dictz-rs/capi`, `dictz.h`): open, add, ask, in five functions.
- Releases also have `SHA256SUMS.txt`, a Debian / Ubuntu package and (a little later) Linux ARM builds.

- **The computer's own voices** — espeak-ng (Linux), the installed voices of Windows and macOS: for languages without an AI voice (Japanese, Korean, Hebrew, Greek, Uzbek, Turkmen …) or instead of one. *Tercihler → Sesli okuma*, `dct voice set ja system-ja`.
- **The read-aloud language of one dictionary** — *Sözlük ayarları…*, `dct view NAME --voice en|off`.
- **Statistics** — *Sözlükler → İstatistikler…*, `dct stats`: words and disk space per dictionary, format and language pair; `--compact` gives unused room back to the disk.
- **Download speed limit**; **kind filter** in the catalog (`dct catalog --kind`); several dictionaries at once: switch on / off, add to a group.
- **A tab remembers its group.** **Selecting looks up only while Ctrl / Alt / Shift is held**, when set (X11).
- **Zipped sound packs** in the sound folders; **pictures and sounds** in your own dictionary.
- **MDict dictionaries in their own look** (Python): the style sheet in the `.mdd` is used, inside that dictionary's articles only.

### Changed
- The free room on the disk is checked before a download, not when it is full.
- A setup archive also carries the names, languages and settings given to dictionaries by hand.

### Fixed
- An error in a thread when a second dictz closed quickly (Python).
- Damaged dictionary files: no hang, no crash, no gigabytes of memory in any reader (MDict, StarDict, dictzip, Slob, DSL …); CI tries other damage on every run.
- Rust: bold text and headwords use the article's own font; Hindi letters in the interface.

## [0.4.3] — 2026-12-24

His words: "şimdi senden todo'daki her şeyi bitirmeni istiyorum. Desktop ve mobil de çok güzel bir şekilde hazırlamanı istiyorum."

And on 2026-12-24: "Todo da ne varsa hepsini bitir. Eğitimleri çok güzel yap lütfen. Özellikle mobile app de"

### Added (both editions, the same files and results)
- **Picture lessons** — the toolbar's cap, Düzen → *Resimli dersler* (Ctrl+Shift+E): 19 topics (greetings, family, numbers, colours, food, animals, home, body, clothes, nature, weather, travel, city, jobs, feelings …), 154 words with pictures, in **28 languages**, any one learnt from any other, without a dictionary and without the internet. Each topic has three lessons: a new word with its picture, which picture, which word, listening, letters to put in order, pairs; a missed word comes again; stars, days in a row, a review when words are due. Pinyin, kana and a transliteration where they help. The same lessons as on the phone.
- **`dct learn`** — the languages; `dct learn en` the topics; `dct learn en fruit` its words; `--lesson 1` a lesson in the terminal; `--due`, `--from`, `--json`.
- **On-screen keyboard** — beside the search box (Ctrl+Shift+K): Ottoman Turkish, Arabic, Persian, Urdu, Sorani, Hebrew, Russian, Ukrainian, Kazakh, Kyrgyz, Greek, Hindi, kana, the accented letters of nine languages, IPA.
- **Slob dictionaries (Aard 2, `.slob`)** — lzma2, zlib, bz2 or stored; links between words and the pictures inside the file work.
- **MDict with LZO blocks** (older `.mdx` / `.mdd`) opens.
- **DSL abbreviations** — `NAME_abrv.dsl` beside `NAME.dsl` is no longer listed as a dictionary: the mouse over *n.*, *Brit.* … shows what it stands for.
- **Search inside the articles** — Düzen → *Makalelerin içinde ara…* (Ctrl+Shift+S), the not-found page's link and `dct search WORDS`: every word, one of them, an exact phrase or words close together; `wor*` = a beginning, `-word` = without. Each dictionary gets a small index of its own (`fulltext/<id>.db`) the first time it is searched, with a progress bar and *Durdur*; Chinese and Japanese work without spaces; accents do not matter.
- **Dictionary groups** — *Sözlükler → Grupları düzenle…*; with at least one group a chooser stands left of the dictionary icons. `dct groups list | show | set | add | drop | rename | delete | use`, and `-g GROUP` for `lookup`, `search`, `words`, `serve`. Kept in `groups.json`.
- **Convert, merge, filter, turn around** — *Sözlükler → Dönüştür veya birleştir…* and `dct convert`: any dictionary dictz reads, or a `.tsv` / `.csv` / `.json` / `.txt` word list, to StarDict, DSL, TSV, CSV, JSON, HTML or TXT, pictures and sounds included; `--match`, `--words`, `--without`, `--reverse`, `--add`.
- **Make your own dictionary** — *Sözlükler → Kendi sözlüğünü yap…*: a table of words and meanings, paste from a spreadsheet, saved as a StarDict in `my-dictionaries/` and added at once; open it again to go on.
- **Find and fix problems** — *Yardım → Sorunları bul ve onar…* and `dct doctor --fix` (`--dry-run`, `--json`): dictionaries whose file moved are found again, damaged article stores are read again, leftovers of removed dictionaries deleted, broken databases set aside. The Python edition also installs its missing parts (web article viewer, sound, AI voice …) the way it was installed itself, and shows a strip with *Onar* above the articles when the web viewer is missing.
- **`dct serve`** — the dictionaries as a search page and a JSON service on this computer (`/api/lookup`, `suggest`, `search`, `dicts`, `/media`); `--open`, `--port`, `--host`, `-g`. Requests with a foreign host name are refused.
- **A phrase that is not found gives its words** ("the apple pear" → *apple*, *pear*), each a link; also in the command line.
- **Regular expressions:** `/^un.*ly$/` in the search box, `dct words -r PATTERN`; `dct words PATTERN` lists headwords by wildcard or part.
- **`dct apple` is `dct lookup apple`:** the first word that is no command and no file is looked up.
- 84 new interface texts in all 24 languages.

### Fixed
- Python edition: a command closes every database it opened, so on Windows `dictz doctor --fix` can delete the old article store of a moved dictionary (it could stay as a *leftover*).
- Text files are checked out with LF on every system (`.gitattributes`): the page of `dct serve` was another file on Windows.
- Releases go to PyPI by Trusted Publishing, like npm: no token that can expire.
- A release no longer waits for a macOS runner: the macOS files are added to it when GitHub has a Mac.
- The word list follows the From / To language filter too.
- **Rust:** the not-found page has a left margin, and its percentages are written the way of the interface language.
- `dct info`, `dump` and others say one line instead of a Python traceback when a dictionary's file is missing.
- **npm:** the release job no longer fails on npm: `setup-node` wrote an `.npmrc` with a placeholder token that npm sent instead of the Trusted Publishing (OIDC) token (E404); and an npm problem now shows as a warning, because the release is already out when npm runs.

## [0.4.2] — 2026-12-15

His words (a screenshot of "English Kurdish v1.1 by Galip" without a speaker): "bazılarında böyle ses olmuyor".

### Fixed
- **🔊 beside every headword again when a dictionary's name gives its languages with a space only** ("English Kurdish v1.1 by Galip"): the name was not read as a language pair, so the AI voice did not know the language of a Latin-letter word and showed no speaker. Two language names in a row are now a pair (never two short codes like "en de"), and "Turkisch" is Turkish too. Both editions, the pair label (EN → KU) included.

### Changed
- **npm:** releases publish `dictz-js` with npm Trusted Publishing (GitHub OIDC, with provenance) instead of a token, which kept asking for a one-time password.

## [0.4.1] — 2026-12-14

His words: "Bir kelime bulunmadığı zaman yakın kelimeler verilmesi lazım … solisitation gibi bir şey aramıştım, solicitation olması gerekiyordu. Fully yerine yanlışlıkla fuly yazmış olabiliriz."

### Fixed
- **"Did you mean" puts typing slips first.** The near words are ordered by the number of mistakes (a wrong, missing, extra or swapped letter counts one), then by how close they are: "recieve" → *receive* (was *reachieve*), "solisitation" → *solicitation*, "definately" → *definitely*. Same order in both editions, in the window, the popup and the command line.
- **A far "starts with" hit no longer hides the near words.** "fuly" opened the article of the rare word *fulyie*; now it says nothing was found and offers *fully*, *fly* … An unfinished word still opens what it starts ("categ" → *category*), and the closest one first ("hous" → *house*, not *housage*).
- **npm:** `lookup()` returns `[]` when nothing is found (it threw an error); new `near(word)` gives the "did you mean" words with their scores.

## [0.4.0] — 2026-12-14

His words: "Sözlük hâlâ hiç cazip değil. Yazı düzeni (çeviri) tuhaf duruyor. Mesela ses yanında olması gerekirken üstünde duruyor. Yazılar daha güzel durabilirdi. Düz yazı gibi."

### Changed
- **Articles are easier to read** (DSL dictionaries like Longman, Oxford, Cambridge, Multitran). The lines of a sense get a little air between them; an **example is a quote** with a soft bar on its left, its 🔊 right before its words; the **part of speech** (noun, verb …) is a small tinted chip. Both editions.
- **Rust:** a long line wraps **under its own start** (hanging indent), not under the left margin; examples get the bar in the link colour.

### Added
- **npm package `dictz-js`** (`npm/`; npm refused the name `dictz` as too close to `docz`): `npm install -g dictz-js` downloads the Rust edition of the same version from the GitHub release (Linux x86-64, Windows x86-64, macOS Apple Silicon) and installs `dictz` and `dct`; `DICTZ_BINARY` uses a dictz you already have. A small JavaScript API over the command line: `lookup`, `suggest`, `dictionaries`, `add`, `say`, `run` (TypeScript types included). CI checks its version with the others and publishes it after the GitHub release (secret `NPM_TOKEN`); its tests run in the lint job.

## [0.3.9] — 2026-12-14

His words (on Windows): "dictz yapay zekâ sesi fena değil ama bazen çok kısa tutuyor. Mesela house'u aratıp sese bastığımda anlaşılmıyor."

### Fixed
- **Single words are read whole and clearly.** The English voice of 0.3.8 (Ryan) says a lone word in 0.15–0.25 s ("cat", "book", "go") — too fast to understand; in a sentence it is fine. English now reads with **Lessac** (0.5–0.6 s for one word, like the other English voices); Ryan stays in the list. Every voice was checked with single words.
- **Silence around every reading** (0.25 s before, 0.35 s after): a sound device waking up (Windows especially) swallowed the beginning of a short word.
- **A word is given to the voice as a sentence** (`house` → `house.`), so it is said whole and with a falling tone.
- **Deleting one voice no longer breaks the others:** espeak-ng (which turns letters into sounds) is opened once per run with the first voice's folder; voices now share one `espeak-ng-data` in the voices folder (17 MB saved per voice), and voices downloaded with 0.3.8 move to it by themselves.
- **Ukrainian reads again:** the 0.3.8 Ukrainian voice (ukrainian_tts) does not know espeak's Ukrainian sounds and said almost nothing; it is replaced by **Lada** (the only other Ukrainian Piper voice, 27 MB).
- Readings made by 0.3.8 are not reused (new cache names). Both editions.

## [0.3.8] — 2026-12-13

His words: "isnady desktop ve isnady mobile için kullanılan yapay zekâ ses teknolojisini buraya da uygula. İlla ses dosyası olmasına gerek yok. İngilizce kelimeler için İngilizce, Türkçe için Türkçe … olacak şekilde."

### Added
- **Read aloud with an AI voice.** A 🔊 beside every headword reads the word in the dictionary's own language — an English headword with an English voice, a Turkish one with a Turkish voice — whether or not the dictionary has sound files. The language is the dictionary's pair (set by hand, from the file or from the name); when that is not known, the word's letters (Arabic / Persian / Urdu, Cyrillic, Georgian, Chinese, Devanagari, Malayalam, Turkish letters). The speaker has the dictionary's colour. Both editions.
- **The voices are isnady's:** Piper (OHF-Voice/piper1-gpl), run on this computer by sherpa-onnx — 38 languages, 77 voices (medium and high quality). A language's voice (70–130 MB, the sherpa-onnx `tts-models` release on GitHub) is downloaded once — after asking, with its size — and then reads with no internet. Voices live in `<data folder>/voices` (or `voice.folder`), shared by both editions; a word read once is kept in the media cache.
- **“Sesi çal” (Alt+S) and the scan popup's sound button** read the word with the AI voice when the page has no sound file; the arrow menu lists *Sesli oku: word* for the words of the page.
- **Tercihler → Sesli okuma:** on / off, the speaker beside the word, the AI voice when there is no sound file, read the word when it opens (`voice.auto`, after the dictionary's own first sound), speed (0.5–2×), ask before downloading, the voices folder; and a table of every language (yours first) with its voice to choose, Download / Delete and ▶ to hear it ("Merhaba! Türkçe.").
- **`dct voice`:** `list [--all] [--json]`, `download LANG|VOICE…`, `remove`, `set LANG VOICE|off|default`, `say WORD… [-l LANG] [-o FILE.wav] [--speed X]` (the language from the dictionary that has the word, else from its letters). Both editions.
- Settings `voice.enabled`, `voice.speaker`, `voice.no_sound`, `voice.auto`, `voice.speed`, `voice.ask`, `voice.voices` (`en = en_GB-alan-medium`, `tr = off`), `voice.folder`.
- Python: `sherpa-onnx` (>= 1.12.26, < 2) is a dependency; the Windows / macOS / Linux builds carry it. Rust: the new default feature `voice` (sherpa-onnx 1.13.8, static; its build downloads the prebuilt library from GitHub). 43 new interface texts in all 24 languages.

## [0.3.7] — 2026-12-13

His words: "Dict desktop'u da geliştir, yeni versiyonlarını çıkaralım" — the speed job promised with the phone app ("GoldenDict gibi hızlı çalışmıyor desktopta").

### Changed
- **Typing no longer looks for base forms on every key.** The live search used Hunspell / built-in rules for each letter typed ("hou" → "ho", "hou" …), which made typing in the search box slow with many dictionaries. Base forms are now looked for only when a word is opened (Enter, a click in the list, double click, the scan popup), as GoldenDict does. Sound folders are still asked while typing, without base forms. Both editions.
- **Adding a dictionary is split into "open" and "register"** (Rust core: `QueryManager::open_for_add` + `add_opened`; `add_dictionary` does both as before). The slow part — reading the files, building the article store — can now run without holding the dictionary list, so programs built on the core (the phone app) stay usable while a big dictionary is added.

## [0.3.6] — 2026-12-12

His words: "bir kelimenin üzerine çift tıkladığımızda arasın, kalemler'e tıklayınca kalem'i arasın, books ise book … Ctrl+C+C ile tüm programların üzerinde yakalasın ve shortcuts altında özelleştirilebilsin … Anki … export ve import'u çok geliştir … resimdeki GoldenDict özelliklerinin hepsi olsun". Both editions.

### Added
- **Double click in an article looks the word up** (Tercihler → Makale: this tab, a new tab, the scan popup, or only select).
- **Base forms (morphology):** "kalemler" finds "kalem", "books" "book", "went" "go" — built-in English and Turkish rules, plus Hunspell dictionaries (`.aff` / `.dic`; `/usr/share/hunspell` on Linux, any folder in Tercihler). Used when the word itself is not found (or always, if chosen), by the search box, Enter, double click, the scan popup and `dct lookup`; `dct stem WORD` lists the forms.
- **Transliteration:** a word typed in Latin letters is also looked up in Russian, Ukrainian, Belarusian, Greek, Arabic (Buckwalter), Japanese hiragana / katakana and German umlauts ("privet" → "привет").
- **Extra sources, like GoldenDict's Sources tabs:** sound folders (house.mp3 → 🔊 under the word), Wikipedia / any MediaWiki (Wiktionary), websites (`%GDWORD%` link), DICT servers (dict.org), programs (their output becomes an article), Lingua Libre and Forvo pronunciations. Online ones are asked in the background and added to the page when they answer; a switch turns them all off.
- **Ctrl+C+C works in every program** with the scan off too, and opens the scan popup or the main window (Tercihler → Kısayollar).
- **Every shortcut can be changed:** Tercihler → Kısayollar has the global hotkeys, Ctrl+C+C and a table of all window shortcuts (click, press the new keys; reset; switch off; clashes shown). Menus show the keys in use.
- **Anki:** *Anki'ye kart olarak gönder* (Ctrl+Shift+N, Düzen menu, right click) makes a card from the word and the article (or the selection) through AnkiConnect; deck, note type, fields and tags in Tercihler → Anki.
- **History and favourites export / import** in TXT, CSV, Anki TSV (with the articles), JSON, HTML (a page with dates and articles) and Markdown — Dosya → Dışa / içe aktar, and `dct history --export / --import FILE`, `dct favorites export / import FILE` (`-` = stdout / stdin).

## [0.3.5] — 2026-12-12

His words: "tüm problemleri çöz, yeni versiyonları çıkaralım". The biggest thing GoldenDict opens and dictz did not: MDict.

### Added
- **MDict dictionaries (`.mdx`) in both editions**, read by dictz itself (no extra package): versions 1.2 and 2.0, stored and zlib blocks, the scrambled key table (`Encrypted="2"`). Only the headwords are read when it opens; an article's block is decompressed when it is shown. `@@@LINK=word` articles show that word, the same headword twice becomes one article (`<hr>` between), `entry://word` links open the word.
- **MDict resource files (`.mdd`)**: pictures and sounds come from `X.mdd`, `X.1.mdd`, `X.2.mdd` … next to `X.mdx`, through the same resolver as `.files` folders and zips.
- MDict files are taken by folder scans, *Sözlük ekle* and the Dictionary Center (MDict catalog entries are installable now).

### Not yet
- LZO-compressed MDicts and those locked to a registration key say so instead of opening; the `.mdd`'s CSS is not applied yet (0.3.6).

## [0.3.4] — 2026-12-11

His words: "sağ click yapıldığında arayabileceğimiz, favorilere atabileceğimiz ya da başka şeyler yapabileceğimiz bir menü çıkabilir. Bunun dışında büyük problemleri ve GoldenDict'ten ne eksikse onları yap, yeni versiyona geçelim".

### Added
- **Right click in an article, both editions:** with a selection — *Ara: …* (here), *Yeni sekmede ara*, *Favorilere ekle / çıkar*, *Kopyala*, *Web'de ara* (Google, Wikipedia, Wiktionary, Google Translate); without one — the page's word to the favourites, *Sesi çal*, *Büyüt*, *Küçült*.
- **DictD** (`.index` + `.dict` / `.dict.dz`) and **XDXF** (`.xdxf`, `.xdxf.dz`) dictionaries open in both editions, read by dictz itself: title, description and languages from the file, the same headword's articles together, XDXF's own tags coloured. Folder scans, *Sözlük ekle* and the Dictionary Center take them. MDict and Slob come next (0.3.5).

## [0.3.3] — 2026-12-11

His words: "ama ilk yüklendiğinde inaktif (menüdeki ses). Sözlükten bir şeyler çaldıktan sonra aktif oluyor. Neden ki??????? Bunu hallet. Bununla beraber tüm hataları hallet ve büyük işleri bitir ki yeni versiyonu yapalım. 0.3.3 galiba değil mi". He chose all four big jobs; they go one version each — this one is languages and pairs plus the fixes.

### Added
- **Languages and pairs (Dictionary Center A), in both editions.** Every dictionary has a pair (EN → TR) and a kind: bilingual, monolingual, thesaurus, encyclopedia or unknown — from the file, else from its name; right click → **Diller ve tür…** sets them by hand (kept in `dictionaries.json`, *Otomatik* finds them again).
- **From / To filter** — the button left of the dictionary bar ("Tüm diller", "EN → TR", "EN ⇄ TR"): From and To lists with how many dictionaries each language has, swap, *both directions*, and the **pair matrix** (rows = from, columns = to; a click picks that pair). Only that pair's dictionaries are searched and shown in the bar, the popup, the suggestions and "did you mean" until *Tüm dilleri göster*. The choice is kept.
- **CLI:** `dct pairs [--matrix] [--enabled] [--json]`, `dct dicts --from en --to tr [--both] [--kind …]` (the list also shows pair and kind), `dct langs NAME [FROM TO] [--kind …] [--clear]`.
- Rust: `.m4a`, `.mp4` and `.aac` sounds play in the built-in player (symphonia); before they always went to an external one.

### Fixed
- The sound button stayed grey on the first page after start until something was played: Python did not update it for the restored tab; the Rust edition drew the toolbar one frame before the page changed and waited for the mouse.

## [0.3.2] — 2026-12-11

His words: "sayfada bir sürü ses olmasına rağmen, yukarıdaki ikon aktif değil … bastıkça sayfada bir sonrakini ya da aynısını ya da ilk olanı ibareleri ile göstererek çalması gerekiyordu. Sen ne düşünüyorsun bu konuda. Sana güveniyorum. Bununla beraber birçok problemi de yap ve yeni versiyonu da yapalım".

### Added
- **The sound button goes through every sound of the page**, in both editions: each press (or Alt+S) plays the next one — first, second, … and round again. Its arrow lists the page's sounds under their dictionaries, each with what it says (*BrE*, *AmE*, *UK /haʊs/*, an example sentence …), with *Play the same again*, *Play the previous one*, *Play the next one* and *Play the first sound*; the one last played is ticked. The tooltip says which sound comes next ("2/14 · Longman DOCE 5th Ed. · AmE") and the status bar which one plays. A sound clicked in the article becomes the current one. The scan popup's button goes through its sounds the same way.

### Fixed
- Python edition: the sound button stayed disabled (and the popup's did nothing) on pages full of sounds — it looked for `sound://` links in the articles after they had been rewritten for the viewer. The sounds now come from the articles as the dictionary wrote them (`htmltext.article_sounds` ↔ `html::article_sounds`, one golden file).
- Rust: no compiler warnings on macOS and Windows any more (imports used only on Linux); the redundant `homepage` is gone from `Cargo.toml`.
- A test of the download queue failed now and then on fast machines (macOS runners); it no longer depends on timing.

## [0.3.1] — 2026-12-11

His words: "önce dictz desktop'un tüm problemlerini halledelim ve yeni versiyonu çıkaralım".

### Added
- **Plain-text dictionaries in colour, in both editions** (like the phone since dictz-mobile 0.3.0): pronunciations (`/haʊs/`, `[haʊs]`) teal, parts of speech (`<n>`, `n.`, `adj.`, `isim`, `sıfat` …) amber, sense numbers (`1.`, `2)`, `a)`) and labels (`Syn:`, `See also:`) violet, examples (`e.g.`, `örnek:`, quotes) green with a side bar, remarks in parentheses muted. Indentation is kept. Python `core/prettytext.py`, Rust `pretty.rs`; both checked against one golden file.
- **`.7z` and `.rar` downloads are unpacked** through an installed 7-Zip (`7z`, `7zz`, `7za`), unar, bsdtar or unrar — Windows 10 and later have bsdtar as `tar`, so nothing extra is needed there. Only regular files that stay inside the target folder are kept. Without such a program the message says what to install.

### Fixed
- A plain-text article with `<n>` or "a < b > c" was taken for HTML and its text disappeared; a definition is HTML now only when it has a real tag (`<b>`, `<br/>`, `<font …>`, XDXF's `<k>` …). Same rule in both editions.
- Rust: HTTPS trusts the system's certificates as well as the bundled ones, so the Dictionary Center, web sounds and `dct update` work behind a company proxy that re-signs HTTPS (the Python edition already did).
- Rust: one sound output is kept open for the whole run instead of a new one per sound (on Linux the start of short words was sometimes cut); it is opened again when the default device changes.

## [0.3.0] — 2026-12-09

His words: "Peki çok daha büyük sözlükler bulamaz mıyız? … ekle o zaman. Bunun dışında bütün problemleri hallet ve dictz ile dictz-mobile'ın yeni versiyonlarını çıkar".

### Added
- **More and bigger dictionaries in the catalog** (built in **kotan-tech/dictz-data**, included by the built-in source *dictz-data*): next to the Wiktionary dictionaries, **Open English WordNet**, **GCIDE** (Webster 1913 and later), **JMdict** (Japanese–English), **CC-CEDICT** (Chinese–English, with pinyin) and **OpenThesaurus** (German synonyms), and the merged **dictz English** (Wiktionary + WordNet), **dictz Japanese–English** (JMdict + Wiktionary) and **dictz Chinese–English** (CC-CEDICT + Wiktionary) — every source in its own block. GCIDE (GPL) and OpenThesaurus (LGPL) stay separate: their licences do not combine with CC BY-SA.
- **The articles of these dictionaries in colour, in both editions:** parts of speech amber, IPA teal (a soft pill in the Python edition), sense numbers violet, examples green with a side bar, tags / forms / etymology muted, a header per source of a merged dictionary; DSL's `[p]`, `[ex]`, `[t]` too. Python: rules in the article CSS (`themes.py`, `plainview.py`); Rust: the classes in `html.rs` (the theme's dark adjustment applies). A pronunciation link shows only the speaker in the Rust edition.

### Changed
- `scripts/wiktionary_build.py` writes semantic classes (`dz-*`) instead of inline colours and skips an odd entry instead of stopping; `catalog.json` lists the merged dictionaries first.
- `docs/dictz-data/catalog.json` includes `https://github.com/kotan-tech/dictz-data/releases/download/catalog/catalog.json` (was a family account's).
- Released from his account and from **kotan-tech/dictz** (public: both build; only his account publishes to PyPI / crates.io).

## [0.2.9] — 2026-12-08

**Very many dictionaries, with IPA and sounds** — his words: "hâlâ sözlükler çok çok çok çok az! … lütfen dictz ve dictz mobile'ın sözlüklerini çok büyütelim, ses dosyaları, IPA … bunları da ekleyelim". Built in his wife Deniz's GitHub account (his Actions minutes ran out).

### Added
- **Wiktionary dictionaries for the catalog** (`scripts/wiktionary_build.py`, jobs `data-build` / `data-catalog` of `ci.yml` on a `data-*` tag): every Wiktionary edition of kaikki.org (wiktextract) — English, German, French, Spanish, Russian, Turkish, Polish, Dutch, Chinese, Greek, Italian, Portuguese, Japanese, Korean, Kurdish, Thai, Czech, Vietnamese, Malay, Indonesian, Simple English — becomes StarDict dictionaries: the edition's language itself (`en → en`, `tr → tr`, …) and every language it explains (`tr → en`, `en → tr`, `ja → en`, …). An article has the part of speech, the **IPA**, a 🔊 per **pronunciation**, the senses with an example, the forms, a short etymology and links to base forms. Licence CC BY-SA 4.0 / GFDL (Wiktionary contributors), shown in the catalog.
- **They reach every installed dictz without an update:** `docs/dictz-data/catalog.json` (the built-in source *dictz-data*) includes the catalog the data jobs publish.
- **Sounds from the web:** a sound link to an `https` address (`sound://https://…`, the Wikimedia Commons pronunciations) is downloaded once into the temporary folder (`dictz-sounds`) and played like a dictionary's own sound — the sound button, Alt+S, the 🔊 links. At most 10 MB, only sound files. Both editions (`remote_sound` in `core/media.py` ↔ `media.rs`).

### Changed
- **Big dictionaries no longer sit in memory:** a StarDict `.dict` is read article by article, and a dictzip `.dict.dz` (what `dictzip` and the Wiktionary builds write) decompresses only the chunks of the article (`parsers/dictdata.py` ↔ `dictdata.rs`). Other gzip files are read whole, as before.
- **Releases from a mirror:** without the PyPI / crates.io secrets, a repository of another owner skips the two publish jobs instead of failing; the binaries and the GitHub release are still made.
- **The sound button moved to the right-hand icons** (between Rastgele and Favori), as he asked: "ses çalma ikonunu sağdaki ikonlarla beraber yapsan daha iyi olurdu". Both editions.
- **No sound without a click** ("ben basmadan çalmasın, ne arasam konuşuyor"): auto-play is switched off once on upgrade (settings layout version 3), so sounds play only from the button, Alt+S or a sound link. Tercihler → Ses → "Aramada ilk sesi otomatik çal" can turn it on again. Both editions.

## [0.2.8] — 2026-12-05

**GoldenDict features** — his words: "yukarıya bir tane GoldenDict'teki gibi ses çalma butonu koy, ilk satırdaki (ilk gelen) ses dosyasını çalabilelim. Bunun dışında GoldenDict'teki kalan tüm özellikleri ekle" (the small ones chosen for this version; the big ones keep their own versions in the roadmap).

### Added
- **Sound button in the toolbar** next to back / forward, like GoldenDict's "Pronounce word": plays the first sound of the articles shown; Alt+S. Greyed out when the page has no sound. Both editions.
- **Wildcards** in the search box: `*` = any letters, `?` = one letter (`app*`, `c?t`, `*ness`). The word list shows every matching headword, Enter opens all their articles. A lone `*` is ignored. Both editions (`core/matching.py` ↔ `matching.rs`), also in `dct suggest`.
- **Ignore punctuation and spaces** (`search.ignore_punctuation`, on): with no exact match, "ice-cream" finds "ice cream" and "icecream", "o'clock" finds "oclock"; also in the word list. Both editions, the same punctuation set.
- **Rename a dictionary** (right click → Yeniden adlandır…), like GoldenDict's "Edit dictionary name": only the name shown changes — article headers, found-in, the side list, tooltips (with the real name under it); the file, its id and the search order stay. Kept as `"title"` in `dictionaries.json` (written only when set, so older versions read the file as before). Empty = the dictionary's own name again.
- **Print** (Dosya → Makaleyi yazdır…, Ctrl+P): Python prints the article as shown through the system print dialog; Rust opens it in the browser with its print dialog (egui cannot print).
- **Portable mode** like GoldenDict: a `portable` folder next to the portable program (next to the `.AppImage`) holds all data.

## [0.2.7] — 2026-12-05

**The open problems of the TODO** — his words: "ne kadar problem veya çözülmesi gereken ne varsa TODO'da hepsini çöz ve yeni versiyonu çıkar".

### Fixed
- **`pip install dictz` gave the plain article viewer** with PySide6 6.12 ("QtWebEngine unavailable … No module named 'PySide6.QtWebEngineCore'"): since Qt 6.12 the web viewer is a wheel of its own. dictz now asks for `PySide6-WebEngine` itself; when it is still missing, the status bar says so at start and Yardım → Hakkında shows the exact command for that Python (and warns when PySide6 is installed for all users: run it as administrator, a `--user` install next to it breaks PySide6).
- **StarDict: articles without `sametypesequence`** showed their type letter ("m…", "h<div>…") and pictures or sounds stored in the article as garbage. Each field is read by its type now (text, HTML, phonetics in brackets; pictures and sounds are left out), in both editions. A file that simply holds the text still opens as before.
- **StarDict: `.ifo` files in an old code page** (e.g. a Turkish or German name in Latin-1) showed "�" in the dictionary name; they are read as Latin-1 when they are not UTF-8, and a UTF-8 BOM no longer makes the file "not a StarDict".
- **Rust: Arabic, Persian and Urdu articles were drawn with unjoined letters, left to right.** Article text is shaped now; a right-to-left line starts on the right and wraps word by word, an Arabic word inside an English line keeps its place.
- **Python: a new interface scale needed a manual restart.** After Tercihler, dictz offers to restart at once (tabs are restored); the restarted dictz reads the new scale instead of the old one.

### Added
- **`dct add FOLDER` and `dct reindex` read several dictionaries at once**, like the window (`dictionaries.build_workers`; `-j N` sets it for one run), with a "3/12 read" counter in a terminal. Both editions.

### Changed
- README screenshots `preferences.png`, `scan-popup.png` and `languages.png` retaken with today's window.

## [0.2.6] — 2026-12-04

**Pictures at their own size and the new icon on old shortcuts** — released with dictz-mobile v0.2.6 (his words: "ikisinin de yeni versiyonlarını çıkar").

### Fixed
- **Pictures in articles were small** (at most 240 px high, his words: "resimler normalde büyük gelmesi lazım GoldenDict'teki gibi"). They come at their own size now, only fitted to the article's width, in both editions. The setting is new (`article.image_height`, 0 = own size; the old `article.max_image_height` is not read any more).
- **Desktop / Start-menu shortcuts kept the old icon** after the icon changed. At start dictz gives shortcuts made by an older version the current icon. On Windows the icon file has a new name (`dictz-icon.ico`), because Explorer keeps an icon by its path. The .ico (16–256 px) and .icns now hold every size, so they stay sharp at any zoom.

## [0.2.5] — 2026-12-04

**Ten problems fixed and a new icon** — his words: "Önce büyük 10 problemi bitir, sonra yeni versiyonları çıkar".

### Fixed
- **The Python welcome page said "add a dictionary" with dictionaries loaded**, and its shortcut line stayed in Turkish in every language. It now says *Sözlükler yükleniyor…* while they load, *N sözlük hazır. Aramak için yazmaya başlayın.* when they are ready, and *add a dictionary* only when there is none — the same three texts as the Rust edition, all translated.
- **Similarity was written "%89" in every language** (the "did you mean" list): Turkish and Azerbaijani keep "%89", German, French, Russian … write "89 %", English and the others "89%" (`i18n.percent` in both editions).
- **Rust: the word list stayed empty** when Enter was pressed before it had filled in (fast typing); it follows the opened word now.
- **The Dictionaries window's Languages column was empty** for most StarDict files although the article header showed "EN → TR": both editions use the header's pair (the file's own languages, else the one in the name).
- **Rust: Preferences was wider than a smaller window** (1200 px): OK, Apply and Cancel were cut off. The window never gets wider than the main window and long help texts wrap.
- **Rust: Esc did not close Preferences or the Dictionaries window** (it does in the Python edition).
- **Rust: with a few dictionaries the Dictionaries window's buttons sat in the middle**; the list fills the window and the buttons stay at the bottom.
- **Rust: the window was not mirrored in Arabic, Persian and Urdu** (only the texts were): the menus start on the right, the word list is on the right and the found-in panel on the left, like the Python edition.

### Added
- **Middle click on a dictionary of the dictionary bar = only this one** (both editions; the menu item "Yalnızca bunu etkinleştir" without the menu).
- **The Rust edition's `dictz.exe` has the dictz icon** (`dictz-rs/build.rs`, `winresource`; a failure only warns).
- **Rust AppImage** for Linux (`dictz-rs-linux-x86_64.AppImage`, `packaging/appimage/build_appimage_rs.sh`) next to the `.tar.gz`.

### Changed
- **A new icon** (both editions and the phone app): an open book on a blue gradient with "A" on the left page and "z" on the right, an amber ribbon bookmark, page edges and a soft shadow (without the letters at 32 px and below). It is drawn as SVG in `packaging/icons/` and rendered by `make_icons.py` into one file both editions read (`icon.rgba.z`, 16–256 px). The Windows exe, the macOS app and the AppImage now carry it (before: none, or a blue square); the window gets every size, desktop shortcuts 256 px.

## [0.2.4] — 2026-12-02

**Clear sound, louder quiet packs, players installed from the preferences, a scan popup like GoldenDict's, the tray on every system, and a command-line help that fits the screen** — in both editions.

### Fixed
- **Most sounds were muffled** (both editions). Two causes, both fixed. (1) The Rust built-in player let rodio convert a sound to the device's rate by *linear interpolation*: a 22 050 Hz pack word on a 48 000 Hz device lost about 5 dB at 9 kHz — the consonants — and got mirror tones. Sounds are now resampled with a windowed-sinc filter (Kaiser window, `dictz-rs/src/audiodsp.rs`) and handed to rodio at the device's own rate, so rodio no longer converts them. (2) A slowed-down sound (**Çalma hızı** below 1) was played slower *and deeper*: rodio's `set_speed` and, before Qt 6.10, Qt's playback rate lower the pitch. The Rust player now slows down with WSOLA (pieces moved to where they fit best, the pitch stays); the Python player turns on Qt's pitch compensation; mpv, FFplay, VLC and MPlayer already kept the pitch.
- **The scan popup did not look like GoldenDict's** (both editions). It is now a frameless window with one thin strip — back / forward (also Alt+← / Alt+→), the word (edit it and press Enter), play the sound, show / hide the dictionary bar, open in the main window, pin, close — the dictionary bar of the dictionaries that answered (click one to jump to its article; `scan.dictionary_bar`), then the articles edge to edge with the same per-dictionary strips as the main window. Drag the strip to move it, the corner to resize it. New icons `pin` and `main-window`; default size 460 × 360.
- **The tray icon did not always appear** (both editions). The Rust edition now tries again every 2 s for a minute when the panel's tray is not there yet (at log-in it often comes up after dictz), as the Python edition already did; when there is still none, the status bar says so and that GNOME needs the AppIndicator extension. On Windows and macOS the tray menu items have fixed ids, so a tray made again after a failed try still answers.
- **Yardım → Komut satırı (CLI) was taller than the screen** (both editions). It is now a resizable window that scrolls, with a filter box; click a command to copy it.

### Added
- **Volume up to 200 %** for quiet sound packs (`audio.volume`, both editions): mpv gets `--volume-max=200`, FFplay a `volume=` filter, MPlayer `-softvol`, VLC `--gain`; the Python built-in player amplifies the samples (`core.audio.gain_wav`), the Rust one too, with a soft limit instead of hard clipping. A **volume slider** sits next to replay / stop in the status bar.
- **Install a missing player from the preferences** (Tercihler → Ses, both editions): a button per player marked "(kurulu değil)" runs the system's installer — `pkexec pacman -S --needed --noconfirm mpv` (or `apt-get`, `dnf`, `zypper`; the password is asked in a window), `winget install --id shinchiro.mpv` / `Gyan.FFmpeg` / `VideoLAN.VLC` on Windows, `brew install mpv` / `ffmpeg` / `--cask vlc` / `mplayer` on macOS — and the list is read again afterwards. Without `pkexec` the `sudo` command is copied to be run in a terminal. Players installed by winget are found in `%LOCALAPPDATA%\Microsoft\WinGet\Links` without a restart. The same commands in both editions (`install_command`, parity golden).
- **"Otomatik şu an: …"** under the player choice says which player *Otomatik* uses now.
- **Sistem açılınca başlat** as a check item in the tray menu (both editions).

### Changed
- ***Otomatik* picks the player that sounds best on every system**: the typed command; else mpv or FFplay when installed (also on Windows and macOS); on Linux then VLC / MPlayer; then the built-in player; then any external one; else the system's. Help text updated in all 25 languages.

## [0.2.3] — 2026-11-25

**Articles look right again when QtWebEngine is missing**, and dictionary colours stay readable on dark themes (Python edition; the Rust edition already drew both right). Also: the private working notes (TODO, handoff) are no longer part of the repository.

### Fixed
- **Python edition without QtWebEngine: the articles looked broken.** When QtWebEngine cannot be loaded (some PySide6 installs and frozen builds) the plain `QTextBrowser` viewer got the web viewer's HTML, which it cannot draw: dictionary headers ran together ("BaBabylon English-EnglishEN → ENBGL⧉◎▾"), dictionary badges appeared at 48 px inside the previous article, sound buttons were missing and left holes, and pictures were not limited in size. The plain viewer now gets its own HTML (`dictz/ui/plainview.py`): a one-row header per dictionary (colour bar, badge, name, language pair, copy / only-here), padded article bodies, the speaker as a small picture, every picture sized to the window width and `article.max_image_height`, zoom that works. The reason QtWebEngine could not be loaded is written to the log (`DICTZ_NO_WEBENGINE=1` forces the plain viewer for testing).
- **Dark dictionary colours on dark themes (Python edition).** Colours from the dictionary (`[c blue]`, `<font color>`, `style="color: …"`) that are too dark for a dark theme are lifted, and too light ones darkened on a light theme — the rule the Rust edition already used (`render.rs::adjust`).

### Changed
- `TODO.md` and the handoff are private working notes: removed from the repository, git-ignored and no longer in the source package; the README no longer links to the TODO.

## [0.2.2] — 2026-11-24

**Sounds that never played now play, and sound on Linux is fixed** — in both editions. Lingvo / GoldenDict sound packs with `.spx`, `.ogg`, `.opus`, ADPCM `.wav` or upper-case extensions, and a player chosen like in GoldenDict.

### Fixed
- **DSL sounds and pictures that were silently dropped.** The `[s]…[/s]` rule (from PyGlossary) knew only lower-case `.wav` / `.mp3` sounds and `.jpg/.jpeg/.gif/.tif/.tiff/.png/.bmp` pictures: `Apple.WAV`, `word.ogg`, `word.spx` (Speex), `.opus`, `.flac` … showed no speaker at all. Now the extension counts in any letter case and the sounds are `.wav .mp3 .ogg .oga .opus .spx .flac .m4a .aac .wma`, the pictures also `.webp` — one list for the DSL rule and the media lookup, the same in both editions (Python replaces PyGlossary's `[s]` handler; parity sample extended).
- **Sounds the built-in player could not decode were silent.** The Rust built-in player now decodes ADPCM `.wav` (common in Lingvo sound packs); what it still cannot decode (`.spx`, `.opus`, `.m4a` …) — and any decoder panic — goes to the first installed external player, else the system's. The Python built-in player decodes all of them through Qt's FFmpeg and falls back the same way when Qt cannot. WebP pictures show in the Rust edition too.
- **Sound on Linux, and choosing a player like in GoldenDict** (both editions). On Linux *Otomatik* now uses an installed external player first — mpv, FFplay, VLC, MPlayer play through PipeWire / PulseAudio, while the built-in players (rodio over ALSA in the Rust edition) sounded bad there; Windows and macOS keep the built-in player first. A program typed into **Özel oynatıcı komutu** is used whenever the player is *Otomatik* or *Özel komut* — just `mplayer` is enough, as in GoldenDict's "external program" field (before, it was ignored unless *Özel komut* was also picked); *Özel komut* with an empty command acts as *Otomatik*. Players that are not installed are marked "(kurulu değil)" in the list, and the status bar says when the chosen player is missing ("MPlayer kurulu değil, Sistemin oynatıcısı kullanılıyor") or when an external player stops at once with an error, e.g. it cannot decode the file ("… sesi çalamadı (çıkış kodu N)"). Help texts updated, all 25 languages.

## [0.2.1] — 2026-11-23

Sounds to the very end with a **player of your choice**, and new screenshots — in both editions. The phone apps move to their own project.

### Changed
- **The phone apps are a separate project** (dictz Mobile, Android and iOS, coming as a paid app). Their folder and CI jobs left this repository, and the repository's history no longer holds them. The desktop editions stay free and open source (GPL-3.0-or-later) on PyPI, crates.io and GitHub Releases; the Rust crate keeps its `center` feature for the phone core.

### Fixed
- **Sounds lost their last syllable** (both editions). The players closed the audio device as soon as the data ended, before its buffer had been heard. Now every sound of the built-in players ends with 350 ms of silence: Python pads a WAV (`core/audio.pad_wav`) and decodes MP3 / Ogg / … with `QAudioDecoder` into such a WAV (kept in the media cache); Rust appends silence to the rodio sink and keeps the stream open until the device has drained. FFplay gets the same tail (`apad`).

### Added
- **Choose the sound player** in Tercihler → Ses (`audio.player`): Otomatik (built-in; else the first of mpv, FFplay, VLC, MPlayer that is installed; else the system's), Dahili oynatıcı, mpv, FFplay, VLC, MPlayer, Sistemin oynatıcısı, Özel komut (`audio.command`, with `{file}`, `{volume}`, `{speed}`). A player that is not installed falls back to the system's. VLC / mpv are also found in their usual Windows and macOS folders.
- **Playback speed** (`audio.speed`, 0.5–1.5): slow a sound down to hear it better (built-in players and every external one).
- **Replay / stop** buttons for the last sound in the status bar (both editions).
- The old "Sistem oynatıcısını kullan" setting becomes `audio.player = system` by itself. Command lines and padded WAVs are the same in both editions (`audio_golden.json`).
- **New README screenshots**, all taken again from the current program (2720×1640): Rust in Dracula and light, Python in Nord, a four-theme picture (`themes.png`), the language picker, *Tercihler → Ses* with the player list, the scan popup, the *Sözlükler* window (`dictionaries.png`), Turkish and Arabic, Arabic in the Rust edition. `docs/screenshots/shoot.py` (Python edition, offscreen, no display) and `docs/screenshots/shoot_rust.sh` (Rust edition under Xvfb) make them all from the invented demo dictionaries.

## [0.2.0] — 2026-11-22

StarDict **synonyms** and one broken source less — in both editions.

### Added
- **StarDict synonyms (`.syn`, also `.syn.dz`):** a word that is not a headword is looked up among the dictionary's synonyms — *went* opens the article of *go*, *mice* the one of *mouse* (exact first, then ignoring case; each article once). Synonyms are offered by the word list, the index and "Bunu mu demek istediniz?" too. Many StarDict dictionaries (Wiktionary builds above all) keep their inflected forms only there, so far more words are found.
- Article stores keep the synonyms (`synonyms` table, same in both editions); a store from an earlier version still works. The `.syn` is part of a StarDict's stamp, so **only StarDicts that have one are read again** on the next start (in the background, as after a file change).

### Removed
- **FreeMdict cloud** is no longer a built-in source: its server answers HTTP 500 to folder listings. A setup that still has it loses it (and its cached list) at the next start, and the default server falls back to dictz-data; a copy pointed at another address is kept as the user's own source. It can still be added by hand (*Kaynaklar → Ekle…*, type Nextcloud share).

## [0.1.9] — 2026-11-22

**27 themes** and default sources that really work — in both editions.

### Added
- **27 interface themes** (Otomatik = the system's light or dark, plus Açık, Koyu, Sepya, Solarized Light / Dark, Gruvbox Light / Dark, GitHub Light / Dark, Catppuccin Latte / Mocha, Rosé Pine Dawn / Rosé Pine, Nord Light / Nord, One Light / One Dark, Nane, Lavanta, Dracula, Monokai, Tokyo Night, Everforest, Gece mavisi, Gece siyahı, Yüksek kontrast (açık / koyu)), from one table shared by both editions: `dictz/resources/themes.json` (Rust copy `dictz-rs/src/gui/themes.json`, made by `make_samples.py`). Each theme colours the window and the article page and brings its own accent colour, used while *Vurgu rengi* is left at its default. Pick one in **Görünüm → Tema**, under the toolbar's theme button (a menu now, light themes first, then the dark ones) or in Tercihler → Görünüm.

### Fixed
- **Default sources still showed errors after v0.1.8:** built-in sources are stored in `sources.json` the first time it is read, so a changed built-in address never reached an existing setup. A stored built-in still on a retired address now moves to today's address (its on / off switch stays, its cached error is dropped; an address the user typed is kept) — `RETIRED_URLS` in `sources.py` / `sources.rs`.
- **StarDict archive:** download.huzheng.org no longer answers at all; the built-in source now reads the huzheng mirror recovered from the Internet Archive, **https://stardict.uber.space/**. The web-folder reader also follows static sites whose folders are `…/index.html` pages.

## [0.1.8] — 2026-11-22

Everything about dictionaries in **one window**, a search that **never freezes**, and a search box that **stays put** — in both editions.

### Changed
- **Fast search:** the word list and "Bunu mu demek istediniz?" are worked out on their own thread (`dictz/core/suggest.py` ↔ `dictz-rs/src/suggest.rs`) with its own read-only connection to the index; typing never waits for them, and only the newest request is answered. The fuzzy candidate list (every headword of the enabled dictionaries) is built **once** in the background — after loading and a moment after a dictionary is switched on or off — with its lower-cased copy, instead of on the first typo and again after every change; each dictionary's own list is kept, so switching one dictionary does not read all the others again. A "no result" page gets its suggestions as soon as they are ready. The Rust matcher skips candidates by length before any work and no longer lower-cases every candidate on every keystroke.
- **The search box is fixed** above the side tabs, with an **Enter button (⏎)** beside it: it stays when Sözlükler, Favoriler or Geçmiş is open, and typing brings the word list back.
- **Tercihler** no longer has a *Sözlükler* page that only pointed elsewhere: the dictionary settings are in **Sözlükler → Ayarlar** (and the Sözlükler menu's *Sözlük ayarları…*).
- Default sources: **StarDict archive** is read over `http://download.huzheng.org/` (the site has no HTTPS, so the old `https://` address was refused); **dictz-data** reads the catalog kept in the dictz repository (`docs/dictz-data/catalog.json`) until its own repository exists, so it no longer answers 404.
- **One Sözlükler window** (Sözlükler → Sözlükler…, Ctrl+M; the cloud button) replaces the dictionary manager, the Dictionary Center and the dictionary pages of Tercihler. Seven tabs: **Sözlüklerim** (search order with drag and ▲ ▼, on / off, only this, info, reindex, open folder, add files / folder, remove from the list or **with the files**, catalog licence and ↑ update per row), **Klasörler** (scanned folders, subfolders box, scan now), **Katalog**, **Kaynaklar**, **İndirmeler**, **İçe / Dışa aktar**, **Ayarlar** (dictionary and catalog settings, saved as you change them). The old *Kurulu* tab is folded into Sözlüklerim and Katalog (update one / all).
- **One Sözlükler menu**: Sözlükler… (Ctrl+M), Sözlük ekle… (Ctrl+O), Klasör ekle… (Ctrl+Shift+O), Bağlantıdan sözlük ekle… (Ctrl+Shift+L), Sözlük klasörleri…, Sözlük indir (katalog)… (Ctrl+Shift+M), Kaynaklar (sunucular)…, Kurulumu dışa / içe aktar…, Tümünü etkinleştir / devre dışı bırak, Sözlük ayarları…. Dosya keeps only the article, favourites, desktop shortcut and Çıkış; Tercihler loses the Sözlükler and Sözlük Merkezi pages.
- **Dictionary icons do something:** in the dictionary bar a click goes to that dictionary's article, **Ctrl+click** switches it on / off (an off dictionary is drawn faded), right click opens a menu (aç / kapa, yalnızca bunu etkinleştir, bilgi, Sözlüklerimde göster, kaldır). Switching re-runs the current search.

### Added
- **Drag to reorder** dictionaries in the Sözlüklerim tab, the dictionary bar, the "Bulunduğu yer" panel and the left pane; the order is saved at once (`move_before` / `set_order`, same in both editions).
- Removing a dictionary *with its files* deletes only its own files (`own_files`: source files, `.syn`, media archive), the same in both editions (`tests/test_center.py`, `dictz-rs/tests/center.rs`).
- New `enter` interface icon; 25 new texts in all 25 interface languages.

## [0.1.7] — 2026-11-22

The **Dictionary Center**: find, download, install, update and remove free dictionaries from many servers — or from your own server, folder or link — with every dictionary's **licence**; export and import the whole setup. In **both editions**, with the same files, commands and results.

### Added
- **Dictionary Center window** (Dosya → Sözlük Merkezi…, Ctrl+Shift+M, the cloud button on the toolbar) with five tabs:
  - **Katalog** — every dictionary of the enabled sources in one sortable table (name, languages, kind, format, words, size, licence, source, date); filters for text, source and target language (with counts and ⇄), source, licence status, format, "only those dictz opens", "hide installed"; a detail pane with the licence and what it allows (credit, share-alike, commercial use), the files and their checksums; ✓ installed, ↑ update available; install with a button or a double click, remove, open the page, copy the links.
  - **Kaynaklar (sunucular)** — the servers: on / off, add, edit, delete, up / down, make default (★), refresh, export / import the list (without passwords), restore the built-in ones. The source editor: address, type (with "guess"), file filter, language pattern, languages and licence for sources that do not say, depth, sign-in (user + password, token, custom header, share password), notes, and a **Dene** button that reads the source at once.
  - **İndirmeler** — the download queue: several at once, progress, speed, pause / resume / cancel / retry; an interrupted download continues where it stopped (HTTP Range); size and SHA-256 / SHA-512 / MD5 are checked; zip, tar, tar.gz, tar.xz and tar.bz2 are unpacked safely (no path leaves the install folder); the history below.
  - **Kurulu** — what was installed from the catalog, with version, date, licence, folder and available update; update one or all, remove with or without the files, open the folder or the licence.
  - **İçe / Dışa aktar** — export / import the **whole setup** as one zip (dictionary list, settings, sources, install records, history and favourites, optionally the dictionary files), merging or replacing; export the dictionary list with licences as CSV / JSON / TXT; build a `catalog.json` for your own server and check one; the licence table.
- **Bağlantıdan sözlük ekle…** (Ctrl+Shift+L): any link to a dictionary file or archive (also `file:`) is downloaded, unpacked and added; a link that looks like a server is offered as a new source.
- **10 source types:** dictz catalog (`catalog.json`, with `include`), FreeDict database, GitHub releases, GitHub folder, web folder listing, WebDAV, Nextcloud share, Internet Archive search, local folder, Telegram channel (listed; files open in Telegram).
- **9 built-in sources:** dictz-data (github.com/bayramkotan/dictz-data, the default server), FreeDict, Wiktionary Dictionaries (Vuizur), Wiktionary StarDict (xxyzz), ECDICT, the StarDict archive at download.huzheng.org, the Internet Archive, the FreeMdict cloud and the Dictionaries_GoldenDict Telegram channel. Every address can be changed or removed.
- **Licences:** 26 licence ids (CC0, CC BY, CC BY-SA, CC BY-NC, GPL, LGPL, AGPL, GFDL, MIT, BSD, Apache, ODbL, WordNet, EDRDG, FreeDict, Wiktionary, public domain, free, personal use, unknown) with status **open / free / unknown / nonfree** and what each allows; other spellings are recognised. Unknown and personal-use dictionaries are marked, can be hidden, and dictz asks before downloading them.
- **ISO 639 language table** (`languages.json`): `en`, `eng`, `English`, `İngilizce`-style names all become one code, shown as "English (en)".
- **Command line:** `dct sources [list|add|edit|remove|enable|disable|default|up|down|refresh|export|import|reset]`, `dct catalog [TEXT] [--from --to --license --format --supported]`, `dct catalog show|languages|updates|build|check`, `dct install ID|NAME|URL…`, `dct uninstall`, `dct downloads [clear]`, `dct licenses`, `dct setup export|import|show`, `dct dicts --export FILE [--format csv|json|txt]`; shell completion for all of them.
- **10 new settings** (page "Sözlük Merkezi"): use internet sources, refresh catalogs every N days, downloads at once, folder for downloaded dictionaries, check checksums, keep archives, add after install, show unknown licences, proxy, timeout — **90 settings in 10 pages**.
- `docs/CATALOG.md` — the catalog format, sidecar `<file>.json`, licences, source types; `docs/dictz-data/` — the starting point of the dictz-data server repository.
- Six new interface icons (download, upload, link, server, center, license); 211 new texts in all 25 interface languages.

### Fixed
- `file:` links are read the same way in both editions and on every system: `file:///C:/x`, `file://C:/x`, `file://C:\x`, `file:C:\x`, `file:///C|/x`, `file://localhost/x` and UNC `file://host/share/x` (the Rust edition read `file://C:\…` as a host name on Windows).

### Changed
- dictz now goes online also for the Dictionary Center's sources, only when it is used; `center.online` switches it off.

### Rust edition
- New default feature `center` (pure-Rust: regex, sha2, md-5, lzma-rs, bzip2 with the pure-Rust backend); `cli` and `gui` turn it on.
- Python ↔ Rust golden tests for every source type (recorded answers in `tests/data/center/`), the licence table, the built-in sources and the language codes.

## [0.1.6] — 2026-11-21

Speaker-only sound buttons, one dictz window ever, and a tray icon from the start — in **both editions**.

### Changed
- **Sound buttons show only a speaker icon** (dictz's own `sound` icon, in the link colour); the file name is in the tooltip ("Sesi çal — house_gb.wav") instead of next to every sound in the article.

### Fixed
- **Only one dictz runs.** A second start — by hand, at log-in, or of the other edition — no longer opens a second window: both editions take an operating-system lock on `instance.lock` in the data folder, and a second start hands its request (show the window, add files, open the popup) to the running one, even while that one is still starting or busy. Before, a window that did not answer within a second (still loading) let a second one open.
- **Tray icon from the start:** when the desktop's tray is not ready yet (at log-in), the Python edition tries again every 2 seconds for a minute instead of giving up.
- Start with the system, the tray icon, close / start to tray and single instance are all in **Preferences → General**.

### Changed (Rust edition)
- Minimum Rust version 1.89 (`File::try_lock`).

## [0.1.5] — 2026-11-21

Dictionaries are added in the background, several at once, and the pictures and sounds of GoldenDict packs are found — in **both editions**.

### Fixed
- **Pictures and sounds of GoldenDict packs** (e.g. Oxford Advanced Learner's 8th): sounds did not play and pictures showed as broken, because the media zip was named `X.dsl.dz.files.zip` (with `.dz`, GoldenDict's name) and dictz looked only for `X.dsl.files.zip` / `X.files.zip`. Now every name GoldenDict tries is looked for — `X.dsl.dz`, `X.dsl` and `X`, each as a `.files/` folder and a `.files.zip`, in any letter case — then StarDict's `res/` and the dictionary's folder.
- A media zip is opened once and its list of names kept, so articles with many pictures and sounds open fast even with zips of 100 000+ files.
- **Adding dictionaries froze the window** (both editions): "Sözlük ekle", the dictionary manager's add, dropped files and "Reindex" read every file in the window's own thread — with big dictionaries the window stood still for minutes with no progress shown. Now all of it runs in the background:
  - new or changed dictionaries are read by **several workers at once** — separate processes in the Python edition (no waiting on Python's GIL), threads in the Rust edition; one coordinating thread writes `dictionaries.json` and the headword index;
  - folders are listed in the background too (adding a big folder tree, the scan at start, "Rescan");
  - work added while a load runs joins it instead of starting a second one;
  - "Reindex" (one dictionary or all) runs in the background; each dictionary keeps its place in the list.
  - Measured with 9 large dictionaries (1.5 million headwords): before, the window was frozen for the whole 36 s; now the longest pause is 0.4 s, and with 2 workers it is done in 21 s.
- **Progress in the status bar**: "Loading dictionaries (3/9): a.dsl, b.bgl", a bar with the share done (the dictionaries being read count with their part), a tooltip with each running dictionary's share, and a **stop** button (adds no more new dictionaries; the ones being read finish).

### Added
- Setting **Dictionaries prepared at once** (`dictionaries.build_workers`, Preferences → Dictionaries, 80 settings): 0 = automatic (processors − 1, at most 4).

## [0.1.4] — 2026-11-21

A compact window like GoldenDict, with dictz's own icons and an interface scale — in **both editions**.

### Changed
- **A new, compact window like GoldenDict** (both editions).
  - The **search box and the word list** are in the left pane (GoldenDict's search pane); Dictionaries, Favourites and History are icon tabs next to it. An empty search box lists the last searched words. Ctrl+F always brings the search pane back.
  - **One toolbar row**: back / forward, the **dictionary bar as small icon toggles** (click: on/off, right click: only this one), then random word, favourite, zoom out / normal / in, theme, scan popup, preferences and the language flag.
  - **dictz's own line icons** (`dictz/resources/icons/*.svg`, drawn in the theme's colour; the Rust edition uses the same pictures), instead of the system's mixed icons.
  - **Articles without cards**: a thin strip per dictionary (icon, name, language pair; copy and "search only here" appear on hover), the text right under it, small paddings. The tab row is hidden while there is only one tab.
  - Smaller paddings, square corners and thin lines everywhere; the same colours in both editions. The status bar shows the last search on the left and the dictionary count and zoom on the right.
  - Smaller default sizes: interface font 13, article font 15, line spacing 1.45, headword 1.2×, side pane 230 px. Settings that were still at the old defaults move to the new ones once; values you chose yourself are kept.
- **Interface scale** (Preferences → Appearance, `appearance.ui_scale`, 50–250 %, 79 settings): makes the whole window larger or smaller on high-resolution screens; on top of the system's own scale. The Python edition applies it after a restart and keeps fractional system scales (125 %, 150 %) sharp.
- README screenshots retaken with the new window.

## [0.1.3] — 2026-11-17

A start reads only the JSON files, and dictz can start with the system in the tray — in **both editions**.

### Changed
- **Nothing is re-scanned or re-read at start.** Every dictionary of the list opens from `dictionaries.json` alone: the list keeps each dictionary's languages, counts, author and a stamp of its files (size + modification time). When the stamp still matches, neither the dictionary file nor its article store is opened until the first lookup. Only when a file really changed is it read again — and the list is updated at once.
  - Dictionary icons are looked for once and kept in `icons/` in the data folder (no folder listing and no Babylon file read at every start).
  - The dictionary folders are not listed again when they have not changed: `scan_cache.json` keeps each folder's listing with its time; adding, removing or renaming a file in a folder is noticed.
  - Adding, removing, moving, switching off or reindexing a dictionary updates the JSON files at once.
  - A folder that changed less than 2 seconds before it was listed is listed again at the next scan: within one file-system clock tick its time may not move when a file is added, and the new file would be missed.

### Added
- **Start with the system** (Preferences → General, `general.autostart`, 78 settings): dictz starts by itself when you log in — Windows (Run key), Linux (`~/.config/autostart`), macOS (LaunchAgent) — hidden in the system tray; the tray icon is always shown then. If dictz is already running, the log-in start does nothing.

## [0.1.2] — 2026-11-17

Fast start, dictionaries that no longer get lost, and dictionary folders like GoldenDict — in **both editions**.

### Fixed
- **Dictionaries no longer get lost.** Several windows, the background loader, the CLI and the other edition could change the list at the same moment; one change then wiped out the other. Every change now takes turns through `dictionaries.json.lock` and reads the file again first. The Rust edition no longer writes two changes into the same temporary file. The previous list is kept as `dictionaries.json.bak` and is used if the file is ever broken.
- Windows: the selftest no longer fails because an article store is still open when its temporary folder is deleted; "Reindex" closes a dictionary's store before replacing it (Windows cannot replace an open file).
- **A dictionary that cannot be opened no longer disappears** from the window: the side panel and the dictionary manager show it as **⚠ Name — could not be opened**, with the reason on hover. It keeps its place and can be switched off or removed.

### Added
- **Dictionary folders, like GoldenDict's Sources → Files.** Preferences → Dictionaries and the dictionary manager show the list of folders; each folder has its own **Subfolders** box, plus **Add folder…**, **Remove** and **Scan now**. The folders are kept in `settings.json` and scanned at every start, so new dictionaries put into them appear by themselves.
  - Every **Add folder…** (menu, dictionary manager, a folder dropped on the window) now keeps the folder in that list and adds its dictionaries in the background, without asking.
  - New setting `dictionaries.flat_folders` (77 settings): the folders scanned without subfolders. `dictionaries.recursive` is the default for a new folder.
  - Removing a folder does not remove its dictionaries.

### Changed
- **Fast start, like GoldenDict** (both editions). A dictionary is now parsed **once**, when it is added or its file changes; its articles go into an article store `articles/<id>.db` in the data folder. Every later start opens those stores and reads nothing else; an article is read (and unpacked) only when it is shown.
  - Measured with 500,000 headwords (StarDict 300k + DSL 100k + Babylon 100k): Python start 7.2 s → 0.07 s, Rust 1.0 s → 0.01 s; the Python window has the dictionaries 0.03 s after it opens.
  - The store is rebuilt by itself when a dictionary's files change (size or modification time); "Reindex" (window, dictionary manager, `dictz reindex`) now reads the file again too.
  - Lookups give exactly the parsers' answers (exact word, then the first case-insensitive match, then up to 50 prefix matches).
  - A store written by one edition is read by the other; removing a dictionary deletes its store.
  - The first start after the update parses every dictionary one last time to build the stores.
- Building the headword index reads only the headwords, not the articles.

## [0.1.1] — 2026-11-16

The dictionary list moves to **`dictionaries.json`**, in **both editions**: dictionaries are no longer mixed up or lost.

### Fixed
- **Dictionaries no longer get mixed up or lost** (both editions). The dictionary list — order, on/off and names — now lives in **`dictionaries.json`** in the data folder, written at once after every change and shared by both editions and the CLI.
  - A dictionary is recognised by its **file path**, not its name. Two different files with the same name both stay in the list; the second one is shown as **`Name (2)`** (then `(3)`…), everywhere: list, article headers, search results.
  - A dictionary whose file is missing or fails to load keeps its place in the list; it is no longer moved or dropped when the others are saved.
  - New dictionaries are added at the end and never take another one's place.
  - The old list in `dictz_index.db` is moved to `dictionaries.json` once, on the first start (order and on/off kept, duplicate files dropped). The headword index stays in `dictz_index.db`.
- New parity golden `registry_golden.json`: both editions write `dictionaries.json` byte for byte the same.

## [0.1.0] — 2026-11-16

The **interface in 25 languages**, **dictionary icons and article cards**, and READMEs with screenshots — in **both editions** (Python and Rust). After 0.0.9 the version moves to 0.1.0, not 0.0.10.

### Added
- **25 interface languages** in **both editions**, chosen from the flag at the top right of the window (or Tercihler → Genel → Arayüz dili, `general.language`; `auto` follows the system language):
  - Türkçe, English, Azərbaycan türkcəsi, Deutsch, Français, Español, Italiano, Português, Nederlands, Polski
  - Русский, Українська, العربية, فارسی, اردو, Қазақша, Кыргызча, Oʻzbekcha, Türkmençe
  - 中文, 日本語, 한국어, Bahasa Indonesia, Bahasa Melayu, हिन्दी
  - Every menu, button, message, settings label and help text is translated; Arabic, Persian and Urdu are laid out right to left (Python) or shaped and reordered (Rust).
  - The catalogues are shared JSON files; a test fails if a text is missing in any language.
- **Dictionary icons and article cards** in **both editions**. Every place that names a dictionary shows the same badge: article headers, the dictionary bar, "found in" and the sidebar list.
  - The badge is the dictionary's own icon when it has one: a picture next to it with the same name (`Oxford.ifo` → `Oxford.ico` / `.png` / `.bmp` / `.jpg` / `.gif`, as in GoldenDict), or the icon stored inside a Babylon `.bgl` file.
  - Otherwise it is a generated badge: the dictionary's monogram (`Adil Hindistan En2Tr` → **AH**) on its own colour, which stays the same everywhere and between runs.
  - Each article is a card. Its header carries the badge, the name, the language pair (`EN → TR`, from the dictionary's metadata or its name: `En2Tr`, `English-Turkish`, `İngilizce → Türkçe`), the format (`StarDict` / `DSL` / `BGL`), the article count, copy / "only this one" and a collapse arrow, on a strip in the dictionary's colour.
  - Tooltips show name, languages, format and word count.
- `dictz/core/dictident.py` / `dictz-rs/src/dictident.rs` with a new parity golden (`dictident_golden.json`); the parity BGL sample now carries an icon.
- README and `dictz-rs/README.md` show screenshots: main window (light and dark), language picker, preferences, scan popup, Arabic interface, Turkish interface. `docs/screenshots/demo_dicts.py` rebuilds the invented demo dictionaries they use.

### Changed
- New setting `general.language` (76 settings).
- The Rust toolbar leaves room for longer translated labels; the language button is always shown.
- Roadmap renumbered: dictionary groups are v0.1.1, and later versions follow (x.y.9 is followed by x.(y+1).0).

## [0.0.9] — 2026-11-16

A **short command name, version flags and desktop shortcuts** in **both editions** (Python and Rust), plus rewritten READMEs.

### Added
- **`dct`**, the short name of `dictz`: the same program with the same commands.
  - Python: a second console script (`pip` / `pipx` install `dictz` and `dct`).
  - Rust: a second binary, `cargo install dictz` installs both.
  - Portable builds: `dct` next to `dictz` (a link on Linux/macOS, `dct.exe` on Windows); `dictz update` updates both.
  - Help and errors show the name you typed.
- **Every version spelling** works and prints `dictz X.Y.Z (… edition)`: `-v`, `-V`, `--version`, `--Version`, `--VERSION`, `-version`, `-Version`, `-VERSION`, `dct version`.
- **Desktop shortcut:** `dct shortcut` (`--desktop-only`, `--menu-only`, `--remove`) and **Dosya → Masaüstü kısayolu oluştur**.
  - Linux: `~/.local/share/applications/dictz.desktop` plus a trusted launcher on the desktop (`xdg-user-dir DESKTOP`, so localized folders like *Masaüstü* work), with the dictz icon.
  - Windows: `dictz.lnk` on the Desktop and in the Start menu, with a `.ico` icon.
  - macOS: a `~/Applications/dictz.app` launcher bundle (Launchpad, Spotlight) with a `.icns` icon, plus a link on the desktop.
  - The shortcut starts the copy you are running: the AppImage, the portable exe, the pipx / venv script or the cargo binary. Existing shortcuts are replaced.
- Shell completion registers both names (bash, zsh, fish, PowerShell).

### Changed
- README and `dictz-rs/README.md` were rewritten with install steps per platform:
  - Linux, Windows and macOS, each portable / pipx / pip / cargo
  - PATH notes for the Windows *Scripts* folder
  - Gatekeeper / SmartScreen notes
  - Wayland and `libxcb-cursor0` notes
  - data folders and a completion table
- CI checks `dct -V` on the wheel, the frozen builds and the Rust release binary.
- Rust: the program entry moved into the library (`dictz::entry`), so both binaries share it.
- Roadmap: dictionary groups move to v0.0.10, and every later version moves up by one.
- CI: no `run-name` any more. The Actions list shows only the commit title, and the preflight fails a release title longer than 72 characters.

## [0.0.8] — 2026-11-16

The **scan popup**, GoldenDict's main feature, in **both editions** (Python and Rust), with the same settings, commands and protocol.

### Added — scan popup
- When scanning is on, a word copied or selected in **any program** opens in a small window next to the mouse:
  - **Ctrl+C+C**: the same text copied twice quickly (interval adjustable, 500 ms by default)
  - **every copy** (optional)
  - **selection** on Linux (X11 and the Wayland desktops that allow it) — select a word, no key needed
- Copied text is cleaned: punctuation around it is stripped, spaces are joined; lines and text longer than the limit are ignored. Copies made inside dictz itself are ignored.
- The popup window:
  - search box, 📌 pin, ⤢ "open in the main window", ✕ / Esc
  - opens next to the mouse and stays on top (both switchable)
  - hides when the mouse leaves (delay adjustable) unless pinned
  - remembers its size
  - links inside an article open in the popup; sounds play
  - lookups go to the history (switchable)
- "Tarama" button in the toolbar and Görünüm menu; "look the clipboard up in the popup" menu item.

### Added — tray, hotkeys, single instance
- **Tray icon**: click = show / hide; menu with scanning on/off, look up clipboard, preferences, quit. Optional "close to tray" and "start in tray".
  - Python: Qt tray. Rust: StatusNotifierItem on Linux (KDE, GNOME with the AppIndicator extension, …), the native tray on Windows and macOS.
- **Global hotkeys** (work while dictz is not focused):
  - Ctrl+F11 shows / hides the main window
  - Ctrl+F12 turns scanning on / off
  - Ctrl+Shift+F11 looks the clipboard up in the popup
  - Changeable or off in Tercihler → Genel kısayollar.
  - Supported on Windows, macOS and Linux X11; on Wayland, bind a desktop shortcut to the new commands instead.
- **Single instance**: starting dictz again brings the running window to the front, passing on any dictionary files.
- New commands, the same in both editions:
  - `dictz show`: brings the running window to the front, starting it if needed
  - `dictz popup [WORD]`: opens the scan popup; with no WORD it uses the clipboard
  - `dictz watch on|off|toggle|status`
  - `dictz gui --popup WORD`
  - Either edition's command line talks to either edition's window over a local, token-protected connection (`instance.json` in the data folder).
- The window and tray use the dictz icon, with identical pixels in both editions.

### Added — settings
- 21 new settings, for **75 in 9 pages**:
  - New page "Tarama penceresi": on/off, Ctrl+C+C, every copy, selection, Ctrl+C+C interval, maximum length, near the mouse, always on top, auto-hide, hide delay, width, height, record in history.
  - New page "Genel kısayollar": on/off and the three hotkeys.
  - General page: tray icon, close to tray, start in tray, single instance.

### Changed
- Python: `python-xlib` is a dependency on Linux (global hotkeys through XGrabKey, no compiler needed). On macOS, `pip install "dictz[hotkeys]"` adds pynput.
- Rust: new default feature `scan`. It is pure Rust on Linux: x11rb and the D-Bus tray, with no new system packages.
- The Rust settings schema is now generated from the Python one by `tests/data/parity/make_samples.py`.
- New parity golden file `scan_golden.json` covers text cleaning, Ctrl+C+C timing, hotkey parsing and the icon pixels. Both test suites check it.

## [0.0.7] — 2026-11-15

Everything below is in **both editions** (Python `pip install dictz`, Rust `cargo install dictz`), with the same commands, settings and output.

### Fixed
- **Python 3.14: Babylon (`.bgl`) dictionaries could not be opened and start-up hung for 5–10 s.**
  - Python 3.14 moved the `_compression` module. PyGlossary's Babylon plugin failed with "Module '_compression' not found … skipping plugin 'babylon_bgl'". dictz now registers the new module under the old name before PyGlossary loads.
  - PyGlossary's log noise is silenced; set `DICTZ_DEBUG=1` to see it again.
  - Dictionaries are loaded **in the background**: the window opens at once and a progress bar shows the loading.
- `dictz add` stored relative paths, so a dictionary added from another folder was "missing" later. Paths are now stored as absolute paths.
- Re-adding dictionaries could switch disabled dictionaries back on.

### Added — command line (`dictz <command>`)
- A detailed command line, like venvstudio / isnady. Without a command the window opens, as before; `dictz FILE…` still opens the window with those dictionaries.
- Commands:
  - looking things up: `lookup` (alias `l`), `suggest` (`s`), `fuzzy` (`f`), `random`, `shell` (interactive prompt)
  - dictionaries: `dicts` (`ls`), `add`, `remove` (`rm`), `enable`, `disable`, `move`, `info`, `reindex`, `scan`, `dump` (tsv / json / txt)
  - your data: `history`, `favorites` (`fav`), `config` (`list` / `get` / `set` / `reset` / `path` / `export` / `import`), `paths`
  - maintenance: `doctor`, `selftest`, **`update`** (`upgrade`), `version`, `completion` (bash / zsh / fish / powershell), `help`
- **`dictz update`** finds out how this copy was installed and updates it in place:
  - Python: pip, pipx, venv, `--user`, editable checkout, system install (with `sudo`) or a portable / AppImage build (downloaded from the GitHub release)
  - Rust: `cargo install` or a portable binary (downloaded and swapped; Windows keeps a `.old` copy until the next start)
  - `--check` only looks; `--yes` does not ask.
- Global options: `--data-dir DIR` (also `DICTZ_DATA_DIR`), `--no-color` (also `NO_COLOR`), `-v/--version`. Most commands have `--json`.
- The Rust Windows build attaches to the calling console, so CLI output shows up in cmd / PowerShell.

### Added — settings (more detailed than GoldenDict)
- **54 settings in 7 pages** (Genel, Görünüm, Makale, Arama, Sözlükler, Ses, Geçmiş ve Favoriler), stored in one **`settings.json`** that both editions read and write.
  - general: restore tabs, restore last search, check for updates on start, confirm quit, remember window, always on top, load in background
  - appearance: theme, accent color, UI font and size, toolbar / dictionary bar / found-in panel / sidebar / status bar on-off, sidebar side, tab title length
  - article: font, size, line spacing, headword size, zoom, max width, dictionary headers, open collapsed, pictures, max picture height, find highlight color
  - search: live search, delay, minimum letters, suggestion count, prefix fallback, fuzzy on/off, threshold, count and fill, max articles, Enter opens a new tab, select all on focus, ignore case
  - dictionaries: dictionary folders (scanned on start), recursive, scan on start, reindex changed files
  - sound: auto-play, volume, system player
  - history: on/off, sidebar counts, database limit (old rows purged), clear on exit
- The **Preferences window** is built from the schema:
  - a search box across all settings
  - ↺ reset per setting, "reset this page" and "reset all"
  - a **Shortcuts** page
  - an **Advanced** page: open data folder, rebuild all indexes, check for updates, clear history / favorites, export / import settings
  - Uygula / Tamam / İptal
- Old settings (Python QSettings, Rust `dictz-rs.ini`) are imported once.

### Added — interface
- **Dictionary bar**: one toggle per dictionary; right-click = only this one; "Tümü" turns all on.
- **"Bulunduğu sözlükler" panel**: which dictionaries have the word; click to jump to that article.
- **Collapsible articles** per dictionary, with "kopyala" (copy as text) and "yalnızca bu" (search only this dictionary in a new tab).
- **Find in page** (Ctrl+Shift+F, F3 / Shift+F3) with highlighting and an n/m counter.
- Save article as HTML or text (Ctrl+S), copy article (Ctrl+Shift+A), random word (Ctrl+R), full screen (F11), always on top, view toggles, theme menu.
- Menus: Dosya, Düzen, Görünüm, **Git**, **Sözlükler**, Yardım (shortcuts F1, command-line help, check for updates, data folder, about).
- Sidebar: filter boxes, counts, right-click remove, favorites export; double-click a dictionary for its details.
- Dictionary manager: table (on, name, format, words, languages, file), add files / folder, top / up / down / bottom, reindex, info, remove with confirmation.
- Status bar: loading progress, "n madde · n sözlük · n ms", enabled dictionaries, zoom.
- Dictionary folders are scanned on start; files changed since indexing are reindexed.

### Changed
- CI tests Python 3.14 as well; the 3.14 classifier was added.
- More parity golden files (`tests/data/parity/`): article text, settings schema, CLI command list, shell completion scripts and shortcuts. Both editions are tested against them.

## [0.0.6] — 2026-11-15

**dictz now ships as two full editions with the same features:** Python (`pip install dictz`, Qt) and Rust (`cargo install dictz`, egui). Both are released from the same tag with the same version.

### Added — Rust edition (`dictz-rs/`, crates.io)
- **Full application**, no longer a scaffold. The binary `dictz` has `--version`, `--selftest` and `FILE…` arguments. The GUI has the same layout, Turkish labels and shortcuts as the Python edition:
  - menu bar, toolbar (back/forward, search, favorite, zoom, theme, preferences), live suggestions
  - tabbed articles
  - sidebar with Sözlükler / Favoriler / Geçmiş
  - dictionary manager (enable/disable, add, remove, up/down, add by path) and preferences (theme, font file, size, search delay)
  - about box, light/dark/auto themes, zoom, drag-and-drop of dictionary files
- **Native parsers**, written in Rust without Python or PyGlossary:
  - **StarDict**
  - **DSL**: a port of PyGlossary's DSL reader
  - **Babylon `.bgl`**: a port of PyGlossary's Babylon reader, covering charsets, `<charset>` tags, entities, part of speech, title and transcription fields, `$index$` markers, type-11 blocks and the Persian clean-up
- **SQLite FTS5 index**, **history** and **favorites** with the same schema and the same files as the Python edition. Both editions share one data folder, so dictionaries, history and favorites appear in both.
- A small HTML renderer for articles (colors, bold/italic, indented paragraphs, links, pictures, sounds), with readable colors in the dark theme.
- System fonts are used as fallbacks for wide script coverage (Turkish, Cyrillic, Greek, Arabic/Persian, CJK), plus a bold face.
- **Portable Rust binaries** on every release: `dictz-rs-linux-x86_64.tar.gz`, `dictz-rs-windows-x86_64.zip`, `dictz-rs-macos-arm64.tar.gz`. Each one runs `--selftest` in CI before it is published.
- Library use without GUI dependencies: `default-features = false`.

### Added — both editions (v0.0.6 features)
- **Fuzzy search / "did you mean"**:
  - When nothing matches, the not-found page lists the closest headwords with their similarity (%).
  - Suggestions are ranked closest-first and filled up with fuzzy matches, marked `≈`.
  - Scores are RapidFuzz `fuzz.ratio`, identical in both editions.
- **DSL pictures and sounds**:
  - `[s]picture.png[/s]` is shown inline and `[s]sound.wav[/s]` gets a ▶ play button.
  - Files are looked up in `X.dsl.files/`, then `X.dsl.files.zip`, then StarDict `res/`, then the dictionary folder; the match is case-insensitive.
  - Python plays sounds with QtMultimedia, Rust with rodio; both fall back to the system player.
- **Dictionaries come back after a restart.** They were lost on every start before.
- **Dictionary order is kept**: the manager's up/down now changes the search order and the sidebar order.
- **Parity tests**: `tests/data/parity/` holds a hand-made DSL, BGL and media zip plus golden output from the Python edition. `dictz-rs/tests/parity.rs` and `tests/test_parity.py` require byte-identical headwords, definitions and metadata. They were also checked against real PyGlossary test dictionaries (4 BGL, 4 DSL: identical).
- `--selftest` gained the **Babylon parser**, **Fuzzy matching** and **Media resolver** checks (6 checks in Rust, 7 in Python).

### Fixed
- **Python:** clicking links in articles did nothing with QtWebEngine; links now open (`bword://`, `http(s)://`, sounds).
- **Python:** DSL headwords containing `&`, `<` or `>` were stored XML-escaped (`rock &amp; roll`).
- Suggestions could come from disabled dictionaries when all dictionaries were disabled; the filter now runs in SQL.
- The PyInstaller spec excluded QtMultimedia; it is bundled now so sounds play in the portable builds.

### Changed
- **CI triggers on tag pushes only** (plus pull requests and manual runs), so a release is exactly **one** run. A plain push to `main` starts nothing.
- The Rust CI jobs install the ALSA headers, run the parity and library-only tests and the selftest, and publish with `cargo publish --locked`.
- `.gitattributes` marks dictionary samples as binary; `dictz-rs/target/` is ignored.

## [0.0.5] — 2026-11-15

### Fixed
- **Portable binaries did not start.** The PyInstaller entry point was `dictz/__main__.py`, whose relative import (`from .app import main`) crashes a frozen executable. New absolute-import launcher `packaging/pyinstaller/launch_dictz.py`.
- **DSL / Babylon files could not be opened from the portable binaries.** In a frozen build PyGlossary looked for its plugins and data (`plugins/`, `langs/langs.json`, `plugins-meta/index.json`) next to the executable instead of inside the PyInstaller bundle. `dictz.parsers.pyglossary_base` now imports PyGlossary so it resolves its root from the bundle, and the plugin `.py` sources are shipped as data so PyGlossary's directory scan finds them.
- PyGlossary 4.x vs 5.x keyword (`format` / `formatName`) for `directRead` is detected at runtime; the wrong one was silently ignored and fell back to extension sniffing.
- macOS bundle version (`CFBundleShortVersionString`) was hard-coded at 0.0.4; it is now read from `dictz/__init__.py`.
- About box showed a hard-coded 0.0.4; now uses `dictz.__version__`.

### Added
- **`dictz --selftest`** — headless check (no window) that loads a StarDict and a DSL dictionary, verifies the DSL + Babylon plugins and the SQLite FTS5 index. Exit code 0/1; report also written to `$DICTZ_SELFTEST_REPORT`.
- **`dictz --version`**
- **One release pipeline** in `.github/workflows/ci.yml`: a `v*` tag publishes to **PyPI**, **crates.io** and **GitHub Releases** (Linux AppImage + tar.gz, Windows zip, macOS Apple Silicon zip).
- Every frozen binary (and the AppImage, and the pip-installed console script) is executed with `--selftest` in CI before anything is published.
- `preflight` job: on a tag, fails within seconds if `PYPI_API_TOKEN` / `CARGO_REGISTRY_TOKEN` secrets are missing or the tag does not match the version in `pyproject.toml`, `dictz/__init__.py` and `dictz-rs/Cargo.toml`.
- **`dictz-rs/`** Rust crate (scaffold): `Dictionary` trait, `DictionaryEntry`, `DictionaryMetadata`, `DictzError`, `VERSION`; version kept in lockstep with the Python package.
- `tests/test_selftest.py` and new packaging assertions (61 tests).

### Changed
- Publishing uses **API-token secrets** instead of PyPI Trusted Publishing: no PyPI-side publisher registration and no GitHub environments needed.
- AppImage is built with `appimagetool` (packs the already-bundled PyInstaller tree) instead of `linuxdeploy`; works on CI without FUSE.
- Intel macOS binary dropped: GitHub's Intel macOS runners never start on public repositories and blocked the whole release. Intel Mac users: `pip install dictz`.
- Re-pushing a tag cancels the previous run instead of queueing behind it.
- `test.yml` + `release.yml` merged into `ci.yml`.

## [0.0.4] — 2026-11-15

### Added
- **Cross-platform portable builds** — Windows portable zip, Linux tarball + AppImage, macOS `.app` bundle
- **`packaging/pyinstaller/dictz.spec`** — single PyInstaller spec that builds on all three OSes; pulls in every PyGlossary plugin, keeps QtWebEngine, trims the unused Qt modules for a ~80 MB size cut
- **`packaging/appimage/build_appimage.sh`** — wraps a PyInstaller `--onedir` build into a standalone AppImage via `linuxdeploy`
- **`scripts/build.sh`** + **`scripts/build.ps1`** — one-command local builds that produce the same artifacts CI does
- **`.github/workflows/release.yml`** — tag-triggered matrix build (Ubuntu 22.04, Windows, macOS Intel + Apple Silicon), uploads each archive as a workflow artifact, and attaches them all to a new GitHub Release with auto-generated notes
- **`.github/workflows/test.yml`** — runs the test suite on every push/PR across Linux/macOS/Windows × Python 3.10/3.11/3.12
- **`docs/PACKAGING.md`** — build process, artifact table, CI flow, known caveats (Windows SmartScreen, macOS Gatekeeper, glibc floor)
- **`tests/test_packaging.py`** — asserts the spec, scripts and workflows exist, have the expected entry points, and are executable

### Changed
- About-box, welcome footer, and version strings bumped to 0.0.4
- README gains badges + links to GitHub Releases and a "Download" section
- TODO.md marks packaging done, promotes fuzzy matching + rich media to the top

## [0.0.3] — 2026-11-13

### Added
- **Tabbed definition view** — each lookup opens in its own tab, Ctrl+T / Ctrl+W / Ctrl+Tab
- **QWebEngineView-based renderer** — rich HTML rendering of definitions, with QTextBrowser fallback
- **Dockable sidebar** with Sözlükler / Favoriler / Geçmiş panes (Ctrl+B)
- **Back / Forward navigation** — Alt+← / Alt+→
- **Favorites + history** — persistent in SQLite
- **Dictionary manager dialog** — add / remove / reorder / enable / disable
- **Light + dark themes** with `auto` selection
- **Preferences dialog** — theme, font, debounce
- **Zoom** — Ctrl+= / Ctrl+- / Ctrl+0
- **Window state persistence**
- `dictz/storage/history.py`, `dictz/storage/settings.py`, UI modules, tests (24 total)

### Changed
- Main window completely rewritten; `IndexStore` schema gets `sort_order`; `QueryManager` honors enabled set

## [0.0.2] — 2026-11-13

### Added
- DSL (ABBYY Lingvo) and Babylon (.bgl) format support via PyGlossary
- `PyGlossaryDictionary` generic base
- CHANGELOG, LICENSE, tests for new parsers

### Changed
- `pyglossary` promoted to required dependency

## [0.0.1] — 2026-11-12

### Added
- Project bootstrap, native StarDict parser, SQLite FTS5 index, basic 3-pane UI, 11 tests
