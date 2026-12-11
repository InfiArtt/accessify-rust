//! A key press as the app sees it: a name ("down", "return", "f6", "a"), modifiers and the character typed.

/// A media key of the keyboard, which works from any window, as in Spotify's app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKey {
	PlayPause,
	Next,
	Previous,
	Stop,
}

/// One key press (or auto-repeat).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct KeyEvent {
	/// "up", "down", "left", "right", "home", "end", "page up", "page down", "return", "escape", "tab",
	/// "backspace", "delete", "space", "apps", "f1".."f24", "a".."z", "0".."9", or "" for other keys.
	pub name: String,
	pub ctrl: bool,
	pub shift: bool,
	pub alt: bool,
	/// The character the key types, when neither Control nor Alt is held.
	pub ch: Option<char>,
}

impl KeyEvent {
	/// No Control and no Alt.
	pub fn plain(&self) -> bool {
		!self.ctrl && !self.alt
	}

	/// The key `name` with exactly these modifiers.
	pub fn is(&self, name: &str, ctrl: bool, shift: bool, alt: bool) -> bool {
		self.name == name && self.ctrl == ctrl && self.shift == shift && self.alt == alt
	}

	/// A key written like "ctrl+shift+right"; a single character also types it.
	#[cfg(test)]
	pub fn parse(text: &str) -> Self {
		let mut key = Self::default();
		let mut parts: Vec<&str> = text.split('+').collect();
		let name = parts.pop().unwrap_or_default();
		for modifier in parts {
			match modifier {
				"ctrl" => key.ctrl = true,
				"shift" => key.shift = true,
				"alt" => key.alt = true,
				_ => {}
			}
		}
		key.name = name.to_owned();
		if key.plain() {
			key.ch = match name {
				"space" => Some(' '),
				_ if name.chars().count() == 1 => name
					.chars()
					.next()
					.map(|c| if key.shift { c.to_ascii_uppercase() } else { c }),
				_ => None,
			};
		}
		key
	}

	/// A key that types `c` (a letter, digit or punctuation), named after it.
	#[cfg(test)]
	pub fn typed(c: char) -> Self {
		Self {
			name: c.to_lowercase().to_string(),
			ch: Some(c),
			shift: c.is_uppercase(),
			..Self::default()
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn keys_are_written_like_shortcuts() {
		let key = KeyEvent::parse("ctrl+shift+right");
		assert!(key.is("right", true, true, false));
		assert_eq!(key.ch, None);
		assert_eq!(KeyEvent::parse("a").ch, Some('a'));
		assert_eq!(KeyEvent::parse("shift+a").ch, Some('A'));
		assert_eq!(KeyEvent::parse("space").ch, Some(' '));
		assert_eq!(KeyEvent::parse("ctrl+a").ch, None);
		assert_eq!(KeyEvent::typed('B').name, "b");
		assert!(KeyEvent::parse("down").plain());
	}
}
