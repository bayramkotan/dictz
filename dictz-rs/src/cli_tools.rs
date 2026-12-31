//! Command line of the 0.4.3 tools — the same commands and output as the
//! Python edition's `dictz/cli_tools.py`: `search`, `words`, `convert`,
//! `groups`, `serve` and `doctor --fix`.

use std::collections::HashSet;
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use clap::Subcommand;
use serde_json::{json, Value};

use super::{group, open_known, print_json, repr, resolve_target, Ctx, Out};
use crate::course::{self, Ask, Progress, Unit, Word};
use crate::groups::Groups;
use crate::media::MediaResolver;
use crate::{convert, fulltext, matching, repair, serve};

const GROUP_ACTIONS: [&str; 8] = [
    "list", "show", "set", "add", "drop", "rename", "delete", "use",
];

#[derive(Subcommand)]
pub enum ToolCmd {
    /// find words inside the articles (full text)
    Search {
        /// words; "a phrase", wor* (beginning), -word (without)
        text: Vec<String>,
        /// every word (all), one of them (any), as typed (phrase), close together (near)
        #[arg(short = 'm', long, default_value = "all", value_parser = ["all", "any", "phrase", "near", "regex"])]
        mode: String,
        /// only this dictionary (repeatable)
        #[arg(short = 'd', long = "dict", value_name = "NAME")]
        dict: Vec<String>,
        /// only the dictionaries of this group
        #[arg(short = 'g', long, value_name = "GROUP")]
        group: Option<String>,
        /// articles per dictionary
        #[arg(short = 'n', long, default_value_t = 20, value_name = "N")]
        limit: usize,
        /// only build the missing search indexes
        #[arg(long)]
        build: bool,
        #[arg(long)]
        json: bool,
    },
    /// list headwords by wildcard or regular expression
    Words {
        /// text found in the word; * and ? are wildcards
        #[arg(default_value = "")]
        pattern: String,
        /// PATTERN is a regular expression
        #[arg(short = 'r', long)]
        regex: bool,
        /// only this dictionary (repeatable)
        #[arg(short = 'd', long = "dict", value_name = "NAME")]
        dict: Vec<String>,
        /// only the dictionaries of this group
        #[arg(short = 'g', long, value_name = "GROUP")]
        group: Option<String>,
        /// at most N words
        #[arg(short = 'n', long, default_value_t = 0, value_name = "N")]
        limit: usize,
        /// only how many
        #[arg(long)]
        count: bool,
        #[arg(long)]
        json: bool,
    },
    /// convert, merge, filter or turn around dictionaries; make one from a word list
    Convert {
        /// dictionary names or files; .tsv .csv .json .txt word lists too
        #[arg(required = true)]
        source: Vec<String>,
        /// the new file: .ifo (StarDict), .dsl, .tsv, .csv, .json, .html, .txt
        #[arg(short = 'o', long, value_name = "FILE")]
        output: String,
        /// format, when the file name does not say
        #[arg(short = 't', long, value_parser = ["stardict", "dsl", "tsv", "csv", "json", "html", "txt"])]
        to: Option<String>,
        /// name of the new dictionary
        #[arg(long, value_name = "NAME", default_value = "")]
        name: String,
        /// keep only headwords that match
        #[arg(long = "match", value_name = "REGEX", default_value = "")]
        matching: String,
        /// keep only the headwords listed in FILE (one per line)
        #[arg(long, value_name = "FILE")]
        words: Option<PathBuf>,
        /// leave out the headwords listed in FILE
        #[arg(long, value_name = "FILE")]
        without: Option<PathBuf>,
        /// meanings become the headwords
        #[arg(long)]
        reverse: bool,
        /// do not copy pictures and sounds
        #[arg(long)]
        no_media: bool,
        /// add the new dictionary to dictz
        #[arg(long)]
        add: bool,
    },
    /// named sets of dictionaries: list, show, set, add, drop, rename, delete, use
    Groups {
        #[arg(default_value = "list", value_parser = clap::builder::PossibleValuesParser::new(GROUP_ACTIONS))]
        action: String,
        #[arg(value_name = "GROUP / DICTIONARY")]
        args: Vec<String>,
        #[arg(long)]
        json: bool,
    },
    /// the dictionaries as a local web page and JSON service
    Serve {
        #[arg(short = 'p', long, default_value_t = 8765, value_name = "N")]
        port: u16,
        /// 0.0.0.0 opens it to your network (anyone there can read the dictionaries)
        #[arg(long, default_value = "127.0.0.1", value_name = "ADDRESS")]
        host: String,
        /// also answer DICT clients (RFC 2229: dict, GNOME Dictionary, Emacs) here; usual port: 2628
        #[arg(long, default_value_t = 0, value_name = "N", hide_default_value = true)]
        dict_port: u16,
        /// only the dictionaries of this group
        #[arg(short = 'g', long, value_name = "GROUP")]
        group: Option<String>,
        /// open the page in the browser
        #[arg(long)]
        open: bool,
    },
    /// words and disk space per dictionary, format and language pair
    Stats {
        /// give unused room in dictz's databases back to the disk
        #[arg(long)]
        compact: bool,
        #[arg(long)]
        json: bool,
    },
    /// what a problem report says about this computer (nothing is sent)
    Report {
        /// open the page the report is sent from
        #[arg(long)]
        open: bool,
    },
    /// how one dictionary's articles look: folded, pictures, size, font, a note
    View {
        /// the dictionary
        name: String,
        /// start folded
        #[arg(long, value_parser = ["on", "off"])]
        closed: Option<String>,
        /// hide its pictures
        #[arg(long, value_parser = ["on", "off"])]
        no_images: Option<String>,
        /// text from right to left
        #[arg(long, value_parser = ["on", "off"])]
        rtl: Option<String>,
        /// leave it out of `dictz search`
        #[arg(long, value_parser = ["on", "off"])]
        no_fulltext: Option<String>,
        /// text size, 50 - 300
        #[arg(long, value_name = "PERCENT")]
        scale: Option<i64>,
        /// font of its articles ("" = as the others)
        #[arg(long, value_name = "NAME")]
        font: Option<String>,
        /// your note above its articles
        #[arg(long, value_name = "TEXT")]
        note: Option<String>,
        /// language its headwords are read in (en, tr …; off = no speaker)
        #[arg(long, value_name = "LANG")]
        voice: Option<String>,
        /// back to the defaults
        #[arg(long)]
        clear: bool,
        #[arg(long)]
        json: bool,
    },
    /// learn words by topic: 28 languages, lessons, days in a row
    Learn {
        /// code of the language to learn: en, de, ja …
        #[arg(value_name = "LANGUAGE", default_value = "", hide_default_value = true)]
        lang: String,
        /// a topic: its name or number
        #[arg(value_name = "TOPIC", default_value = "", hide_default_value = true)]
        topic: String,
        /// language of the explanations (default: the interface language)
        #[arg(
            long = "from",
            value_name = "LANGUAGE",
            default_value = "",
            hide_default_value = true
        )]
        source: String,
        /// play this lesson of TOPIC in the terminal
        #[arg(short = 'l', long, value_parser = clap::value_parser!(u8).range(1..=3))]
        lesson: Option<u8>,
        /// the words whose time to review has come
        #[arg(long)]
        due: bool,
        #[arg(long)]
        json: bool,
        #[arg(long, hide = true)]
        seed: Option<u64>,
    },
    /// your days in a row: flame, calendar, medal, awards, today's tasks
    Streak {
        #[arg(long)]
        json: bool,
    },
}

