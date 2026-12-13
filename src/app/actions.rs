//! What can be done with an item beyond playing it: saving, following, playlists, links, song info,
//! lyrics, the sleep timer and the account's devices. Each asks the Web API through `Effect::Web` and
//! carries on in `web_done` when the answer arrives, with what to do next in a [`Then`].

use super::{App, MenuAction, Row, View};
use crate::effect::{Effect, Sound, Source, WebCall};
use crate::lyrics::{Lyrics, Query};
use crate::model::{Item, Kind, Link, duration};
use crate::soloist::command;
use crate::strings as s;
use serde_json::{Value, json};

/// The most songs one request may add to or remove from a playlist (a Web API limit).
const PLAYLIST_BATCH: usize = 100;
/// The most songs Play from here hands to Spotify at once.
const PLAY_LIST_MOST: usize = 100;
/// The minutes the sleep timer offers.
const SLEEP_MINUTES: [u32; 8] = [10, 15, 20, 30, 45, 60, 90, 120];
/// Spotify's DJ talks with clips that have no URI of their own.
const DJ_CLIP: &str = "spotify:media:";

/// Songs on their way to a playlist: some songs, or a whole album.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adding {
	/// What to say they are: the song's or album's name.
	pub name: String,
	pub uris: Vec<String>,
	/// An album whose songs are still to be fetched.
	pub album: Option<String>,
}

impl Adding {
	fn item(item: &Item) -> Self {
		Self {
			name: item.name.clone(),
			uris: if item.kind == Kind::Album {
				Vec::new()
			} else {
				vec![item.uri.clone()]
			},
			album: (item.kind == Kind::Album).then(|| item.id.clone()),
		}
	}
}

/// What to do with the Web API's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Then {
	/// The signed-in user: keep their id, to know which playlists are theirs.
	Me,
	/// Whether the item is saved (or followed); flip it.
	Toggle(Item),
	/// Saved, removed, followed or unfollowed.
	Toggled { name: String, saved: bool, kind: Kind },
	/// Done: say this, and load the view again (the playlists after one was deleted).
	SaidAndReload(String),
	/// The user's playlists, to choose one to add to.
	PlaylistsFor(Adding),
	/// An album's songs, to add to a playlist.
	AlbumSongs { playlist: Link, adding: Adding },
	/// The playlist's songs, to add only the new ones.
	CheckThenAdd { playlist: Link, adding: Adding },
	/// Songs were added; `last` for the final batch.
	Added {
		playlist: String,
		count: usize,
		last: bool,
	},
	/// A new playlist; then add these to it.
	Created(Option<Adding>),
	/// A song was moved or removed; on failure, load the playlist again.
	Rearranged,
	/// The playlist's songs, to find the copies.
	Duplicates(Item),
	/// Song info, built up request by request.
	Info {
		item: Item,
		step: InfoStep,
		lines: Vec<String>,
	},
	/// The account's devices.
	Devices,
}

/// Where song info has got to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InfoStep {
	Track,
	Album,
	Artist,
	Episode,
}

/// Something to confirm first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pending {
	DeletePlaylist(Item),
	Clear(Item),
	RemoveCopies {
		playlist: Item,
		copies: Vec<(String, usize)>,
	},
	AddAgain {
		playlist: Link,
		adding: Adding,
	},
}

/// A song taken out of a playlist, to put back with Control+Z.
#[derive(Debug, Clone)]
pub struct Removed {
	pub playlist_id: String,
	pub item: Item,
	pub position: usize,
}

/// When the sleep timer stops playback.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Sleep {
	/// At this time, in milliseconds since 1970.
	At(f64),
	/// When the song or episode playing now ends.
	EndOfItem,
}

impl App {
	// --- The item menu ----------------------------------------------------------------------

