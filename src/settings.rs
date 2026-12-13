//! The settings dialog, as in Delta: tabs of controls (check boxes, sliders, choices, text, buttons).
//! Control+Tab changes the tab, Tab and the arrows move, Left and Right change, Enter presses.
//! Every change is saved at once and takes effect at once.

use crate::config::Config;
use crate::strings as s;

/// What a control is and holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ctl {
	Check(bool),
	Slider {
		value: i64,
		min: i64,
		max: i64,
		step: i64,
		unit: &'static str,
	},
	Choice {
		options: Vec<String>,
		index: usize,
	},
	/// Text edited in place; a secret one is never read out.
	Text {
		value: String,
		secret: bool,
	},
	Button,
	/// Read-only information.
	Info,
	/// An equalizer band's gain, in hundredths of a dB.
	Gain(i32),
}

/// Which setting a control changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Id {
	AnnounceTracks,
	SingAlong,
	LyricsLead,
	EqOn,
	EqPreset,
	/// The gain of the equalizer's band at this position.
	EqBand(usize),
	EqSaveAs,
	EqDelete,
	EqApply,
	VolumeStep,
	SeekStep,
	InitialVolume,
	UiSounds,
	WrapLists,
	TypingEcho,
	SearchLimit,
	MediaKeys,
	CheckUpdates,
	UpdateApp,
	DeviceName,
	OutputDevice,
	CacheSize,
	VerboseLog,
	SoloistBuild,
	UpdateSoloist,
	AllowNetwork,
	PairAgain,
	Account,
	SignIn,
	SignOut,
	ApiKey,
	PasteApiKey,
	GetApiKey,
	OwnClient,
	About,
	Changelog,
}

/// One control of a tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setting {
	pub id: Id,
	pub label: String,
	pub ctl: Ctl,
}

impl Setting {
	fn new(id: Id, label: &str, ctl: Ctl) -> Self {
		Self {
			id,
			label: label.into(),
			ctl,
		}
	}

	/// How the control reads: "Interface sounds, check box, checked".
	pub fn words(&self) -> String {
		match &self.ctl {
			Ctl::Check(on) => format!(
				"{}, {}, {}",
				self.label,
				s::CHECK_BOX,
				if *on { s::CHECKED } else { s::NOT_CHECKED }
			),
			Ctl::Slider { value, unit, .. } => format!("{}, {}, {value} {unit}", self.label, s::SLIDER),
			Ctl::Choice { options, index } => {
				format!("{}: {}, {}", self.label, options[*index], s::ARROWS_CHANGE)
			}
			Ctl::Text { value, secret } => {
				let shown = match (value.is_empty(), secret) {
					(true, _) => s::BLANK,
					(false, true) => s::SET,
					(false, false) => value.as_str(),
				};
				format!("{}, {}, {shown}", self.label, s::EDIT)
			}
			Ctl::Button => format!("{}, {}", self.label, s::BUTTON),
			Ctl::Info => self.label.clone(),
			Ctl::Gain(gain) => format!(
				"{}, {}, {}",
				self.label,
				s::SLIDER,
				crate::equalizer::gain_words(*gain)
			),
		}
	}
}

/// The values the starting volume can take: `None` keeps the system's volume.
pub const INITIAL_VOLUMES: [Option<u8>; 12] = [
	None,
	Some(0),
	Some(10),
	Some(20),
	Some(30),
	Some(40),
	Some(50),
	Some(60),
	Some(70),
	Some(80),
	Some(90),
	Some(100),
];
/// The cache sizes offered, in MB; 0 is no limit.
pub const CACHE_SIZES: [u32; 5] = [0, 500, 1024, 2048, 5120];
/// The typing echo modes, as the setting stores them.
pub const ECHO_MODES: [&str; 4] = ["characters", "words", "both", "off"];

