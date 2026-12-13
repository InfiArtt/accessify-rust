//! Lyrics from lrclib.net, a free lyrics library that needs no key: timed (LRC) when it has them,
//! plain otherwise. Sing along speaks each timed line as the song reaches it.

use crate::http;
use crate::webapi::query_string;
use serde_json::Value;
use std::time::Duration;

/// Where lyrics come from.
const LRCLIB: &str = "https://lrclib.net/api";
/// How long one lookup may take.
const TIMEOUT: Duration = Duration::from_secs(15);
/// lrclib asks clients to name themselves.
const USER_AGENT: &str = concat!("Accessify/", env!("CARGO_PKG_VERSION"));

/// The song to find lyrics for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
	/// The song's Spotify URI, to match the answer to the song.
	pub uri: String,
	pub title: String,
	pub artist: String,
	pub album: String,
	pub duration_s: u64,
}

/// One line of lyrics, with when it is sung when the lyrics are timed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
	pub at_ms: Option<u64>,
	pub text: String,
}

/// A song's lyrics.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Lyrics {
	pub uri: String,
	pub lines: Vec<Line>,
}

impl Lyrics {
	/// Whether the lines have times, so they can be sung along.
	pub fn timed(&self) -> bool {
		self.lines.iter().any(|l| l.at_ms.is_some())
	}

	/// The index of the line being sung at `position_ms`, if any has started.
	pub fn line_at(&self, position_ms: u64) -> Option<usize> {
		self.lines
			.iter()
			.rposition(|l| l.at_ms.is_some_and(|at| at <= position_ms))
	}
}

/// Look the song up: the exact match first, then a search. `Ok(None)` when lrclib has nothing.
pub fn fetch(query: &Query) -> Result<Option<Lyrics>, String> {
	let exact = query_string(&[
		("track_name", query.title.clone()),
		("artist_name", query.artist.clone()),
		("album_name", query.album.clone()),
		("duration", query.duration_s.to_string()),
	]);
	let reply = get(&format!("{LRCLIB}/get{exact}"))?;
	if let Some(lyrics) = reply.as_ref().and_then(|v| from_record(v, &query.uri)) {
		return Ok(Some(lyrics));
	}
	let search = query_string(&[
		("track_name", query.title.clone()),
		("artist_name", query.artist.clone()),
	]);
	let found = get(&format!("{LRCLIB}/search{search}"))?;
	Ok(found
		.as_ref()
		.and_then(Value::as_array)
		.and_then(|list| best_match(list, query.duration_s))
		.and_then(|record| from_record(record, &query.uri)))
}

/// GET a URL: its JSON, `None` for a 404, or why it failed.
fn get(url: &str) -> Result<Option<Value>, String> {
	let reply = http::request("GET", url, &[("User-Agent", USER_AGENT)], None, TIMEOUT)?;
	match reply.status {
		200..=299 => Ok(serde_json::from_str(&reply.body).ok()),
		404 => Ok(None),
		status => Err(format!("lrclib.net answered {status}")),
	}
}

/// Of the search results, the one with lyrics whose length is closest to the song's.
fn best_match(list: &[Value], duration_s: u64) -> Option<&Value> {
	let length = |v: &Value| v.get("duration").and_then(Value::as_f64).unwrap_or(0.0);
	let has_lyrics = |v: &&Value| {
		["syncedLyrics", "plainLyrics"].iter().any(|k| {
			v.get(*k)
				.and_then(Value::as_str)
				.is_some_and(|t| !t.trim().is_empty())
		})
	};
	#[expect(clippy::cast_precision_loss, reason = "a song's length in seconds is small")]
	let wanted = duration_s as f64;
	list.iter()
		.filter(has_lyrics)
		.filter(|v| duration_s == 0 || (length(v) - wanted).abs() <= 5.0)
		.min_by(|a, b| (length(a) - wanted).abs().total_cmp(&(length(b) - wanted).abs()))
}

/// The lyrics of an lrclib record: timed when it has them.
fn from_record(record: &Value, uri: &str) -> Option<Lyrics> {
	let text = |key: &str| {
		record
			.get(key)
			.and_then(Value::as_str)
			.filter(|t| !t.trim().is_empty())
	};
	let lines = if let Some(synced) = text("syncedLyrics") {
		parse_lrc(synced)
	} else {
		text("plainLyrics")?
			.lines()
			.map(str::trim)
			.filter(|l| !l.is_empty())
			.map(|l| Line {
				at_ms: None,
				text: l.to_owned(),
			})
			.collect()
	};
	(!lines.is_empty()).then(|| Lyrics {
		uri: uri.to_owned(),
		lines,
	})
}

