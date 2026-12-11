//! Sound playback for DSL `[s]` media (`audio.player`, `audio.speed`,
//! `audio.volume`; choices and command lines in [`crate::audioplay`]).
//!
//! The built-in player (rodio, the `audio` feature) decodes WAV, MP3, Ogg
//! Vorbis and FLAC in-process. It used to cut the last syllable: the output
//! stream was dropped as soon as the data was used up, before the device's
//! buffer had been heard. Now [`crate::audioplay::TAIL_MS`] of silence is
//! played after the sound and the stream is kept a moment longer. Since
//! v0.2.4 the sound is prepared by [`crate::audiodsp::render`] (sinc
//! resampling to the device's rate, slowing down without lowering the pitch,
//! volume up to 200 %) — rodio's own conversion made words sound muffled.
//! External players run as their own process; one sound at a time. The
//! status bar is told ([`take_note`]) when the chosen player is not installed
//! or an external player gives up at once (bad codec, wrong option).

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use crate::audioplay;
use crate::i18n::{tr, tr_args};

/// What to play and how.
#[derive(Clone, Debug)]
pub struct Request {
    pub bytes: Vec<u8>,
    pub name: String,
    pub cache_dir: PathBuf,
    /// 0–200.
    pub volume: i64,
    /// 0.5–1.5.
    pub speed: f64,
    pub player: String,
    pub command: String,
}

/// Bumped by every new sound and by [`stop`]: a built-in playback whose
/// number is no longer current stops.
static GENERATION: AtomicU64 = AtomicU64::new(0);
static CHILD: Mutex<Option<Child>> = Mutex::new(None);
static LAST: Mutex<Option<Request>> = Mutex::new(None);
/// A message for the status bar from the playing thread.
static NOTE: Mutex<Option<String>> = Mutex::new(None);

fn note(msg: String) {
    if let Ok(mut n) = NOTE.lock() {
        *n = Some(msg);
    }
}

/// The status-bar message the player left, if any (taken once).
pub fn take_note() -> Option<String> {
    NOTE.lock().ok().and_then(|mut n| n.take())
}

/// Stop what is playing.
pub fn stop() {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    if let Ok(mut c) = CHILD.lock() {
        if let Some(mut child) = c.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Play the last sound again.
pub fn replay() {
    let last = LAST.lock().ok().and_then(|l| l.clone());
    if let Some(r) = last {
        play(r);
    }
}

/// The status-bar slider moved: a replay uses `volume`.
pub fn set_volume(volume: i64) {
    if let Ok(mut l) = LAST.lock() {
        if let Some(r) = l.as_mut() {
            r.volume = volume;
        }
    }
}

/// `true` once a sound was played (the status bar shows replay / stop).
pub fn has_last() -> bool {
    LAST.lock().map(|l| l.is_some()).unwrap_or(false)
}

/// Play without blocking the window. Returns at once.
pub fn play(req: Request) {
    stop();
    if let Ok(mut l) = LAST.lock() {
        *l = Some(req.clone());
    }
    let gen = GENERATION.load(Ordering::SeqCst);
    std::thread::spawn(move || {
        let prefer = audioplay::prefers_external();
        let used = audioplay::resolve(&req.player, cfg!(feature = "audio"), &req.command, prefer);
        if audioplay::EXTERNAL.contains(&req.player.as_str()) && used != req.player {
            note(tr_args(
                "{player} kurulu değil, {used} kullanılıyor",
                &[
                    ("player", &tr(audioplay::label(&req.player))),
                    ("used", &tr(audioplay::label(&used))),
                ],
            ));
        }
        // a decoder that panics (rodio has done so on some files) counts as
        // "cannot play": the sound goes to an external player instead
        if used == "internal"
            && std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| play_inline(&req, gen)))
                .is_ok_and(|r| r.is_ok())
        {
            return;
        }
        let used = if used == "internal" {
            audioplay::resolve("auto", false, "", prefer)
        } else {
            used
        };
        let Ok(file) = audioplay::cache_file(&req.cache_dir, &req.name, &req.bytes) else {
            return;
        };
        if used != "system" {
            let program = if used == "command" {
                String::new()
            } else {
                audioplay::find_program(&used)
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default()
            };
            let cmd = audioplay::player_command(
                &used,
                &program,
                &file.to_string_lossy(),
                req.volume,
                req.speed,
                &req.command,
            );
            if let Some((exe, args)) = cmd.split_first() {
                let mut c = Command::new(exe);
                c.args(args)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
                }
                if let Ok(child) = c.spawn() {
                    let pid = child.id();
                    if let Ok(mut slot) = CHILD.lock() {
                        *slot = Some(child);
                    }
                    let name = if used == "command" {
                        exe.clone()
                    } else {
                        tr(audioplay::label(&used))
                    };
                    watch(pid, &name);
                    return;
                }
            }
        }
        let _ = super::system::open_external(&file.to_string_lossy());
    });
}