/// The tabs and their controls for these settings.
#[expect(
	clippy::too_many_lines,
	reason = "the whole table of settings, read best in one place"
)]
/// `soloist` is the running build's version and days left, in words; `update`, a newer Accessify's
/// version, when one is known.
pub fn tabs(
	config: &Config,
	signed_in: bool,
	soloist: &str,
	update: Option<&str>,
) -> Vec<(&'static str, Vec<Setting>)> {
	let volume_names = INITIAL_VOLUMES
		.iter()
		.map(|v| v.map_or_else(|| s::SYSTEM_VOLUME.to_owned(), s::percent))
		.collect();
	let volume_index = INITIAL_VOLUMES
		.iter()
		.position(|v| *v == config.initial_volume)
		.unwrap_or(0);
	let cache_index = CACHE_SIZES
		.iter()
		.position(|c| *c == config.cache_size_mb)
		.unwrap_or(0);
	let echo_index = ECHO_MODES
		.iter()
		.position(|e| *e == config.typing_echo)
		.unwrap_or(0);
	let mut account = vec![Setting::new(
		Id::Account,
		if signed_in { s::SIGNED_IN } else { s::NOT_SIGNED_IN },
		Ctl::Info,
	)];
	account.push(Setting::new(
		Id::SignIn,
		if signed_in {
			s::SIGN_IN_AGAIN
		} else {
			s::LIB_SIGN_IN
		},
		Ctl::Button,
	));
	if signed_in {
		account.push(Setting::new(Id::SignOut, s::SIGN_OUT, Ctl::Button));
	}
	account.extend([
		Setting::new(
			Id::ApiKey,
			s::API_KEY,
			Ctl::Text {
				value: config.api_key.clone(),
				secret: true,
			},
		),
		Setting::new(Id::PasteApiKey, s::PASTE_API_KEY, Ctl::Button),
		Setting::new(Id::GetApiKey, s::GET_API_KEY, Ctl::Button),
		Setting::new(
			Id::OwnClient,
			s::OWN_CLIENT_ID,
			Ctl::Text {
				value: config.client_id.clone(),
				secret: false,
			},
		),
	]);
	vec![
		(
			s::TAB_PLAYBACK,
			vec![
				Setting::new(
					Id::AnnounceTracks,
					s::ANNOUNCE_TRACKS,
					Ctl::Check(config.announce_tracks),
				),
				Setting::new(Id::SingAlong, s::SING_ALONG, Ctl::Check(config.sing_along)),
				Setting::new(
					Id::LyricsLead,
					s::LYRICS_LEAD,
					Ctl::Slider {
						value: i64::from(config.lyrics_lead_ms),
						min: 0,
						max: 3000,
						step: 250,
						unit: s::UNIT_MS,
					},
				),
				Setting::new(
					Id::VolumeStep,
					s::VOLUME_STEP,
					Ctl::Slider {
						value: i64::from(config.volume_step),
						min: 1,
						max: 25,
						step: 1,
						unit: s::UNIT_PERCENT,
					},
				),
				Setting::new(
					Id::SeekStep,
					s::SEEK_STEP,
					Ctl::Slider {
						value: i64::from(config.seek_step_seconds),
						min: 5,
						max: 120,
						step: 5,
						unit: s::UNIT_SECONDS,
					},
				),
				Setting::new(
					Id::InitialVolume,
					s::STARTING_VOLUME,
					Ctl::Choice {
						options: volume_names,
						index: volume_index,
					},
				),
			],
		),
		(s::TAB_EQUALIZER, equalizer_tab(config)),
		(
			s::TAB_INTERFACE,
			vec![
				Setting::new(Id::UiSounds, s::UI_SOUNDS, Ctl::Check(config.ui_sounds)),
				Setting::new(Id::WrapLists, s::WRAP_LISTS, Ctl::Check(config.wrap_lists)),
				Setting::new(Id::MediaKeys, s::MEDIA_KEYS, Ctl::Check(config.media_keys)),
				Setting::new(
					Id::TypingEcho,
					s::TYPING_ECHO,
					Ctl::Choice {
						options: s::ECHO_NAMES.iter().map(|n| (*n).to_owned()).collect(),
						index: echo_index,
					},
				),
				Setting::new(
					Id::SearchLimit,
					s::SEARCH_LIMIT,
					Ctl::Slider {
						value: i64::from(config.effective_search_limit()),
						min: 5,
						max: i64::from(if config.has_own_client_id() {
							crate::config::DEV_MODE_SEARCH_LIMIT
						} else {
							50
						}),
						step: 5,
						unit: s::UNIT_RESULTS,
					},
				),
			],
		),
		(
			s::TAB_SOLOIST,
			vec![
				Setting::new(
					Id::DeviceName,
					s::DEVICE_NAME,
					Ctl::Text {
						value: config.device_name.clone(),
						secret: false,
					},
				),
				Setting::new(
					Id::OutputDevice,
					&s::output_device(&config.audio_device_name),
					Ctl::Button,
				),
				Setting::new(
					Id::CacheSize,
					s::CACHE_SIZE,
					Ctl::Choice {
						options: s::CACHE_NAMES.iter().map(|n| (*n).to_owned()).collect(),
						index: cache_index,
					},
				),
				Setting::new(Id::VerboseLog, s::VERBOSE_LOG, Ctl::Check(config.verbose_log)),
				Setting::new(Id::SoloistBuild, soloist, Ctl::Info),
				Setting::new(Id::UpdateSoloist, s::UPDATE_SOLOIST, Ctl::Button),
				Setting::new(Id::AllowNetwork, s::ALLOW_NETWORK, Ctl::Button),
				Setting::new(Id::PairAgain, s::LIB_PAIR, Ctl::Button),
			],
		),
		(s::TAB_ACCOUNT, account),
		(
			s::TAB_ABOUT,
			vec![
				Setting::new(Id::About, &s::about(crate::updater::VERSION), Ctl::Info),
				Setting::new(Id::Changelog, s::CHANGELOG, Ctl::Button),
				Setting::new(
					Id::CheckUpdates,
					s::CHECK_UPDATES,
					Ctl::Check(config.check_for_updates),
				),
				Setting::new(
					Id::UpdateApp,
					&update.map_or_else(|| s::check_updates_now(crate::updater::VERSION), s::update_to),
					Ctl::Button,
				),
			],
		),
	]
}

