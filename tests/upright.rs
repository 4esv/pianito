//! Regressions from the upright field report (issue #96).
//!
//! Synthetic versions of the three detection findings: one stiff string read
//! sharp between C#3 and B5, room noise that tripped the octave-below guard,
//! and the previous key still ringing while the next one is profiled.

use pianito::audio::{PitchDetector, TestAudioSource};
use pianito::tuning::notes::Note;
use pianito::tuning::temperament::Temperament;

/// The reporter's capture rate.
const SR: u32 = 48_000;

fn cents(a: f32, b: f32) -> f32 {
    1200.0 * (a / b).log2()
}

/// One stiff string with strong lower partials.
fn string(f0: f32, b: f32, secs: f32) -> Vec<f32> {
    let partials = [(1, 0.5), (2, 0.45), (3, 0.3), (4, 0.2), (5, 0.1), (6, 0.05)];
    TestAudioSource::inharmonic(f0, b, &partials, secs, SR)
        .samples()
        .to_vec()
}

fn mix(a: &mut [f32], b: &[f32]) {
    for (x, y) in a.iter_mut().zip(b) {
        *x += y;
    }
}

#[test]
fn single_stiff_string_reads_its_fundamental_from_c_sharp_3_to_b5() {
    let detector = PitchDetector::new(SR);
    let temperament = Temperament::new();
    let mut worst = 0.0f32;
    let mut failures = Vec::new();

    // C3 and below use the partial fit, which reports the stiffness-free f0.
    for midi in 49..=83u8 {
        let target = temperament.frequency(midi);
        for b in [0.0003f32, 0.0006, 0.0012] {
            let truth = target * (1.0 + b).sqrt();
            let samples = string(target, b, 0.4);
            let label = Note::from_midi(midi).unwrap().display_name();
            match detector.detect_for_target(&samples, target) {
                Ok(r) => {
                    let err = cents(r.frequency, truth);
                    worst = worst.max(err.abs());
                    if err.abs() >= 1.0 {
                        failures.push(format!("{label} B={b}: {err:+.2} c"));
                    }
                }
                Err(e) => failures.push(format!("{label} B={b}: {e:?}")),
            }
        }
    }

    assert!(
        failures.is_empty(),
        "worst {worst:.2} c, {} of 105 off by 1 c or more:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn room_noise_under_the_note_does_not_trip_the_octave_guard() {
    // The report's rejected A4 frames had a peak between 135 and 258 Hz at
    // 2.5-4% of the note, never near 220 Hz.
    let detector = PitchDetector::new(SR);
    let mut rejected = Vec::new();
    for noise_hz in [135.0f32, 150.0, 170.0, 190.0, 205.0, 235.0, 258.0] {
        let mut samples = string(440.0, 0.0006, 0.4);
        let noise = TestAudioSource::sine(noise_hz, 0.4, SR);
        let quiet: Vec<f32> = noise.samples().iter().map(|s| s * 0.02).collect();
        mix(&mut samples, &quiet);
        if detector.detect_for_target(&samples, 440.0).is_err() {
            rejected.push(noise_hz);
        }
    }
    assert!(
        rejected.is_empty(),
        "A4 rejected with noise at {rejected:?} Hz"
    );
}

#[test]
fn octave_below_strike_without_a_fundamental_is_still_rejected() {
    // A3 with no 220 Hz component, heard while A4 is the target. Partial 3
    // (660 Hz) is the evidence left.
    let samples = TestAudioSource::inharmonic(
        220.0,
        0.0004,
        &[(2, 1.0), (3, 0.4), (4, 0.3), (5, 0.15)],
        0.4,
        SR,
    );
    let result = PitchDetector::new(SR).detect_for_target(samples.samples(), 440.0);
    assert!(result.is_err(), "read A3 as A4: {result:?}");
}
