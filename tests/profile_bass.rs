//! Profiling a bass key while the previous one still rings (issue #96).

use pianito::audio::{PartialAnalyzer, PitchDetector, TestAudioSource};
use pianito::tuning::temperament::Temperament;

const SR: u32 = 48_000;

fn string(f0: f32, partials: &[(u16, f32)]) -> Vec<f32> {
    TestAudioSource::inharmonic(f0, 0.0005, partials, 0.4, SR)
        .samples()
        .to_vec()
}

#[test]
fn partials_stay_within_50_cents_below_the_note_from_a_sharp_0_to_b2() {
    // A weak bass fundamental under a previous key with a strong one.
    let analyzer = PartialAnalyzer::new(SR);
    let temperament = Temperament::new();
    let mut stale = Vec::new();

    for midi in 22..=47u8 {
        let f0 = temperament.frequency(midi);
        let ringing = string(temperament.frequency(midi - 1), &[(1, 0.5), (2, 0.3)]);
        let struck = string(f0, &[(1, 0.01), (2, 0.5), (3, 0.3), (4, 0.2)]);
        let mixed: Vec<f32> = ringing.iter().zip(&struck).map(|(a, b)| a + b).collect();
        let window = (PitchDetector::window_for_target(f0).as_secs_f32() * SR as f32) as usize;

        for p in analyzer.analyze_excluding_flat(&mixed[mixed.len() - window..], f0) {
            let cents = 1200.0 * (p.freq_hz / (f32::from(p.n) * f0)).log2();
            if cents < -50.0 {
                stale.push(format!("midi {midi} partial {}: {cents:+.0} c", p.n));
            }
        }
    }

    assert!(
        stale.is_empty(),
        "{} stale:\n{}",
        stale.len(),
        stale.join("\n")
    );
}
