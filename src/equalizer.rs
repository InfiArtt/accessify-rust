//! The equalizer: Spotify's own, which Soloist carries inside.
//!
//! Soloist reads it from its preferences file when it starts (`settings/Users/<user>/prefs` in its data
//! folder), with the same names Spotify's desktop app uses: `audio.equalizer_v2` turns it on, and six
//! `audio.equalizer.*_gain_v2` values hold the bands' gains. A gain is stored as a fixed-point number:
//! `dB / 24 * 2^32`. The bands and the presets are those of Spotify's desktop app. Since it only plays
//! on Soloist's sound, nothing else on the computer (NVDA included) is touched.
//!
//! Gains are kept in hundredths of a decibel, as some of Spotify's presets need.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// One band: its frequency and the name of its gain in the preferences.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Band {
	pub hertz: u32,
	pref: &'static str,
}

/// Spotify's six bands: a low shelf, four peaks and a high shelf.
pub const BANDS: [Band; 6] = [
	Band {
		hertz: 60,
		pref: "audio.equalizer.low_shelf_gain_v2",
	},
	Band {
		hertz: 150,
		pref: "audio.equalizer.low_peak_gain_v2",
	},
	Band {
		hertz: 400,
		pref: "audio.equalizer.low_mid_peak_gain_v2",
	},
	Band {
		hertz: 1000,
		pref: "audio.equalizer.high_mid_peak_gain_v2",
	},
	Band {
		hertz: 2400,
		pref: "audio.equalizer.high_peak_gain_v2",
	},
	Band {
		hertz: 15000,
		pref: "audio.equalizer.high_shelf_gain_v2",
	},
];

/// The furthest a band goes either way, in hundredths of a dB (12 dB, as in Spotify).
pub const MAX_GAIN: i32 = 1200;
/// How far one arrow press moves a band, in hundredths of a dB.
pub const GAIN_STEP: i32 = 50;
/// The preference that turns the equalizer on.
const ENABLED_PREF: &str = "audio.equalizer_v2";

/// Gains of the six bands, in hundredths of a dB.
pub type Gains = [i32; 6];

/// A preset of Spotify's: its key, its name and its gains.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preset {
	pub key: &'static str,
	pub name: &'static str,
	pub gains: Gains,
}

const fn preset(key: &'static str, name: &'static str, gains: Gains) -> Preset {
	Preset { key, name, gains }
}

/// Spotify's presets, in the order and with the gains of its desktop app. They can't be changed or
/// deleted.
pub const PRESETS: [Preset; 22] = [
	preset("flat", "Flat", [0, 0, 0, 0, 0, 0]),
	preset("acoustic", "Acoustic", [490, 395, 215, 175, 350, 215]),
	preset("bassBooster", "Bass booster", [425, 350, 125, 0, 0, 0]),
	preset("bassReducer", "Bass reducer", [-425, -350, -125, 0, 0, 0]),
	preset("classical", "Classical", [375, 300, -150, -150, 0, 375]),
	preset("dance", "Dance", [655, 499, 192, 365, 515, 0]),
	preset("deep", "Deep", [355, 175, 285, 250, 145, -215]),
	preset("electronic", "Electronic", [380, 120, -215, 225, 85, 480]),
	preset("hiphop", "HipHop", [425, 150, -100, -100, 150, 300]),
	preset("jazz", "Jazz", [300, 150, -150, -150, 0, 375]),
	preset("latin", "Latin", [300, 0, -150, -150, -150, 450]),
	preset("loudness", "Loudness", [400, 0, -200, 0, -100, 100]),
	preset("lounge", "Lounge", [-150, -50, 400, 250, 0, 100]),
	preset("piano", "Piano", [200, 0, 300, 150, 350, 350]),
	preset("pop", "Pop", [-100, 0, 400, 400, 200, -150]),
	preset("rnb", "RnB", [692, 565, -219, -150, 232, 375]),
	preset("rock", "Rock", [400, 300, -50, -100, 50, 450]),
	preset("smallSpeakers", "Small speakers", [425, 350, 125, 0, -125, -425]),
	preset("spokenWord", "Spoken word", [-47, 0, 346, 461, 484, 0]),
	preset("trebleBooster", "Treble booster", [0, 0, 0, 125, 250, 550]),
	preset("trebleReducer", "Treble reducer", [0, 0, 0, -125, -250, -550]),
	preset("vocalBooster", "Vocal booster", [-300, -300, 375, 375, 300, -150]),
];

/// A preset the user saved: its name and gains.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomPreset {
	pub name: String,
	pub gains: Gains,
}

/// Spotify's preset with this key.
pub fn spotify_preset(key: &str) -> Option<&'static Preset> {
	PRESETS.iter().find(|p| p.key == key)
}

/// "60 Hz", "2.4 kHz".
pub fn band_name(band: &Band) -> String {
	if band.hertz >= 1000 {
		let khz = f64::from(band.hertz) / 1000.0;
		format!("{} kHz", trim_number(khz))
	} else {
		format!("{} Hz", band.hertz)
	}
}

