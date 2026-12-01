//! Cutting a stretch out of a recording without changing a sample: read
//! the integer samples of WAV or FLAC files, and write them as FLAC, which
//! is lossless, so the cut holds exactly what the original held.
//!
//! FLAC is written by the `flacenc` crate, and every stream it writes is
//! decoded again with `claxon` and checked sample for sample before it is
//! used, so an encoder fault can never change a reading in a bundle.

use crate::audio::{self, AudioError};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Integer samples, interleaved by channel.
#[derive(Debug, Clone, PartialEq)]
pub struct Pcm {
    pub sample_rate: u32,
    pub channels: u16,
    pub bits_per_sample: u16,
    pub samples: Vec<i32>,
}

impl Pcm {
    /// Samples per channel.
    pub fn frames(&self) -> usize {
        self.samples.len() / self.channels.max(1) as usize
    }

    pub fn duration_s(&self) -> f64 {
        self.frames() as f64 / self.sample_rate as f64
    }
}

/// `len_s` seconds from `from_s` of the files read one after another (the
/// segments of one recording), with their samples untouched. The files must
/// share a sample rate, channel count and sample size.
pub fn cut(files: &[PathBuf], from_s: f64, len_s: f64) -> Result<Pcm, AudioError> {
    cut_with_reader(files, from_s, len_s, read)
}

fn cut_with_reader(
    files: &[PathBuf],
    from_s: f64,
    len_s: f64,
    read_segment: impl Fn(&Path) -> Result<Pcm, AudioError>,
) -> Result<Pcm, AudioError> {
    let no_audio = || AudioError::Unsupported("no audio in that stretch".into());
    let first = audio::info(files.first().ok_or_else(no_audio)?)?;
    let rate = f64::from(first.sample_rate);
    let a = (from_s.max(0.0) * rate).round() as u64;
    let b = ((from_s.max(0.0) + len_s.max(0.0)) * rate).round() as u64;
    let mut out: Option<Pcm> = None;
    let mut pos = 0u64; // frames before the current file, at the first file's rate
    for (i, f) in files.iter().enumerate() {
        if pos >= b {
            break;
        }
        let info = if i == 0 { first } else { audio::info(f)? };
        let mismatch = || {
            AudioError::Unsupported(format!(
                "{} does not match the segments before it",
                f.display()
            ))
        };
        if info.sample_rate != first.sample_rate {
            return Err(mismatch());
        }
        if let Some(n) = info.frames {
            if pos + n <= a {
                pos += n;
                continue;
            }
        }
        let p = read_segment(f)?;
        let n = p.frames() as u64;
        if p.sample_rate != info.sample_rate
            || out
                .as_ref()
                .is_some_and(|o| (o.channels, o.bits_per_sample) != (p.channels, p.bits_per_sample))
        {
            return Err(mismatch());
        }
        let lo = a.saturating_sub(pos).min(n) as usize;
        let hi = b.saturating_sub(pos).min(n) as usize;
        let ch = p.channels as usize;
        let part = &p.samples[lo * ch..hi * ch];
        match &mut out {
            Some(o) => o.samples.extend_from_slice(part),
            None => {
                out = Some(Pcm {
                    samples: part.to_vec(),
                    ..p
                })
            }
        }
        pos += n;
    }
    out.ok_or_else(no_audio)
}

/// Every sample of a WAV or FLAC file (a WAV since kept as FLAC read
/// from its FLAC, [`crate::audio::kept`]).
pub fn read(path: &Path) -> Result<Pcm, AudioError> {
    crate::audio::kept(path, read_at)
}

fn read_at(path: &Path) -> Result<Pcm, AudioError> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "wav" => {
            let mut r = crate::audio::open_wav(path)?;
            let s = r.spec();
            if s.sample_format != hound::SampleFormat::Int {
                return Err(AudioError::Unsupported(
                    "floating-point WAV can't be cut losslessly to FLAC".into(),
                ));
            }
            let samples = r
                .samples::<i32>()
                .collect::<Result<Vec<_>, _>>()
                .map_err(AudioError::Wav)?;
            Ok(Pcm {
                sample_rate: s.sample_rate,
                channels: s.channels,
                bits_per_sample: s.bits_per_sample,
                samples,
            })
        }
        "flac" => {
            let mut r = crate::flac::reader(path)?;
            let s = r.streaminfo();
            let samples = r
                .samples()
                .collect::<Result<Vec<_>, _>>()
                .map_err(AudioError::Flac)?;
            Ok(Pcm {
                sample_rate: s.sample_rate,
                channels: s.channels as u16,
                bits_per_sample: s.bits_per_sample as u16,
                samples,
            })
        }
        other => Err(AudioError::Unsupported(format!("file extension '{other}'"))),
    }
}

/// Write `pcm` as a FLAC file.
pub fn write_flac(path: &Path, pcm: &Pcm) -> Result<(), AudioError> {
    let bytes = encode_flac(pcm)?;
    let mut f = std::fs::File::create(path).map_err(AudioError::Io)?;
    f.write_all(&bytes).map_err(AudioError::Io)
}