/// The dictionaries of a group, in list order.
pub fn group_names(ctx: &mut Ctx, wanted: &str) -> Vec<String> {
    let g = Groups::open(Some(&ctx.data_dir));
    let Some(name) = g.find(wanted) else {
        super::die(format!(
            "error: no group named {} (see `dictz groups`)",
            repr(wanted)
        ));
    };
    let ids = g.ids(&name);
    ctx.rows()
        .into_iter()
        .filter(|r| r.enabled && ids.contains(&r.id))
        .map(|r| r.name)
        .collect()
}

/// `-d` and `-g` together; `None` = every enabled dictionary.
pub fn chosen(ctx: &mut Ctx, dict: &[String], group: Option<&str>) -> Option<Vec<String>> {
    let names = (!dict.is_empty()).then(|| ctx.resolve_names(dict));
    match group {
        None => names,
        Some(g) => {
            let inside = group_names(ctx, g);
            Some(match names {
                None => inside,
                Some(n) => n.into_iter().filter(|n| inside.contains(n)).collect(),
            })
        }
    }
}

pub fn run(ctx: &mut Ctx, cmd: ToolCmd, out: &Out) -> i32 {
    match cmd {
        ToolCmd::Search {
            text,
            mode,
            dict,
            group,
            limit,
            build,
            json,
        } => {
            let names = chosen(ctx, &dict, group.as_deref());
            let text = text.join(" ");
            search(ctx, names, &text, &mode, limit, build, json, out)
        }
        ToolCmd::Words {
            pattern,
            regex,
            dict,
            group,
            limit,
            count,
            json,
        } => {
            let names = chosen(ctx, &dict, group.as_deref());
            words(ctx, names, pattern.trim(), regex, limit, count, json)
        }
        ToolCmd::Convert {
            source,
            output,
            to,
            name,
            matching,
            words,
            without,
            reverse,
            no_media,
            add,
        } => {
            let fmt = to.or_else(|| convert::format_for(&output).map(str::to_string));
            let Some(fmt) = fmt else {
                eprintln!(
                    "error: which format? End the file name in .ifo .dsl .tsv .csv .json .html .txt or use --to"
                );
                return 2;
            };
            let books: Vec<convert::Book> = source.iter().map(|s| book(ctx, s)).collect();
            let mut b = convert::merge(books, &name);
            if !matching.is_empty() || words.is_some() || without.is_some() {
                let (w, wo) = (word_set(words.as_deref()), word_set(without.as_deref()));
                b = match convert::keep(b, &matching, w.as_ref(), wo.as_ref()) {
                    Ok(b) => b,
                    Err(_) => {
                        eprintln!("error: not a valid regular expression: {matching}");
                        return 2;
                    }
                };
            }
            if reverse {
                b = convert::reverse(&b, &name);
            }
            if b.entries.is_empty() {
                eprintln!("error: nothing to write: no entries");
                return 1;
            }
            let target = crate::registry::norm_path(Path::new(&output));
            let target = if output.starts_with('~') {
                PathBuf::from(target)
            } else {
                PathBuf::from(&output)
            };
            let (path, media) = match convert::write(&b, &target, &fmt, !no_media) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("error: {e}");
                    return 1;
                }
            };
            let mut extra = String::new();
            if !b.synonyms.is_empty() {
                extra += &format!(", {} synonyms", self::group(b.synonyms.len() as i64));
            }
            if media > 0 {
                extra += &format!(", {} media files", self::group(media as i64));
            }
            println!(
                "wrote {}: {} entries{extra}",
                path.display(),
                self::group(b.entries.len() as i64)
            );
            if add {
                if fmt != "stardict" && fmt != "dsl" {
                    eprintln!("error: --add needs a .ifo or .dsl file");
                    return 2;
                }
                let mut qm = ctx.qm(Some(Vec::new()), true);
                let res = convert::add_to(&mut qm, &b, &path);
                ctx.index = qm.index.take();
                match res {
                    Ok(n) => println!("added: {n}"),
                    Err(e) => {
                        eprintln!("error: {e}");
                        return 1;
                    }
                }
            }
            0
        }
        ToolCmd::Groups { action, args, json } => groups(ctx, &action, &args, json),
        ToolCmd::Serve {
            port,
            host,
            dict_port,
            group,
            open,
        } => serve_cmd(ctx, (port, dict_port), &host, group.as_deref(), open),
        ToolCmd::Learn {
            lang,
            topic,
            source,
            lesson,
            due,
            json,
            seed,
        } => learn(ctx, &lang, &topic, &source, lesson, due, json, seed),
        ToolCmd::Streak { json } => streak(ctx, json),
        ToolCmd::Stats { compact, json } => stats(ctx, compact, json),
        ToolCmd::Report { open } => report(ctx, open),
        ToolCmd::View {
            name,
            closed,
            no_images,
            rtl,
            no_fulltext,
            scale,
            font,
            note,
            voice,
            clear,
            json,
        } => {
            let flags = [closed, no_images, rtl, no_fulltext];
            view(ctx, &name, flags, scale, [font, note, voice], clear, json)
        }
    }
}

