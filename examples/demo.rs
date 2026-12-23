//! The real interface and pitch detection, driven by a synthetic string
//! instead of a microphone. No piano needed.
//!
//! ```sh
//! HOME=$(mktemp -d) cargo run --release --example demo
//! ```
//!
//! Changing `HOME` keeps demo sessions out of your tuning history.
//!
//! The string plays whichever note pianito asks for. It starts out of tune
//! and is pulled to pitch over a few seconds, as if someone were turning the
//! pin. Each `Space` starts the next string. `docs/demo.gif` is a recording of
//! this program.

use std::f32::consts::TAU;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crossterm::event::KeyCode;
use pianito::audio::{AudioSource, PitchDetector, PitchUpdate, PitchWorker};
use pianito::config::EffectiveConfig;
use pianito::tuning::stretch::StretchMode;
use pianito::ui::{self, App};

const SAMPLE_RATE: u32 = 44_100;
const FRAME: Duration = Duration::from_millis(16);
/// Seconds between strikes of the same string.
const STRIKE_EVERY: f32 = 2.5;
/// Seconds to pull a string to pitch.
const PULL: f32 = 5.0;
/// Where successive strings start, in cents from the target.
const START_CENTS: [f32; 6] = [-24.0, 17.0, -13.0, -31.0, 9.0, -19.0];
/// Partial number and amplitude.
const PARTIALS: [(f32, f32); 4] = [(1.0, 0.5), (2.0, 0.12), (3.0, 0.06), (4.0, 0.03)];

/// What the interface wants to hear, shared with the string.
#[derive(Clone, Copy, Default)]
struct Cue {
    target_hz: Option<f32>,
    string: usize,
}

struct SyntheticString {
    cue: Arc<Mutex<Cue>>,
    started: Instant,
    produced: usize,
    string: usize,
    string_start: usize,
    phase: f32,
    recent: Vec<f32>,
}

impl SyntheticString {
    fn new(cue: Arc<Mutex<Cue>>) -> Self {
        Self {
            cue,
            started: Instant::now(),
            produced: 0,
            string: 0,
            string_start: 0,
            phase: 0.0,
            recent: Vec::new(),
        }
    }

    fn next_sample(&mut self, target_hz: f32) -> f32 {
        let age = (self.produced - self.string_start) as f32 / SAMPLE_RATE as f32;
        let pull = (age / PULL).min(1.0);
        let start = START_CENTS[self.string % START_CENTS.len()];
        let cents = start * (1.0 - pull) * (1.0 - pull);
        let hz = target_hz * 2.0f32.powf(cents / 1200.0);
        self.phase = (self.phase + hz / SAMPLE_RATE as f32).fract();

        let since_strike = age % STRIKE_EVERY;
        let envelope = (1.0 - (-since_strike / 0.004).exp()) * (-since_strike / 1.8).exp();
        let wave: f32 = PARTIALS
            .iter()
            .map(|(n, amplitude)| amplitude * (TAU * n * self.phase).sin())
            .sum();
        envelope * wave
    }
}

impl AudioSource for SyntheticString {
    /// Like the microphone reader: the latest window, in real time.
    fn read_samples(&mut self, buffer: &mut [f32]) -> usize {
        let cue = *self.cue.lock().unwrap();
        if cue.string != self.string {
            self.string = cue.string;
            self.string_start = self.produced;
        }
        let due = (self.started.elapsed().as_secs_f32() * SAMPLE_RATE as f32) as usize;
        if due <= self.produced {
            return 0;
        }
        while self.produced < due {
            let sample = cue.target_hz.map_or(1e-5, |hz| self.next_sample(hz));
            self.recent.push(sample);
            self.produced += 1;
        }
        let keep = PitchDetector::max_window_samples(SAMPLE_RATE);
        let excess = self.recent.len().saturating_sub(keep);
        self.recent.drain(..excess);

        let read = self.recent.len().min(buffer.len());
        buffer[..read].copy_from_slice(&self.recent[self.recent.len() - read..]);
        read
    }

    fn sample_rate(&self) -> u32 {
        SAMPLE_RATE
    }
}

fn main() -> anyhow::Result<()> {
    let mut app = App::with_config(&EffectiveConfig {
        a4: 440.0,
        tolerance: 5.0,
        beep: false,
        quick_mode: false,
        profile_mode: false,
        show_menu: true,
        resume: false,
        stretch: StretchMode::Railsback,
    });
    app.set_sample_rate(SAMPLE_RATE);

    let cue = Arc::new(Mutex::new(Cue::default()));
    let worker = PitchWorker::spawn(SyntheticString::new(Arc::clone(&cue)));
    let mut terminal = ui::init()?;
    let result = run(&mut app, &worker, &cue, &mut terminal);
    ui::restore()?;
    result
}

fn run(
    app: &mut App,
    worker: &PitchWorker,
    cue: &Mutex<Cue>,
    terminal: &mut ui::Tui,
) -> anyhow::Result<()> {
    while !app.should_quit() {
        let now = Instant::now();
        let target = app.current_target_freq();
        cue.lock().unwrap().target_hz = target;
        worker.set_target(target);

        match worker.latest_update() {
            Some(PitchUpdate::Detected {
                frequency,
                confidence,
                samples,
            }) => {
                app.update_pitch(frequency, confidence);
                app.capture_profiling_partials(frequency, confidence, &samples);
            }
            Some(PitchUpdate::Silence) => app.clear_pitch(),
            None => {}
        }
        app.observe_audio_signal(worker.has_signal(), now);
        app.tick(now);
        terminal.draw(|frame| app.render(frame))?;

        if let Some(event) = ui::poll_event(FRAME)? {
            if let Some(key) = ui::is_key_press(&event) {
                if key == KeyCode::Char(' ') {
                    cue.lock().unwrap().string += 1;
                }
                app.handle_key(key);
            }
        }
    }
    Ok(())
}