	/// The actions of an item, wherever it is: in a list or playing.
	#[expect(
		clippy::too_many_lines,
		reason = "the actions in their fixed order read best together"
	)]
	pub(super) fn item_actions(&self, item: &Item, in_list: bool) -> Vec<(String, MenuAction)> {
		let mut entries: Vec<(String, MenuAction)> = Vec::new();
		let dj = item.uri.starts_with(DJ_CLIP);
		if in_list {
			if item.kind.opens() {
				entries.push((s::MENU_OPEN.into(), MenuAction::Open(item.clone())));
			}
			if item.kind.playable() {
				entries.push((s::MENU_PLAY.into(), MenuAction::Play(item.clone())));
			}
			if item.kind.queueable() {
				entries.push((s::MENU_QUEUE.into(), MenuAction::Queue(item.clone())));
			}
		}
		if dj {
			return entries;
		}
		if matches!(item.kind, Kind::Track | Kind::Episode) {
			entries.push((s::MENU_INFO.into(), MenuAction::Info(item.clone())));
		}
		if item.kind == Kind::Track {
			entries.push((s::MENU_LYRICS.into(), MenuAction::Lyrics(item.clone())));
		}
		if self.signed_in {
			if let Some(word) = self.toggle_word(item) {
				entries.push((word.into(), MenuAction::Toggle(item.clone())));
			}
			if matches!(item.kind, Kind::Track | Kind::Episode) {
				entries.push((
					s::MENU_ADD_TO_PLAYLIST.into(),
					MenuAction::AddTo(Adding::item(item)),
				));
			}
			if item.kind == Kind::Album {
				entries.push((s::MENU_ADD_ALBUM.into(), MenuAction::AddTo(Adding::item(item))));
			}
			if in_list && self.own_playlist_view().is_some() && item.kind != Kind::Playlist {
				entries.push((
					s::MENU_REMOVE_FROM_PLAYLIST.into(),
					MenuAction::RemoveFromPlaylist,
				));
			}
			if item.kind == Kind::Playlist && self.is_mine(item) {
				entries.push((
					s::MENU_EDIT_PLAYLIST.into(),
					MenuAction::EditPlaylist(item.clone()),
				));
				entries.push((
					s::MENU_REMOVE_DUPLICATES.into(),
					MenuAction::Duplicates(item.clone()),
				));
				entries.push((
					s::MENU_CLEAR_PLAYLIST.into(),
					MenuAction::Confirm(Pending::Clear(item.clone())),
				));
				entries.push((
					s::MENU_DELETE_PLAYLIST.into(),
					MenuAction::Confirm(Pending::DeletePlaylist(item.clone())),
				));
			}
		}
		if let Some(album) = item.album.clone() {
			entries.push((
				format!("{}: {}", s::MENU_ALBUM, album.name),
				MenuAction::Album(album),
			));
		}
		if item.kind != Kind::Artist {
			let artists = if item.artists.is_empty() {
				item.artist.iter().cloned().collect()
			} else {
				item.artists.clone()
			};
			for artist in artists {
				entries.push((
					format!("{}: {}", s::MENU_ARTIST, artist.name),
					MenuAction::Artist(artist),
				));
			}
		}
		if self.signed_in && item.kind == Kind::Track {
			for artist in item.artists.iter().chain(item.artist.iter()).take(1) {
				let follow = Item {
					kind: Kind::Artist,
					uri: artist.uri.clone(),
					id: artist.id.clone(),
					name: artist.name.clone(),
					..Item::default()
				};
				entries.push((s::follow_artist(&artist.name), MenuAction::Toggle(follow)));
			}
		}
		if item.kind == Kind::Artist {
			entries.push((
				s::MENU_TOP_SONGS.into(),
				MenuAction::Top {
					title: s::top_songs_of(&item.name),
					path: format!("artists/{}/top-tracks", item.id),
				},
			));
		}
		if !item.uri.is_empty() {
			entries.push((s::MENU_COPY_LINK.into(), MenuAction::CopyLink(item.clone())));
		}
		entries
	}

	/// What saving or following the item is called, or `None` for the user's own playlists.
	fn toggle_word(&self, item: &Item) -> Option<&'static str> {
		Some(match item.kind {
			Kind::Track => s::MENU_LIKE,
			Kind::Playlist if self.is_mine(item) => return None,
			Kind::Artist | Kind::Playlist => s::MENU_FOLLOW,
			Kind::Chapter => return None,
			_ => s::MENU_SAVE,
		})
	}

	fn is_mine(&self, playlist: &Item) -> bool {
		self.my_id.as_deref().is_some_and(|me| me == playlist.owner_id)
	}

	/// The playlist the main view shows, when it is the user's own.
	pub(super) fn own_playlist_view(&self) -> Option<&Item> {
		self.top()
			.opened
			.as_ref()
			.filter(|p| p.kind == Kind::Playlist && self.is_mine(p))
	}

	pub(super) fn show_item_menu(&mut self) {
		let Some(item) = self.top().current_item().cloned() else {
			self.out.sound(Sound::Edge);
			return;
		};
		let entries = self.item_actions(&item, true);
		self.open_menu(s::MENU_ACTIONS, entries);
	}

	/// The actions of what plays now, from the now playing bar or a shortcut.
	pub(super) fn show_playing_menu(&mut self) {
		let Some(item) = self.playing_item() else {
			return;
		};
		let entries = self.item_actions(&item, false);
		self.open_menu(&item.name, entries);
	}

	/// What plays now, or `None` after saying nothing does.
	pub(super) fn playing_item(&mut self) -> Option<Item> {
		let item = self
			.playback
			.item
			.as_ref()
			.filter(|e| !e.uri.is_empty())
			.map(crate::playback::entity_item);
		if item.is_none() {
			self.out.sound(Sound::Edge);
			self.out.say_now(s::NOTHING_PLAYING);
		}
		item
	}

	/// Carry out one of the actions above; true when it was one of them.
	pub(super) fn item_action(&mut self, action: MenuAction) -> bool {
		match action {
			MenuAction::Toggle(item) => self.toggle(&item),
			MenuAction::AddTo(adding) => self.choose_playlist(adding),
			MenuAction::AddToPlaylist { playlist, adding } => self.add_to(playlist, adding),
			MenuAction::NewPlaylist(adding) => self.open_playlist_form(None, adding),
			MenuAction::EditPlaylist(item) => self.open_playlist_form(Some(item), None),
			MenuAction::RemoveFromPlaylist => self.remove_current(),
			MenuAction::Duplicates(item) => {
				self.out.say_now(s::LOOKING_FOR_COPIES);
				self.out.push(Effect::WebAll {
					path: format!("playlists/{}/items", item.id),
					then: Then::Duplicates(item),
				});
			}
			MenuAction::Confirm(pending) => self.confirm(pending),
			MenuAction::Confirmed(pending) => self.do_pending(pending),
			MenuAction::CopyLink(item) => {
				self.out.push(Effect::SetClipboard(item.link()));
				self.out.say_now(s::LINK_COPIED);
			}
			MenuAction::Info(item) => self.song_info(item),
			MenuAction::Lyrics(item) => self.open_lyrics(&item),
			MenuAction::Seek(at) => self.seek_to(at),
			MenuAction::SingAlong => self.toggle_sing_along(),
			MenuAction::Sleep(sleep) => self.set_sleep(sleep),
			MenuAction::SleepOff => {
				self.sleep = None;
				self.out.say_now(s::SLEEP_OFF);
			}
			MenuAction::Device(id) => {
				self.out.push(Effect::Transfer(id));
				self.out.say_now(s::MOVING_PLAYBACK);
			}
			MenuAction::Top { title, path } => self.open_plays_through(&title, &path),
			_ => return false,
		}
		true
	}

	// --- Save, follow, link -----------------------------------------------------------------

	fn toggle(&mut self, item: &Item) {
		self.out.push(Effect::Web {
			call: WebCall::get("me/library/contains").query("uris", item.uri.clone()),
			then: Then::Toggle(item.clone()),
		});
	}

	/// Like what plays now, or unlike it.
	pub(super) fn like_playing(&mut self) {
		if let Some(item) = self.playing_item().filter(|i| self.can_act(i)) {
			self.toggle(&item);
		}
	}

	/// Follow the first artist of what plays now, or unfollow them.
	pub(super) fn follow_playing(&mut self) {
		let Some(item) = self.playing_item().filter(|i| self.can_act(i)) else {
			return;
		};
		let Some(artist) = item.artists.first() else {
			self.out.say_now(s::NO_ARTIST);
			return;
		};
		let follow = Item {
			kind: Kind::Artist,
			uri: artist.uri.clone(),
			id: artist.id.clone(),
			name: artist.name.clone(),
			..Item::default()
		};
		self.toggle(&follow);
	}

	pub(super) fn add_playing(&mut self) {
		if let Some(item) = self.playing_item().filter(|i| self.can_act(i)) {
			self.choose_playlist(Adding::item(&item));
		}
	}

	pub(super) fn copy_playing_link(&mut self) {
		if let Some(item) = self.playing_item().filter(|i| !i.uri.starts_with(DJ_CLIP)) {
			self.out.push(Effect::SetClipboard(item.link()));
			self.out.say_now(s::LINK_COPIED);
		}
	}

	/// Whether the Web API can act on the item: signed in, and not DJ talking.
	fn can_act(&mut self, item: &Item) -> bool {
		if item.uri.starts_with(DJ_CLIP) {
			self.out.say_now(s::DJ_TALKING);
			return false;
		}
		if !self.signed_in {
			self.out.sound(Sound::Error);
			self.out.say_now(s::NOT_SIGNED_IN);
			return false;
		}
		true
	}

	// --- Playlists --------------------------------------------------------------------------

	fn choose_playlist(&mut self, adding: Adding) {
		self.out.say_now(s::LOADING);
		self.out.push(Effect::WebAll {
			path: "me/playlists".into(),
			then: Then::PlaylistsFor(adding),
		});
	}

	fn add_to(&mut self, playlist: Link, adding: Adding) {
		if let Some(album) = adding.album.clone() {
			self.out.push(Effect::WebAll {
				path: format!("albums/{album}/tracks"),
				then: Then::AlbumSongs { playlist, adding },
			});
		} else {
			self.out.push(Effect::WebAll {
				path: format!("playlists/{}/items", playlist.id),
				then: Then::CheckThenAdd { playlist, adding },
			});
		}
	}

	/// Send songs to a playlist, a hundred at a time.
	fn send_songs(&mut self, playlist: &Link, uris: &[String]) {
		let batches = uris.chunks(PLAYLIST_BATCH).count();
		for (index, batch) in uris.chunks(PLAYLIST_BATCH).enumerate() {
			self.out.push(Effect::Web {
				call: WebCall::new("POST", format!("playlists/{}/items", playlist.id))
					.body(json!({ "uris": batch })),
				then: Then::Added {
					playlist: playlist.name.clone(),
					count: uris.len(),
					last: index + 1 == batches,
				},
			});
		}
	}

	fn confirm(&mut self, pending: Pending) {
		let question = match &pending {
			Pending::DeletePlaylist(p) if self.is_mine(p) => s::confirm_delete(&p.name),
			Pending::DeletePlaylist(p) => s::confirm_unfollow(&p.name),
			Pending::Clear(p) => s::confirm_clear(&p.name),
			Pending::RemoveCopies { playlist, copies } => s::confirm_copies(copies.len(), &playlist.name),
			Pending::AddAgain { playlist, adding } => s::already_in(&adding.name, &playlist.name),
		};
		let yes = match &pending {
			Pending::AddAgain { .. } => s::ADD_AGAIN,
			_ => s::YES,
		};
		let entries = vec![
			(yes.to_owned(), MenuAction::Confirmed(pending)),
			(s::CANCEL.to_owned(), MenuAction::Close),
		];
		self.open_menu(&question, entries);
	}

	fn do_pending(&mut self, pending: Pending) {
		match pending {
			Pending::DeletePlaylist(playlist) => {
				let mine = self.is_mine(&playlist);
				self.out.push(Effect::Web {
					call: WebCall::new("DELETE", "me/library").query("uris", playlist.uri.clone()),
					then: Then::SaidAndReload(if mine {
						s::playlist_deleted(&playlist.name)
					} else {
						s::unfollowed(&playlist.name)
					}),
				});
			}
			Pending::Clear(playlist) => self.out.push(Effect::Web {
				call: WebCall::new("PUT", format!("playlists/{}/items", playlist.id))
					.body(json!({"uris": []})),
				then: Then::SaidAndReload(s::playlist_cleared(&playlist.name)),
			}),
			Pending::RemoveCopies { playlist, mut copies } => {
				// Highest positions first, so each removal leaves the positions still to go alone.
				copies.sort_by_key(|(_, at)| std::cmp::Reverse(*at));
				let count = copies.len();
				let batches = copies.chunks(PLAYLIST_BATCH).count();
				for (index, batch) in copies.chunks(PLAYLIST_BATCH).enumerate() {
					let items: Vec<Value> = batch
						.iter()
						.map(|(uri, at)| json!({"uri": uri, "positions": [at]}))
						.collect();
					self.out.push(Effect::Web {
						call: WebCall::new("DELETE", format!("playlists/{}/items", playlist.id))
							.body(json!({ "items": items })),
						then: if index + 1 == batches {
							Then::SaidAndReload(s::copies_removed(count, &playlist.name))
						} else {
							Then::Rearranged
						},
					});
				}
			}
			Pending::AddAgain { playlist, adding } => self.send_songs(&playlist, &adding.uris),
		}
	}

	/// Alt with Up, Down, Home or End moves the song in the user's own playlist. True when handled.
	pub(super) fn move_key(&mut self, name: &str) -> bool {
		let Some(playlist) = self.own_playlist_view().cloned() else {
			return false;
		};
		let view = self.top();
		let Some(Row::Item(from)) = view.list.current().and_then(|r| view.rows.get(r).copied()) else {
			return false;
		};
		let last = view.items.len() - 1;
		if view.next.is_some() && matches!(name, "end") {
			// The end of the playlist isn't loaded yet.
			self.out.sound(Sound::Edge);
			self.out.say_now(s::LOAD_ALL_FIRST);
			return true;
		}
		let to = match name {
			"up" => from.checked_sub(1),
			"down" => (from < last).then_some(from + 1),
			"home" => (from > 0).then_some(0),
			"end" => (from < last).then_some(last),
			_ => return false,
		};
		let Some(to) = to else {
			self.out.sound(Sound::Edge);
			self.out.say_now(s::CANT_MOVE);
			return true;
		};
		// Spotify inserts before a position: moving down means before the one after the target.
		let insert_before = if to > from { to + 1 } else { to };
		self.out.push(Effect::Web {
			call: WebCall::new("PUT", format!("playlists/{}/items", playlist.id))
				.body(json!({"range_start": from, "insert_before": insert_before})),
			then: Then::Rearranged,
		});
		let view = self.top_mut();
		let item = view.items.remove(from);
		view.items.insert(to, item);
		view.rebuild();
		let row = view.rows.iter().position(|r| *r == Row::Item(to)).unwrap_or(0);
		view.list.select(row);
		let words = view.list.describe();
		self.out.sound(Sound::Move);
		self.out.say_now(words);
		true
	}

	/// Delete in the user's own playlist takes the song out; Control+Z puts it back.
	pub(super) fn remove_current(&mut self) {
		let Some(playlist) = self.own_playlist_view().cloned() else {
			return;
		};
		let view = self.top();
		let Some(Row::Item(at)) = view.list.current().and_then(|r| view.rows.get(r).copied()) else {
			return;
		};
		let item = view.items[at].clone();
		self.out.push(Effect::Web {
			call: WebCall::new("DELETE", format!("playlists/{}/items", playlist.id))
				.body(json!({"items": [{"uri": item.uri, "positions": [at]}]})),
			then: Then::Rearranged,
		});
		let view = self.top_mut();
		view.items.remove(at);
		if view.items.is_empty() {
			view.message = Some(s::EMPTY.into());
		}
		view.rebuild();
		let row = view
			.rows
			.iter()
			.position(|r| *r == Row::Item(at.min(view.items.len().saturating_sub(1))))
			.unwrap_or(0);
		view.list.select(row);
		let rest = view.list.describe();
		self.out.sound(Sound::Close);
		self.out.say_now(format!("{}. {rest}", s::removed(&item.name)));
		self.undo = Some(Removed {
			playlist_id: playlist.id,
			item,
			position: at,
		});
	}

	/// Put back the song taken out last.
	pub(super) fn undo_remove(&mut self) {
		let Some(removed) = self.undo.take() else {
			self.out.sound(Sound::Edge);
			self.out.say_now(s::NOTHING_TO_UNDO);
			return;
		};
		self.out.push(Effect::Web {
			call: WebCall::new("POST", format!("playlists/{}/items", removed.playlist_id))
				.body(json!({"uris": [removed.item.uri], "position": removed.position})),
			then: Then::Rearranged,
		});
		let in_view = self
			.top()
			.opened
			.as_ref()
			.is_some_and(|p| p.id == removed.playlist_id);
		if in_view {
			let view = self.top_mut();
			let at = removed.position.min(view.items.len());
			view.items.insert(at, removed.item.clone());
			view.message = None;
			view.rebuild();
			let row = view.rows.iter().position(|r| *r == Row::Item(at)).unwrap_or(0);
			view.list.select(row);
		}
		self.out.sound(Sound::Enter);
		self.out.say_now(s::put_back(&removed.item.name));
	}

	// --- The Web API's answers ----------------------------------------------------------------

	#[expect(
		clippy::too_many_lines,
		reason = "one match over every answer reads best whole"
	)]
	pub(super) fn web_done(&mut self, then: Then, result: Result<Value, String>) {
		let reply = match result {
			Ok(reply) => reply,
			Err(reason) => {
				match then {
					Then::Me => {}
					Then::Info { item, lines, .. } if !lines.is_empty() => self.show_info(&item, lines),
					Then::Rearranged => {
						self.out.sound(Sound::Error);
						self.out.say(s::failed(&reason));
						// What the list shows may no longer be what Spotify has.
						self.load(false);
					}
					_ => {
						self.out.sound(Sound::Error);
						self.out.say(s::failed(&reason));
					}
				}
				return;
			}
		};
		match then {
			Then::Me => self.my_id = reply["id"].as_str().map(str::to_owned),
			Then::Toggle(item) => {
				let saved = reply.get(0).and_then(Value::as_bool).unwrap_or(false);
				let method = if saved { "DELETE" } else { "PUT" };
				self.out.push(Effect::Web {
					call: WebCall::new(method, "me/library").query("uris", item.uri.clone()),
					then: Then::Toggled {
						name: item.name.clone(),
						saved: !saved,
						kind: item.kind,
					},
				});
			}
			Then::Toggled { name, saved, kind } => {
				self.out.sound(Sound::Enter);
				self.out.say_now(s::toggled(&name, saved, kind));
			}
			Then::SaidAndReload(text) => {
				self.out.sound(Sound::Enter);
				self.out.say_now(text);
				if self.top().source.is_some() && !self.top().is_search {
					self.load(false);
				}
			}
			Then::PlaylistsFor(adding) => {
				let mut entries = vec![(
					s::NEW_PLAYLIST.to_owned(),
					MenuAction::NewPlaylist(Some(adding.clone())),
				)];
				for playlist in reply.as_array().into_iter().flatten().filter_map(Item::from_json) {
					if self.is_mine(&playlist) {
						let link = Link {
							id: playlist.id.clone(),
							uri: playlist.uri.clone(),
							name: playlist.name.clone(),
						};
						entries.push((
							playlist.name.clone(),
							MenuAction::AddToPlaylist {
								playlist: link,
								adding: adding.clone(),
							},
						));
					}
				}
				self.open_menu(&s::add_to_which(&adding.name), entries);
			}
			Then::AlbumSongs { playlist, mut adding } => {
				adding.uris = entries_uris(&reply);
				adding.album = None;
				if adding.uris.is_empty() {
					self.out.say_now(s::EMPTY);
					return;
				}
				self.add_to(playlist, adding);
			}
			Then::CheckThenAdd { playlist, adding } => {
				let there = entries_uris(&reply);
				let new: Vec<String> = adding
					.uris
					.iter()
					.filter(|u| !there.contains(u))
					.cloned()
					.collect();
				if new.is_empty() {
					self.confirm(Pending::AddAgain { playlist, adding });
				} else {
					if new.len() < adding.uris.len() {
						self.out.say(s::skipped_copies(adding.uris.len() - new.len()));
					}
					self.send_songs(&playlist, &new);
				}
			}
			Then::Added {
				playlist,
				count,
				last,
			} => {
				if last {
					self.out.sound(Sound::Enter);
					self.out.say(s::added_to(count, &playlist));
				}
			}
			Then::Created(adding) => {
				let playlist = Link {
					id: reply["id"].as_str().unwrap_or_default().to_owned(),
					uri: reply["uri"].as_str().unwrap_or_default().to_owned(),
					name: reply["name"].as_str().unwrap_or_default().to_owned(),
				};
				self.out.sound(Sound::Enter);
				self.out.say_now(s::playlist_created(&playlist.name));
				if let Some(adding) = adding {
					self.add_to(playlist, adding);
				} else if self.top().source == Some(playlists_source()) {
					self.load(false);
				}
			}
			Then::Rearranged => {}
			Then::Duplicates(playlist) => {
				let uris = entries_uris(&reply);
				let mut seen = std::collections::HashSet::new();
				let copies: Vec<(String, usize)> = uris
					.into_iter()
					.enumerate()
					.filter(|(_, uri)| !seen.insert(uri.clone()))
					.map(|(at, uri)| (uri, at))
					.collect();
				if copies.is_empty() {
					self.out.say_now(s::NO_COPIES);
				} else {
					self.confirm(Pending::RemoveCopies { playlist, copies });
				}
			}
			Then::Info { item, step, lines } => self.info_step(item, step, lines, &reply),
			Then::Devices => self.open_devices(&reply),
		}
	}

	// --- Song info -----------------------------------------------------------------------------

	/// Show what is known about a song or episode.
	pub(super) fn song_info(&mut self, item: Item) {
		if item.uri.starts_with(DJ_CLIP) {
			self.show_info(&item, vec![s::DJ_TALKING.into()]);
			return;
		}
		let step = if item.kind == Kind::Track {
			InfoStep::Track
		} else {
			InfoStep::Episode
		};
		let path = match step {
			InfoStep::Track => format!("tracks/{}", item.id),
			_ => format!("episodes/{}", item.id),
		};
		self.out.say_now(s::LOADING);
		self.out.push(Effect::Web {
			call: WebCall::get(path).query("market", "from_token"),
			then: Then::Info {
				item,
				step,
				lines: Vec::new(),
			},
		});
	}

	/// Song info from the now playing bar or a shortcut.
	pub(super) fn playing_info(&mut self) {
		if let Some(item) = self.playing_item() {
			if self.signed_in || item.uri.starts_with(DJ_CLIP) {
				self.song_info(item);
			} else {
				let mut lines = vec![item.name.clone()];
				lines.extend((!item.by.is_empty()).then(|| item.by.clone()));
				self.show_info(&item, lines);
			}
		}
	}

	fn info_step(&mut self, item: Item, step: InfoStep, mut lines: Vec<String>, reply: &Value) {
		let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
		let next = match step {
			InfoStep::Track => {
				lines.push(text(reply, "name"));
				let artists: Vec<String> = reply["artists"]
					.as_array()
					.into_iter()
					.flatten()
					.map(|a| text(a, "name"))
					.collect();
				lines.push(s::info_by(&artists.join(", ")));
				lines.push(s::info_album(
					&text(&reply["album"], "name"),
					&text(&reply["album"], "album_type"),
				));
				lines.push(s::info_track_number(
					reply["track_number"].as_u64().unwrap_or(0),
					reply["album"]["total_tracks"].as_u64().unwrap_or(0),
					reply["disc_number"].as_u64().unwrap_or(1),
				));
				if let Some(length) = reply["duration_ms"].as_u64() {
					lines.push(s::info_length(&duration(length)));
				}
				if reply["explicit"].as_bool() == Some(true) {
					lines.push(s::INFO_EXPLICIT.into());
				}
				if let Some(popularity) = reply["popularity"].as_u64() {
					lines.push(s::info_popularity(popularity));
				}
				let album = text(&reply["album"], "id");
				(!album.is_empty()).then(|| (format!("albums/{album}"), InfoStep::Album))
			}
			InfoStep::Album => {
				lines.push(s::info_released(&text(reply, "release_date")));
				let label = text(reply, "label");
				if !label.is_empty() {
					lines.push(s::info_label(&label));
				}
				for copyright in reply["copyrights"].as_array().into_iter().flatten() {
					lines.push(text(copyright, "text"));
				}
				item.artists
					.first()
					.map(|a| (format!("artists/{}", a.id), InfoStep::Artist))
			}
			InfoStep::Artist => {
				let genres: Vec<String> = reply["genres"]
					.as_array()
					.into_iter()
					.flatten()
					.filter_map(Value::as_str)
					.map(str::to_owned)
					.collect();
				if !genres.is_empty() {
					lines.push(s::info_genres(&genres.join(", ")));
				}
				if let Some(followers) = reply["followers"]["total"].as_u64() {
					lines.push(s::info_followers(&text(reply, "name"), followers));
				}
				None
			}
			InfoStep::Episode => {
				lines.push(text(reply, "name"));
				lines.push(s::info_show(
					&text(&reply["show"], "name"),
					&text(&reply["show"], "publisher"),
				));
				lines.push(s::info_released(&text(reply, "release_date")));
				if let Some(length) = reply["duration_ms"].as_u64() {
					lines.push(s::info_length(&duration(length)));
				}
				let about = text(reply, "description");
				if !about.is_empty() {
					lines.push(about);
				}
				None
			}
		};
		match next {
			Some((path, step)) => self.out.push(Effect::Web {
				call: WebCall::get(path).query("market", "from_token"),
				then: Then::Info { item, step, lines },
			}),
			None => self.show_info(&item, lines),
		}
	}

	/// The info, a line per row, read-only; Control+C copies a line.
	fn show_info(&mut self, item: &Item, mut lines: Vec<String>) {
		let playing = self.playback.item.as_ref().is_some_and(|e| e.uri == item.uri);
		if playing && self.codec.is_some() {
			lines.push(format!("{}: {}", s::QUALITY, self.quality_words()));
		}
		lines.retain(|l| !l.trim().is_empty());
		let entries = lines.into_iter().map(|line| (line, MenuAction::Read)).collect();
		self.open_menu(&s::info_title(&item.name), entries);
	}

	// --- Lyrics and Sing along -------------------------------------------------------------------

	/// Open a song's lyrics, fetching them first when needed.
	pub(super) fn open_lyrics(&mut self, item: &Item) {
		if item.kind != Kind::Track || item.uri.starts_with(DJ_CLIP) {
			self.out.say_now(s::LYRICS_SONGS_ONLY);
			return;
		}
		if let Some(lyrics) = self.lyrics.clone().filter(|l| l.uri == item.uri) {
			self.show_lyrics(&item.name, &lyrics);
			return;
		}
		self.lyrics_to_show = Some(item.uri.clone());
		self.out.say_now(s::LOADING_LYRICS);
		self.fetch_lyrics(item);
	}

	pub(super) fn playing_lyrics(&mut self) {
		if let Some(item) = self.playing_item() {
			self.open_lyrics(&item);
		}
	}

	fn fetch_lyrics(&mut self, item: &Item) {
		self.out.push(Effect::FetchLyrics(Query {
			uri: item.uri.clone(),
			title: item.name.clone(),
			artist: item
				.artists
				.first()
				.map_or_else(|| item.by.clone(), |a| a.name.clone()),
			album: item.album.as_ref().map_or_default(|a| a.name.clone()),
			duration_s: item.duration_ms.unwrap_or(0) / 1000,
		}));
	}

	/// lrclib answered.
	pub(super) fn lyrics_arrived(&mut self, uri: &str, result: Result<Option<Lyrics>, String>) {
		let show = self.lyrics_to_show.as_deref() == Some(uri);
		if show {
			self.lyrics_to_show = None;
		}
		let lyrics = match result {
			Ok(Some(lyrics)) => lyrics,
			Ok(None) => {
				if show {
					self.out.say_now(s::NO_LYRICS);
				}
				self.lyrics = Some(Lyrics {
					uri: uri.to_owned(),
					lines: Vec::new(),
				});
				return;
			}
			Err(reason) => {
				if show {
					self.out.sound(Sound::Error);
					self.out.say_now(s::failed(&reason));
				}
				return;
			}
		};
		let playing = self.playback.item.as_ref().is_some_and(|e| e.uri == uri);
		if playing || show {
			self.lyrics = Some(lyrics.clone());
			self.sung = None;
		}
		if show {
			let name = self
				.top()
				.items
				.iter()
				.chain(
					self.playback
						.item
						.iter()
						.map(crate::playback::entity_item)
						.collect::<Vec<_>>()
						.iter(),
				)
				.find(|i| i.uri == uri)
				.map_or_else(String::new, |i| i.name.clone());
			self.show_lyrics(&name, &lyrics);
		}
	}

	fn show_lyrics(&mut self, name: &str, lyrics: &Lyrics) {
		if lyrics.lines.is_empty() {
			self.out.say_now(s::NO_LYRICS);
			return;
		}
		let playing = self.playback.item.as_ref().is_some_and(|e| e.uri == lyrics.uri);
		let mut entries = vec![(self.sing_along_words(), MenuAction::SingAlong)];
		for line in &lyrics.lines {
			let action = match line.at_ms {
				Some(at) if playing => MenuAction::Seek(at),
				_ => MenuAction::Read,
			};
			entries.push((line.text.clone(), action));
		}
		let current = if playing {
			lyrics
				.line_at(self.playback.position_ms((self.now)()))
				.map_or(0, |at| at + 1)
		} else {
			0
		};
		self.open_menu(&s::lyrics_title(name, lyrics.timed()), entries);
		if let Some(menu) = self.menu.as_mut() {
			menu.list.select(current);
			menu.is_lyrics = true;
		}
	}

	fn sing_along_words(&self) -> String {
		format!(
			"{}, {}, {}",
			s::SING_ALONG,
			s::CHECK_BOX,
			if self.config.sing_along {
				s::CHECKED
			} else {
				s::NOT_CHECKED
			}
		)
	}

	pub(super) fn toggle_sing_along(&mut self) {
		self.config.sing_along = !self.config.sing_along;
		self.save_config();
		let words = self.sing_along_words();
		if let Some(menu) = self.menu.as_mut().filter(|m| m.is_lyrics) {
			let mut rows = menu.list.rows().to_vec();
			rows[0].clone_from(&words);
			let at = menu.list.current().unwrap_or(0);
			menu.list.set_rows(rows);
			menu.list.select(at);
		}
		self.out.say_now(if self.config.sing_along {
			s::SING_ALONG_ON
		} else {
			s::SING_ALONG_OFF
		});
		if self.config.sing_along {
			self.sung = None;
			self.lyrics_for_playing();
		}
	}

	/// A new song plays: fetch its lyrics when Sing along is on.
	pub(super) fn lyrics_for_playing(&mut self) {
		self.sung = None;
		if !self.config.sing_along {
			return;
		}
		let Some(item) = self.playback.item.as_ref().map(crate::playback::entity_item) else {
			return;
		};
		if item.kind != Kind::Track || item.uri.starts_with(DJ_CLIP) {
			return;
		}
		if self.lyrics.as_ref().is_some_and(|l| l.uri == item.uri) {
			return;
		}
		self.lyrics = None;
		self.fetch_lyrics(&item);
	}

	/// Time went by: speak the next line a little before it is sung, and keep the sleep timer.
	pub(super) fn tick(&mut self) {
		let now = (self.now)();
		match self.sleep {
			Some(Sleep::At(at)) if now >= at => self.fall_asleep(),
			_ => {}
		}
		if !self.config.sing_along || !self.playback.is_playing() {
			return;
		}
		let Some(lyrics) = self.lyrics.as_ref() else {
			return;
		};
		if self.playback.item.as_ref().is_none_or(|e| e.uri != lyrics.uri) {
			return;
		}
		let ahead = self.playback.position_ms(now) + u64::from(self.config.lyrics_lead_ms);
		let Some(line) = lyrics.line_at(ahead) else {
			self.sung = None;
			return;
		};
		match self.sung {
			// After a seek back, wait for the next line rather than repeat this one.
			Some(sung) if sung > line => self.sung = Some(line),
			Some(sung) if sung == line => {}
			_ => {
				let text = lyrics.lines[line].text.clone();
				self.sung = Some(line);
				self.out.say_now(text);
			}
		}
	}

	// --- Sleep timer ----------------------------------------------------------------------------

	pub(super) fn open_sleep_timer(&mut self) {
		let mut entries = Vec::new();
		if let Some(words) = self.sleep_words() {
			entries.push((words, MenuAction::Read));
			entries.push((s::SLEEP_TURN_OFF.into(), MenuAction::SleepOff));
		}
		entries.push((s::SLEEP_END_OF_ITEM.into(), MenuAction::Sleep(Sleep::EndOfItem)));
		for minutes in SLEEP_MINUTES {
			let at = (self.now)() + f64::from(minutes) * 60_000.0;
			entries.push((s::minutes(minutes), MenuAction::Sleep(Sleep::At(at))));
		}
		self.open_menu(s::SLEEP_TIMER, entries);
	}

	/// How long until the timer stops playback.
	pub(super) fn sleep_words(&self) -> Option<String> {
		Some(match self.sleep? {
			Sleep::EndOfItem => s::SLEEP_AT_END.into(),
			Sleep::At(at) => {
				#[expect(
					clippy::cast_possible_truncation,
					clippy::cast_sign_loss,
					reason = "a short span"
				)]
				let left = ((at - (self.now)()).max(0.0) / 1000.0) as u64;
				s::sleep_left(&duration(left * 1000))
			}
		})
	}

	fn set_sleep(&mut self, sleep: Sleep) {
		self.sleep = Some(sleep);
		self.out.sound(Sound::Enter);
		self.out.say_now(self.sleep_words().unwrap_or_default());
	}

	/// The song or episode changed: the timer set for its end goes off.
	pub(super) fn item_ended(&mut self) {
		if self.sleep == Some(Sleep::EndOfItem) {
			self.fall_asleep();
		}
	}

	fn fall_asleep(&mut self) {
		self.sleep = None;
		if self.playback.is_playing() {
			self.soloist(command("pause", &[]));
			self.playback.status = "paused".into();
		}
		self.out.say(s::SLEEP_DONE);
	}

	// --- Devices, links, next in queue -------------------------------------------------------------

	pub(super) fn list_devices(&mut self) {
		if !self.signed_in {
			self.out.say_now(s::NOT_SIGNED_IN);
			return;
		}
		self.out.say_now(s::LOADING);
		self.out.push(Effect::Web {
			call: WebCall::get("me/player/devices"),
			then: Then::Devices,
		});
	}

	fn open_devices(&mut self, reply: &Value) {
		let mut entries = Vec::new();
		for device in reply["devices"].as_array().into_iter().flatten() {
			let name = device["name"].as_str().unwrap_or_default();
			let kind = device["type"].as_str().unwrap_or_default().to_lowercase();
			let mut label = format!("{name}, {kind}");
			if device["is_active"].as_bool() == Some(true) {
				label.push_str(&format!(", {}", s::PLAYING_HERE));
			}
			if name == self.config.device_name {
				label.push_str(&format!(", {}", s::THIS_APP));
			}
			if let Some(id) = device["id"].as_str() {
				entries.push((label, MenuAction::Device(id.to_owned())));
			}
		}
		if entries.is_empty() {
			self.out.say_now(s::NO_DEVICES);
			return;
		}
		self.open_menu(s::DEVICES, entries);
	}

	/// Play or open the Spotify link on the clipboard.
	pub(super) fn play_from_link(&mut self) {
		let text = (self.paste)().unwrap_or_default();
		let Some(item) = parse_link(&text) else {
			self.out.sound(Sound::Error);
			self.out.say_now(s::NO_LINK);
			return;
		};
		if item.kind.opens() && item.kind != Kind::Album && item.kind != Kind::Playlist {
			self.open_item(&item);
		} else {
			self.out.sound(Sound::Enter);
			self.out.say_now(s::PLAYING_LINK);
			self.soloist(command("play", &[("uri", json!(item.uri))]));
		}
	}

	pub(super) fn say_next_in_queue(&mut self) {
		let next = self.playback.queue_items().into_iter().next();
		self.out
			.say_now(next.map_or_else(|| s::QUEUE_EMPTY.to_owned(), |item| s::next_up(&item.row())));
	}

	// --- Lists that play through ----------------------------------------------------------------

	/// Open a list whose songs play one after another from the one chosen (top songs, recently played).
	pub(super) fn open_plays_through(&mut self, title: &str, path: &str) {
		self.open_view(
			title,
			Source::Path {
				path: path.into(),
				context: None,
			},
		);
		self.top_mut().plays_through = true;
	}

	/// Play a song of such a list, and the ones after it.
	pub(super) fn play_through(&mut self, index: usize) -> bool {
		let view: &View = self.top();
		if !view.plays_through || !self.signed_in {
			return false;
		}
		let uris: Vec<String> = view.items[index..]
			.iter()
			.filter(|i| i.kind == Kind::Track && i.unplayable.is_none())
			.take(PLAY_LIST_MOST)
			.map(|i| i.uri.clone())
			.collect();
		if uris.is_empty() {
			return false;
		}
		self.out.sound(Sound::Enter);
		self.out.push(Effect::PlayUris { uris, offset: 0 });
		true
	}

	/// The time ranges of the top lists.
	pub(super) fn open_top(&mut self, kind: &str) {
		let title = if kind == "tracks" {
			s::LIB_TOP_TRACKS
		} else {
			s::LIB_TOP_ARTISTS
		};
		let entries = s::TOP_RANGES
			.iter()
			.map(|(range, words)| {
				(
					(*words).to_owned(),
					MenuAction::Top {
						title: format!("{title}, {words}"),
						path: format!("me/top/{kind}?time_range={range}"),
					},
				)
			})
			.collect();
		self.open_menu(title, entries);
	}

	/// Ask who the user is, to know their own playlists.
	pub(super) fn ask_who_i_am(&mut self) {
		if self.signed_in && self.my_id.is_none() {
			self.out.push(Effect::Web {
				call: WebCall::get("me"),
				then: Then::Me,
			});
		}
	}
}

