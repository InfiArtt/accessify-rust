//! Items from Spotify's Web API (songs, albums, playlists...) and how each reads as a row of a list.

use crate::strings as s;
use serde_json::Value;

/// What kind of thing an item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
	#[default]
	Track,
	Album,
	Artist,
	Playlist,
	Show,
	Episode,
	Audiobook,
	Chapter,
}

impl Kind {
	/// The kind of a Web API object's `type`.
	pub fn from_type(value: &str) -> Option<Self> {
		Some(match value {
			"track" => Self::Track,
			"album" => Self::Album,
			"artist" => Self::Artist,
			"playlist" => Self::Playlist,
			"show" => Self::Show,
			"episode" => Self::Episode,
			"audiobook" => Self::Audiobook,
			"chapter" => Self::Chapter,
			_ => return None,
		})
	}

	/// Whether it holds other items, so Enter opens it rather than plays it.
	pub fn opens(self) -> bool {
		matches!(
			self,
			Self::Album | Self::Artist | Self::Playlist | Self::Show | Self::Audiobook
		)
	}

	/// Whether Soloist's `add_to_queue` takes it (song URIs only).
	pub fn queueable(self) -> bool {
		self == Self::Track
	}

	/// The word in Spotify's links: `open.spotify.com/<word>/<id>`.
	pub fn link_word(self) -> &'static str {
		match self {
			Self::Track => "track",
			Self::Album => "album",
			Self::Artist => "artist",
			Self::Playlist => "playlist",
			Self::Show => "show",
			Self::Episode | Self::Chapter => "episode",
			Self::Audiobook => "audiobook",
		}
	}

	/// Whether Soloist's `play` takes its URI (track, album, playlist or episode).
	pub fn playable(self) -> bool {
		matches!(
			self,
			Self::Track | Self::Album | Self::Playlist | Self::Episode | Self::Chapter
		)
	}
}

/// Something an item belongs to or is by, that can be opened: its album, its first artist.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Link {
	pub id: String,
	pub uri: String,
	pub name: String,
}

impl Link {
	fn from_json(value: Option<&Value>) -> Option<Self> {
		let value = value?;
		let text = |key: &str| {
			value
				.get(key)
				.and_then(Value::as_str)
				.unwrap_or_default()
				.to_owned()
		};
		let link = Self {
			id: text("id"),
			uri: text("uri"),
			name: text("name"),
		};
		(!link.id.is_empty()).then_some(link)
	}
}

/// One item of a list.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Item {
	pub kind: Kind,
	pub uri: String,
	pub id: String,
	pub name: String,
	/// Who made it: artists, the playlist's owner, the show's publisher.
	pub by: String,
	pub duration_ms: Option<u64>,
	/// The year of an album, the number of songs of a playlist.
	pub extra: String,
	/// The album a song is on.
	pub album: Option<Link>,
	/// The first artist of a song or album.
	pub artist: Option<Link>,
	/// Every artist of a song or album.
	pub artists: Vec<Link>,
	/// Who owns a playlist (their user id), whether it is public, and its description.
	pub owner_id: String,
	pub public: Option<bool>,
	pub description: String,
	/// Why Spotify won't play it for this account ("it has to be bought"), when it says so.
	pub unplayable: Option<String>,
}

impl Item {
	/// Read a Web API object, or `None` for nulls (removed songs) and unknown types.
	pub fn from_json(value: &Value) -> Option<Self> {
		let kind = Kind::from_type(value.get("type")?.as_str()?)?;
		let text = |key: &str| {
			value
				.get(key)
				.and_then(Value::as_str)
				.unwrap_or_default()
				.to_owned()
		};
		let at = |path: &str| {
			value
				.pointer(path)
				.and_then(Value::as_str)
				.unwrap_or_default()
				.to_owned()
		};
		let artists = value.get("artists").and_then(Value::as_array);
		let names = artists.map_or_default(|list| {
			list.iter()
				.filter_map(|a| a.get("name").and_then(Value::as_str))
				.collect::<Vec<_>>()
				.join(", ")
		});
		let by = match kind {
			Kind::Track | Kind::Album => names,
			Kind::Playlist => at("/owner/display_name"),
			Kind::Show | Kind::Audiobook => text("publisher"),
			Kind::Episode => at("/show/name"),
			Kind::Artist | Kind::Chapter => String::new(),
		};
		let extra = match kind {
			Kind::Album => text("release_date").chars().take(4).collect(),
			Kind::Playlist => value
				.pointer("/items/total")
				.or_else(|| value.pointer("/tracks/total"))
				.and_then(Value::as_u64)
				.map_or_default(s::songs_count),
			_ => String::new(),
		};
		Some(Self {
			kind,
			uri: text("uri"),
			id: text("id"),
			name: text("name"),
			by,
			duration_ms: value.get("duration_ms").and_then(Value::as_u64),
			extra,
			album: if kind == Kind::Track {
				Link::from_json(value.get("album"))
			} else {
				None
			},
			artist: Link::from_json(artists.and_then(|list| list.first())),
			artists: artists
				.map_or_default(|list| list.iter().filter_map(|a| Link::from_json(Some(a))).collect()),
			owner_id: at("/owner/id"),
			public: value.get("public").and_then(Value::as_bool),
			description: text("description"),
			// Spotify says whether it plays only when asked for a market.
			unplayable: (value.get("is_playable").and_then(Value::as_bool) == Some(false))
				.then(|| s::unplayable(value.pointer("/restrictions/reason").and_then(Value::as_str))),
		})
	}

