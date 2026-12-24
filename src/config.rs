//! CLI arguments and configuration.

use clap::{Parser, Subcommand};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use crate::tuning::stretch::StretchMode;

/// CLI Piano Tuner with guided coaching.
#[derive(Parser, Debug)]
#[command(name = "pianito")]
#[command(author, version, about, long_about = None)]
pub struct Args {
    #[command(subcommand)]
    pub command: Option<Command>,

    /// Resume interrupted session.
    #[arg(long)]
    pub resume: bool,

    /// Start in Quick Tune (calibrate to the piano's current pitch center,
    /// then tune).
    #[arg(long)]
    pub quick: bool,

    /// Start in Profile mode (measure the piano before tuning).
    #[arg(long)]
    pub profile: bool,

    /// Show the mode-select menu instead of auto-starting the default mode.
    #[arg(long)]
    pub menu: bool,

    /// Custom A4 reference frequency in Hz.
    #[arg(long, value_parser = parse_a4, allow_negative_numbers = true)]
    pub a4: Option<f32>,

    /// Beep once when a note locks into the in-tune zone.
    #[arg(long)]
    pub beep: bool,

    /// How piano stretch is applied to tuning targets.
    #[arg(long, value_enum)]
    pub stretch: Option<StretchMode>,
}

/// Subcommands.
#[derive(Subcommand, Debug)]
pub enum Command {
    /// Analyze a recording for pitch.
    Analyze {
        /// Path to WAV file.
        file: String,
    },
    /// Generate a reference tone.
    Reference {
        /// Note name (e.g., "A4", "C5").
        note: String,
        /// Duration in seconds (0-60).
        #[arg(long, default_value = "2.0", value_parser = parse_duration)]
        duration: f32,
    },
    /// Show tuning history.
    History,
    /// Clear saved sessions.
    Reset,
}

/// Parse and validate the reference tone duration.
///
/// NOTE: `Duration::from_secs_f32` panics on negative/NaN values and huge
/// values overflow the sample buffer allocation, so reject them at the CLI
/// edge. The range check also rejects NaN and infinity.
fn parse_duration(s: &str) -> Result<f32, String> {
    let duration: f32 = s
        .parse()
        .map_err(|_| format!("'{}' is not a valid number", s))?;
    if !(0.0..=60.0).contains(&duration) {
        return Err("duration must be between 0 and 60 seconds".to_string());
    }
    Ok(duration)
}

/// Whether `hz` can serve as a reference pitch. Zero, negative and
/// non-finite values leave every note without a target frequency.
fn is_valid_a4(hz: f32) -> bool {
    hz.is_finite() && hz > 0.0
}

fn parse_a4(s: &str) -> Result<f32, String> {
    s.parse()
        .ok()
        .filter(|&hz| is_valid_a4(hz))
        .ok_or_else(|| "A4 must be a frequency above 0 Hz".to_string())
}

/// Application configuration loaded from file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// Default A4 reference.
    #[serde(default = "default_a4")]
    pub a4: f32,
    /// Default tolerance in cents.
    #[serde(default = "default_tolerance")]
    pub tolerance: f32,
    /// Enable beep on lock.
    #[serde(default)]
    pub beep: bool,
    /// Default tuning mode ("concert" or "quick").
    #[serde(default = "default_mode")]
    pub default_mode: String,
    /// How stretch is applied to tuning targets ("off", "railsback", or
    /// "profile"); see [`StretchMode`].
    #[serde(default)]
    pub stretch: StretchMode,
}

fn default_a4() -> f32 {
    440.0
}

fn default_tolerance() -> f32 {
    5.0
}

fn default_mode() -> String {
    "concert".to_string()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            a4: default_a4(),
            tolerance: default_tolerance(),
            beep: false,
            default_mode: default_mode(),
            stretch: StretchMode::default(),
        }
    }
}

impl Config {
    /// Get the config file path.
    pub fn config_path() -> Option<PathBuf> {
        ProjectDirs::from("", "", "pianito").map(|dirs| dirs.config_dir().join("config.toml"))
    }

    /// Load configuration from `config.toml` in the platform config dir (see
    /// [`Self::config_path`] — XDG on Linux, `Application Support` on macOS,
    /// `%APPDATA%` on Windows).
    pub fn load() -> Self {
        match Self::config_path() {
            Some(path) => Self::load_from(&path),
            None => Self::default(),
        }
    }

