//! Sound processing for the built-in player (Rust edition).
//!
//! Two things made the built-in player sound "muffled" (v0.2.4):
//!
//! * rodio converts a sound to the device's rate by **linear
//!   interpolation**: a 22 050 Hz pack word played on a 48 000 Hz device loses
//!   4–6 dB above 8 kHz — the consonants. [`resample`] does it with a
//!   windowed-sinc filter (Kaiser window) instead, and the sound is handed to
//!   rodio already at the device's rate, so rodio passes it through.
//! * `Sink::set_speed` plays the samples faster or slower, which **lowers the
//!   pitch** of a slowed-down word. [`stretch`] changes the length and keeps
//!   the pitch (WSOLA: overlapping pieces moved to where they fit best).
//!
//! [`render`] does both, adds the volume (up to 200 %, softly limited) and
//! the silence at the end ([`crate::audioplay::TAIL_MS`]). No dependency.

/// Zero crossings of the sinc on each side of a resampled point.
const ZEROS: f64 = 16.0;
/// Kaiser window shape (≈ 80 dB stop band).
const BETA: f64 = 8.0;

/// Modified Bessel function I₀ (series), for the Kaiser window.
fn bessel_i0(x: f64) -> f64 {
    let (mut sum, mut term, q) = (1.0, 1.0, x * x / 4.0);
    for k in 1..40 {
        term *= q / (k * k) as f64;
        sum += term;
        if term < sum * 1e-12 {
            break;
        }
    }
    sum
}

/// Interleaved `input` (`channels`) at `from` Hz, resampled to `to` Hz with
/// a windowed-sinc low-pass (cut-off just under the lower Nyquist).
pub fn resample(input: &[f32], channels: usize, from: u32, to: u32) -> Vec<f32> {
    let ch = channels.max(1);
    if from == to || from == 0 || to == 0 || input.len() < ch {
        return input.to_vec();
    }
    let frames = input.len() / ch;
    let ratio = to as f64 / from as f64;
    let cutoff = ratio.min(1.0) * 0.96; // of the input's Nyquist
    let half = (ZEROS / cutoff).ceil() as i64; // half length in input frames
    let norm = bessel_i0(BETA);
    let out_frames = ((frames as f64) * ratio).round() as usize;
    let mut out = vec![0f32; out_frames * ch];
    let mut weights = Vec::with_capacity(2 * half as usize + 2);
    for n in 0..out_frames {
        let t = n as f64 / ratio; // position in input frames
        let centre = t.floor() as i64;
        let (lo, hi) = (centre - half + 1, centre + half);
        weights.clear();
        let mut wsum = 0.0;
        for k in lo..=hi {
            let x = t - k as f64;
            let r = x / half as f64;
            let w = if r.abs() >= 1.0 {
                0.0
            } else {
                let sinc = if x.abs() < 1e-9 {
                    1.0
                } else {
                    let a = std::f64::consts::PI * cutoff * x;
                    a.sin() / a
                };
                sinc * bessel_i0(BETA * (1.0 - r * r).sqrt()) / norm
            };
            weights.push(w);
            wsum += w;
        }
        // normalised: no change of loudness, no ripple at the edges
        let inv = if wsum.abs() > 1e-12 { 1.0 / wsum } else { 0.0 };
        for c in 0..ch {
            let mut acc = 0.0f64;
            for (i, k) in (lo..=hi).enumerate() {
                if k >= 0 && (k as usize) < frames {
                    acc += weights[i] * input[k as usize * ch + c] as f64;
                }
            }
            out[n * ch + c] = (acc * inv) as f32;
        }
    }
    out
}

/// Interleaved `input` played at `speed` (0.5–1.5) without changing its
/// pitch: WSOLA with 30 ms Hann pieces, half overlapping.
pub fn stretch(input: &[f32], channels: usize, rate: u32, speed: f64) -> Vec<f32> {
    let ch = channels.max(1);
    let speed = speed.clamp(0.5, 1.5);
    let frames = input.len() / ch;
    if (speed - 1.0).abs() < 1e-3 || frames == 0 {
        return input.to_vec();
    }
    let n = ((rate as f64 * 0.030) as usize).max(64) & !1; // piece length
    let hop = n / 2; // output hop
    let tol = n / 4; // search ± around the nominal input position
    if frames < n + 2 * tol {
        return input.to_vec();
    }
    // mono copy for finding the best fit
    let mono: Vec<f32> = (0..frames)
        .map(|i| input[i * ch..i * ch + ch].iter().sum::<f32>() / ch as f32)
        .collect();
    let window: Vec<f32> = (0..n)
        .map(|i| (0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / n as f64).cos()) as f32)
        .collect();
    let out_frames = (frames as f64 / speed) as usize + n;
    let mut out = vec![0f32; out_frames * ch];
    let mut norm = vec![0f32; out_frames];
    let mut prev: usize = 0; // input position of the last piece
    let mut k = 0usize;
    loop {
        let out_pos = k * hop;
        let nominal = (out_pos as f64 * speed) as usize;
        if nominal + n + tol >= frames || out_pos + n > out_frames {
            break;
        }
        let pos = if k == 0 {
            0
        } else {
            // the natural continuation of the previous piece …
            let natural = prev + hop;
            // … matched against candidates around the nominal position
            let (a, b) = (nominal.saturating_sub(tol), (nominal + tol).min(frames - n));
            let mut best = (f32::MIN, nominal.min(frames - n));
            let mut d = a;
            while d <= b {
                let mut s = 0f32;
                let mut j = 0;
                while j < n && natural + j < frames {
                    s += mono[d + j] * mono[natural + j];
                    j += 2;
                }
                if s > best.0 {
                    best = (s, d);
                }
                d += 1;
            }
            best.1
        };
        for j in 0..n {
            let w = window[j];
            for c in 0..ch {
                out[(out_pos + j) * ch + c] += input[(pos + j) * ch + c] * w;
            }
            norm[out_pos + j] += w;
        }
        prev = pos;
        k += 1;
    }
    let used = (k.saturating_sub(1)) * hop + n;
    out.truncate(used * ch);
    for (i, v) in out.iter_mut().enumerate() {
        let w = norm[i / ch];
        if w > 1e-3 {
            *v /= w;
        }
    }
    out
}

