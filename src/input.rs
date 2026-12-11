//! A virtual text field, as in Delta: no Windows edit control, every key spoken by the app.

use crate::effect::{Effect, Out, Sound};
use crate::keys::KeyEvent;
use crate::strings as s;

/// What typing speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Echo {
	Characters,
	Words,
	Both,
	Off,
}

impl Echo {
	/// The setting's value: "characters", "words", "both" or "off".
	pub fn from_setting(value: &str) -> Self {
		match value {
			"words" => Self::Words,
			"both" => Self::Both,
			"off" => Self::Off,
			_ => Self::Characters,
		}
	}
}

/// One line of editable text with a cursor.
#[derive(Debug, Clone, Default)]
pub struct TextField {
	chars: Vec<char>,
	cursor: usize,
	/// Control+A was pressed: typing or deleting replaces everything.
	all_selected: bool,
}

impl TextField {
	/// Replace the text, with the cursor at its end.
	pub fn set_text(&mut self, text: &str) {
		self.chars = text.chars().collect();
		self.cursor = self.chars.len();
		self.all_selected = false;
	}

	pub fn text(&self) -> String {
		self.chars.iter().collect()
	}

	/// The whole text, or "blank".
	pub fn spoken(&self) -> String {
		if self.chars.is_empty() {
			s::BLANK.into()
		} else {
			self.text()
		}
	}

	fn char_at_cursor(&self) -> String {
		self.chars
			.get(self.cursor)
			.map_or_else(|| s::BLANK.into(), |c| s::char_name(*c))
	}

	/// The word that starts at the cursor.
	fn word_at_cursor(&self) -> String {
		let word: String = self.chars[self.cursor..]
			.iter()
			.take_while(|c| !c.is_whitespace())
			.collect();
		if word.is_empty() {
			self.char_at_cursor()
		} else {
			word
		}
	}

	/// Where the word before `from` starts.
	fn word_start_before(&self, from: usize) -> usize {
		let mut i = from;
		while i > 0 && self.chars[i - 1].is_whitespace() {
			i -= 1;
		}
		while i > 0 && !self.chars[i - 1].is_whitespace() {
			i -= 1;
		}
		i
	}

	/// Where the word after the cursor starts.
	fn next_word_start(&self) -> usize {
		let mut i = self.cursor;
		while i < self.chars.len() && !self.chars[i].is_whitespace() {
			i += 1;
		}
		while i < self.chars.len() && self.chars[i].is_whitespace() {
			i += 1;
		}
		i
	}

	fn replace_selection(&mut self) {
		if self.all_selected {
			self.chars.clear();
			self.cursor = 0;
			self.all_selected = false;
		}
	}

	/// The word just finished before the cursor, for word echo.
	fn last_word(&self) -> String {
		let end = self.cursor.saturating_sub(1);
		let start = self.word_start_before(end);
		self.chars[start..end].iter().collect()
	}