fn stats(ctx: &mut Ctx, compact: bool, as_json: bool) -> i32 {
    use crate::stats::{self, human};
    let dir = ctx.data_dir.clone();
    let rows = ctx.rows();
    if compact {
        let (freed, busy) = stats::compact(&dir);
        let more = match busy {
            0 => String::new(),
            n => format!(", {n} databases in use"),
        };
        eprintln!("freed {}{more}", human(freed));
    }
    let st = stats::build(&dir, ctx.index(), &rows);
    if as_json {
        print_json(&json!(st));
        return 0;
    }
    let dash = |s: &str| {
        if s.is_empty() {
            "—".to_string()
        } else {
            s.to_string()
        }
    };
    let mut some: Vec<_> = st.dictionaries.iter().collect();
    some.sort_by(|a, b| b.words.cmp(&a.words).then_with(|| a.name.cmp(&b.name)));
    for d in some {
        println!(
            "{:>12}  {:>7} + {:<7}  {:<9}  {:<9} {}{}",
            group(d.words),
            human(d.files),
            human(d.data),
            dash(&d.pair),
            d.format,
            d.name,
            if d.on { "" } else { "  (off)" }
        );
    }
    println!();
    for (by_pair, title) in [(false, "format"), (true, "languages")] {
        println!("{title}:");
        for (k, n, w) in stats::totals(&st, by_pair) {
            println!("  {:<10} {n:>4}  {:>12} words", dash(&k), group(w));
        }
    }
    let sum = |f: fn(&stats::Row) -> u64| human(st.dictionaries.iter().map(f).sum());
    println!(
        "\n{} dictionaries, {} words; files {}, made by dictz {}, databases {}",
        st.dictionaries.len(),
        group(st.dictionaries.iter().map(|d| d.words).sum()),
        sum(|d| d.files),
        sum(|d| d.data),
        human(st.databases)
    );
    0
}

fn report(ctx: &mut Ctx, open: bool) -> i32 {
    let problems = doctor_problems(ctx);
    let kinds: Vec<&str> = problems.iter().map(|p| p.kind).collect();
    let rows: Vec<(String, bool)> = ctx
        .rows()
        .into_iter()
        .map(|r| (r.format, r.enabled))
        .collect();
    let lang = ctx.prefs().str("general.language");
    let text = crate::report::build(
        &crate::report::system(),
        if lang.is_empty() { "-" } else { &lang },
        &rows,
        &kinds,
        &crate::crash::summary(&ctx.data_dir.join(crate::crash::FOLDER)),
    );
    print!("{text}");
    if open {
        let body = format!("\n\n---\n{text}");
        let _ = crate::desktop::open_external(&crate::report::issue_url("", &body));
    }
    0
}