/// Samples × `volume` / 100; above 100 % peaks are rounded off softly
/// instead of clipping hard.
pub fn gain(samples: &mut [f32], volume: i64) {
    let g = volume.clamp(0, crate::audioplay::MAX_VOLUME) as f32 / 100.0;
    for s in samples.iter_mut() {
        let v = *s * g;
        *s = if g > 1.0 && v.abs() > 0.8 {
            // 0.8 → 1.0 knee: tanh-like, never above 1
            v.signum() * (0.8 + 0.2 * ((v.abs() - 0.8) / 0.2).tanh())
        } else {
            v.clamp(-1.0, 1.0)
        };
    }
}

/// The sound ready for a device running at `out_rate`: stretched to
/// `speed` (pitch kept), resampled, `volume` applied, silence at the end.
pub fn render(
    input: &[f32],
    channels: usize,
    rate: u32,
    out_rate: u32,
    speed: f64,
    volume: i64,
) -> Vec<f32> {
    let stretched = stretch(input, channels, rate, speed);
    let mut out = resample(&stretched, channels, rate, out_rate);
    gain(&mut out, volume);
    let tail = (out_rate as u64 * crate::audioplay::TAIL_MS as u64 / 1000) as usize;
    out.extend(std::iter::repeat_n(0.0, tail * channels.max(1)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f64, rate: u32, secs: f64) -> Vec<f32> {
        (0..(rate as f64 * secs) as usize)
            .map(|i| {
                (2.0 * std::f64::consts::PI * freq * i as f64 / rate as f64).sin() as f32 * 0.5
            })
            .collect()
    }

    fn rms(x: &[f32]) -> f64 {
        (x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len() as f64).sqrt()
    }

    /// Strength of `freq` in `x` (one DFT bin).
    fn level(x: &[f32], rate: u32, freq: f64) -> f64 {
        let (mut re, mut im) = (0.0, 0.0);
        for (i, v) in x.iter().enumerate() {
            let a = 2.0 * std::f64::consts::PI * freq * i as f64 / rate as f64;
            re += *v as f64 * a.cos();
            im += *v as f64 * a.sin();
        }
        (re * re + im * im).sqrt() / x.len() as f64
    }

    #[test]
    fn high_frequencies_survive_resampling() {
        // a 9 kHz consonant-like tone in a 22 050 Hz pack word, played at 48 kHz:
        // linear interpolation loses ~5 dB here, the sinc filter < 0.5 dB
        let x = sine(9000.0, 22050, 0.5);
        let y = resample(&x, 1, 22050, 48000);
        assert_eq!(
            y.len(),
            (x.len() as f64 * 48000.0 / 22050.0).round() as usize
        );
        let mid = &y[2000..y.len() - 2000];
        let db = 20.0 * (rms(mid) / rms(&x[1000..x.len() - 1000])).log10();
        assert!(db.abs() < 0.5, "{db} dB");
        // no image of it left at 22050 − 9000 = 13 050 Hz
        assert!(level(mid, 48000, 13050.0) < level(mid, 48000, 9000.0) * 0.01);
    }

    #[test]
    fn slowing_down_keeps_the_pitch() {
        let x = sine(440.0, 16000, 1.0);
        let y = stretch(&x, 1, 16000, 0.75);
        let want = x.len() as f64 / 0.75;
        assert!(
            (y.len() as f64 - want).abs() < want * 0.05,
            "{} vs {want}",
            y.len()
        );
        let mid = &y[2000..y.len() - 2000];
        // still 440 Hz, not 330 Hz
        assert!(level(mid, 16000, 440.0) > 10.0 * level(mid, 16000, 330.0));
        assert!((rms(mid) - rms(&x)).abs() < 0.05);
        assert_eq!(stretch(&x, 1, 16000, 1.0), x);
    }

    #[test]
    fn louder_is_limited_and_tail_is_silent() {
        let mut x = vec![0.1, -0.1, 0.9, -0.9];
        gain(&mut x, 200);
        assert!((x[0] - 0.2).abs() < 1e-6 && (x[1] + 0.2).abs() < 1e-6);
        assert!(x[2] < 1.0 && x[2] > 0.95 && x[3] > -1.0);
        let r = render(&[0.5; 100], 1, 8000, 8000, 1.0, 100);
        assert_eq!(
            r.len(),
            100 + 8000 * crate::audioplay::TAIL_MS as usize / 1000
        );
        assert!(r[100..].iter().all(|v| *v == 0.0));
    }
}