/// The equalizer's controls: on or off, the preset, the six bands, and saving or deleting a preset.
fn equalizer_tab(config: &Config) -> Vec<Setting> {
	use crate::equalizer::{BANDS, band_name};
	let (options, index) = preset_options(config);
	let mut list = vec![
		Setting::new(Id::EqOn, s::EQ_ON, Ctl::Check(config.eq_enabled)),
		Setting::new(Id::EqPreset, s::EQ_PRESET, Ctl::Choice { options, index }),
	];
	for (position, band) in BANDS.iter().enumerate() {
		list.push(Setting::new(
			Id::EqBand(position),
			&band_name(band),
			Ctl::Gain(config.eq_gains[position]),
		));
	}
	if config.eq_preset.is_empty() {
		list.push(Setting::new(
			Id::EqSaveAs,
			s::EQ_SAVE_AS,
			Ctl::Text {
				value: String::new(),
				secret: false,
			},
		));
	}
	if config.eq_custom.iter().any(|p| p.name == config.eq_preset) {
		list.push(Setting::new(
			Id::EqDelete,
			&s::eq_delete(&config.eq_preset),
			Ctl::Button,
		));
	}
	list.push(Setting::new(Id::EqApply, s::EQ_APPLY, Ctl::Button));
	list
}

/// The presets to choose from (Spotify's, then the user's), with Manual first while the gains were set
/// by hand; and which one is chosen.
fn preset_options(config: &Config) -> (Vec<String>, usize) {
	let mut names: Vec<String> = Vec::new();
	if config.eq_preset.is_empty() {
		names.push(s::EQ_MANUAL.into());
	}
	names.extend(crate::equalizer::PRESETS.iter().map(|p| p.name.to_owned()));
	names.extend(config.eq_custom.iter().map(|p| p.name.clone()));
	let index = if config.eq_preset.is_empty() {
		0
	} else {
		preset_keys(config)
			.iter()
			.position(|k| *k == config.eq_preset)
			.unwrap_or(0)
	};
	(names, index)
}

/// The keys of the presets in the order offered: Spotify's keys, then the user's names.
fn preset_keys(config: &Config) -> Vec<String> {
	crate::equalizer::PRESETS
		.iter()
		.map(|p| p.key.to_owned())
		.chain(config.eq_custom.iter().map(|p| p.name.clone()))
		.collect()
}

/// Choose the preset `key`: its gains, and the equalizer on, as in Spotify.
pub fn choose_preset(config: &mut Config, key: &str) {
	let gains = crate::equalizer::spotify_preset(key)
		.map(|p| p.gains)
		.or_else(|| config.eq_custom.iter().find(|p| p.name == key).map(|p| p.gains));
	if let Some(gains) = gains {
		config.eq_gains = gains;
		key.clone_into(&mut config.eq_preset);
		config.eq_enabled = true;
	}
}

impl Id {
	/// Whether this setting is part of the equalizer, which Soloist takes in when it starts.
	pub fn is_equalizer(self) -> bool {
		matches!(
			self,
			Self::EqOn | Self::EqPreset | Self::EqBand(_) | Self::EqSaveAs | Self::EqDelete
		)
	}
}

/// What a key does to a control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
	Left,
	Right,
	Home,
	End,
	Press,
}

/// What changing a setting needs besides saving.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applied {
	/// Saved; nothing else to do.
	Saved,
	/// Saved, and Soloist must start again to use it.
	Restart,
	/// The key does nothing on this control.
	Nothing,
}