/// Say so when the external player (`pid`) stops within 1.5 s with an error.
fn watch(pid: u32, name: &str) {
    for _ in 0..15 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let Ok(mut slot) = CHILD.lock() else { return };
        let Some(child) = slot.as_mut() else { return };
        if child.id() != pid {
            return; // another sound took its place
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    let code = status
                        .code()
                        .map(|c| c.to_string())
                        .unwrap_or_else(|| "?".into());
                    note(tr_args(
                        "{player} sesi çalamadı (çıkış kodu {code})",
                        &[("player", &name), ("code", &code)],
                    ));
                }
                slot.take();
                return;
            }
            Ok(None) => {}
            Err(_) => return,
        }
    }
}

#[cfg(feature = "audio")]
fn play_inline(req: &Request, gen: u64) -> Result<(), String> {
    use rodio::cpal::traits::HostTrait;
    use rodio::{DeviceTrait, Source};
    use std::time::Duration;
    // rodio for wav / mp3 / ogg / flac; symphonia for m4a / mp4 / aac (0.3.3)
    let (channels, rate, samples) =
        match rodio::Decoder::new(std::io::Cursor::new(req.bytes.clone())) {
            Ok(source) => {
                let (c, r) = (source.channels(), source.sample_rate());
                (c, r, source.convert_samples::<f32>().collect::<Vec<f32>>())
            }
            Err(e) => {
                let ext = req
                    .name
                    .rsplit('.')
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let pcm =
                    crate::audiodecode::decode(&req.bytes, &ext).ok_or_else(|| e.to_string())?;
                (pcm.channels, pcm.rate, pcm.samples)
            }
        };
    // the device's own rate (what OutputStream::try_default opens), so rodio
    // does not convert again with its linear interpolation
    let device = rodio::cpal::default_host().default_output_device();
    let device_name = device
        .as_ref()
        .and_then(|d| d.name().ok())
        .unwrap_or_default();
    let out_rate = device
        .and_then(|d| d.default_output_config().ok())
        .map(|c| c.sample_rate().0)
        .unwrap_or(rate);
    let pcm = crate::audiodsp::render(
        &samples,
        channels as usize,
        rate,
        out_rate,
        req.speed,
        req.volume,
    );
    if GENERATION.load(Ordering::SeqCst) != gen {
        return Ok(()); // another sound came while this one was prepared
    }
    let sink = match rodio::Sink::try_new(&output(&device_name, false)?) {
        Ok(s) => s,
        // the device went away: open it again once
        Err(_) => rodio::Sink::try_new(&output(&device_name, true)?).map_err(|e| e.to_string())?,
    };
    sink.append(rodio::buffer::SamplesBuffer::new(channels, out_rate, pcm));
    while !sink.empty() {
        if GENERATION.load(Ordering::SeqCst) != gen {
            sink.stop();
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

/// One sound output for the whole run (0.3.1). Opening a new ALSA /
/// PulseAudio stream for every sound clicked and sometimes cut the start of
/// short words on Linux; now the stream is kept by a small thread and opened
/// again only when the default device changes (headphones) or fails.
#[cfg(feature = "audio")]
fn output(device: &str, fresh: bool) -> Result<rodio::OutputStreamHandle, String> {
    use std::sync::mpsc;
    type Kept = (String, rodio::OutputStreamHandle, mpsc::Sender<()>);
    static OUT: Mutex<Option<Kept>> = Mutex::new(None);
    let mut slot = OUT.lock().map_err(|e| e.to_string())?;
    if !fresh {
        if let Some((name, h, _)) = slot.as_ref() {
            if name == device {
                return Ok(h.clone());
            }
        }
    }
    // dropping the old sender ends the old keeper thread and its stream
    slot.take();
    let (ready_tx, ready_rx) = mpsc::channel();
    let (stop_tx, stop_rx) = mpsc::channel::<()>();
    std::thread::Builder::new()
        .name("dictz-audio-out".into())
        .spawn(move || match rodio::OutputStream::try_default() {
            Ok((stream, handle)) => {
                let _ = ready_tx.send(Ok(handle));
                let _ = stop_rx.recv(); // until a new stream replaces this one
                drop(stream);
            }
            Err(e) => {
                let _ = ready_tx.send(Err(e.to_string()));
            }
        })
        .map_err(|e| e.to_string())?;
    let handle = ready_rx.recv().map_err(|e| e.to_string())??;
    *slot = Some((device.to_string(), handle.clone(), stop_tx));
    Ok(handle)
}

#[cfg(not(feature = "audio"))]
fn play_inline(_req: &Request, _gen: u64) -> Result<(), String> {
    Err("built without the audio feature".into())
}
