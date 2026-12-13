//! The playlist form: a new playlist, or the details of one of the user's own. As in the settings,
//! Tab and the arrows move between the fields; typing goes into the field that has the focus.

use super::App;
use super::actions::{Adding, Then};
use crate::effect::{Effect, Sound, WebCall};
use crate::input::{Echo, TextField};
use crate::keys::KeyEvent;
use crate::model::Item;
use crate::strings as s;
use serde_json::json;

/// The fields of the form, in Tab order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
	Name,
	Description,
	Public,
	Save,
	Cancel,
}

const FIELDS: [Field; 5] = [
	Field::Name,
	Field::Description,
	Field::Public,
	Field::Save,
	Field::Cancel,
];

/// A playlist being made or changed.
pub struct PlaylistForm {
	/// The playlist being changed; `None` for a new one.
	editing: Option<Item>,
	/// Songs to put in the new playlist once it exists.
	adding: Option<Adding>,
	name: TextField,
	description: TextField,
	public: bool,
	at: usize,
}

impl App {
	pub(super) fn open_playlist_form(&mut self, editing: Option<Item>, adding: Option<Adding>) {
		let mut name = TextField::default();
		let mut description = TextField::default();
		let mut public = false;
		if let Some(playlist) = &editing {
			name.set_text(&playlist.name);
			description.set_text(&playlist.description);
			public = playlist.public.unwrap_or(false);
		}
		let title = if editing.is_some() {
			s::EDIT_PLAYLIST
		} else {
			s::NEW_PLAYLIST
		};
		self.form = Some(PlaylistForm {
			editing,
			adding,
			name,
			description,
			public,
			at: 0,
		});
		self.out.sound(Sound::Open);
		let first = self.form_words();
		self.out.say_now(format!("{title}. {first}"));
	}

	fn form_words(&self) -> String {
		let Some(form) = self.form.as_ref() else {
			return String::new();
		};
		match FIELDS[form.at] {
			Field::Name => format!("{}, {}, {}", s::PLAYLIST_NAME, s::EDIT, form.name.spoken()),
			Field::Description => format!(
				"{}, {}, {}",
				s::PLAYLIST_DESCRIPTION,
				s::EDIT,
				form.description.spoken()
			),
			Field::Public => format!(
				"{}, {}, {}",
				s::PLAYLIST_PUBLIC,
				s::CHECK_BOX,
				if form.public { s::CHECKED } else { s::NOT_CHECKED }
			),
			Field::Save => format!(
				"{}, {}",
				if form.editing.is_some() {
					s::SAVE
				} else {
					s::CREATE
				},
				s::BUTTON
			),
			Field::Cancel => format!("{}, {}", s::CANCEL, s::BUTTON),
		}
	}

	pub(super) fn form_key(&mut self, key: &KeyEvent) {
		let Some(form) = self.form.as_mut() else { return };
		let field = FIELDS[form.at];
		let in_text = matches!(field, Field::Name | Field::Description);
		if key.plain() && matches!(key.name.as_str(), "tab" | "up" | "down") {
			let back = key.name == "up" || (key.name == "tab" && key.shift);
			form.at = if back {
				(form.at + FIELDS.len() - 1) % FIELDS.len()
			} else {
				(form.at + 1) % FIELDS.len()
			};
			self.out.sound(Sound::Move);
			let words = self.form_words();
			self.out.say_now(words);
			return;
		}
		if key.plain() && !key.shift && key.name == "escape" {
			self.close_form(s::CANCELLED);
			return;
		}
		let enter = key.plain() && !key.shift && matches!(key.name.as_str(), "return" | "enter");
		let space = key.plain() && !key.shift && key.name == "space";
		match field {
			Field::Name | Field::Description if enter => self.submit_form(),
			Field::Public if enter || space => {
				form.public = !form.public;
				let words = self.form_words();
				self.out.say_now(words);
			}
			Field::Save if enter || space => self.submit_form(),
			Field::Cancel if enter || space => self.close_form(s::CANCELLED),
			_ if in_text => {
				let echo = Echo::from_setting(&self.config.typing_echo);
				let field = if field == Field::Name {
					&mut form.name
				} else {
					&mut form.description
				};
				field.key(key, echo, self.paste.as_ref(), &mut self.out);
			}
			_ => {}
		}
	}

	fn close_form(&mut self, words: &str) {
		self.form = None;
		self.out.sound(Sound::Close);
		let under = self.pane_words();
		self.out.say_now(format!("{words}. {under}"));
	}

	fn submit_form(&mut self) {
		let Some(form) = self.form.as_mut() else { return };
		let name = form.name.text().trim().to_owned();
		if name.is_empty() {
			form.at = 0;
			self.out.sound(Sound::Error);
			self.out.say_now(s::NAME_NEEDED);
			return;
		}
		let body = json!({
			"name": name,
			"description": form.description.text().trim(),
			"public": form.public,
		});
		let effect = match &form.editing {
			Some(playlist) => Effect::Web {
				call: WebCall::new("PUT", format!("playlists/{}", playlist.id)).body(body),
				then: Then::SaidAndReload(s::playlist_saved(&name)),
			},
			None => Effect::Web {
				call: WebCall::new("POST", "me/playlists").body(body),
				then: Then::Created(form.adding.clone()),
			},
		};
		self.form = None;
		self.out.sound(Sound::Close);
		self.out.push(effect);
	}
}