/// Read LRC text: `[mm:ss.xx] words`, perhaps several times on one line. Lines without words
/// (empty, or only a music note) are dropped.
pub fn parse_lrc(text: &str) -> Vec<Line> {
	let mut lines = Vec::new();
	for raw in text.lines() {
		let mut rest = raw.trim();
		let mut times = Vec::new();
		while let Some(after) = rest.strip_prefix('[') {
			let Some(end) = after.find(']') else { break };
			if let Some(ms) = timestamp(&after[..end]) {
				times.push(ms);
			}
			rest = after[end + 1..].trim_start();
		}
		let words = rest.trim();
		// Lines of only music notes or dashes say nothing.
		if !words.chars().any(char::is_alphanumeric) || times.is_empty() {
			continue;
		}
		for at in times {
			lines.push(Line {
				at_ms: Some(at),
				text: words.to_owned(),
			});
		}
	}
	lines.sort_by_key(|l| l.at_ms);
	lines
}

/// `mm:ss`, `mm:ss.xx` or `mm:ss.xxx` in milliseconds.
fn timestamp(tag: &str) -> Option<u64> {
	let (minutes, seconds) = tag.split_once(':')?;
	let minutes: u64 = minutes.trim().parse().ok()?;
	let (whole, fraction) = seconds.split_once('.').unwrap_or((seconds, ""));
	let whole: u64 = whole.trim().parse().ok()?;
	let fraction_ms = match fraction.len() {
		0 => 0,
		1 => fraction.parse::<u64>().ok()? * 100,
		2 => fraction.parse::<u64>().ok()? * 10,
		_ => fraction.get(..3)?.parse::<u64>().ok()?,
	};
	Some(minutes * 60_000 + whole * 1000 + fraction_ms)
}

#[cfg(test)]
mod tests {
	use super::*;
	use serde_json::json;

	#[test]
	fn lrc_lines_are_read_in_time_order() {
		let lines = parse_lrc(
			"[ar: Someone]\n[00:12.50] First\n\n[00:05.1][01:00.123]Chorus\n[00:20]\n[00:30] ♪\nNo time",
		);
		assert_eq!(
			lines,
			[
				Line {
					at_ms: Some(5100),
					text: "Chorus".into()
				},
				Line {
					at_ms: Some(12_500),
					text: "First".into()
				},
				Line {
					at_ms: Some(60_123),
					text: "Chorus".into()
				},
			]
		);
		assert_eq!(timestamp("x:10"), None);
	}

	#[test]
	fn the_line_being_sung_follows_the_position() {
		let lyrics = Lyrics {
			uri: "u".into(),
			lines: parse_lrc("[00:01]One\n[00:03]Two"),
		};
		assert!(lyrics.timed());
		assert_eq!(lyrics.line_at(500), None);
		assert_eq!(lyrics.line_at(1000), Some(0));
		assert_eq!(lyrics.line_at(9000), Some(1));
	}

	#[test]
	fn records_give_timed_or_plain_lyrics() {
		let timed = json!({"syncedLyrics": "[00:01.00] Hello", "plainLyrics": "Hello"});
		assert!(from_record(&timed, "u").unwrap().timed());
		let plain = json!({"syncedLyrics": null, "plainLyrics": "Hello\n\nWorld"});
		let lyrics = from_record(&plain, "u").unwrap();
		assert!(!lyrics.timed());
		assert_eq!(lyrics.lines.len(), 2);
		assert_eq!(from_record(&json!({"plainLyrics": " "}), "u"), None);
	}

	#[test]
	fn the_search_result_closest_in_length_wins() {
		let list = [
			json!({"duration": 200.0, "plainLyrics": "far"}),
			json!({"duration": 181.0, "plainLyrics": "near"}),
			json!({"duration": 180.0, "plainLyrics": ""}),
		];
		assert_eq!(best_match(&list, 180).unwrap()["plainLyrics"], "near");
		assert_eq!(best_match(&list[..1], 180), None);
	}
}