/// What is set for one dictionary alone ([`crate::look::View`]).
#[allow(clippy::too_many_arguments)]
fn view(
    ctx: &mut Ctx,
    name: &str,
    flags: [Option<String>; 4],
    scale: Option<i64>,
    texts: [Option<String>; 3],
    clear: bool,
    as_json: bool,
) -> i32 {
    let name = ctx.resolve_names(&[name.to_string()]).remove(0);
    let mut v = if clear {
        Default::default()
    } else {
        ctx.index().view_of(&name)
    };
    let mut changed = clear || scale.is_some() || texts.iter().any(Option::is_some);
    let on = [
        &mut v.closed,
        &mut v.no_images,
        &mut v.rtl,
        &mut v.no_fulltext,
    ];
    for (slot, given) in on.into_iter().zip(flags) {
        if let Some(g) = given {
            *slot = g == "on";
            changed = true;
        }
    }
    if let Some(n) = scale {
        v.scale = n;
    }
    for (slot, given) in [&mut v.font, &mut v.note, &mut v.voice]
        .into_iter()
        .zip(texts)
    {
        if let Some(t) = given {
            *slot = t;
        }
    }
    if changed {
        ctx.index().set_view(&name, &v);
    }
    let shown = ctx.index().view_of(&name).to_value();
    if as_json {
        print_json(&json!({"name": name, "view": shown}));
        return 0;
    }
    println!("{name}");
    let shown = shown.as_object().cloned().unwrap_or_default();
    for (k, x) in &shown {
        let text = match x {
            Value::Bool(_) => "on".to_string(),
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        println!("  {}: {}", k.replace('_', "-"), text);
    }
    if shown.is_empty() {
        println!("  as the others");
    }
    0
}

// ------------------------------------------------------------------ search

fn progress(name: &str, done: usize, total: usize) -> bool {
    let mut e = std::io::stderr();
    if e.is_terminal() {
        let end = if done >= total { "\n" } else { "" };
        let _ = write!(e, "\rindexing {name}: {}%{end}", done * 100 / total.max(1));
        let _ = e.flush();
    }
    true
}

#[allow(clippy::too_many_arguments)]
fn search(
    ctx: &mut Ctx,
    names: Option<Vec<String>>,
    text: &str,
    mode: &str,
    limit: usize,
    build: bool,
    as_json: bool,
    out: &Out,
) -> i32 {
    let mut qm = ctx.qm(names, true);
    ctx.index = qm.index.take();
    let rows: Vec<(String, String)> = qm
        .loaded_names()
        .into_iter()
        .map(|n| (qm.dict_id(&n), n))
        .collect();
    let dir = ctx.data_dir.clone();
    if build {
        let mut n = 0;
        for (id, name) in &rows {
            if !fulltext::is_ready(&dir, id) {
                match fulltext::build(&dir, id, &mut |d, t| progress(name, d, t)) {
                    Ok(k) => n += k.unwrap_or(0),
                    Err(e) => {
                        eprintln!("error: {e}");
                        return 1;
                    }
                }
            }
        }
        println!("{} articles indexed", group(n as i64));
        return 0;
    }
    if text.trim().is_empty() {
        eprintln!("error: search needs WORDS");
        return 2;
    }
    let hits =
        fulltext::search(&dir, &rows, text, mode, limit.max(1), &mut progress).unwrap_or_default();
    if as_json {
        let a: Vec<Value> = hits
            .iter()
            .map(|h| {
                json!({"dictionary": h.dictionary, "headword": h.headword,
                       "snippet": h.snippet.replace([fulltext::OPEN, fulltext::CLOSE], "")})
            })
            .collect();
        print_json(&Value::Array(a));
        return i32::from(hits.is_empty());
    }
    if hits.is_empty() {
        eprintln!("{}", out.err(&format!("Nothing found for '{text}'.")));
        return 1;
    }
    let (a, b) = if out.color {
        ("\x1b[1;33m", "\x1b[0m")
    } else {
        ("", "")
    };
    let mut last = "";
    for h in &hits {
        if h.dictionary != last {
            last = &h.dictionary;
            println!("{}", out.head(&format!("== {last} ==")));
        }
        println!(
            "{}: {}",
            out.bold(&h.headword),
            h.snippet
                .replace(fulltext::OPEN, a)
                .replace(fulltext::CLOSE, b)
        );
    }
    0
}

fn words(
    ctx: &mut Ctx,
    names: Option<Vec<String>>,
    pat: &str,
    regex: bool,
    limit: usize,
    count: bool,
    as_json: bool,
) -> i32 {
    let mut qm = ctx.qm(names, true);
    ctx.index = qm.index.take();
    let mut words = qm.all_headwords();
    if regex && !pat.is_empty() {
        if regex::Regex::new(pat).is_err() {
            eprintln!("error: not a valid regular expression: {pat}");
            return 2;
        }
        words = matching::regex_matches(pat, &words, usize::MAX);
    } else if matching::has_wildcard(pat) {
        let low = pat.to_lowercase();
        words.retain(|w| matching::wildcard_match(&low, &w.to_lowercase()));
    } else if !pat.is_empty() {
        let low = pat.to_lowercase();
        words.retain(|w| w.to_lowercase().contains(&low));
    }
    if limit > 0 {
        words.truncate(limit);
    }
    if count {
        println!("{}", words.len());
    } else if as_json {
        print_json(&json!(words));
    } else {
        let stdout = std::io::stdout();
        let mut w = std::io::BufWriter::new(stdout.lock());
        for x in &words {
            if writeln!(w, "{x}").is_err() {
                return 0; // the reader (head, less) is gone
            }
        }
        let _ = w.flush();
    }
    i32::from(words.is_empty())
}

// ------------------------------------------------------------------ convert

/// A file, a word list or a dictionary of the list.
fn book(ctx: &mut Ctx, source: &str) -> convert::Book {
    let path = if source.starts_with('~') {
        PathBuf::from(crate::registry::norm_path(Path::new(source)))
    } else {
        PathBuf::from(source)
    };
    if convert::is_word_list(source) {
        let Ok(raw) = std::fs::read(&path) else {
            super::die(format!("error: no such file: {source}"));
        };
        let part = |p: Option<&std::ffi::OsStr>| {
            p.map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        return convert::read_list(
            &String::from_utf8_lossy(&raw),
            &part(path.extension()).to_lowercase(),
            &part(path.file_stem()),
        )
        .unwrap_or_else(|e| super::die(format!("error: {e}")));
    }
    let path = resolve_target(ctx, &path.to_string_lossy());
    let (d, _) = open_known(ctx, &path);
    convert::from_dictionary(d.as_ref(), Some(MediaResolver::for_dictionary(&path)))
}

fn word_set(file: Option<&Path>) -> Option<HashSet<String>> {
    let f = file?;
    let raw =
        std::fs::read(f).unwrap_or_else(|e| super::die(format!("error: {}: {e}", f.display())));
    Some(
        String::from_utf8_lossy(&raw)
            .trim_start_matches('\u{feff}')
            .lines()
            .map(|l| l.trim().to_lowercase())
            .filter(|l| !l.is_empty())
            .collect(),
    )
}

// ------------------------------------------------------------------ learn

#[allow(clippy::too_many_arguments)]
fn learn(
    ctx: &Ctx,
    lang: &str,
    topic: &str,
    source: &str,
    lesson: Option<u8>,
    due: bool,
    as_json: bool,
    seed: Option<u64>,
) -> i32 {
    let course = course::load();
    let mut p = Progress::load(Some(&ctx.data_dir));
    for code in [lang, source] {
        if !code.is_empty() && !course.has(code) {
            let all: Vec<&str> = course.langs.iter().map(|l| l.0.as_str()).collect();
            eprintln!(
                "error: no course for {}; there are: {}",
                repr(code),
                all.join(" ")
            );
            return 1;
        }
    }
    if lang.is_empty() && !due {
        if as_json {
            let a: Vec<Value> = course
                .langs
                .iter()
                .map(|(x, n)| json!({"lang": x, "name": n, "learnt": p.learnt(x), "chosen": *x == p.lang}))
                .collect();
            print_json(&Value::Array(a));
            return 0;
        }
        for (x, n) in &course.langs {
            let mark = if *x == p.lang { '*' } else { ' ' };
            let k = match p.learnt(x) {
                0 => String::new(),
                k => format!("  ({k} learnt)"),
            };
            println!("{mark} {x:<4} {n}{k}");
        }
        println!("\nTopics of a language: dictz learn LANGUAGE");
        return 0;
    }
    let lang = if lang.is_empty() {
        p.lang.clone()
    } else {
        lang.to_string()
    };
    if lang.is_empty() {
        eprintln!("error: which language? For example: dictz learn en");
        return 2;
    }
    let native = if source.is_empty() {
        course::explained_in(&lang, &crate::i18n::current())
    } else {
        source.to_string()
    };
    let rows = |words: &[Word]| {
        if as_json {
            let a: Vec<Value> = words
                .iter()
                .map(|w| json!({"word": w.of(&lang), "reading": w.reading(&lang), "meaning": w.of(&native)}))
                .collect();
            print_json(&Value::Array(a));
            return;
        }
        for w in words {
            println!("{}{} = {}", w.of(&lang), read_as(w, &lang), w.of(&native));
        }
    };
    if due {
        rows(&p.due(&lang));
        return 0;
    }
    if topic.is_empty() {
        let stars = |id: &str| -> Vec<u32> {
            (0..course::LESSONS)
                .map(|k| p.stars_of(&lang, id, k))
                .collect()
        };
        if as_json {
            let a: Vec<Value> = course
                .units
                .iter()
                .map(|u| json!({"topic": u.id, "title": crate::i18n::tr(&u.title), "words": u.words.len(), "stars": stars(&u.id)}))
                .collect();
            print_json(&Value::Array(a));
            return 0;
        }
        println!(
            "{}: {} learnt, {} days in a row",
            course.name(&lang),
            p.learnt(&lang),
            p.streak_now()
        );
        for (i, u) in course.units.iter().enumerate() {
            let s: Vec<String> = stars(&u.id).into_iter().map(star_text).collect();
            println!(
                "{:>2}  {}  {:<11} {}",
                i + 1,
                s.join(" "),
                u.id,
                crate::i18n::tr(&u.title)
            );
        }
        println!("\nA lesson: dictz learn {lang} TOPIC --lesson 1");
        return 0;
    }
    let Some(unit) = course.unit(topic) else {
        eprintln!("error: no topic {} (see `dictz learn {lang}`)", repr(topic));
        return 1;
    };
    let Some(lesson) = lesson else {
        rows(&unit.words);
        return 0;
    };
    let seed = seed.unwrap_or_else(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_secs())
    });
    play(&mut p, unit, lesson as usize - 1, &lang, &native, seed)
}

