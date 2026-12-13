//! The user's settings, kept as JSON in `%APPDATA%\accessify\config.json`.
//!
//! Everything that could differ between users or setups lives here rather than in the code.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Settings of the client. Missing fields take their default, so an old file keeps working.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct Config {
	/// Full path to `soloist.exe`. Empty: only connect to a Soloist that is already running.
	pub soloist_path: String,
	/// The Soloist API key from the Spotify for Developers dashboard. Empty: read `SOLOIST_API_KEY`.
	pub api_key: String,
	/// The name Soloist shows in the Spotify app's device picker.
	pub device_name: String,
	/// Soloist's data directory (device identity, stored session). Empty: Soloist's own default,
	/// `%LOCALAPPDATA%\soloist\data`, which `soloist ctl` finds by itself.
	pub data_dir: String,
	/// Soloist's playback cache. Empty: Soloist's own default, `%LOCALAPPDATA%\soloist\cache`.
	pub cache_dir: String,
	/// The most the cache may hold, in MB: 0 for no limit, otherwise at least 100.
	pub cache_size_mb: u32,
	/// The volume Soloist starts at, 0 to 100. Empty (null): the system's current volume.
	pub initial_volume: Option<u8>,
	/// The volume Soloist had last, to start with when `initial_volume` is `None`.
	pub last_volume: Option<u8>,
	/// Let Soloist write detailed logs to `accessify.log` in its data directory.
	pub verbose_log: bool,
	/// The output device Soloist plays on (a Windows endpoint ID). Empty: the system's default.
	pub audio_device: String,
	/// That device's name, to say which it is.
	pub audio_device_name: String,
	/// How long pairing waits for a Spotify app to choose the device, in seconds.
	pub pair_timeout_seconds: u64,
	/// Where Soloist's WebSocket API listens. Port 0 lets Windows choose a free one.
	pub ws_address: String,
	/// The Client ID of the user's own app on Spotify for Developers. Empty: the shared one.
	pub client_id: String,
	/// The port of the sign-in redirect on 127.0.0.1.
	pub redirect_port: u16,
	/// Results per search page (an own Client ID may ask for at most 10).
	pub search_limit: u32,
	/// Items per page of playlists, saved songs and other lists (Spotify allows up to 50).
	pub page_size: u32,
	/// Speak each new song as it starts.
	pub announce_tracks: bool,
	/// Play the short interface sounds (moving, edges, opening, closing).
	pub ui_sounds: bool,
	/// The keyboard's media keys control Accessify from any window.
	pub media_keys: bool,
	/// Spotify's equalizer, in Soloist: on or off, the preset chosen (a key of Spotify's, a saved
	/// preset's name, or empty for gains set by hand), the six gains in hundredths of a dB, and the
	/// presets the user saved.
	pub eq_enabled: bool,
	pub eq_preset: String,
	pub eq_gains: crate::equalizer::Gains,
	pub eq_custom: Vec<crate::equalizer::CustomPreset>,
	/// Speak each line of a song's lyrics as it comes.
	pub sing_along: bool,
	/// How long before a line is sung Sing along speaks it, in milliseconds.
	pub lyrics_lead_ms: u32,
	/// Ask GitHub for a newer Accessify at start.
	pub check_for_updates: bool,
	/// Let the arrows go round from the last item to the first and back.
	pub wrap_lists: bool,
	/// What typing in the search field speaks: "characters", "words", "both" or "off".
	pub typing_echo: String,
	/// How much one volume step changes, in percent.
	pub volume_step: u8,
	/// How far one seek step jumps, in seconds.
	pub seek_step_seconds: u32,
	/// How long to wait for a started Soloist to open its WebSocket, in seconds.
	pub start_timeout_seconds: u64,
	/// How long to wait for the browser sign-in, in seconds.
	pub sign_in_timeout_seconds: u64,
}