/// A gain as it is read out: "+4.25 dB", "-1.5 dB", "0 dB".
pub fn gain_words(hundredths: i32) -> String {
	let db = trim_number(f64::from(hundredths) / 100.0);
	if hundredths > 0 {
		format!("+{db} dB")
	} else {
		format!("{db} dB")
	}
}

/// A number without trailing zeros: 4.5, 4.25, 4.
fn trim_number(value: f64) -> String {
	let text = format!("{value:.2}");
	text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// A gain as the preferences store it: `dB / 24 * 2^32`, kept within a signed 32-bit number.
pub fn pref_value(hundredths: i32) -> i64 {
	let value = (f64::from(hundredths) / 100.0 / 24.0 * 4_294_967_296.0).round();
	#[expect(
		clippy::cast_possible_truncation,
		reason = "clamped to the 32-bit range first"
	)]
	let value = value.clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i64;
	value
}

/// The preference files of every account Soloist has logged in with, in its data folder.
fn pref_files(data_dir: &Path) -> Vec<PathBuf> {
	let Ok(entries) = std::fs::read_dir(data_dir.join("settings").join("Users")) else {
		return Vec::new();
	};
	entries
		.flatten()
		.map(|e| e.path().join("prefs"))
		.filter(|p| p.is_file())
		.collect()
}

/// Write the equalizer into Soloist's preferences: `Some(gains)` turns it on with them, `None` off.
///
/// Soloist must not be running: it reads them when it starts. Before Soloist has logged in once there
/// is no preferences file yet, and nothing to write.
pub fn write(data_dir: &Path, gains: Option<Gains>) -> Result<(), String> {
	for path in pref_files(data_dir) {
		let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
		let mut lines: Vec<String> = text
			.lines()
			.filter(|line| !line.starts_with("audio.equalizer"))
			.map(str::to_owned)
			.collect();
		lines.push(format!("{ENABLED_PREF}={}", gains.is_some()));
		if let Some(gains) = gains {
			for (band, gain) in BANDS.iter().zip(gains) {
				lines.push(format!("{}={}", band.pref, pref_value(gain)));
			}
		}
		let mut text = lines.join("\n");
		text.push('\n');
		std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn gains_are_stored_as_spotify_stores_them() {
		// Spotify's desktop app wrote these for its Classical preset.
		assert_eq!(pref_value(375), 671_088_640);
		assert_eq!(pref_value(300), 536_870_912);
		assert_eq!(pref_value(-150), -268_435_456);
		assert_eq!(pref_value(0), 0);
		assert_eq!(pref_value(-1200), i64::from(i32::MIN));
		assert_eq!(pref_value(1200), i64::from(i32::MAX));
	}

	#[test]
	fn bands_and_gains_read_well() {
		let names: Vec<String> = BANDS.iter().map(band_name).collect();
		assert_eq!(names, ["60 Hz", "150 Hz", "400 Hz", "1 kHz", "2.4 kHz", "15 kHz"]);
		assert_eq!(gain_words(425), "+4.25 dB");
		assert_eq!(gain_words(-150), "-1.5 dB");
		assert_eq!(gain_words(0), "0 dB");
		assert_eq!(gain_words(-47), "-0.47 dB");
		assert_eq!(spotify_preset("rock").unwrap().name, "Rock");
		assert!(spotify_preset("mine").is_none());
	}

	#[test]
	fn the_equalizer_is_written_into_every_accounts_preferences() {
		let dir = std::env::temp_dir().join(format!("accessify-eq-{}", std::process::id()));
		let _ = std::fs::remove_dir_all(&dir);
		let user = dir.join("settings").join("Users").join("me-user");
		std::fs::create_dir_all(&user).unwrap();
		std::fs::write(
			user.join("prefs"),
			"audio.gapless_migrated_to_ps=true\naudio.equalizer_v2=true\naudio.equalizer.low_shelf_gain_v2=5\n",
		)
		.unwrap();
		write(&dir, Some(PRESETS[4].gains)).unwrap();
		let text = std::fs::read_to_string(user.join("prefs")).unwrap();
		assert_eq!(
			text,
			"audio.gapless_migrated_to_ps=true\naudio.equalizer_v2=true\n\
			audio.equalizer.low_shelf_gain_v2=671088640\naudio.equalizer.low_peak_gain_v2=536870912\n\
			audio.equalizer.low_mid_peak_gain_v2=-268435456\naudio.equalizer.high_mid_peak_gain_v2=-268435456\n\
			audio.equalizer.high_peak_gain_v2=0\naudio.equalizer.high_shelf_gain_v2=671088640\n"
		);
		write(&dir, None).unwrap();
		let text = std::fs::read_to_string(user.join("prefs")).unwrap();
		assert_eq!(
			text,
			"audio.gapless_migrated_to_ps=true\naudio.equalizer_v2=false\n"
		);
		// Before Soloist has logged in, there is nothing to write.
		assert!(write(&dir.join("nowhere"), None).is_ok());
		let _ = std::fs::remove_dir_all(&dir);
	}
}
