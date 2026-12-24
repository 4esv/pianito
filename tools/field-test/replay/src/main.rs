//! Replays recorded takes through pianito's real detection paths.
//!
//! Usage:
//!   replay <wav> <midi> [<wav> <midi> ...]   one JSON line per take
//!   replay --railsback                       "<midi> <cents>" per key
//!
//! Per take it runs, frame by frame over [T0, 3 s] with a 20 ms hop and the
//! worker's 400 ms window:
//! - `guided`: `detect_for_target` (Tuning mode's path) + median filter
//! - `full`: `detect` (full range, no target) + median filter; no mode of the
//!   app runs this while a key is selected
//! - `fit_*`: Profile mode, which reads through the guided path (#83): partial
//!   capture on each accepted guided frame + `fit_note_inharmonicity`
//!
//! Cents are against 440 ET. Env: `T0` overrides the start offset in seconds.
//! The default is register-aware, matching `truth.py`'s analysis window (bass
//! 0.25 s / mid 0.15 s / treble 0.05 s), so fast-decaying treble is measured
//! from its loud attack rather than its silent tail (issue #85).
//! `GUIDED_ONLY=1` skips the slow full-range path. Any WAV `pianito analyze`
//! reads works here: 16/24/32-bit integer or float, mono or multichannel.

use pianito::audio::{AudioSource, MedianFilter, PartialAnalyzer, PitchDetector, WavAudioSource};
use pianito::tuning::inharmonicity::fit_note_inharmonicity;
use pianito::tuning::StretchCurve;
use serde_json::{json, Value};

fn et(midi: u8) -> f32 {
    440.0 * 2f32.powf((midi as f32 - 69.0) / 12.0)
}

fn cents(f: f32, target: f32) -> f32 {
    1200.0 * (f / target).log2()
}

/// Register-aware default analysis start offset, mirroring `truth.py`'s
/// window so the replay measures the same loud part of the strike the
/// independent reference does. Issue #85: the old flat 0.5 s default started
/// after a top-octave note's fast decay, so C7-C8 read 0% even though the
/// detector resolves them.
fn default_t0(midi: u8) -> f32 {
    if midi < 48 {
        0.25 // bass: long strings, want resolution
    } else if midi < 84 {
        0.15 // mid
    } else {
        0.05 // treble: decays fast, measure the attack
    }
}

fn summarize(v: &[f32]) -> Value {
    if v.is_empty() {
        return Value::Null;
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    let q = |p: f32| s[((s.len() - 1) as f32 * p).round() as usize];
    json!({"n": s.len(), "med": q(0.5), "p10": q(0.1), "p90": q(0.9), "min": s[0], "max": s[s.len() - 1]})
}

/// The whole file as mono in [-1, 1], through the app's own WAV reader.
fn read_wav(path: &str) -> (u32, Vec<f32>) {
    let mut source = WavAudioSource::open(path).expect("open wav");
    let mut x = Vec::new();
    let mut buffer = [0.0; 4096];
    loop {
        let n = source.read_samples(&mut buffer);
        if n == 0 {
            return (source.sample_rate(), x);
        }
        x.extend_from_slice(&buffer[..n]);
    }
}

fn replay(path: &str, midi: u8, t0_secs: f32, guided_only: bool) -> Value {
    let (sr, x) = read_wav(path);
    let det = PitchDetector::new(sr);
    let pa = PartialAnalyzer::new(sr);
    let target = et(midi);
    let win = PitchDetector::max_window_samples(sr);
    let hop = sr as usize / 50;
    let register = PitchDetector::window_for_partials(target);
    let register_len = (sr as f64 * register.as_secs_f64()).round() as usize;

    let mut guided_filter = MedianFilter::new(MedianFilter::DEFAULT_WINDOW);
    let mut full_filter = MedianFilter::new(MedianFilter::DEFAULT_WINDOW);
    let (mut guided, mut full, mut fit_b, mut fit_c) = (vec![], vec![], vec![], vec![]);
    let (mut frames, mut guided_fail, mut full_fail) = (0, 0, 0);

    let start = (t0_secs * sr as f32) as usize;
    let stop = x.len().min(3 * sr as usize);
    let mut end = start;
    while end <= stop {
        let w = &x[end.saturating_sub(win)..end];
        frames += 1;
        match det.detect_for_target(w, target) {
            Ok(p) => {
                let f = guided_filter.push(p.frequency);
                // Same gate App::update_pitch applies before the meter moves
                if p.confidence > 0.6 {
                    guided.push(cents(f, target));
                    // App::capture_profiling_partials: register-trimmed window,
                    // nothing below the reading (the previous key still rings)
                    let tw = &w[w.len().saturating_sub(register_len)..];
                    if let Some(fit) = fit_note_inharmonicity(&pa.analyze_excluding_flat(tw, f)) {
                        fit_b.push(fit.b.max(1e-7).log10());
                        fit_c.push(cents(fit.f0, target));
                    }
                }
            }
            Err(_) => guided_fail += 1,
        }
        if !guided_only {
            match det.detect(w) {
                Ok(p) => {
                    let f = full_filter.push(p.frequency);
                    if p.confidence > 0.6 {
                        full.push(cents(f, target));
                    }
                }
                Err(_) => full_fail += 1,
            }
        }
        end += hop;
    }

    json!({
        "path": path, "midi": midi, "target": target, "frames": frames,
        "guided": summarize(&guided), "guided_fail": guided_fail,
        "full": summarize(&full), "full_fail": full_fail,
        "fit_log10b": summarize(&fit_b), "fit_cents": summarize(&fit_c),
    })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--railsback") {
        let curve = StretchCurve::railsback_default();
        for midi in 21u8..=108 {
            println!("{} {:.2}", midi, curve.offset_cents(midi));
        }
        return;
    }
    let t0_override: Option<f32> = std::env::var("T0").ok().and_then(|v| v.parse().ok());
    let guided_only = std::env::var("GUIDED_ONLY").is_ok();
    for pair in args.chunks(2) {
        let midi: u8 = pair[1].parse().expect("midi number");
        let t0 = t0_override.unwrap_or_else(|| default_t0(midi));
        println!("{}", replay(&pair[0], midi, t0, guided_only));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_wavs_of_every_depth_read_at_full_scale() {
        for bits in [16u16, 24, 32] {
            let path =
                std::env::temp_dir().join(format!("replay-{}-{bits}.wav", std::process::id()));
            let spec = hound::WavSpec {
                channels: 1,
                sample_rate: 48000,
                bits_per_sample: bits,
                sample_format: hound::SampleFormat::Int,
            };
            let mut writer = hound::WavWriter::create(&path, spec).unwrap();
            writer.write_sample(1i32 << (bits - 2)).unwrap();
            writer.finalize().unwrap();
            let (_, x) = read_wav(path.to_str().unwrap());
            std::fs::remove_file(&path).unwrap();
            assert_eq!(x, [0.5], "{bits}-bit");
        }
    }
}
