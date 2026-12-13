//! What Soloist is doing, put together from its events, and how to say it.

use crate::model::{Item, Kind, duration};
use crate::soloist::{Entity, Event, Options, Position, QueueEntry, context_name};
use crate::strings as s;
use serde_json::Value;

/// What an event changed, so the app knows what to update and say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
	Track,
	Status,
	Volume,
	Options,
	Queue,
	/// The account or device changed; the text is what to say.
	Device(String),
	/// Soloist refused a command; the text is its reason.
	Refused(String),
	Nothing,
}

/// The state of playback as Soloist last reported it.
#[derive(Debug, Clone, Default)]
pub struct Playback {
	pub logged_in: bool,
	pub is_active: bool,
	pub device_name: String,
	/// `idle`, `playing`, `paused` or `buffering`.
	pub status: String,
	pub item: Option<Entity>,
	/// What is being played from (album, playlist...).
	pub context: Option<Value>,
	pub position: Option<Position>,
	pub volume: Option<f64>,
	pub options: Options,
	pub upcoming: Vec<QueueEntry>,
}

impl Playback {
	/// Take in an event and say what it changed.
	pub fn apply(&mut self, event: Event) -> Change {
		match event {
			Event::AuthState {
				logged_in,
				is_active,
				device_name,
			} => {
				let before = (self.logged_in, self.is_active);
				self.logged_in = logged_in;
				self.is_active = is_active;
				if !device_name.is_empty() {
					self.device_name = device_name;
				}
				if before == (logged_in, is_active) {
					Change::Nothing
				} else {
					Change::Device(self.device_text())
				}
			}
			Event::DeviceChanged {
				is_active,
				device_name,
			} => {
				let changed = self.is_active != is_active;
				self.is_active = is_active;
				if !device_name.is_empty() {
					self.device_name = device_name;
				}
				if changed {
					Change::Device(self.device_text())
				} else {
					Change::Nothing
				}
			}
			Event::PlaybackState(state) => {
				let new_track = state.item.as_ref().map(|i| &i.uri) != self.item.as_ref().map(|i| &i.uri);
				self.logged_in = true;
				self.status = state.status;
				self.item = state.item;
				self.context = state.context.or(self.context.take());
				self.position = state.position;
				self.volume = state.volume.or(self.volume);
				self.is_active = state.is_active;
				if let Some(options) = state.options {
					self.options = options;
				}
				if new_track { Change::Track } else { Change::Status }
			}
			Event::TrackChanged { item } => {
				let new_track = item.as_ref().map(|i| &i.uri) != self.item.as_ref().map(|i| &i.uri);
				self.item = item;
				if new_track { Change::Track } else { Change::Nothing }
			}
			Event::PlaybackChanged { status } => {
				self.status = status;
				Change::Status
			}
			Event::VolumeChanged { volume } => {
				self.volume = Some(volume);
				Change::Volume
			}
			Event::OptionsChanged { options } => {
				self.options = options;
				Change::Options
			}
			Event::PositionSync { position } => {
				self.position = Some(position);
				Change::Nothing
			}
			Event::QueueChanged { upcoming, .. } => {
				self.upcoming = upcoming;
				Change::Queue
			}
			Event::Error { message } => {
				// Soloist's own words for this ("command requires authentication") don't say what to do.
				if message.to_lowercase().contains("authenticat") {
					self.logged_in = false;
					Change::Refused(self.device_text())
				} else {
					Change::Refused(message)
				}
			}
			Event::ContextChanged { context } => {
				self.context = context;
				Change::Status
			}
			Event::CommandResult { .. } | Event::Unknown => Change::Nothing,
		}
	}

	/// What the device is: paired, active or not.
	pub fn device_text(&self) -> String {
		let name = if self.device_name.is_empty() {
			"Soloist"
		} else {
			&self.device_name
		};
		match (self.logged_in, self.is_active) {
			(false, _) => s::device_not_paired(name),
			(true, true) => s::device_active(name),
			(true, false) => s::device_inactive(name),
		}
	}

	/// The current item as "Song by Artist", or `None` when nothing is loaded.
	pub fn title(&self) -> Option<String> {
		let item = self.item.as_ref()?;
		Some(s::song_by(&item.name(), &item.creators()))
	}

	/// The position now, in milliseconds, kept within the item's length.
	pub fn position_ms(&self, now_ms: f64) -> u64 {
		let at = self.position.map_or(0, |p| p.at(now_ms));
		self.duration_ms().map_or(at, |length| at.min(length))
	}

