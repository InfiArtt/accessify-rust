//! A virtual list: rows of text read as "label, 3 of 12", moved through with the arrows,
//! and filtered by typing, as in Delta's list menus.

use crate::effect::{Out, Sound};
use crate::keys::KeyEvent;
use crate::strings as s;

/// How many rows Page Up and Page Down move.
const PAGE: usize = 10;

/// What a key did to the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListKey {
	Handled,
	/// Enter on the row with this index (into all rows, not only the filtered ones).
	Activate(usize),
	/// Not a list key.
	Unhandled,
}

/// A list of rows, with a type-to-filter.
#[derive(Debug, Clone, Default)]
pub struct ListBox {
	rows: Vec<String>,
	/// The rows that match the filter, as indexes into `rows`.
	visible: Vec<usize>,
	/// Position in `visible`.
	index: usize,
	filter: String,
}

impl ListBox {
	pub fn new(rows: Vec<String>) -> Self {
		let mut list = Self::default();
		list.set_rows(rows);
		list
	}

	/// Replace the rows, staying on the same row number where possible.
	pub fn set_rows(&mut self, rows: Vec<String>) {
		let current = self.current().unwrap_or(0);
		self.rows = rows;
		self.refilter();
		self.select(current);
	}

	pub fn rows(&self) -> &[String] {
		&self.rows
	}

	/// The current row, as an index into all rows.
	pub fn current(&self) -> Option<usize> {
		self.visible.get(self.index).copied()
	}

	/// Go to `row` (an index into all rows), or the nearest one shown.
	pub fn select(&mut self, row: usize) {
		self.index = self
			.visible
			.iter()
			.position(|r| *r >= row)
			.unwrap_or(self.visible.len().saturating_sub(1));
	}

	pub fn has_filter(&self) -> bool {
		!self.filter.is_empty()
	}

	/// The current row with its place: "Song by Artist, 3 of 12".
	pub fn describe(&self) -> String {
		match self.current() {
			Some(row) => s::position_in(&self.rows[row], self.index + 1, self.visible.len()),
			None if self.has_filter() => s::NO_MATCHES.into(),
			None => s::EMPTY.into(),
		}
	}

	fn refilter(&mut self) {
		let filter = self.filter.to_lowercase();
		self.visible = (0..self.rows.len())
			.filter(|i| self.rows[*i].to_lowercase().contains(&filter))
			.collect();
		self.index = self.index.min(self.visible.len().saturating_sub(1));
	}

	/// Move by `step` rows; at an end wrap (when `wrap`) or stay and say so.
	fn step(&mut self, step: isize, wrap: bool, out: &mut Out) {
		let count = self.visible.len();
		if count == 0 {
			out.sound(Sound::Edge);
			out.say_now(self.describe());
			return;
		}
		let target = isize::try_from(self.index).unwrap_or(0) + step;
		let last = isize::try_from(count - 1).unwrap_or(0);
		if (0..=last).contains(&target) {
			self.index = usize::try_from(target).unwrap_or(0);
			out.sound(Sound::Move);
		} else if wrap && count > 1 && step.abs() == 1 {
			self.index = if target < 0 { count - 1 } else { 0 };
			out.sound(Sound::Wrap);
		} else if step.abs() > 1 && self.index != usize::try_from(target.clamp(0, last)).unwrap_or(0) {
			// Page Up and Down stop at the ends rather than refuse.
			self.index = usize::try_from(target.clamp(0, last)).unwrap_or(0);
			out.sound(Sound::Move);
		} else {
			out.sound(Sound::Edge);
		}
		out.say_now(self.describe());
	}

