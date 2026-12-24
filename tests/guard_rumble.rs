//! The octave-below guard in a rumbling room (issue #96).

use pianito::audio::{PitchDetector, TestAudioSource};
use pianito::tuning::temperament::Temperament;

const SR: u32 = 48_000;

/// Low-frequency room noise at `rms`: white noise through two 100 Hz low-passes.
fn rumble(len: usize, rms: f32, seed: u64) -> Vec<f32> {
    let mut state = seed;
    let mut white = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state as f64 / u64::MAX as f64) as f32 * 2.0 - 1.0
    };
    let a = 1.0 - (-std::f32::consts::TAU * 100.0 / SR as f32).exp();
    let (mut first, mut second) = (0.0f32, 0.0f32);
    let settle = SR as usize / 10;
    let noise: Vec<f32> = (0..len + settle)
        .map(|_| {
            first += a * (white() - first);
            second += a * (first - second);
            second
        })
        .skip(settle)
        .collect();
    let gain = rms / (noise.iter().map(|v| v * v).sum::<f32>() / len as f32).sqrt();
    noise.iter().map(|v| v * gain).collect()
}

#[test]
fn rumble_below_a_quiet_note_from_c_sharp_3_to_b3_does_not_trip_the_octave_guard() {
    // Half the fundamental of these keys is 69 to 123 Hz, inside the rumble.
    // The note is at -30 dBFS and the noise at -40 dBFS.
    let detector = PitchDetector::new(SR);
    let temperament = Temperament::new();
    let amp = 10f32.powf(-30.0 / 20.0);
    let partials = [(1, 0.5), (2, 0.45), (3, 0.3), (4, 0.2), (5, 0.1)].map(|(n, a)| (n, a * amp));
    let mut rejected = Vec::new();

    for seed in 0..4u64 {
        for midi in 49..=59u8 {
            let f0 = temperament.frequency(midi);
            let mut samples = TestAudioSource::inharmonic(f0, 0.0004, &partials, 0.4, SR)
                .samples()
                .to_vec();
            let seed = seed * 977 + u64::from(midi) * 131 + 1;
            let noise = rumble(samples.len(), 0.01, seed);
            for (s, n) in samples.iter_mut().zip(noise) {
                *s += n;
            }
            if detector.detect_for_target(&samples, f0).is_err() {
                rejected.push(midi);
            }
        }
    }

    assert!(
        rejected.is_empty(),
        "{} of 44 rejected, midi {rejected:?}",
        rejected.len()
    );
}