/// Change the setting `id` by `act` in `config`. Buttons and text are handled by the app.
#[expect(
	clippy::too_many_lines,
	reason = "one match over every setting, read best whole"
)]
pub fn change(config: &mut Config, id: Id, act: Act) -> Applied {
	let slide = |value: i64, min: i64, max: i64, step: i64| -> Option<i64> {
		let next = match act {
			Act::Left => value - step,
			Act::Right => value + step,
			Act::Home => min,
			Act::End => max,
			Act::Press => return None,
		};
		let next = next.clamp(min, max);
		(next != value).then_some(next)
	};
	let choose = |index: usize, count: usize| -> Option<usize> {
		let next = match act {
			Act::Left => index.checked_sub(1)?,
			Act::Right | Act::Press => (index + 1) % count,
			Act::Home => 0,
			Act::End => count - 1,
		};
		(next != index && next < count).then_some(next)
	};
	let toggle = |on: bool| -> Option<bool> { (act == Act::Press).then_some(!on) };
	match id {
		Id::AnnounceTracks => set(toggle(config.announce_tracks), |v| config.announce_tracks = v),
		Id::EqOn => set(toggle(config.eq_enabled), |v| config.eq_enabled = v),
		Id::EqPreset => {
			let keys = preset_keys(config);
			// While the gains were set by hand, Manual comes first and the presets one place later.
			let manual = usize::from(config.eq_preset.is_empty());
			let index = if config.eq_preset.is_empty() {
				0
			} else {
				keys.iter().position(|k| *k == config.eq_preset).unwrap_or(0)
			};
			match choose(index, keys.len() + manual) {
				Some(next) if next >= manual => {
					choose_preset(config, &keys[next - manual]);
					Applied::Saved
				}
				_ => Applied::Nothing,
			}
		}
		Id::EqBand(position) => {
			use crate::equalizer::{GAIN_STEP, MAX_GAIN};
			let gain = i64::from(config.eq_gains[position]);
			set(
				slide(
					gain,
					-i64::from(MAX_GAIN),
					i64::from(MAX_GAIN),
					i64::from(GAIN_STEP),
				),
				|v| {
					config.eq_gains[position] = i32::try_from(v).unwrap_or(0);
					// A band changed by hand: the gains are no preset's any more.
					config.eq_preset.clear();
					config.eq_enabled = true;
				},
			)
		}
		Id::UiSounds => set(toggle(config.ui_sounds), |v| config.ui_sounds = v),
		Id::MediaKeys => set(toggle(config.media_keys), |v| config.media_keys = v),
		Id::CheckUpdates => set(toggle(config.check_for_updates), |v| config.check_for_updates = v),
		Id::WrapLists => set(toggle(config.wrap_lists), |v| config.wrap_lists = v),
		Id::VerboseLog => restart(set(toggle(config.verbose_log), |v| config.verbose_log = v)),
		Id::VolumeStep => set(slide(i64::from(config.volume_step), 1, 25, 1), |v| {
			config.volume_step = u8::try_from(v).unwrap_or(5);
		}),
		Id::SingAlong => set(toggle(config.sing_along), |v| config.sing_along = v),
		Id::LyricsLead => set(slide(i64::from(config.lyrics_lead_ms), 0, 3000, 250), |v| {
			config.lyrics_lead_ms = u32::try_from(v).unwrap_or(1000);
		}),
		Id::SeekStep => set(slide(i64::from(config.seek_step_seconds), 5, 120, 5), |v| {
			config.seek_step_seconds = u32::try_from(v).unwrap_or(10);
		}),
		Id::SearchLimit => {
			let most = if config.has_own_client_id() {
				crate::config::DEV_MODE_SEARCH_LIMIT
			} else {
				50
			};
			set(
				slide(i64::from(config.effective_search_limit()), 5, i64::from(most), 5),
				|v| {
					config.search_limit = u32::try_from(v).unwrap_or(20);
				},
			)
		}
		Id::InitialVolume => {
			let index = INITIAL_VOLUMES
				.iter()
				.position(|v| *v == config.initial_volume)
				.unwrap_or(0);
			set(choose(index, INITIAL_VOLUMES.len()), |i| {
				config.initial_volume = INITIAL_VOLUMES[i];
			})
		}
		Id::TypingEcho => {
			let index = ECHO_MODES
				.iter()
				.position(|e| *e == config.typing_echo)
				.unwrap_or(0);
			set(choose(index, ECHO_MODES.len()), |i| {
				config.typing_echo = ECHO_MODES[i].into();
			})
		}
		Id::CacheSize => {
			let index = CACHE_SIZES
				.iter()
				.position(|c| *c == config.cache_size_mb)
				.unwrap_or(0);
			restart(set(choose(index, CACHE_SIZES.len()), |i| {
				config.cache_size_mb = CACHE_SIZES[i];
			}))
		}
		_ => Applied::Nothing,
	}
}