/// ` [pinyin]` when the word has a reading.
fn read_as(w: &Word, lang: &str) -> String {
    match w.reading(lang) {
        "" => String::new(),
        r => format!(" [{r}]"),
    }
}

fn star_text(n: u32) -> String {
    "*".repeat(n as usize) + &"-".repeat(3 - n.min(3) as usize)
}

/// A lesson in the terminal: numbers to choose, words to type.
fn play(p: &mut Progress, unit: &Unit, lesson: usize, lang: &str, native: &str, seed: u64) -> i32 {
    use std::io::{BufRead, Write};
    let mut steps: Vec<_> = course::plan(unit, lesson, lang, seed, false)
        .into_iter()
        .filter(|s| s.ask != Ask::Match)
        .collect();
    let mut dice = course::Dice::new(seed + 1);
    let (mut asked, mut right, mut i) = (0, 0, 0);
    while i < steps.len() {
        let s = steps[i].clone();
        i += 1;
        let (word, meaning) = (s.word.of(lang), s.word.of(native));
        if s.ask == Ask::Meet {
            println!("\n  {word}{} = {meaning}", read_as(&s.word, lang));
            continue;
        }
        if s.ask == Ask::Build {
            println!("\n{meaning} = ?   ({})", s.letters.join(" "));
        } else {
            let (asks, shown) = if s.ask == Ask::Picture {
                (word, native)
            } else {
                (meaning, lang)
            };
            println!("\n{asks} = ?");
            let l: Vec<String> = s
                .options
                .iter()
                .enumerate()
                .map(|(k, o)| format!("{}) {}", k + 1, o.of(shown)))
                .collect();
            println!("   {}", l.join("   "));
        }
        print!("> ");
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        if std::io::stdin().lock().read_line(&mut line).unwrap_or(0) == 0 {
            println!("\nstopped");
            let _ = p.save();
            return 0;
        }
        let line = line.trim();
        let ok = if s.ask == Ask::Build {
            course::same(line, word)
        } else {
            s.options
                .iter()
                .position(|o| o.id == s.word.id)
                .map(|k| (k + 1).to_string())
                .as_deref()
                == Some(line)
        };
        if !s.again {
            asked += 1;
            right += ok as usize;
        }
        p.grade(lang, word, ok);
        if ok {
            println!("right");
        } else {
            println!("no: {word} = {meaning}");
            steps.push(course::step(s.ask, &s.word, unit, lang, &mut dice, true));
        }
    }
    let stars = course::stars_for(right, asked);
    p.lang = lang.into();
    p.finish(lang, &unit.id, lesson, stars);
    let event = p.round_over(true);
    if let Err(e) = p.save() {
        eprintln!("error: {e}");
        return 1;
    }
    println!("\n{}  {right} of {asked} right", star_text(stars));
    print_event(event);
    0
}