	/// Handle a key. False when it is not a text key (Enter, Tab, Escape, F-keys...).
	#[expect(
		clippy::too_many_lines,
		reason = "one match over every editing key reads best whole"
	)]
	pub fn key(
		&mut self,
		key: &KeyEvent,
		echo: Echo,
		paste: &dyn Fn() -> Option<String>,
		out: &mut Out,
	) -> bool {
		let word = key.ctrl && !key.alt;
		match (key.name.as_str(), key.ctrl, key.alt) {
			("left", _, false) => {
				let target = if word {
					self.word_start_before(self.cursor)
				} else {
					self.cursor.saturating_sub(1)
				};
				out.sound(if target == self.cursor {
					Sound::Edge
				} else {
					Sound::Move
				});
				self.cursor = target;
				self.all_selected = false;
				out.say_now(if word {
					self.word_at_cursor()
				} else {
					self.char_at_cursor()
				});
			}
			("right", _, false) => {
				let target = if word {
					self.next_word_start()
				} else {
					(self.cursor + 1).min(self.chars.len())
				};
				out.sound(if target == self.cursor {
					Sound::Edge
				} else {
					Sound::Move
				});
				self.cursor = target;
				self.all_selected = false;
				out.say_now(if word {
					self.word_at_cursor()
				} else {
					self.char_at_cursor()
				});
			}
			("home", _, false) => {
				self.cursor = 0;
				self.all_selected = false;
				out.say_now(self.char_at_cursor());
			}
			("end", _, false) => {
				self.cursor = self.chars.len();
				self.all_selected = false;
				out.say_now(self.char_at_cursor());
			}
			("up" | "down", false, false) => out.say_now(self.spoken()),
			("backspace", _, false) => {
				if self.all_selected {
					self.replace_selection();
					out.say_now(s::BLANK);
				} else if self.cursor == 0 {
					out.sound(Sound::Edge);
				} else {
					let start = if word {
						self.word_start_before(self.cursor)
					} else {
						self.cursor - 1
					};
					let removed: String = self.chars.drain(start..self.cursor).collect();
					self.cursor = start;
					out.say_now(if removed.chars().count() == 1 {
						s::char_name(removed.chars().next().unwrap_or(' '))
					} else {
						removed
					});
				}
			}
			("delete", false, false) => {
				if self.all_selected {
					self.replace_selection();
					out.say_now(s::BLANK);
				} else if self.cursor < self.chars.len() {
					self.chars.remove(self.cursor);
					out.say_now(self.char_at_cursor());
				} else {
					out.sound(Sound::Edge);
				}
			}
			("a", true, false) => {
				self.all_selected = !self.chars.is_empty();
				out.say_now(format!("{}: {}", s::SELECTED_ALL, self.spoken()));
			}
			("c" | "x", true, false) => {
				if self.chars.is_empty() {
					out.say_now(s::NOTHING_TO_COPY);
				} else {
					out.push(Effect::SetClipboard(self.text()));
					if key.name == "x" {
						self.chars.clear();
						self.cursor = 0;
						self.all_selected = false;
						out.say_now(s::CUT);
					} else {
						out.say_now(s::COPIED);
					}
				}
			}
			("v", true, false) => match paste() {
				Some(text) => {
					self.replace_selection();
					let text: Vec<char> = text.chars().filter(|c| *c != '\r' && *c != '\n').collect();
					let count = text.len();
					self.chars.splice(self.cursor..self.cursor, text);
					self.cursor += count;
					out.say_now(s::PASTED);
				}
				None => out.say_now(s::CLIPBOARD_ERROR),
			},
			_ => match key.ch {
				Some(c) if key.plain() && !c.is_control() => {
					self.replace_selection();
					self.chars.insert(self.cursor, c);
					self.cursor += 1;
					let ends_word = c.is_whitespace() || (c.is_ascii_punctuation() && c != '\'' && c != '-');
					let character = matches!(echo, Echo::Characters | Echo::Both);
					let words = matches!(echo, Echo::Words | Echo::Both) && ends_word;
					if words {
						out.say_now(self.last_word());
					} else if character {
						out.say_now(s::char_name(c));
					}
				}
				_ => return false,
			},
		}
		true
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn typed(field: &mut TextField, text: &str) {
		let mut out = Out::default();
		for c in text.chars() {
			field.key(&KeyEvent::typed(c), Echo::Characters, &|| None, &mut out);
		}
	}

	fn press(field: &mut TextField, key: &str) -> Out {
		let mut out = Out::default();
		field.key(
			&KeyEvent::parse(key),
			Echo::Characters,
			&|| Some("pasted\r\n".into()),
			&mut out,
		);
		out
	}

	#[test]
	fn typing_echoes_and_arrows_read() {
		let mut field = TextField::default();
		let mut out = Out::default();
		field.key(&KeyEvent::typed('h'), Echo::Characters, &|| None, &mut out);
		assert_eq!(out.spoken(), ["h"]);
		typed(&mut field, "ello world");
		assert_eq!(field.text(), "hello world");
		assert_eq!(press(&mut field, "left").spoken(), ["d"]);
		assert_eq!(press(&mut field, "ctrl+left").spoken(), ["world"]);
		assert_eq!(press(&mut field, "ctrl+left").spoken(), ["hello"]);
		assert_eq!(press(&mut field, "left").sounds(), [Sound::Edge]);
		assert_eq!(press(&mut field, "ctrl+right").spoken(), ["world"]);
		assert_eq!(press(&mut field, "end").spoken(), ["blank"]);
		assert_eq!(press(&mut field, "up").spoken(), ["hello world"]);
		assert_eq!(press(&mut field, "home").spoken(), ["h"]);
	}

	#[test]
	fn deleting_says_what_went() {
		let mut field = TextField::default();
		typed(&mut field, "ab cd");
		assert_eq!(press(&mut field, "backspace").spoken(), ["d"]);
		assert_eq!(press(&mut field, "ctrl+backspace").spoken(), ["c"]);
		press(&mut field, "home");
		assert_eq!(press(&mut field, "delete").spoken(), ["b"]);
		assert_eq!(field.text(), "b ");
		assert_eq!(press(&mut field, "backspace").sounds(), [Sound::Edge]);
	}

	#[test]
	fn select_all_copy_cut_and_paste() {
		let mut field = TextField::default();
		assert_eq!(press(&mut field, "ctrl+c").spoken(), [s::NOTHING_TO_COPY]);
		typed(&mut field, "abc");
		assert_eq!(press(&mut field, "ctrl+a").spoken(), ["Selected all: abc"]);
		typed(&mut field, "x");
		assert_eq!(field.text(), "x");
		let out = press(&mut field, "ctrl+c");
		assert!(out.0.contains(&Effect::SetClipboard("x".into())));
		assert_eq!(press(&mut field, "ctrl+v").spoken(), [s::PASTED]);
		assert_eq!(field.text(), "xpasted");
		press(&mut field, "ctrl+x");
		assert_eq!(field.text(), "");
		typed(&mut field, "q");
		press(&mut field, "ctrl+a");
		assert_eq!(press(&mut field, "delete").spoken(), ["blank"]);
		assert!(!field.key(
			&KeyEvent::parse("return"),
			Echo::Off,
			&|| None,
			&mut Out::default()
		));
	}

	#[test]
	fn word_echo_speaks_finished_words() {
		let mut field = TextField::default();
		let mut out = Out::default();
		for c in "hi there ".chars() {
			field.key(&KeyEvent::typed(c), Echo::Words, &|| None, &mut out);
		}
		assert_eq!(out.spoken(), ["hi", "there"]);
		assert_eq!(Echo::from_setting("both"), Echo::Both);
		assert_eq!(Echo::from_setting("nonsense"), Echo::Characters);
	}
}