fn set<T>(value: Option<T>, apply: impl FnOnce(T)) -> Applied {
	match value {
		Some(value) => {
			apply(value);
			Applied::Saved
		}
		None => Applied::Nothing,
	}
}

fn restart(applied: Applied) -> Applied {
	if applied == Applied::Saved {
		Applied::Restart
	} else {
		applied
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn find(tabs: &[(&str, Vec<Setting>)], id: Id) -> Setting {
		tabs.iter()
			.flat_map(|(_, list)| list)
			.find(|s| s.id == id)
			.unwrap()
			.clone()
	}

	#[test]
	fn controls_read_their_kind_and_value() {
		let config = Config {
			api_key: "secret".into(),
			..Config::default()
		};
		let tabs = tabs(&config, false, "Soloist", None);
		assert_eq!(
			tabs.iter().map(|t| t.0).collect::<Vec<_>>(),
			[
				"Playback",
				"Equalizer",
				"Interface",
				"Soloist",
				"Account",
				"About"
			]
		);
		assert_eq!(
			find(&tabs, Id::UiSounds).words(),
			"Interface sounds, check box, checked"
		);
		assert_eq!(
			find(&tabs, Id::VolumeStep).words(),
			"Volume step, slider, 5 percent"
		);
		assert_eq!(
			find(&tabs, Id::InitialVolume).words(),
			"Starting volume: Last used, left and right arrows change it"
		);
		assert_eq!(find(&tabs, Id::ApiKey).words(), "Soloist API key, edit, set");
		assert_eq!(
			find(&tabs, Id::OwnClient).words(),
			"Own Client ID, optional, edit, blank"
		);
		assert_eq!(
			find(&tabs, Id::DeviceName).words(),
			"Device name, edit, Accessify"
		);
		assert_eq!(
			find(&tabs, Id::UpdateSoloist).words(),
			"Update Soloist now, button"
		);
		assert_eq!(find(&tabs, Id::Account).words(), "Not signed in to Spotify");
		assert!(tabs[4].1.iter().all(|s| s.id != Id::SignOut));
		assert!(
			self::tabs(&config, true, "Soloist", Some("9.0.0"))[4]
				.1
				.iter()
				.any(|s| s.id == Id::SignOut)
		);
	}

	#[test]
	fn changes_stay_in_range_and_say_what_they_need() {
		let mut config = Config::default();
		assert_eq!(change(&mut config, Id::VolumeStep, Act::Right), Applied::Saved);
		assert_eq!(config.volume_step, 6);
		assert_eq!(change(&mut config, Id::VolumeStep, Act::End), Applied::Saved);
		assert_eq!(change(&mut config, Id::VolumeStep, Act::Right), Applied::Nothing);
		assert_eq!(config.volume_step, 25);
		assert_eq!(change(&mut config, Id::UiSounds, Act::Left), Applied::Nothing);
		assert_eq!(change(&mut config, Id::UiSounds, Act::Press), Applied::Saved);
		assert!(!config.ui_sounds);
		assert_eq!(change(&mut config, Id::CacheSize, Act::Right), Applied::Restart);
		assert_eq!(config.cache_size_mb, 500);
		assert_eq!(
			change(&mut config, Id::InitialVolume, Act::Left),
			Applied::Nothing
		);
		assert_eq!(change(&mut config, Id::InitialVolume, Act::End), Applied::Saved);
		assert_eq!(config.initial_volume, Some(100));
		assert_eq!(change(&mut config, Id::TypingEcho, Act::Press), Applied::Saved);
		assert_eq!(config.typing_echo, "words");
		assert_eq!(change(&mut config, Id::VerboseLog, Act::Press), Applied::Restart);
		assert_eq!(change(&mut config, Id::SearchLimit, Act::Right), Applied::Saved);
		assert_eq!(config.search_limit, 25);
		assert_eq!(change(&mut config, Id::SeekStep, Act::Home), Applied::Saved);
		assert_eq!(config.seek_step_seconds, 5);
		assert_eq!(change(&mut config, Id::SignIn, Act::Press), Applied::Nothing);
	}
}
