//! Sounds the rodio decoder does not open (0.3.3): `.m4a`, `.mp4` and raw
//! `.aac` (ADTS) are decoded with symphonia straight from memory into
//! interleaved `f32` samples. Until 0.3.2 they always went to an external
//! player. `.opus`, `.spx` and `.wma` still do (symphonia has no decoder).

use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

/// A decoded sound: channels, sample rate, interleaved samples.
pub struct Pcm {
    /// Number of channels.
    pub channels: u16,
    /// Samples per second.
    pub rate: u32,
    /// Interleaved samples, -1.0 … 1.0.
    pub samples: Vec<f32>,
}

/// Decode `bytes` (`ext` is a hint such as "m4a"); `None` when symphonia
/// cannot read it either.
pub fn decode(bytes: &[u8], ext: &str) -> Option<Pcm> {
    let mss = MediaSourceStream::new(
        Box::new(std::io::Cursor::new(bytes.to_vec())),
        Default::default(),
    );
    let mut hint = Hint::new();
    if !ext.is_empty() {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .ok()?;
    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)?
        .clone();
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .ok()?;
    let mut out = Vec::new();
    let mut channels = track
        .codec_params
        .channels
        .map(|c| c.count() as u16)
        .unwrap_or(0);
    let mut rate = track.codec_params.sample_rate.unwrap_or(0);
    while let Ok(packet) = format.next_packet() {
        if packet.track_id() != track.id {
            continue;
        }
        let Ok(decoded) = decoder.decode(&packet) else {
            continue; // a broken packet: skip it, like the players do
        };
        let spec = *decoded.spec();
        channels = spec.channels.count() as u16;
        rate = spec.rate;
        let mut buf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
        buf.copy_interleaved_ref(decoded);
        out.extend_from_slice(buf.samples());
    }
    (channels > 0 && rate > 0 && !out.is_empty()).then_some(Pcm {
        channels,
        rate,
        samples: out,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn nothing_from_garbage() {
        assert!(super::decode(b"not a sound at all", "m4a").is_none());
    }

    /// A real `.m4a` (AAC) when ffmpeg is there to make one.
    #[test]
    fn m4a_decodes() {
        let dir = std::env::temp_dir().join(format!("dictz-m4a-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let f = dir.join("t.m4a");
        let ok = std::process::Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=0.5",
                "-c:a",
                "aac",
            ])
            .arg(&f)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok {
            eprintln!("no ffmpeg here");
            return;
        }
        let pcm = super::decode(&std::fs::read(&f).unwrap(), "m4a").expect("decoded");
        assert_eq!(pcm.channels, 1);
        assert_eq!(pcm.rate, 44100);
        let secs = pcm.samples.len() as f64 / pcm.rate as f64;
        assert!((0.4..0.7).contains(&secs), "{secs}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
