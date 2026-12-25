//! The computer's own voices (0.4.4): espeak-ng on Linux, `say` on macOS, the
//! installed Windows voices. Same commands as `dictz/core/sysvoice.py`;
//! `tests/data/parity/sysvoice_golden.json` compares the two. In
//! [`crate::voices`] they are voices called `system-<language>` with nothing
//! to download.

use std::path::{Path, PathBuf};

use crate::voices::VoiceError;

/// What the names of these voices start with.
pub const PREFIX: &str = "system-";

/// Languages without an AI voice: code, name, what ▶ says. Off until chosen.
pub const EXTRA: &[(&str, &str, &str)] = &[
    ("az", "Azərbaycanca", "Salam"),
    ("bg", "Български", "Здравей"),
    ("bn", "বাংলা", "নমস্কার"),
    ("el", "Ελληνικά", "Γεια σου"),
    ("et", "Eesti", "Tere"),
    ("he", "עברית", "שלום"),
    ("hr", "Hrvatski", "Bok"),
    ("ja", "日本語", "こんにちは"),
    ("ko", "한국어", "안녕하세요"),
    ("ku", "Kurdî", "Silav"),
    ("ky", "Кыргызча", "Салам"),
    ("lt", "Lietuvių", "Labas"),
    ("ms", "Bahasa Melayu", "Helo"),
    ("sq", "Shqip", "Përshëndetje"),
    ("ta", "தமிழ்", "வணக்கம்"),
    ("te", "తెలుగు", "నమస్కారం"),
    ("th", "ไทย", "สวัสดี"),
    ("tk", "Türkmençe", "Salam"),
    ("uz", "Oʻzbekcha", "Salom"),
];

/// The words come through the environment: nothing in them can be a command.
pub const WINDOWS_SCRIPT: &str =
    "$ErrorActionPreference='Stop'; Add-Type -AssemblyName System.Speech; \
$s=New-Object System.Speech.Synthesis.SpeechSynthesizer; \
$v=$s.GetInstalledVoices() | Where-Object { $_.Enabled -and \
$_.VoiceInfo.Culture.TwoLetterISOLanguageName -eq $env:DICTZ_LANG } | Select-Object -First 1; \
if (-not $v) { exit 3 }; $s.SelectVoice($v.VoiceInfo.Name); $s.Rate=[int]$env:DICTZ_RATE; \
$s.SetOutputToWaveFile($env:DICTZ_OUT); $s.Speak($env:DICTZ_TEXT); $s.Dispose()";

/// This system: linux, macos or windows.
pub fn system() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

/// The program that reads.
pub fn program() -> Option<PathBuf> {
    let names: &[&str] = match system() {
        "windows" => &["powershell", "pwsh"],
        "macos" => &["say"],
        _ => &["espeak-ng", "espeak"],
    };
    let path = std::env::var_os("PATH")?;
    let dirs: Vec<PathBuf> = std::env::split_paths(&path).collect();
    names.iter().find_map(|n| {
        dirs.iter()
            .map(|d| d.join(format!("{n}{}", std::env::consts::EXE_SUFFIX)))
            .find(|p| p.is_file())
    })
}

/// Can this computer read by itself?
pub fn available() -> bool {
    program().is_some()
}

/// The first voice of `lang` in the answer of `say -v ?`
/// (`Yelda   tr_TR    # Merhaba`), "" = none.
pub fn mac_voice(listing: &str, lang: &str) -> String {
    for line in listing.lines() {
        let head = line.split('#').next().unwrap_or("").trim_end();
        let Some((name, code)) = head.rsplit_once(' ') else {
            continue;
        };
        let two: String = code.chars().take(2).collect::<String>().to_lowercase();
        let next = code.chars().nth(2);
        if !name.trim().is_empty() && two == lang && matches!(next, None | Some('_') | Some('-')) {
            return name.trim().to_string();
        }
    }
    String::new()
}

/// Arguments and environment of a command.
pub type Command = (Vec<String>, Vec<(String, String)>);

/// What is run to write `text` into the WAV `out` ([`Command`]).
pub fn command(
    on: &str,
    prog: &str,
    lang: &str,
    text: &str,
    speed: f64,
    out: &str,
    voice: &str,
) -> Command {
    let speed = speed.clamp(0.5, 2.0);
    let v = |a: &[&str]| a.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    match on {
        "windows" => (
            v(&[
                prog,
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                WINDOWS_SCRIPT,
            ]),
            [
                ("DICTZ_LANG", lang.to_string()),
                ("DICTZ_TEXT", text.to_string()),
                ("DICTZ_OUT", out.to_string()),
                ("DICTZ_RATE", (((speed - 1.0) * 10.0) as i64).to_string()),
            ]
            .into_iter()
            .map(|(k, x)| (k.to_string(), x))
            .collect(),
        ),
        "macos" => {
            let rate = ((175.0 * speed) as i64).to_string();
            (
                v(&[
                    prog,
                    "-v",
                    voice,
                    "-r",
                    &rate,
                    "-o",
                    out,
                    "--file-format=WAVE",
                    "--data-format=LEI16@22050",
                    "--",
                    text,
                ]),
                vec![],
            )
        }
        _ => {
            let name = match lang {
                "zh" => "cmn",
                "no" => "nb",
                l => l,
            };
            let rate = ((160.0 * speed) as i64).to_string();
            (
                v(&[prog, "-v", name, "-s", &rate, "-w", out, "--", text]),
                vec![],
            )
        }
    }
}

fn run((args, env): Command) -> std::io::Result<std::process::Output> {
    let mut c = std::process::Command::new(&args[0]);
    c.args(&args[1..])
        .envs(env)
        .stdin(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // no console window
    }
    c.output()
}

/// Write `text` read by the computer's voice into `out`.
pub fn speak(lang: &str, text: &str, speed: f64, out: &Path) -> Result<(), VoiceError> {
    let Some(prog) = program() else {
        return Err(VoiceError(
            "no voice program on this computer (Linux: install espeak-ng)".into(),
        ));
    };
    let prog = prog.to_string_lossy().into_owned();
    let failed = |e: std::io::Error| VoiceError(format!("{prog}: {e}"));
    let mut voice = String::new();
    if system() == "macos" {
        let list = run((vec![prog.clone(), "-v".into(), "?".into()], vec![])).map_err(failed)?;
        voice = mac_voice(&String::from_utf8_lossy(&list.stdout), lang);
        if voice.is_empty() {
            return Err(VoiceError(format!("this computer has no voice for {lang}")));
        }
    }
    let target = out.to_string_lossy();
    let r = run(command(system(), &prog, lang, text, speed, &target, &voice)).map_err(failed)?;
    let size = std::fs::metadata(out).map(|m| m.len()).unwrap_or(0);
    if !r.status.success() || size <= 44 {
        let _ = std::fs::remove_file(out);
        let said = String::from_utf8_lossy(&r.stderr);
        let more = match said.trim().lines().next() {
            Some(l) if r.status.code() != Some(3) => format!(" ({l})"),
            _ => String::new(),
        };
        return Err(VoiceError(format!(
            "this computer has no voice for {lang}{more}"
        )));
    }
    Ok(())
}