/// What the day that was just done brought.
pub(super) fn print_event(e: Option<crate::streak::Event>) {
    let Some(e) = e else { return };
    let badge = match e.badge {
        0 => String::new(),
        n => format!(" - {n} days, a badge!"),
    };
    println!("Today counts: {} days in a row{badge}", e.streak);
    if e.saved > 0 {
        println!("{} missed days covered by a streak saver", e.saved);
    }
    if e.freeze {
        println!("A streak saver earned: it covers a day you miss");
    }
    if e.back > 0 {
        println!("Your {} days came back", e.back);
    }
}

const FLAME_NAMES: [&str; 6] = [
    "no flame yet",
    "spark",
    "flame",
    "blue flame",
    "purple flame",
    "golden flame",
];
const MEDAL_NAMES: [&str; 4] = ["no medal yet", "bronze", "silver", "gold"];

/// The days in a row, the last weeks, the month's medal, the awards and what
/// is left for today.
fn streak(ctx: &mut Ctx, as_json: bool) -> i32 {
    use crate::streak as rules;
    let p = Progress::load(Some(&ctx.data_dir));
    let (row, today) = (&p.row, course::today());
    let due = if course::load().has(&p.lang) {
        p.due(&p.lang).len()
    } else {
        0
    };
    let items = ctx.history().history_items(300).unwrap_or_default();
    let tasks = row.tasks(due, p.looked_words(&items, course::now()).len());
    let monday = today - (today - 1) % 7;
    let squares: Vec<i64> = (monday - 21..=today).map(|n| row.day(n, today)).collect();
    let (now, goal, lost) = (row.now(today), row.goal(today).1, row.rescue(today));
    let (y, m, _) = rules::civil(today);
    let (done, whole, medal) = row.month(y, m);
    let (week, before) = (row.week(today, 0), row.week(today, 1));
    let awards: Vec<_> = p
        .values()
        .into_iter()
        .map(|(k, v)| (k, v, rules::steps(k, v)))
        .collect();
    if as_json {
        let tasks: Vec<Value> = tasks
            .iter()
            .map(|(n, k, of)| json!({"task": n, "done": k, "of": of}))
            .collect();
        let awards: Vec<Value> = awards
            .iter()
            .map(|(k, v, s)| json!({"award": k, "count": v, "step": s.0, "next": s.2}))
            .collect();
        print_json(&json!({
            "days": now, "longest": row.best, "freezes": row.left(today), "today": row.done(today),
            "answers": p.today, "goal": p.goal, "next_badge": row.next_badge(),
            "tasks": tasks, "last_weeks": squares,
            "flame": rules::flame(now), "next_mark": goal, "comes_back": lost,
            "month": {"days": done, "whole": whole, "medal": medal}, "week": week, "last_week": before,
            "awards": awards,
        }));
        return 0;
    }
    println!(
        "{now} days in a row ({}), the longest {}, savers {}",
        FLAME_NAMES[rules::flame(now)],
        row.best,
        row.left(today)
    );
    if goal > 0 {
        println!("next mark: {goal} days");
    }
    if lost > 0 {
        println!(
            "your {lost} days can still come back: {} of {} words today",
            p.today.min(rules::BACK),
            rules::BACK
        );
    }
    println!("\n  Mo Tu We Th Fr Sa Su");
    let marks: Vec<&str> = (monday - 21..)
        .zip(&squares)
        .map(|(n, k)| match k {
            k if *k < 0 => "  *",
            _ if row.whole.contains(&rules::iso(n)) => "  O",
            0 => "  .",
            _ => "  x",
        })
        .collect();
    for week in marks.chunks(7) {
        println!("{}", week.concat());
    }
    println!("\nx = done, O = every task done, * = covered by a streak saver");
    println!(
        "this month: {done} days, {whole} whole, {}",
        MEDAL_NAMES[medal]
    );
    let sum = |l: &[u32]| l.iter().sum::<u32>();
    println!(
        "this week: {} words, last week {}",
        sum(&week),
        sum(&before)
    );
    println!("\nawards");
    for (name, value, (_, last, to)) in awards {
        let text = match name {
            "row" => "longest row",
            "days" => "days learned",
            "words" => "words learned",
            "looked" => "learned from look-ups",
            "answers" => "words answered",
            _ => "whole days",
        };
        let full = if to > 0 {
            (10 * (value - last) / (to - last)).min(10) as usize
        } else {
            10
        };
        let next = if to > 0 {
            format!(" / {to}")
        } else {
            String::new()
        };
        println!(
            "  {text:<22} [{}{}] {value}{next}",
            "#".repeat(full),
            "-".repeat(10 - full)
        );
    }
    println!(
        "\ntoday: {}, {} of {} words",
        if row.done(today) {
            "done"
        } else {
            "not done yet"
        },
        p.today,
        p.goal
    );
    for (name, k, of) in tasks {
        let text = match name {
            "review" => "old words",
            "looked" => "words you looked up",
            _ => "a lesson",
        };
        let mark = if k >= of { 'x' } else { ' ' };
        println!("  [{mark}] {text} {k}/{of}");
    }
    println!("\nA lesson: dictz learn; the words you looked up: dictz cards --looked");
    0
}