	/// The current item's length in milliseconds.
	pub fn duration_ms(&self) -> Option<u64> {
		self.item.as_ref().and_then(Entity::duration_ms)
	}

	/// Where playback is: "1:23 of 3:21".
	pub fn position_text(&self, now_ms: f64) -> String {
		let at = duration(self.position_ms(now_ms));
		self.duration_ms()
			.map_or_else(|| at.clone(), |length| s::time_of(&at, &duration(length)))
	}

	/// What plays, where and from what: "Song by Artist, 1:23 of 3:21, from Playlist".
	pub fn now_line(&self, now_ms: f64) -> String {
		let Some(title) = self.title() else {
			return s::NOTHING_PLAYING.into();
		};
		let mut line = format!("{title}, {}", self.position_text(now_ms));
		if let Some(name) = self.context_name() {
			line.push_str(&s::from_context(&name));
		}
		if !self.is_playing() {
			line.push_str(&format!(", {}", self.status_word()));
		}
		line
	}

	/// The name of what is being played from.
	pub fn context_name(&self) -> Option<String> {
		self.context.as_ref().and_then(context_name)
	}

	/// The status as a word.
	pub fn status_word(&self) -> &'static str {
		match self.status.as_str() {
			"playing" => s::PLAYING,
			"paused" => s::PAUSED,
			"buffering" => s::BUFFERING,
			_ => s::STOPPED,
		}
	}

	pub fn is_playing(&self) -> bool {
		matches!(self.status.as_str(), "playing" | "buffering")
	}

	/// The volume in whole percent, or 0 when not known yet.
	pub fn volume_percent(&self) -> u8 {
		#[expect(
			clippy::cast_possible_truncation,
			clippy::cast_sign_loss,
			reason = "clamped to 0..=100"
		)]
		let percent = self.volume.unwrap_or(0.0).round().clamp(0.0, 100.0) as u8;
		percent
	}

	/// The queue as list items.
	pub fn queue_items(&self) -> Vec<Item> {
		self.upcoming
			.iter()
			.filter_map(|e| e.item.as_ref())
			.map(entity_item)
			.collect()
	}
}

/// The repeat modes in the order Left and Right go through them.
pub const REPEAT_MODES: [&str; 3] = ["off", "context", "track"];

/// The repeat mode `step` places after `mode` (negative goes back), wrapping around.
pub fn cycle_repeat(mode: &str, step: i32) -> &'static str {
	let index = REPEAT_MODES.iter().position(|m| *m == mode).unwrap_or(0);
	let count = i32::try_from(REPEAT_MODES.len()).unwrap_or(3);
	let next = (i32::try_from(index).unwrap_or(0) + step).rem_euclid(count);
	REPEAT_MODES[usize::try_from(next).unwrap_or(0)]
}

/// A repeat mode (`off`, `context`, `track`) as a word.
pub fn repeat_word(mode: &str) -> &'static str {
	match mode {
		"context" => s::REPEAT_ALL,
		"track" => s::REPEAT_ONE,
		_ => s::REPEAT_OFF,
	}
}