/// The bytes of a FLAC file holding `pcm`, checked by decoding them again.
pub fn encode_flac(pcm: &Pcm) -> Result<Vec<u8>, AudioError> {
    let format = crate::flac::Format {
        sample_rate: pcm.sample_rate,
        channels: pcm.channels,
        bits_per_sample: pcm.bits_per_sample,
    };
    if pcm.channels == 0 || !pcm.samples.len().is_multiple_of(pcm.channels as usize) {
        return Err(AudioError::Unsupported(format!(
            "{} channels of {}-bit samples",
            pcm.channels, pcm.bits_per_sample
        )));
    }
    let mut out = std::io::Cursor::new(Vec::new());
    let mut rest = pcm.samples.as_slice();
    crate::flac::encode(format, &mut out, |buf, most| {
        let (now, later) = rest.split_at(most.min(rest.len()));
        buf.extend_from_slice(now);
        rest = later;
        Ok(())
    })?;
    let failed = |e: String| AudioError::Unsupported(format!("FLAC encoder: {e}"));
    let bytes = out.into_inner();
    if !decodes_to(&bytes, pcm) {
        return Err(failed("the stream does not decode to its samples".into()));
    }
    Ok(bytes)
}

/// Whether `bytes` is a FLAC stream holding exactly `pcm`.
fn decodes_to(bytes: &[u8], pcm: &Pcm) -> bool {
    let Ok(mut r) = claxon::FlacReader::new(std::io::Cursor::new(bytes)) else {
        return false;
    };
    let s = r.streaminfo();
    if s.sample_rate != pcm.sample_rate
        || s.channels != pcm.channels as u32
        || s.bits_per_sample != pcm.bits_per_sample as u32
    {
        return false;
    }
    let mut back = r.samples();
    pcm.samples
        .iter()
        .all(|&want| matches!(back.next(), Some(Ok(v)) if v == want))
        && back.next().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(p: &Pcm) {
        let bytes = encode_flac(p).unwrap();
        let mut r = claxon::FlacReader::new(std::io::Cursor::new(bytes)).unwrap();
        let s = r.streaminfo();
        assert_eq!(s.sample_rate, p.sample_rate);
        assert_eq!(s.channels as u16, p.channels);
        assert_eq!(s.bits_per_sample as u16, p.bits_per_sample);
        assert_eq!(s.samples, Some(p.frames() as u64));
        let back: Vec<i32> = r.samples().map(|v| v.unwrap()).collect();
        assert_eq!(back, p.samples);
    }

    fn noise(n: usize, seed: u64, amp: i32) -> Vec<i32> {
        let mut s = seed;
        (0..n)
            .map(|_| {
                s = s
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                ((s >> 33) as i64 % (2 * amp as i64 + 1) - amp as i64) as i32
            })
            .collect()
    }

    /// Ticks at 8 a second over a quiet background, as a watch on a stand.
    fn ticks(n: usize) -> Vec<i32> {
        let mut x = noise(n, 1, 40);
        for t in (0..x.len()).step_by(6000) {
            for i in 0..300.min(x.len() - t) {
                x[t + i] += (20000.0 * (-(i as f64) / 60.0).exp() * (i as f64 * 0.9).sin()) as i32;
            }
        }
        x
    }

    /// A minute of ticks took 2,592,913 bytes with the encoder this crate
    /// had before `flacenc` (fixed predictors, 4096-sample blocks); a bundle
    /// may not grow by more than 5%.
    #[test]
    fn excerpts_stay_as_small() {
        let p = Pcm {
            sample_rate: 48000,
            channels: 1,
            bits_per_sample: 16,
            samples: ticks(48000 * 60),
        };
        let n = encode_flac(&p).unwrap().len();
        assert!(n as f64 <= 2_592_913.0 * 1.05, "{n} bytes");
    }

    #[test]
    fn a_stream_that_does_not_decode_to_its_samples_is_caught() {
        let p = Pcm {
            sample_rate: 48000,
            channels: 1,
            bits_per_sample: 16,
            samples: ticks(48000),
        };
        let bytes = encode_flac(&p).unwrap();
        assert!(decodes_to(&bytes, &p));
        let mut other = p.clone();
        other.samples[1000] += 1;
        assert!(!decodes_to(&bytes, &other));
        other.samples.pop();
        assert!(!decodes_to(&bytes, &other));
        assert!(!decodes_to(&bytes[..bytes.len() / 2], &p));
    }

    #[test]
    fn mono_16_bit_ticks_and_noise() {
        let x = ticks(48000 * 3 + 123);
        round_trip(&Pcm {
            sample_rate: 48000,
            channels: 1,
            bits_per_sample: 16,
            samples: x,
        });
    }

    #[test]
    fn extremes_silence_and_short_blocks() {
        let mut x = vec![0i32; 5000];
        x.extend([i16::MAX as i32, i16::MIN as i32].repeat(3000));
        x.extend(noise(3, 2, 30000));
        round_trip(&Pcm {
            sample_rate: 44100,
            channels: 1,
            bits_per_sample: 16,
            samples: x,
        });
        round_trip(&Pcm {
            sample_rate: 8000,
            channels: 1,
            bits_per_sample: 16,
            samples: vec![7],
        });
    }

    #[test]
    fn stereo_24_bit() {
        let l = noise(10_000, 3, 8_000_000);
        let r = noise(10_000, 4, 1000);
        let x = l.iter().zip(&r).flat_map(|(&a, &b)| [a, b]).collect();
        round_trip(&Pcm {
            sample_rate: 96000,
            channels: 2,
            bits_per_sample: 24,
            samples: x,
        });
    }

    #[test]
    fn frame_numbers_past_one_byte() {
        // 200 blocks: frame numbers past 127 take two bytes.
        round_trip(&Pcm {
            sample_rate: 48000,
            channels: 1,
            bits_per_sample: 16,
            samples: noise(4096 * 200 + 5, 5, 100),
        });
    }

    #[test]
    fn cut_refuses_a_rate_change_only_if_the_stretch_needs_the_next_segment() {
        let dir = std::env::temp_dir().join(format!("otg-excerpt-rates-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let [slow, fast] = [8000, 16000].map(|sample_rate| {
            let path = dir.join(format!("{sample_rate}.wav"));
            let spec = hound::WavSpec {
                channels: 1,
                sample_rate,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            };
            let mut writer = hound::WavWriter::create(&path, spec).unwrap();
            for frame in 0..sample_rate {
                writer.write_sample(frame as i16).unwrap();
            }
            writer.finalize().unwrap();
            path
        });
        let rising = [slow.clone(), fast.clone()];
        let skipped = cut(&rising, 1.25, f64::INFINITY);
        let at_boundary = cut(&rising, 0.5, 0.5);
        let crossing = cut(&[fast, slow], 0.0, 1.5);
        std::fs::remove_dir_all(&dir).unwrap();

        for result in [skipped, crossing] {
            assert!(matches!(result, Err(AudioError::Unsupported(message))
                if message.contains("does not match the segments before it")));
        }
        assert_eq!(
            at_boundary.unwrap().samples,
            (4000..8000).collect::<Vec<_>>()
        );
    }

    #[test]
    fn cut_rejects_a_rate_change_between_the_header_and_sample_reads() {
        let wav =
            std::env::temp_dir().join(format!("otg-excerpt-switch-{}.wav", std::process::id()));
        write_test_segment(&wav, 8000, 1, 16);
        let replacement = Pcm {
            sample_rate: 16000,
            ..read(&wav).unwrap()
        };
        let flac = wav.with_extension("flac");
        let result = cut_with_reader(std::slice::from_ref(&wav), 0.0, f64::INFINITY, |path| {
            // The header came from the WAV. The ordinary reader now finds its kept FLAC.
            write_flac(&flac, &replacement).unwrap();
            std::fs::remove_file(path).unwrap();
            let decoded = read(path)?;
            assert_eq!(decoded, replacement);
            Ok(decoded)
        });
        std::fs::remove_file(flac).unwrap();
        assert_segment_mismatch(result);
    }

    #[test]
    fn cut_rejects_segments_with_different_channels_or_bit_depth() {
        let dir = std::env::temp_dir().join(format!("otg-excerpt-formats-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let files = [dir.join("first.wav"), dir.join("second.wav")];
        write_test_segment(&files[0], 8000, 1, 16);
        for (channels, bits) in [(2, 16), (1, 24)] {
            write_test_segment(&files[1], 8000, channels, bits);
            assert_segment_mismatch(cut(&files, 0.0, f64::INFINITY));
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn write_test_segment(path: &Path, sample_rate: u32, channels: u16, bits_per_sample: u16) {
        let spec = hound::WavSpec {
            channels,
            sample_rate,
            bits_per_sample,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(path, spec).unwrap();
        for i in 0..32 * i32::from(channels) {
            writer.write_sample(i).unwrap();
        }
        writer.finalize().unwrap();
    }

    fn assert_segment_mismatch(result: Result<Pcm, AudioError>) {
        assert!(matches!(result, Err(AudioError::Unsupported(message))
            if message.contains("does not match the segments before it")));
    }

    #[test]
    fn cut_spans_segments() {
        let dir = std::env::temp_dir().join(format!("tg-excerpt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 1000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut files = Vec::new();
        for k in 0..3 {
            let f = dir.join(format!("audio-{k}.wav"));
            let mut w = hound::WavWriter::create(&f, spec).unwrap();
            for i in 0..2000 {
                w.write_sample((k * 2000 + i) as i16).unwrap();
            }
            w.finalize().unwrap();
            files.push(f);
        }
        let p = cut(&files, 1.5, 3.0).unwrap();
        assert_eq!(p.samples, (1500..4500).collect::<Vec<i32>>());
        let flac = dir.join("cut.flac");
        write_flac(&flac, &p).unwrap();
        assert_eq!(read(&flac).unwrap(), p);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