	/// Its page on Spotify's website, which opens in the app or the browser.
	pub fn link(&self) -> String {
		let id = self.uri.rsplit(':').next().unwrap_or(&self.id);
		format!("https://open.spotify.com/{}/{id}", self.kind.link_word())
	}

	/// How the item reads in a list: "Song by Artist, 3:21", "Album by Artist, album, 2020"...
	pub fn row(&self) -> String {
		let length = self.duration_ms.map(duration);
		let mut parts = Vec::new();
		match self.kind {
			Kind::Track => parts.push(s::song_by(&self.name, &self.by)),
			Kind::Album => {
				parts.push(s::song_by(&self.name, &self.by));
				parts.push(s::KIND_ALBUM.into());
			}
			Kind::Episode => {
				parts.push(self.name.clone());
				if !self.by.is_empty() {
					parts.push(self.by.clone());
				}
			}
			Kind::Artist | Kind::Chapter | Kind::Playlist | Kind::Show | Kind::Audiobook => {
				parts.push(self.name.clone());
			}
		}
		match self.kind {
			Kind::Artist => parts.push(s::KIND_ARTIST.into()),
			Kind::Playlist => parts.push(s::kind_by(s::KIND_PLAYLIST, &self.by)),
			Kind::Show => parts.push(s::kind_by(s::KIND_PODCAST, &self.by)),
			Kind::Audiobook => parts.push(s::kind_by(s::KIND_AUDIOBOOK, &self.by)),
			_ => {}
		}
		if !self.extra.is_empty() {
			parts.push(self.extra.clone());
		}
		parts.extend(self.unplayable.clone());
		parts.extend(length);
		parts.join(", ")
	}
}

/// A length as "3:21" or "1:02:03".
pub fn duration(ms: u64) -> String {
	let seconds = ms / 1000;
	let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
	if hours > 0 {
		format!("{hours}:{minutes:02}:{seconds:02}")
	} else {
		format!("{minutes}:{seconds:02}")
	}
}

/// One page of a list, and the offset of the next page if there is one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Page {
	pub items: Vec<Item>,
	pub next_offset: Option<u32>,
}