// ------------------------------------------------------------------ groups

fn groups(ctx: &mut Ctx, action: &str, args: &[String], as_json: bool) -> i32 {
    let mut g = Groups::open(Some(&ctx.data_dir));
    let rows: Vec<(String, String)> = ctx.rows().into_iter().map(|r| (r.id, r.name)).collect();
    let inside = |g: &Groups, name: &str| -> Vec<String> {
        let ids = g.ids(name);
        rows.iter()
            .filter(|(i, _)| ids.contains(i))
            .map(|(_, n)| n.clone())
            .collect()
    };
    if action == "list" {
        if as_json {
            let a: Vec<Value> = g
                .names()
                .into_iter()
                .map(
                    |n| json!({"name": n, "active": n == g.active, "dictionaries": inside(&g, &n)}),
                )
                .collect();
            print_json(&Value::Array(a));
        } else if g.items.is_empty() {
            println!("No groups. Make one: dictz groups set NAME DICTIONARY…");
        } else {
            for n in g.names() {
                let mark = if n == g.active { '*' } else { ' ' };
                println!("{mark} {n}  ({})", inside(&g, &n).len());
            }
        }
        return 0;
    }
    let Some((wanted, rest)) = args.split_first() else {
        if action == "use" {
            g.set_active("");
            println!("searching every dictionary");
            return 0;
        }
        eprintln!("error: groups {action} needs a GROUP");
        return 2;
    };
    let found = g.find(wanted);
    if found.is_none() && action != "set" && action != "add" {
        eprintln!(
            "error: no group named {} (see `dictz groups`)",
            repr(wanted)
        );
        return 1;
    }
    let name = found.unwrap_or_else(|| wanted.trim().to_string());
    match action {
        "show" => {
            let names = inside(&g, &name);
            if as_json {
                print_json(&json!(names));
            } else {
                for n in names {
                    println!("{n}");
                }
            }
            return 0;
        }
        "use" => {
            g.set_active(&name);
            println!("active group: {name}");
            return 0;
        }
        "delete" => {
            g.delete(&name);
            println!("deleted: {name}");
            return 0;
        }
        "rename" => {
            if rest.len() != 1 || !g.rename(&name, &rest[0]) {
                eprintln!("error: groups rename needs GROUP NEW-NAME (a name not in use)");
                return 2;
            }
            println!("renamed: {name} -> {}", rest[0].trim());
            return 0;
        }
        _ => {}
    }
    let chosen = ctx.resolve_names(rest);
    let ids: Vec<String> = chosen
        .iter()
        .filter_map(|n| rows.iter().find(|(_, x)| x == n).map(|(i, _)| i.clone()))
        .collect();
    if ids.is_empty() {
        eprintln!("error: groups {action} needs GROUP DICTIONARY…");
        return 2;
    }
    match action {
        "set" => g.set(&name, &ids),
        "add" => g.add(&name, &ids),
        _ => g.drop_from(&name, &ids),
    }
    println!("{name}: {} dictionaries", inside(&g, &name).len());
    0
}