impl Default for Config {
	fn default() -> Self {
		Self {
			soloist_path: String::new(),
			api_key: String::new(),
			device_name: "Accessify".into(),
			data_dir: String::new(),
			cache_dir: String::new(),
			cache_size_mb: 0,
			initial_volume: None,
			last_volume: None,
			verbose_log: false,
			audio_device: String::new(),
			audio_device_name: String::new(),
			pair_timeout_seconds: 300,
			ws_address: "127.0.0.1:0".into(),
			client_id: String::new(),
			redirect_port: 8898,
			search_limit: 20,
			page_size: 50,
			announce_tracks: true,
			ui_sounds: true,
			check_for_updates: true,
			media_keys: true,
			eq_enabled: false,
			eq_preset: "flat".into(),
			eq_gains: [0; 6],
			eq_custom: Vec::new(),
			sing_along: false,
			lyrics_lead_ms: 1000,
			wrap_lists: false,
			typing_echo: "characters".into(),
			volume_step: 5,
			seek_step_seconds: 10,
			start_timeout_seconds: 20,
			sign_in_timeout_seconds: 300,
		}
	}
}

impl Config {
	/// The API key to start Soloist with: the setting, or the `SOLOIST_API_KEY` environment variable.
	pub fn effective_api_key(&self) -> String {
		if self.api_key.trim().is_empty() {
			std::env::var("SOLOIST_API_KEY")
				.unwrap_or_default()
				.trim()
				.to_owned()
		} else {
			self.api_key.trim().to_owned()
		}
	}

	/// Soloist's data directory: the setting, or Soloist's default `%LOCALAPPDATA%\soloist\data`.
	pub fn soloist_data_dir(&self) -> PathBuf {
		if self.data_dir.trim().is_empty() {
			env_dir("LOCALAPPDATA").join("soloist").join("data")
		} else {
			PathBuf::from(self.data_dir.trim())
		}
	}

	/// Whether the user set a Client ID of their own: 32 hexadecimal digits.
	pub fn has_own_client_id(&self) -> bool {
		let id = self.client_id.trim();
		id.len() == 32 && id.chars().all(|c| c.is_ascii_hexdigit())
	}

	/// The Client ID to sign in with: the user's own, or the shared one so nobody has to register an app.
	pub fn effective_client_id(&self) -> &str {
		if self.has_own_client_id() {
			self.client_id.trim()
		} else {
			SHARED_CLIENT_ID
		}
	}

	/// The redirect URI registered on the Client ID in use.
	pub fn redirect_uri(&self) -> String {
		let path = if self.has_own_client_id() {
			OWN_REDIRECT_PATH
		} else {
			SHARED_REDIRECT_PATH
		};
		format!("http://127.0.0.1:{}{path}", self.redirect_port)
	}

	/// Results per search page: the setting, at most what the Client ID in use may ask for.
	pub fn effective_search_limit(&self) -> u32 {
		let most = if self.has_own_client_id() {
			DEV_MODE_SEARCH_LIMIT
		} else {
			50
		};
		self.search_limit.clamp(1, most)
	}
}

/// The ncspot client ID, as Accessify Play uses it: extended quota and PKCE, so nobody has to
/// register an app. Its request limit is shared by everyone using it, so users may set their own.
pub const SHARED_CLIENT_ID: &str = "d420a117a32841c2b3474932e49fb54b";
/// The redirect path registered on the shared client ID; Spotify takes any port on 127.0.0.1.
pub const SHARED_REDIRECT_PATH: &str = "/ncspot_login";
/// The redirect path to register on an own client ID.
pub const OWN_REDIRECT_PATH: &str = "/login";
/// The most results one search may ask for from a Development Mode app (an own Client ID).
pub const DEV_MODE_SEARCH_LIMIT: u32 = 10;

fn env_dir(name: &str) -> PathBuf {
	std::env::var_os(name).map_or_else(|| PathBuf::from("."), PathBuf::from)
}

/// The folder of the client's own files: `%APPDATA%\accessify`.
pub fn app_dir() -> PathBuf {
	env_dir("APPDATA").join("accessify")
}

/// The settings file.
pub fn config_path() -> PathBuf {
	app_dir().join("config.json")
}

/// The device name the app had before it was called Accessify.
const OLD_DEVICE_NAME: &str = "Soloist Client";

/// Bring the files of the app's old name (Soloist Client) over: its folder, and its device name.
pub fn migrate_old_name() {
	migrate_from(&env_dir("APPDATA").join("soloist-client"), &app_dir());
}

