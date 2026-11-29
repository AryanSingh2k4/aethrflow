//! 16 kHz mono WAV encode/decode.
//!
//! The sidecar protocol is "a WAV file on disk", so this module is the only
//! place that knows the sample format. Decoding rejects anything that is not
//! exactly 16 kHz mono 16-bit/float — resampling belongs to `aethr-audio`, and
//! silently accepting a mismatched file would transcribe chipmunk audio.

use std::path::Path;

use crate::{io_error, AsrError, SAMPLE_RATE_HZ};

/// Write `samples` (`-1.0..=1.0`) as a 16-bit PCM, 16 kHz mono WAV.
///
/// Out-of-range floats are clamped, not wrapped; `NaN` becomes silence. The
/// file is finalised before returning, so it is immediately readable.
pub fn write_wav_16k_mono(path: &Path, samples: &[f32]) -> Result<(), AsrError> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: SAMPLE_RATE_HZ,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };

    let mut writer = hound::WavWriter::create(path, spec)
        .map_err(|error| io_error("could not create WAV file", error))?;

    for &sample in samples {
        writer
            .write_sample(quantize(sample))
            .map_err(|error| io_error("could not write WAV sample", error))?;
    }

    writer
        .finalize()
        .map_err(|error| io_error("could not finalize WAV file", error))
}

/// Read a 16 kHz mono WAV back into `-1.0..=1.0` floats.
///
/// Accepts 16-bit integer PCM and 32-bit float PCM. Stereo, other sample rates
/// and non-RIFF files are [`AsrError::Io`]: the caller should surface a clear
/// "unsupported audio" message rather than guess.
pub fn read_wav_mono_16k(path: &Path) -> Result<Vec<f32>, AsrError> {
    let mut reader =
        hound::WavReader::open(path).map_err(|error| io_error("could not open WAV file", error))?;
    let spec = reader.spec();

    if spec.channels != 1 {
        return Err(AsrError::Io(format!(
            "unsupported WAV: expected 1 channel, found {}",
            spec.channels
        )));
    }
    if spec.sample_rate != SAMPLE_RATE_HZ {
        return Err(AsrError::Io(format!(
            "unsupported WAV: expected {SAMPLE_RATE_HZ} Hz, found {} Hz",
            spec.sample_rate
        )));
    }

    match (spec.sample_format, spec.bits_per_sample) {
        (hound::SampleFormat::Int, 16) => reader
            .samples::<i16>()
            .map(|sample| {
                sample
                    .map(|value| f32::from(value) / 32_768.0)
                    .map_err(|error| io_error("could not decode WAV sample", error))
            })
            .collect(),
        (hound::SampleFormat::Float, 32) => reader
            .samples::<f32>()
            .map(|sample| sample.map_err(|error| io_error("could not decode WAV sample", error)))
            .collect(),
        (format, bits) => Err(AsrError::Io(format!(
            "unsupported WAV: expected 16-bit PCM or 32-bit float, found {bits}-bit {format:?}"
        ))),
    }
}

/// Clamp and scale one float to i16 without wrapping.
///
/// `NaN` propagates through `clamp`/`round` and becomes `0` via Rust's
/// saturating float-to-int cast, which is the intended "silence" behaviour.
fn quantize(sample: f32) -> i16 {
    let scaled = (sample.clamp(-1.0, 1.0) * 32_768.0).round();
    scaled.clamp(-32_768.0, 32_767.0) as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("aethr-asr-test-{}-{name}.wav", std::process::id()))
    }

    #[test]
    fn wav_round_trip_preserves_length_rate_and_peak() {
        let path = temp_path("roundtrip");
        let samples: Vec<f32> = (0..16_000)
            .map(|index| 0.5 * (2.0 * std::f32::consts::PI * 440.0 * index as f32 / 16_000.0).sin())
            .collect();

        write_wav_16k_mono(&path, &samples).unwrap();

        let spec = hound::WavReader::open(&path).unwrap().spec();
        assert_eq!(spec.sample_rate, 16_000);
        assert_eq!(spec.channels, 1);

        let read_back = read_wav_mono_16k(&path).unwrap();
        let _ = std::fs::remove_file(&path);

        assert!(read_back.len().abs_diff(samples.len()) <= 1);
        let peak = read_back
            .iter()
            .fold(0.0f32, |acc, value| acc.max(value.abs()));
        assert!((peak - 0.5).abs() < 1e-3, "expected peak 0.5, got {peak}");
    }

    #[test]
    fn read_rejects_stereo() {
        let path = temp_path("stereo");
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: 16_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(&path, spec).unwrap();
        for _ in 0..160 {
            writer.write_sample(0i16).unwrap();
            writer.write_sample(0i16).unwrap();
        }
        writer.finalize().unwrap();

        let result = read_wav_mono_16k(&path);
        let _ = std::fs::remove_file(&path);

        assert!(matches!(result, Err(AsrError::Io(message)) if message.contains("1 channel")));
    }

    #[test]
    fn read_rejects_non_riff_file() {
        let path = temp_path("garbage");
        std::fs::write(&path, b"this is not a wave file, it is a trap").unwrap();

        let result = read_wav_mono_16k(&path);
        let _ = std::fs::remove_file(&path);

        assert!(matches!(result, Err(AsrError::Io(_))));
    }

    #[test]
    fn write_clamps_out_of_range_instead_of_wrapping() {
        let path = temp_path("clamp");
        write_wav_16k_mono(&path, &[2.0, -2.0, f32::NAN, 0.0]).unwrap();

        let read_back = read_wav_mono_16k(&path).unwrap();
        let _ = std::fs::remove_file(&path);

        assert!(
            read_back[0] > 0.999,
            "positive overflow wrapped: {:?}",
            read_back[0]
        );
        assert!(
            read_back[1] < -0.999,
            "negative overflow wrapped: {:?}",
            read_back[1]
        );
        assert_eq!(read_back[2], 0.0);
        assert_eq!(read_back[3], 0.0);
    }

    #[test]
    fn read_rejects_wrong_sample_rate() {
        let path = temp_path("8k");
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 8_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(&path, spec).unwrap();
        for _ in 0..800 {
            writer.write_sample(0i16).unwrap();
        }
        writer.finalize().unwrap();

        let result = read_wav_mono_16k(&path);
        let _ = std::fs::remove_file(&path);

        assert!(matches!(result, Err(AsrError::Io(message)) if message.contains("16000")));
    }
}
