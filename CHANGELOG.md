# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- Building from source needs Rust 1.88. ratatui moved to 0.30 and crossterm
  to 0.29, which drops an `lru` release with an open unsoundness advisory.

### Fixed

- Profiling reads the whole capture for notes below C4, so a key still ringing
  a semitone below no longer bends the inharmonicity fit of the bass. (#96)
- `pianito analyze` prints cents with their sign (`+7.9`) instead of padding
  them with `+` characters (`7.9+++++++++`).
- `--a4` rejects values that are not a frequency above 0 Hz. The same values
  in `config.toml` fall back to 440.

## [0.1.1] - 2026-12-23

Fixes from the first run on a real piano, a spinet
([field report](https://github.com/4esv/pianito/blob/main/docs/field-tests/2026-09-26-everett-spinet.md)),
and a shorter start.

### Changed

- `pianito` with no flags starts tuning at once in Concert Pitch mode.
  `--menu` opens the mode menu that used to come first. (#95)
- A first `Space` on a note outside tolerance shows a warning and saves
  nothing. A second `Space` saves the real reading. (#81)

### Added

- `--profile` starts Profile mode directly. (#95)

### Fixed

- Notes from C3 up read the string's fundamental. Stiff strings read up to
  10 cents sharp. (#96)
- Room noise below a note no longer blocks its reading. (#96)
- Profile mode no longer records the previous key's partials. (#96)
- Confirming a note after it decayed saved 0.0 cents. It now saves the last
  confident reading, and does nothing if there was none. (#80)
- The key an octave below the target read as in tune. It now gives no
  reading. (#82)
- Profile mode searches around the expected note, so the low bass reads and
  octave errors stop. (#83)
- Bass notes up to 200 cents off are found. The limit was 100, which lost a
  piano a semitone flat. (#84)
- Profile mode fits each note from the whole strike instead of the last audio
  frame. (#86)
- Quitting Profile mode partway keeps the notes measured so far. (#87)
- The default stretch curve is anchored at A4. A4 was 0.84 cents sharp. (#88)

## [0.1.0] - 2026-07-09

First public release.

### Added

**Pitch detection**

- Real-time pitch detection with the YIN algorithm, hardened with
  octave-error validation and a temporal median filter.
- FFT partial analyzer, shared by bass detection, treble refinement, and the
  inharmonicity engine.
- Partial-based bass f0 estimation for A0-B2 and spectral refinement for the
  treble, with per-note adaptive windows - all 88 keys detect reliably.
- An 88-key synthetic detection corpus (inharmonic partials, weak bass
  fundamentals, register rolloff, decay, noise) gates accuracy in CI.

**Tuning**

- Equal-temperament targets with selectable stretch: `off`, `railsback`
  (default), or `profile` - a per-piano curve fit from measured
  inharmonicity (stiffness coefficient B per note).
- Traditional tuning order: temperament octave F3-F4 first, then octaves up,
  then down.
- Guided multi-string coaching for bichords and trichords - the
  mute-and-match unison workflow.
- Three modes: Concert Pitch, Quick Tune (calibrates to the piano's own
  pitch center), and Profile Piano (measure all 88 keys, then tune
  worst-deviation-first). Profiling records each note's partial spectrum and
  measurement context (A4, target, confidence).

**Terminal UI**

- Hero tuning screen: note glyph, needle smoothing and trail, lock flash,
  an in-tune zone derived from the configured tolerance, and sub-tolerance
  drift display.
- Pitch worker thread with a 60 fps render tick.
- `?` help overlay, piano progress display, silence watchdog, and a
  multi-message status line.
- Theme hardening: `NO_COLOR` support, light-terminal palettes, and graceful
  degradation on small terminals.

**CLI and configuration**

- `analyze`, `reference`, `history`, and `reset` subcommands.
- Flags: `--a4`, `--quick`, `--beep`, `--resume`, `--stretch`.
- `config.toml`: `a4`, `tolerance`, `beep`, `default_mode`, `stretch`.

**Persistence and platform**

- Session persistence with schema versions and an explicit
  session-to-profile link; interrupted sessions resume.
- macOS and Linux (ALSA) support; CI builds and tests both, with `cargo
  audit` and MSRV (Rust 1.82) gates.
- Release binaries and installers via dist: shell installer and a Homebrew
  tap.

[unreleased]: https://github.com/4esv/pianito/compare/v0.1.1...HEAD
[0.1.1]: https://github.com/4esv/pianito/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/4esv/pianito/releases/tag/v0.1.0