fn migrate_from(old: &Path, new: &Path) {
	if old.exists() && !new.exists() {
		let _ = std::fs::rename(old, new);
	}
	let path = new.join("config.json");
	if let Ok((mut config, _)) = load_from(&path)
		&& config.device_name == OLD_DEVICE_NAME
	{
		config.device_name = Config::default().device_name;
		let _ = save_to(&path, &config);
	}
}

/// Load the settings from `path`, writing the defaults there first when it does not exist.
///
/// Returns the settings and whether the file was just created.
pub fn load_from(path: &Path) -> Result<(Config, bool), String> {
	if !path.exists() {
		let config = Config::default();
		save_to(path, &config)?;
		return Ok((config, true));
	}
	let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
	let config = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
	Ok((config, false))
}

/// Write the settings to `path` as readable JSON.
pub fn save_to(path: &Path, config: &Config) -> Result<(), String> {
	if let Some(dir) = path.parent() {
		std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
	}
	let text = serde_json::to_string_pretty(config).map_err(|e| e.to_string())?;
	std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn temp_file(name: &str) -> PathBuf {
		let dir = std::env::temp_dir().join(format!("accessify-test-{}-{name}", std::process::id()));
		let _ = std::fs::remove_dir_all(&dir);
		dir.join("config.json")
	}

	#[test]
	fn missing_file_is_created_with_defaults() {
		let path = temp_file("create");
		let (config, created) = load_from(&path).unwrap();
		assert!(created);
		assert_eq!(config, Config::default());
		let (again, created) = load_from(&path).unwrap();
		assert!(!created);
		assert_eq!(again, config);
	}

	#[test]
	fn missing_fields_take_defaults() {
		let path = temp_file("partial");
		std::fs::create_dir_all(path.parent().unwrap()).unwrap();
		std::fs::write(&path, r#"{"device_name": "Kamar"}"#).unwrap();
		let (config, _) = load_from(&path).unwrap();
		assert_eq!(config.device_name, "Kamar");
		assert_eq!(config.redirect_port, 8898);
	}

	#[test]
	fn broken_file_is_reported() {
		let path = temp_file("broken");
		std::fs::create_dir_all(path.parent().unwrap()).unwrap();
		std::fs::write(&path, "{").unwrap();
		assert!(load_from(&path).is_err());
	}

	#[test]
	fn the_old_name_moves_over() {
		let root = temp_file("migrate").parent().unwrap().to_path_buf();
		let (old, new) = (root.join("old"), root.join("new"));
		let old_config = Config {
			device_name: "Soloist Client".into(),
			api_key: "key".into(),
			..Config::default()
		};
		save_to(&old.join("config.json"), &old_config).unwrap();
		std::fs::write(old.join("token.json"), "{}").unwrap();
		migrate_from(&old, &new);
		assert!(!old.exists() && new.join("token.json").exists());
		let (config, _) = load_from(&new.join("config.json")).unwrap();
		assert_eq!(
			(config.device_name.as_str(), config.api_key.as_str()),
			("Accessify", "key")
		);
		// A name the user chose stays.
		save_to(
			&new.join("config.json"),
			&Config {
				device_name: "Kitchen".into(),
				..Config::default()
			},
		)
		.unwrap();
		migrate_from(&old, &new);
		assert_eq!(
			load_from(&new.join("config.json")).unwrap().0.device_name,
			"Kitchen"
		);
	}

	#[test]
	fn without_an_own_client_id_the_shared_one_signs_in() {
		let config = Config {
			redirect_port: 9000,
			search_limit: 30,
			..Config::default()
		};
		assert_eq!(config.effective_client_id(), SHARED_CLIENT_ID);
		assert_eq!(config.redirect_uri(), "http://127.0.0.1:9000/ncspot_login");
		assert_eq!(config.effective_search_limit(), 30);
		let own = Config {
			client_id: "0123456789abcdef0123456789ABCDEF".into(),
			..config
		};
		assert_eq!(own.effective_client_id(), "0123456789abcdef0123456789ABCDEF");
		assert_eq!(own.redirect_uri(), "http://127.0.0.1:9000/login");
		assert_eq!(own.effective_search_limit(), 10);
		let wrong = Config {
			client_id: "abc".into(),
			..Config::default()
		};
		assert!(!wrong.has_own_client_id());
	}
}