impl Page {
	/// Read a Web API paging object (`items`, `offset`, `total`, `next`).
	///
	/// Entries may be the items themselves, or hold them in `track`, `item`, `album` or `show`
	/// (saved songs, playlist entries, saved albums and podcasts); entries that hold nothing are skipped.
	pub fn from_json(paging: &Value) -> Self {
		let entries = paging
			.get("items")
			.and_then(Value::as_array)
			.map_or_default(Vec::as_slice);
		let items = entries
			.iter()
			.filter_map(|entry| {
				let inner = ["item", "track", "album", "show", "audiobook", "episode"]
					.iter()
					.find_map(|key| {
						entry
							.get(*key)
							.filter(|v| v.is_object() && v.get("type").is_some())
					});
				Item::from_json(inner.unwrap_or(entry))
			})
			.collect();
		let has_next = paging.get("next").is_some_and(|next| !next.is_null());
		let offset = paging.get("offset").and_then(Value::as_u64).unwrap_or(0);
		let next_offset = has_next.then(|| u32::try_from(offset + entries.len() as u64).unwrap_or(u32::MAX));
		Self { items, next_offset }
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use serde_json::json;

	fn track() -> Value {
		json!({"type": "track", "uri": "spotify:track:1", "id": "1", "name": "Song",
			"artists": [{"name": "A", "id": "a1", "uri": "spotify:artist:a1"}, {"name": "B"}],
			"album": {"id": "al", "uri": "spotify:album:al", "name": "Record"}, "duration_ms": 201_000})
	}

	fn row(value: &Value) -> String {
		Item::from_json(value).unwrap().row()
	}

	#[test]
	fn rows_read_the_same_way_for_every_kind() {
		assert_eq!(row(&track()), "Song by A, B, 3:21");
		assert_eq!(
			row(
				&json!({"type": "album", "name": "Record", "artists": [{"name": "A"}], "release_date": "2020-05-01"})
			),
			"Record by A, album, 2020"
		);
		assert_eq!(
			row(
				&json!({"type": "playlist", "name": "Mix", "owner": {"display_name": "Rafli"}, "items": {"total": 12}})
			),
			"Mix, playlist by Rafli, 12 songs"
		);
		assert_eq!(
			row(&json!({"type": "playlist", "name": "Old", "owner": {}, "tracks": {"total": 1}})),
			"Old, playlist, 1 song"
		);
		assert_eq!(row(&json!({"type": "artist", "name": "A"})), "A, artist");
		assert_eq!(
			row(
				&json!({"type": "episode", "name": "Ep 1", "show": {"name": "Show"}, "duration_ms": 3_723_000})
			),
			"Ep 1, Show, 1:02:03"
		);
		assert_eq!(
			row(&json!({"type": "show", "name": "Show", "publisher": "Studio"})),
			"Show, podcast by Studio"
		);
		assert_eq!(
			row(&json!({"type": "audiobook", "name": "Book", "publisher": "P"})),
			"Book, audiobook by P"
		);
		assert_eq!(row(&json!({"type": "chapter", "name": "One"})), "One");
	}

	#[test]
	fn what_spotify_wont_play_says_why() {
		let bought = json!({"type": "chapter", "name": "One", "is_playable": false,
			"restrictions": {"reason": "payment_required"}, "duration_ms": 60_000});
		assert_eq!(
			row(&bought),
			"One, not playable: it has to be bought on Spotify, 1:00"
		);
		let mut song = track();
		song["is_playable"] = json!(false);
		song["restrictions"] = json!({"reason": "market"});
		assert_eq!(
			row(&song),
			"Song by A, B, not playable: not available in your country, 3:21"
		);
		for (reason, words) in [
			(json!("product"), "not playable with your subscription"),
			(json!("explicit"), "not playable: explicit content is turned off"),
			(json!(null), "not playable"),
		] {
			song["restrictions"] = json!({"reason": reason});
			assert_eq!(Item::from_json(&song).unwrap().unplayable.as_deref(), Some(words));
		}
		song["is_playable"] = json!(true);
		assert_eq!(Item::from_json(&song).unwrap().unplayable, None);
	}

	#[test]
	fn songs_know_their_album_and_artist() {
		let item = Item::from_json(&track()).unwrap();
		assert_eq!(item.album.unwrap().name, "Record");
		assert_eq!(item.artist.unwrap().uri, "spotify:artist:a1");
	}

	#[test]
	fn unknown_and_empty_objects_are_skipped() {
		assert_eq!(Item::from_json(&json!({"type": "something"})), None);
		assert_eq!(Item::from_json(&Value::Null), None);
	}

	#[test]
	fn pages_unwrap_entries_and_find_the_next_offset() {
		let album = json!({"type": "album", "name": "Saved", "artists": []});
		let page = Page::from_json(&json!({
			"items": [{"item": track()}, {"track": track()}, {"track": null}, track(), {"album": album, "added_at": "x"}],
			"offset": 50, "next": "https://api.spotify.com/..."
		}));
		assert_eq!(page.items.len(), 4);
		assert_eq!(page.items[3].kind, Kind::Album);
		assert_eq!(page.next_offset, Some(55));
		assert_eq!(
			Page::from_json(&json!({"items": [track()], "next": null})).next_offset,
			None
		);
		assert_eq!(Page::from_json(&json!({})), Page::default());
	}

	#[test]
	fn kinds_say_what_enter_does() {
		assert!(Kind::Playlist.opens() && !Kind::Track.opens());
		assert!(Kind::Track.queueable() && !Kind::Episode.queueable());
		assert!(Kind::Episode.playable() && !Kind::Artist.playable());
	}

	#[test]
	fn durations_are_minutes_or_hours() {
		assert_eq!(duration(59_999), "0:59");
		assert_eq!(duration(3_600_000), "1:00:00");
	}
}