/// A Soloist entity as a list item, with its album and artists when Soloist names them.
pub fn entity_item(entity: &Entity) -> Item {
	let id = entity.uri.rsplit(':').next().unwrap_or_default().to_owned();
	let kind = Kind::from_type(&entity.entity_type).unwrap_or(Kind::Track);
	let link = |value: &Value| {
		let uri = value.get("uri").and_then(Value::as_str)?;
		Some(crate::model::Link {
			id: uri.rsplit(':').next().unwrap_or_default().to_owned(),
			uri: uri.to_owned(),
			name: value
				.pointer("/decorations/identity/name")
				.and_then(Value::as_str)
				.unwrap_or_default()
				.to_owned(),
		})
	};
	let parent = entity.decorations.pointer("/parent/entity");
	let album = parent
		.filter(|p| p.get("entity_type").and_then(Value::as_str) == Some("album"))
		.and_then(link);
	let artists: Vec<_> = entity
		.decorations
		.get("creators")
		.and_then(Value::as_array)
		.map_or_default(|list| {
			list.iter()
				.filter_map(|c| c.get("entity"))
				.filter(|e| e.get("entity_type").and_then(Value::as_str) == Some("artist"))
				.filter_map(link)
				.collect()
		});
	Item {
		kind,
		uri: entity.uri.clone(),
		id,
		name: entity.name(),
		by: entity.creators(),
		duration_ms: entity.duration_ms(),
		album: album.filter(|_| kind == Kind::Track),
		artist: artists.first().cloned(),
		artists,
		..Item::default()
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::soloist::PlaybackState;
	use serde_json::json;

	fn song(uri: &str, name: &str) -> Entity {
		Entity {
			uri: uri.into(),
			entity_type: "track".into(),
			decorations: json!({"identity": {"name": name}, "creators": [{"name": "Singer"}],
				"playback": {"duration_ms": 200_000}}),
		}
	}

	fn playing() -> Playback {
		let mut playback = Playback::default();
		playback.apply(Event::PlaybackState(PlaybackState {
			status: "playing".into(),
			item: Some(song("spotify:track:1", "Song")),
			position: Some(Position {
				position_ms: 60_000.0,
				timestamp_ms: 0.0,
				speed: 1.0,
			}),
			volume: Some(49.6),
			context: Some(json!({"decorations": {"identity": {"name": "Chill"}}})),
			is_active: true,
			options: Some(Options {
				shuffle: true,
				repeat: "context".into(),
			}),
		}));
		playback
	}

	#[test]
	fn the_now_line_says_song_position_and_context() {
		let mut playback = playing();
		assert_eq!(
			playback.now_line(1000.0),
			"Song by Singer, 1:01 of 3:20, from Chill"
		);
		assert_eq!(playback.volume_percent(), 50);
		playback.apply(Event::PlaybackChanged {
			status: "paused".into(),
		});
		assert_eq!(
			playback.now_line(1000.0),
			"Song by Singer, 1:01 of 3:20, from Chill, paused"
		);
		assert_eq!(playback.position_ms(1e12), 200_000);
	}

	#[test]
	fn not_paired_says_how_to_pair() {
		let playback = Playback {
			device_name: "Room".into(),
			..Playback::default()
		};
		assert!(playback.device_text().contains("choose \"Room\""));
		assert_eq!(playback.now_line(0.0), s::NOTHING_PLAYING);
	}

	#[test]
	fn events_say_what_changed() {
		let mut playback = playing();
		assert_eq!(
			playback.apply(Event::TrackChanged {
				item: Some(song("spotify:track:1", "Song"))
			}),
			Change::Nothing
		);
		assert_eq!(
			playback.apply(Event::TrackChanged {
				item: Some(song("spotify:track:2", "Two"))
			}),
			Change::Track
		);
		assert_eq!(
			playback.apply(Event::VolumeChanged { volume: 80.0 }),
			Change::Volume
		);
		assert_eq!(
			playback.apply(Event::OptionsChanged {
				options: Options {
					shuffle: false,
					repeat: "track".into()
				}
			}),
			Change::Options
		);
		assert_eq!(cycle_repeat(&playback.options.repeat, 1), "off");
		assert_eq!(
			playback.apply(Event::Error { message: "x".into() }),
			Change::Refused("x".into())
		);
		assert!(matches!(
			playback.apply(Event::DeviceChanged {
				is_active: false,
				device_name: "Room".into()
			}),
			Change::Device(_)
		));
		assert_eq!(
			playback.apply(Event::AuthState {
				logged_in: true,
				is_active: false,
				device_name: String::new()
			}),
			Change::Nothing
		);
		assert_eq!(
			playback.apply(Event::ContextChanged { context: None }),
			Change::Status
		);
		assert_eq!(playback.apply(Event::Unknown), Change::Nothing);
		assert_eq!(
			playback.apply(Event::QueueChanged {
				previous: vec![],
				upcoming: vec![QueueEntry {
					item: Some(song("spotify:track:3", "Three")),
					..QueueEntry::default()
				}],
			}),
			Change::Queue
		);
		assert_eq!(playback.queue_items()[0].name, "Three");
	}

	#[test]
	fn repeat_cycles_both_ways() {
		assert_eq!(cycle_repeat("off", 1), "context");
		assert_eq!(cycle_repeat("track", 1), "off");
		assert_eq!(cycle_repeat("off", -1), "track");
		assert_eq!(repeat_word("track"), s::REPEAT_ONE);
	}

	#[test]
	fn entities_become_list_items() {
		let item = entity_item(&song("spotify:track:abc", "Song"));
		assert_eq!(
			(item.id.as_str(), item.row().as_str()),
			("abc", "Song by Singer, 3:20")
		);
	}
}