// ------------------------------------------------------------------ serve

fn serve_cmd(
    ctx: &mut Ctx,
    (port, dict_port): (u16, u16),
    host: &str,
    group: Option<&str>,
    open: bool,
) -> i32 {
    let names = group.map(|g| group_names(ctx, g));
    let qm = ctx.qm(names, true);
    let prefs = ctx.prefs().clone();
    let listener = match std::net::TcpListener::bind((host, port)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("error: cannot listen on {host}:{port}: {e}");
            return 1;
        }
    };
    let ask = match dict_port {
        0 => None,
        n => match std::net::TcpListener::bind((host, n)) {
            Ok(l) => Some(l),
            Err(e) => {
                eprintln!("error: cannot listen on {host}:{n}: {e}");
                return 1;
            }
        },
    };
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(port);
    let shown = if host == "0.0.0.0" || host == "::" {
        "127.0.0.1"
    } else {
        host
    };
    let url = format!("http://{shown}:{port}/");
    println!(
        "dictz: {} dictionaries at {url}  (Ctrl+C stops it)",
        qm.loaded_names().len()
    );
    if ask.is_some() {
        println!("dictz: DICT protocol at dict://{shown}:{dict_port}/");
    }
    let _ = std::io::stdout().flush();
    if open {
        let _ = crate::desktop::open_external(&url);
    }
    let cutoff = prefs.float("search.fuzzy_cutoff");
    let service = serve::Service {
        qm,
        data_dir: Some(ctx.data_dir.clone()),
        cutoff,
        forms: Some(Box::new(move |w| super::cli_forms(&prefs, w))),
    };
    let service = Arc::new(Mutex::new(service));
    if let Some(l) = ask {
        let service = service.clone();
        std::thread::spawn(move || crate::dictserve::run(l, service));
    }
    serve::run(listener, service, host);
    0
}

// ------------------------------------------------------------------ doctor

pub fn doctor_problems(ctx: &mut Ctx) -> Vec<repair::Problem> {
    let folders: Vec<PathBuf> = ctx
        .prefs()
        .list("dictionaries.folders")
        .into_iter()
        .filter(|f| !f.trim().is_empty())
        .map(PathBuf::from)
        .collect();
    let rows = ctx.rows();
    repair::check_data(&ctx.data_dir, &rows, &folders, true)
}

/// Fix what can be; returns how many are left.
pub fn fix_problems(ctx: &mut Ctx, problems: &[repair::Problem], out: &Out) -> usize {
    let mut left = 0;
    let dir = ctx.data_dir.clone();
    for p in problems {
        let ok = if p.fix.is_empty() {
            false
        } else if p.kind == "database" {
            ctx.index = None;
            ctx.history = None;
            repair::set_aside(p)
        } else {
            repair::fix_data(&dir, ctx.index(), p)
                && (matches!(p.kind, "leftover" | "duplicate") || reopen(ctx, &p.name, out))
        };
        if ok {
            println!("  fixed: {} {}", p.kind, p.name);
        } else {
            left += 1;
        }
    }
    left
}

fn reopen(ctx: &mut Ctx, name: &str, out: &Out) -> bool {
    let Ok(Some(row)) = ctx.index().get_dictionary(name) else {
        return false;
    };
    let dir = ctx.data_dir.clone();
    let res = crate::articles::open_cached(&row.path, &dir, false).and_then(|(mut d, _)| {
        d.metadata_mut().name = name.to_string();
        ctx.index().index_dictionary(d.as_ref())
    });
    if let Err(e) = &res {
        println!("{}", out.err(&format!("  {name}: {e}")));
    }
    res.is_ok()
}