/// The source of the user's playlists.
pub(super) fn playlists_source() -> Source {
	Source::Path {
		path: "me/playlists".into(),
		context: None,
	}
}

/// The song URIs of raw listing entries (playlist entries hold them in `item` or `track`).
fn entries_uris(reply: &Value) -> Vec<String> {
	reply
		.as_array()
		.into_iter()
		.flatten()
		.filter_map(|entry| {
			let inner = ["item", "track"]
				.iter()
				.find_map(|k| entry.get(*k).filter(|v| v.is_object()))
				.unwrap_or(entry);
			inner.get("uri").and_then(Value::as_str).map(str::to_owned)
		})
		.collect()
}

/// A Spotify link or URI as an item to play or open.
pub fn parse_link(text: &str) -> Option<Item> {
	let text = text.trim();
	let (kind, id) = if let Some(rest) = text.strip_prefix("spotify:") {
		rest.split_once(':')?
	} else {
		let path = text.split_once("open.spotify.com/")?.1.split(['?', '#']).next()?;
		let mut parts = path
			.split('/')
			.filter(|p| !p.is_empty() && !p.starts_with("intl-"));
		(parts.next()?, parts.next()?)
	};
	let kind = Kind::from_type(kind)?;
	let id = id.trim();
	(!id.is_empty() && id.chars().all(char::is_alphanumeric)).then(|| Item {
		kind,
		uri: format!("spotify:{}:{id}", kind.link_word()),
		id: id.to_owned(),
		name: String::new(),
		..Item::default()
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn links_and_uris_become_items() {
		let song = parse_link("https://open.spotify.com/intl-id/track/abc123?si=x").unwrap();
		assert_eq!(
			(song.kind, song.uri.as_str()),
			(Kind::Track, "spotify:track:abc123")
		);
		let album = parse_link("spotify:album:XYZ").unwrap();
		assert_eq!(album.kind, Kind::Album);
		assert_eq!(parse_link("hello"), None);
		assert_eq!(parse_link("https://open.spotify.com/track/a-b"), None);
		assert_eq!(parse_link("https://open.spotify.com/user/x"), None);
	}

	#[test]
	fn entry_uris_come_from_inside_playlist_entries() {
		let reply = json!([{"item": {"uri": "a"}}, {"track": {"uri": "b"}}, {"uri": "c"}, {"item": null}]);
		assert_eq!(entries_uris(&reply), ["a", "b", "c"]);
	}
}