    /// Load configuration from a specific path, falling back to defaults on a
    /// missing file, read error, or parse error.
    ///
    /// NOTE: split out from `load()` so tests can exercise the load logic
    /// against a `TempDir` path instead of the real user config dir.
    pub fn load_from(path: &Path) -> Self {
        if !path.exists() {
            return Self::default();
        }

        match fs::read_to_string(path) {
            Ok(content) => toml::from_str(&content).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    /// Save configuration to file.
    pub fn save(&self) -> anyhow::Result<()> {
        let path = Self::config_path()
            .ok_or_else(|| anyhow::anyhow!("Could not determine config directory"))?;

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        let content = toml::to_string_pretty(self)?;
        fs::write(&path, content)?;

        Ok(())
    }

    /// Merge CLI args with config, returning effective settings.
    pub fn merge_with_args(&self, args: &Args) -> EffectiveConfig {
        EffectiveConfig {
            a4: args.a4.unwrap_or(if is_valid_a4(self.a4) {
                self.a4
            } else {
                default_a4()
            }),
            tolerance: self.tolerance,
            beep: args.beep || self.beep,
            quick_mode: args.quick || self.default_mode == "quick",
            profile_mode: args.profile,
            show_menu: args.menu,
            resume: args.resume,
            stretch: args.stretch.unwrap_or(self.stretch),
        }
    }
}

/// Effective configuration after merging config file and CLI args.
#[derive(Debug, Clone)]
pub struct EffectiveConfig {
    /// A4 reference frequency.
    pub a4: f32,
    /// Tolerance in cents.
    pub tolerance: f32,
    /// Enable beep on lock.
    pub beep: bool,
    /// Use quick tune mode.
    pub quick_mode: bool,
    /// Start in Profile mode.
    pub profile_mode: bool,
    /// Show the mode-select menu instead of auto-starting the default mode.
    pub show_menu: bool,
    /// Resume previous session.
    pub resume: bool,
    /// How stretch is applied to tuning targets.
    pub stretch: StretchMode,
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_default_config_values() {
        let config = Config::default();
        assert_eq!(config.a4, 440.0);
        assert_eq!(config.tolerance, 5.0);
        assert!(!config.beep);
        assert_eq!(config.default_mode, "concert");
        assert_eq!(config.stretch, StretchMode::Railsback);
    }

    #[test]
    fn test_default_functions() {
        assert_eq!(default_a4(), 440.0);
        assert_eq!(default_tolerance(), 5.0);
        assert_eq!(default_mode(), "concert");
    }

    #[test]
    fn test_merge_with_args_defaults() {
        let config = Config::default();
        let args = Args {
            command: None,
            resume: false,
            quick: false,
            a4: None,
            beep: false,
            stretch: None,
            menu: false,
            profile: false,
        };
        let effective = config.merge_with_args(&args);

        assert_eq!(effective.a4, 440.0);
        assert_eq!(effective.tolerance, 5.0);
        assert!(!effective.beep);
        assert!(!effective.quick_mode);
        assert!(!effective.resume);
    }

    #[test]
    fn test_merge_with_args_overrides_a4() {
        let config = Config::default();
        let args = Args {
            command: None,
            resume: false,
            quick: false,
            a4: Some(442.0),
            beep: false,
            stretch: None,
            menu: false,
            profile: false,
        };
        let effective = config.merge_with_args(&args);
        assert_eq!(effective.a4, 442.0);
    }

    #[test]
    fn test_merge_with_args_enables_beep() {
        let config = Config::default();
        let args = Args {
            command: None,
            resume: false,
            quick: false,
            a4: None,
            beep: true,
            stretch: None,
            menu: false,
            profile: false,
        };
        let effective = config.merge_with_args(&args);
        assert!(effective.beep);
    }

    #[test]
    fn test_merge_with_args_quick_mode_from_arg() {
        let config = Config::default();
        let args = Args {
            command: None,
            resume: false,
            quick: true,
            a4: None,
            beep: false,
            stretch: None,
            menu: false,
            profile: false,
        };
        let effective = config.merge_with_args(&args);
        assert!(effective.quick_mode);
    }

    #[test]
    fn test_merge_with_args_quick_mode_from_config() {
        let config = Config {
            default_mode: "quick".to_string(),
            ..Config::default()
        };
        let args = Args {
            command: None,
            resume: false,
            quick: false,
            a4: None,
            beep: false,
            stretch: None,
            menu: false,
            profile: false,
        };
        let effective = config.merge_with_args(&args);
        assert!(effective.quick_mode);
    }

    #[test]
    fn test_merge_with_args_resume_flag() {
        let config = Config::default();
        let args = Args {
            command: None,
            resume: true,
            quick: false,
            a4: None,
            beep: false,
            stretch: None,
            menu: false,
            profile: false,
        };
        let effective = config.merge_with_args(&args);
        assert!(effective.resume);
    }

    #[test]
    fn test_merge_with_args_profile_and_menu_flags() {
        let config = Config::default();
        let args = Args {
            command: None,
            resume: false,
            quick: false,
            profile: true,
            menu: true,
            a4: None,
            beep: false,
            stretch: None,
        };
        let effective = config.merge_with_args(&args);
        assert!(effective.profile_mode);
        assert!(effective.show_menu);
    }

    #[test]
    fn test_merge_beep_from_config() {
        let config = Config {
            beep: true,
            ..Config::default()
        };
        let args = Args {
            command: None,
            resume: false,
            quick: false,
            a4: None,
            beep: false,
            stretch: None,
            menu: false,
            profile: false,
        };
        let effective = config.merge_with_args(&args);
        assert!(effective.beep); // Config beep is true
    }

    #[test]
    fn test_config_serialization() {
        let config = Config {
            a4: 442.0,
            tolerance: 10.0,
            beep: true,
            default_mode: "quick".to_string(),
            stretch: StretchMode::Off,
        };

        let toml = toml::to_string(&config).expect("Should serialize");
        assert!(toml.contains("a4 = 442"));
        assert!(toml.contains("tolerance = 10"));
        assert!(toml.contains("beep = true"));
        assert!(toml.contains("default_mode = \"quick\""));
        assert!(toml.contains("stretch = \"off\""));
    }

    #[test]
    fn test_config_deserialization() {
        let toml = r#"
            a4 = 442.0
            tolerance = 10.0
            beep = true
            default_mode = "quick"
        "#;

        let config: Config = toml::from_str(toml).expect("Should deserialize");
        assert_eq!(config.a4, 442.0);
        assert_eq!(config.tolerance, 10.0);
        assert!(config.beep);
        assert_eq!(config.default_mode, "quick");
    }

    #[test]
    fn test_config_partial_deserialization_uses_defaults() {
        let toml = r#"
            a4 = 442.0
        "#;

        let config: Config = toml::from_str(toml).expect("Should deserialize");
        assert_eq!(config.a4, 442.0);
        assert_eq!(config.tolerance, 5.0); // default
        assert!(!config.beep); // default
        assert_eq!(config.default_mode, "concert"); // default
    }

    #[test]
    fn test_config_load_missing_file_returns_default() {
        // Hermetic: point at a path inside a fresh TempDir that does not
        // exist, so the result never depends on the developer's real
        // ~/.config/pianito (a dogfooded a4=442 must not break this test).
        let temp_dir = TempDir::new().expect("Should create temp dir");
        let missing = temp_dir.path().join("config.toml");
        assert!(!missing.exists());

        let config = Config::load_from(&missing);
        assert_eq!(config.a4, 440.0);
        assert_eq!(config.tolerance, 5.0);
    }

    #[test]
    fn test_config_save_and_load_roundtrip() {
        let temp_dir = TempDir::new().expect("Should create temp dir");
        let config_path = temp_dir.path().join("config.toml");

        let original = Config {
            a4: 442.0,
            tolerance: 10.0,
            beep: true,
            default_mode: "quick".to_string(),
            stretch: StretchMode::Profile,
        };

        // Save to temp file
        let content = toml::to_string_pretty(&original).expect("Should serialize");
        fs::write(&config_path, content).expect("Should write");

        // Load from temp file
        let content = fs::read_to_string(&config_path).expect("Should read");
        let loaded: Config = toml::from_str(&content).expect("Should deserialize");

        assert_eq!(loaded.a4, 442.0);
        assert_eq!(loaded.tolerance, 10.0);
        assert!(loaded.beep);
        assert_eq!(loaded.default_mode, "quick");
        assert_eq!(loaded.stretch, StretchMode::Profile);
    }

    #[test]
    fn test_invalid_toml_falls_back_to_default() {
        let invalid_toml = "this is not valid toml {{{}";
        let config: Config = toml::from_str(invalid_toml).unwrap_or_default();
        assert_eq!(config.a4, 440.0); // Should fall back to default
    }

    fn args(a4: Option<f32>, quick: bool, beep: bool) -> Args {
        Args {
            command: None,
            resume: false,
            quick,
            a4,
            beep,
            stretch: None,
            menu: false,
            profile: false,
        }
    }

    #[test]
    fn empty_toml_is_all_defaults() {
        let config: Config = toml::from_str("").unwrap();
        assert_eq!(config.a4, 440.0);
        assert_eq!(config.tolerance, 5.0);
        assert!(!config.beep);
        assert_eq!(config.default_mode, "concert");
    }

    #[test]
    fn malformed_field_fails_the_whole_parse() {
        // WARNING: pins the behavior behind load()'s unwrap_or_default():
        // one bad field (e.g. a quoted number) discards the ENTIRE config,
        // silently reverting a4 to 440.
        assert!(toml::from_str::<Config>("a4 = \"442\"").is_err());
        assert!(toml::from_str::<Config>("a4 = 442.0\ntolerance = true").is_err());
    }

    #[test]
    fn cli_a4_overrides_config_a4() {
        let config = Config {
            a4: 442.0,
            ..Config::default()
        };
        let effective = config.merge_with_args(&args(Some(443.0), false, false));
        assert_eq!(effective.a4, 443.0);
    }

    #[test]
    fn config_a4_used_without_cli_override() {
        let config = Config {
            a4: 442.0,
            ..Config::default()
        };
        let effective = config.merge_with_args(&args(None, false, false));
        assert_eq!(effective.a4, 442.0);
    }

    #[test]
    fn duration_accepts_valid_values() {
        assert_eq!(parse_duration("2.0").unwrap(), 2.0);
        assert_eq!(parse_duration("60").unwrap(), 60.0);
        assert_eq!(parse_duration("0").unwrap(), 0.0);
    }

    #[test]
    fn duration_rejects_out_of_range_and_non_finite() {
        assert!(parse_duration("-1").is_err());
        assert!(parse_duration("60.1").is_err());
        assert!(parse_duration("1e30").is_err());
        assert!(parse_duration("NaN").is_err());
        assert!(parse_duration("inf").is_err());
        assert!(parse_duration("abc").is_err());
    }

    #[test]
    fn cli_parses_each_stretch_mode() {
        let off = Args::try_parse_from(["pianito", "--stretch", "off"]).expect("valid");
        assert_eq!(off.stretch, Some(StretchMode::Off));

        let railsback = Args::try_parse_from(["pianito", "--stretch", "railsback"]).expect("valid");
        assert_eq!(railsback.stretch, Some(StretchMode::Railsback));

        let profile = Args::try_parse_from(["pianito", "--stretch", "profile"]).expect("valid");
        assert_eq!(profile.stretch, Some(StretchMode::Profile));
    }

    #[test]
    fn cli_rejects_unknown_stretch_mode() {
        assert!(Args::try_parse_from(["pianito", "--stretch", "bogus"]).is_err());
    }

    #[test]
    fn cli_omitted_stretch_flag_is_none() {
        let args = Args::try_parse_from(["pianito"]).expect("valid");
        assert!(args.stretch.is_none());
    }

    #[test]
    fn toml_parses_each_stretch_mode() {
        for (text, expected) in [
            ("stretch = \"off\"", StretchMode::Off),
            ("stretch = \"railsback\"", StretchMode::Railsback),
            ("stretch = \"profile\"", StretchMode::Profile),
        ] {
            let config: Config = toml::from_str(text).expect("valid stretch key");
            assert_eq!(config.stretch, expected);
        }
    }

    #[test]
    fn missing_stretch_key_defaults_to_railsback() {
        let config: Config = toml::from_str("").unwrap();
        assert_eq!(config.stretch, StretchMode::Railsback);
    }

    #[test]
    fn cli_stretch_flag_overrides_config_stretch() {
        let config = Config {
            stretch: StretchMode::Railsback,
            ..Config::default()
        };
        let args = Args {
            stretch: Some(StretchMode::Off),
            ..args(None, false, false)
        };
        let effective = config.merge_with_args(&args);
        assert_eq!(effective.stretch, StretchMode::Off);
    }

    #[test]
    fn config_stretch_used_without_cli_override() {
        let config = Config {
            stretch: StretchMode::Profile,
            ..Config::default()
        };
        let effective = config.merge_with_args(&args(None, false, false));
        assert_eq!(effective.stretch, StretchMode::Profile);
    }

    #[test]
    fn test_a4_without_a_pitch_is_rejected_on_the_command_line() {
        for bad in ["0", "-440", "nan", "inf", "concert"] {
            assert!(
                Args::try_parse_from(["pianito", "--a4", bad]).is_err(),
                "--a4 {bad} was accepted"
            );
        }
        let args = Args::try_parse_from(["pianito", "--a4", "415"]).unwrap();
        assert_eq!(args.a4, Some(415.0));
    }

    #[test]
    fn test_a4_without_a_pitch_in_the_config_falls_back_to_440() {
        let args = Args::try_parse_from(["pianito"]).unwrap();
        for bad in [0.0, -440.0, f32::NAN, f32::INFINITY] {
            let config = Config {
                a4: bad,
                ..Config::default()
            };
            assert_eq!(config.merge_with_args(&args).a4, 440.0, "a4 = {bad}");
        }
    }
}