	/// Handle a key; `wrap` makes the arrows go round at the ends.
	pub fn key(&mut self, key: &KeyEvent, wrap: bool, out: &mut Out) -> ListKey {
		if !key.plain() {
			return ListKey::Unhandled;
		}
		match key.name.as_str() {
			"up" if !key.shift => self.step(-1, wrap, out),
			"down" if !key.shift => self.step(1, wrap, out),
			"page up" => self.step(-isize::try_from(PAGE).unwrap_or(10), false, out),
			"page down" => self.step(isize::try_from(PAGE).unwrap_or(10), false, out),
			"home" | "end" => {
				let target = if key.name == "home" {
					0
				} else {
					self.visible.len().saturating_sub(1)
				};
				out.sound(if target == self.index {
					Sound::Edge
				} else {
					Sound::Move
				});
				self.index = target;
				out.say_now(self.describe());
			}
			"return" | "enter" if !key.shift => {
				return self.current().map_or(ListKey::Handled, ListKey::Activate);
			}
			"backspace" if self.has_filter() => {
				self.filter.pop();
				self.index = 0;
				self.refilter();
				let said = if self.filter.is_empty() {
					s::FILTER_CLEARED.to_owned()
				} else {
					self.filter.clone()
				};
				out.say_now(format!("{said}. {}", self.describe()));
			}
			"escape" if self.has_filter() => {
				self.filter.clear();
				self.refilter();
				out.say_now(format!("{}. {}", s::FILTER_CLEARED, self.describe()));
			}
			_ => match key.ch {
				Some(c) if !c.is_control() && (c != ' ' || self.has_filter()) => {
					self.filter.push(c);
					self.index = 0;
					self.refilter();
					out.say_now(format!("{}, {}", s::char_name(c), self.describe()));
				}
				_ => return ListKey::Unhandled,
			},
		}
		ListKey::Handled
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn list() -> ListBox {
		ListBox::new(vec!["Alpha".into(), "Beta".into(), "Gamma".into()])
	}

	fn press(list: &mut ListBox, key: &str, wrap: bool) -> (ListKey, Out) {
		let mut out = Out::default();
		let result = list.key(&KeyEvent::parse(key), wrap, &mut out);
		(result, out)
	}

	#[test]
	fn arrows_say_the_row_and_its_place() {
		let mut list = list();
		let (_, out) = press(&mut list, "down", false);
		assert_eq!(out.spoken(), ["Beta, 2 of 3"]);
		assert_eq!(out.sounds(), [Sound::Move]);
		press(&mut list, "end", false);
		let (_, out) = press(&mut list, "down", false);
		assert_eq!(
			(out.spoken(), out.sounds()),
			(vec!["Gamma, 3 of 3".to_owned()], vec![Sound::Edge])
		);
		let (_, out) = press(&mut list, "down", true);
		assert_eq!(
			(out.spoken(), out.sounds()),
			(vec!["Alpha, 1 of 3".to_owned()], vec![Sound::Wrap])
		);
		let (_, out) = press(&mut list, "page down", false);
		assert_eq!(out.spoken(), ["Gamma, 3 of 3"]);
		let (_, out) = press(&mut list, "home", false);
		assert_eq!(out.spoken(), ["Alpha, 1 of 3"]);
	}

	#[test]
	fn typing_filters_and_backspace_and_escape_clear() {
		let mut list = list();
		let (_, out) = press(&mut list, "m", false);
		assert_eq!(out.spoken(), ["m, Gamma, 1 of 1"]);
		assert_eq!(press(&mut list, "return", false).0, ListKey::Activate(2));
		let (_, out) = press(&mut list, "x", false);
		assert_eq!(out.spoken(), ["x, No matches"]);
		let (_, out) = press(&mut list, "backspace", false);
		assert_eq!(out.spoken(), ["m. Gamma, 1 of 1"]);
		let (_, out) = press(&mut list, "escape", false);
		assert_eq!(out.spoken(), ["Filter cleared. Alpha, 1 of 3"]);
		assert_eq!(press(&mut list, "escape", false).0, ListKey::Unhandled);
		assert_eq!(press(&mut list, "space", false).0, ListKey::Unhandled);
		assert_eq!(press(&mut list, "ctrl+down", false).0, ListKey::Unhandled);
	}

	#[test]
	fn new_rows_keep_the_place() {
		let mut list = list();
		list.select(2);
		list.set_rows(vec!["A".into(), "B".into(), "C".into(), "D".into()]);
		assert_eq!(list.current(), Some(2));
		list.set_rows(vec![]);
		assert_eq!(list.describe(), s::EMPTY);
		let (_, out) = press(&mut list, "down", false);
		assert_eq!(out.sounds(), [Sound::Edge]);
	}
}
