//! Talking to Spotify Soloist: starting it, and its local WebSocket API.
//!
//! Soloist plays the audio; this module sends it commands and turns what it reports into [`Event`]s.
//! The protocol is described at <https://developer.spotify.com/documentation/soloist/reference/websocket-api>.

use crate::config::Config;
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::ErrorKind;
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};

/// Exit code of a Soloist build that is more than 90 days old.
pub const EXIT_EXPIRED: i32 = 10;
/// How often the connection thread looks for commands to send while it waits for events.
const POLL: Duration = Duration::from_millis(100);
/// How often Soloist's log is read for news.
const LOG_POLL: Duration = Duration::from_millis(500);
/// How long to wait before connecting again after the connection was lost.
const RECONNECT_DELAY: Duration = Duration::from_secs(3);

/// Something Soloist reports. Unknown event types are kept as [`Event::Unknown`].
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
	/// Whether a Spotify account is connected to the device.
	AuthState {
		logged_in: bool,
		#[serde(default)]
		is_active: bool,
		#[serde(default)]
		device_name: String,
	},
	/// The whole playback state, sent on connect and for `get_state`.
	PlaybackState(PlaybackState),
	/// A new item started.
	TrackChanged {
		#[serde(default)]
		item: Option<Entity>,
	},
	/// Playing, paused, buffering or idle.
	PlaybackChanged { status: String },
	/// The volume, 0 to 100.
	VolumeChanged { volume: f64 },
	/// The device became active or inactive.
	DeviceChanged {
		is_active: bool,
		#[serde(default)]
		device_name: String,
	},
	/// What is being played from (album, playlist...).
	ContextChanged {
		#[serde(default)]
		context: Option<Value>,
	},
	/// Shuffle and repeat.
	OptionsChanged { options: Options },
	/// Where playback is, to count on from.
	PositionSync { position: Position },
	/// The queue, for `get_queue` and whenever it changes.
	QueueChanged {
		#[serde(default)]
		previous: Vec<QueueEntry>,
		#[serde(default)]
		upcoming: Vec<QueueEntry>,
	},
	/// A command was accepted (not necessarily carried out yet).
	CommandResult { command: String },
	/// A command was refused.
	Error { message: String },
	/// An event type this client does not know.
	#[serde(other)]
	Unknown,
}

/// The playback state as `playback_state` and `get_state` report it.
#[derive(Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(default)]
pub struct PlaybackState {
	pub status: String,
	pub item: Option<Entity>,
	/// What is being played from (album, playlist...), as Soloist describes it.
	pub context: Option<Value>,
	pub position: Option<Position>,
	pub volume: Option<f64>,
	pub is_active: bool,
	pub options: Option<Options>,
}

/// The URI of a context (album, playlist...), to play within it again.
pub fn context_uri(context: &Value) -> Option<String> {
	["/uri", "/entity/uri"]
		.iter()
		.find_map(|path| context.pointer(path).and_then(Value::as_str))
		.filter(|uri| uri.starts_with("spotify:"))
		.map(str::to_owned)
}

/// The name of a context (album, playlist...): its decorated name, its own name, or its URI.
pub fn context_name(context: &Value) -> Option<String> {
	[
		"/decorations/identity/name",
		"/entity/decorations/identity/name",
		"/name",
		"/uri",
		"/entity/uri",
	]
	.iter()
	.find_map(|path| context.pointer(path).and_then(Value::as_str))
	.or_else(|| context.as_str())
	.filter(|name| !name.is_empty())
	.map(str::to_owned)
}

/// Where playback was at a moment, and how fast it advances.
#[derive(Deserialize, Debug, Clone, Copy, Default, PartialEq)]
#[serde(default)]
pub struct Position {
	pub position_ms: f64,
	pub timestamp_ms: f64,
	pub speed: f64,
}

impl Position {
	/// The position at `now_ms` (milliseconds since 1970), counted on from the reported one.
	pub fn at(&self, now_ms: f64) -> u64 {
		let elapsed = (now_ms - self.timestamp_ms).max(0.0);
		let position = self.position_ms + elapsed * self.speed;
		// Positions are whole milliseconds well inside u64.
		#[expect(
			clippy::cast_possible_truncation,
			clippy::cast_sign_loss,
			reason = "clamped to >= 0"
		)]
		let ms = position.max(0.0) as u64;
		ms
	}
}

/// Shuffle and repeat.
#[derive(Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(default)]
pub struct Options {
	pub shuffle: bool,
	/// `off`, `context` or `track`.
	pub repeat: String,
}

/// One entry of the queue.
#[derive(Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(default)]
pub struct QueueEntry {
	pub uid: String,
	/// `context`, `queue` or `autoplay`.
	pub source: String,
	pub item: Option<Entity>,
}

/// A song, episode or other item as Soloist describes it.
#[derive(Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(default)]
pub struct Entity {
	pub uri: String,
	pub entity_type: String,
	pub decorations: Value,
}

impl Entity {
	/// The item's name.
	pub fn name(&self) -> String {
		name_of(&self.decorations).unwrap_or_default()
	}

	/// The names of its artists or creators, joined with commas.
	pub fn creators(&self) -> String {
		self.decorations
			.get("creators")
			.and_then(Value::as_array)
			.map_or_default(|list| {
				list.iter()
					.filter_map(creator_name)
					.collect::<Vec<_>>()
					.join(", ")
			})
	}

	/// The length of the item in milliseconds, when known.
	pub fn duration_ms(&self) -> Option<u64> {
		self.decorations
			.pointer("/playback/duration_ms")
			.and_then(Value::as_u64)
	}
}

/// The name in a decorations object: `identity.name`.
fn name_of(decorations: &Value) -> Option<String> {
	decorations
		.pointer("/identity/name")
		.and_then(Value::as_str)
		.map(str::to_owned)
}

/// A creator's name: creators may be entities, decorated entities or plain names.
fn creator_name(creator: &Value) -> Option<String> {
	if let Some(name) = creator.as_str() {
		return Some(name.to_owned());
	}
	[
		"/decorations/identity/name",
		"/entity/decorations/identity/name",
		"/identity/name",
		"/name",
	]
	.iter()
	.find_map(|path| creator.pointer(path).and_then(Value::as_str))
	.map(str::to_owned)
}

/// Build a command message: `{"type": "command", "command": name, ...fields}`.
pub fn command(name: &str, fields: &[(&str, Value)]) -> String {
	let mut message = json!({"type": "command", "command": name});
	for (key, value) in fields {
		message[*key] = value.clone();
	}
	message.to_string()
}

/// The commands that set a repeat mode (`off`, `context` or `track`), in the order Soloist needs them.
pub fn repeat_commands(mode: &str) -> Vec<String> {
	let set = |name: &str, on: bool| command(name, &[("enabled", json!(on))]);
	match mode {
		"context" => vec![set("set_repeat_track", false), set("set_repeat_context", true)],
		"track" => vec![set("set_repeat_context", false), set("set_repeat_track", true)],
		_ => vec![set("set_repeat_track", false), set("set_repeat_context", false)],
	}
}

/// What the connection thread reports.
#[derive(Debug, Clone, PartialEq)]
pub enum Report {
	/// Connected to Soloist.
	Connected,
	/// The connection could not be made or was lost; it is tried again.
	Disconnected(String),
	/// Soloist reported something.
	Event(Box<Event>),
}

/// A handle to send commands to Soloist; the connection lives in its own thread.
#[derive(Clone)]
pub struct Connection {
	commands: Sender<String>,
}

impl Connection {
	/// Send a command message (see [`command`]). Sent once connected; dropped if the client is closing.
	pub fn send(&self, message: String) {
		let _ = self.commands.send(message);
	}
}

/// Read the address Soloist's WebSocket listens on from `ws.addr` and `ws.port` in its data directory.
pub fn read_ws_address(data_dir: &Path) -> Option<SocketAddr> {
	let addr = std::fs::read_to_string(data_dir.join("ws.addr")).ok()?;
	parse_ws_address(
		&addr,
		std::fs::read_to_string(data_dir.join("ws.port")).ok().as_deref(),
	)
}

/// Combine the contents of `ws.addr` and `ws.port` into a socket address.
pub fn parse_ws_address(addr: &str, port: Option<&str>) -> Option<SocketAddr> {
	let addr = addr.trim().trim_start_matches("ws://").trim_end_matches('/');
	if let Ok(full) = addr.parse::<SocketAddr>() {
		return Some(full);
	}
	let port: u16 = port?.trim().parse().ok()?;
	let host = if addr.is_empty() || addr == "0.0.0.0" {
		"127.0.0.1"
	} else {
		addr
	};
	format!("{host}:{port}").parse().ok()
}

/// How Soloist is started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
	/// As a Spotify Connect device with the WebSocket API on.
	Daemon,
	/// Only to pair: wait for a Spotify app to choose the device, store the session, and exit.
	Pair,
}

/// The arguments to start Soloist with, from the settings. The API key comes separately.
pub fn daemon_args(config: &Config, mode: Mode) -> Vec<String> {
	let mut args = vec!["--device-name".to_owned(), config.device_name.clone()];
	args.extend([
		"--data-dir".to_owned(),
		config.soloist_data_dir().display().to_string(),
	]);
	if !config.cache_dir.trim().is_empty() {
		args.extend(["--cache-dir".to_owned(), config.cache_dir.trim().to_owned()]);
	}
	// Soloist refuses cache sizes between 1 and 99 MB.
	if config.cache_size_mb > 0 {
		args.extend([
			"--cache-size".to_owned(),
			config.cache_size_mb.max(100).to_string(),
		]);
	}
	if config.verbose_log {
		args.push("--verbose".to_owned());
	}
	match mode {
		Mode::Daemon => {
			if let Some(volume) = config.initial_volume.or(config.last_volume) {
				args.extend(["--initial-volume".to_owned(), volume.min(100).to_string()]);
			}
			if !config.audio_device.is_empty() {
				args.extend(["--audio-device".to_owned(), config.audio_device.clone()]);
			}
			args.extend(["--ws".to_owned(), config.ws_address.clone()]);
		}
		Mode::Pair => args.push("--pair".to_owned()),
	}
	args
}

/// Why Soloist could not be started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartError {
	/// There is no `soloist.exe` yet.
	NotInstalled,
	/// There is no API key yet.
	NoKey,
	/// The build is more than 90 days old.
	Expired,
	Failed(String),
}

impl StartError {
	/// The reason in words.
	pub fn text(&self) -> String {
		match self {
			Self::NotInstalled => crate::strings::SOLOIST_NOT_INSTALLED.into(),
			Self::NoKey => crate::strings::SOLOIST_NO_KEY.into(),
			Self::Expired => crate::strings::SOLOIST_EXPIRED.into(),
			Self::Failed(reason) => reason.clone(),
		}
	}
}

/// Start Soloist in `mode`, its output going to `accessify.log` in its data directory.
fn spawn(config: &Config, mode: Mode) -> Result<Child, StartError> {
	let path = config.soloist_path.trim();
	if path.is_empty() || !Path::new(path).exists() {
		return Err(StartError::NotInstalled);
	}
	let api_key = config.effective_api_key();
	if api_key.is_empty() {
		return Err(StartError::NoKey);
	}
	let failed = |e: std::io::Error| StartError::Failed(e.to_string());
	let data_dir = config.soloist_data_dir();
	std::fs::create_dir_all(&data_dir).map_err(failed)?;
	// Old address files of a Soloist that did not shut down cleanly would point nowhere.
	let _ = std::fs::remove_file(data_dir.join("ws.addr"));
	let _ = std::fs::remove_file(data_dir.join("ws.port"));
	let log = std::fs::File::create(data_dir.join("accessify.log")).map_err(failed)?;
	let log_err = log.try_clone().map_err(failed)?;
	let mut command = Command::new(path);
	command
		.args(daemon_args(config, mode))
		.arg("--api-key")
		.arg(&api_key);
	command.stdin(Stdio::null()).stdout(log).stderr(log_err);
	hide_console(&mut command);
	command
		.spawn()
		.map_err(|e| StartError::Failed(format!("Soloist could not be started: {e}")))
}

/// What Soloist's log tells that its WebSocket doesn't.
#[derive(Debug, Clone, PartialEq)]
pub enum LogNote {
	/// The build's version, "2.0.0.23".
	Version(String),
	/// Days until the build stops working.
	ExpiresIn(u32),
	/// Soloist could not log in to Spotify, and why ("make sure the API key is valid").
	LoginFailed(String),
	/// What Soloist streams, written when it opens the sound for a song: "flac", "vorbis"...
	Codec(String),
	/// Bits per second, as the codec states it (FLAC states 700000 whatever the song).
	Bitrate(u32),
	/// Bits per second the song's file averages, written just before Soloist opens the sound for it.
	AverageBitrate(u32),
	/// Hertz.
	SampleRate(u32),
	/// The song's loudness in dB, written just before Soloist opens the sound for it.
	Loudness(f64),
	/// The format Windows runs the output device at: hertz and bits per sample.
	DeviceFormat { hertz: u32, bits: u32 },
	/// The sound ran dry and waits for data (`true`), or has enough again (`false`).
	Buffering(bool),
}

/// Reads Soloist's log line by line, keeping what a block of several lines needs.
#[derive(Debug, Default)]
pub struct LogReader {
	/// Inside the block that describes the output device's format.
	in_device_format: bool,
	device_hertz: Option<u32>,
}

impl LogReader {
	/// What `line` says, if it is one of the lines the app cares about.
	pub fn read(&mut self, line: &str) -> Option<LogNote> {
		// The lines of a block start with spaces; every other line starts with the time.
		if line.starts_with(char::is_whitespace) {
			if !self.in_device_format {
				return None;
			}
			let (name, value) = line.trim().split_once(": ")?;
			let value: u32 = value.trim().parse().ok()?;
			match name {
				"nSamplesPerSec" => self.device_hertz = Some(value),
				"wBitsPerSample" => {
					self.in_device_format = false;
					return Some(LogNote::DeviceFormat {
						hertz: self.device_hertz.take()?,
						bits: value,
					});
				}
				_ => {}
			}
			return None;
		}
		self.in_device_format = log_message(line).trim() == "Audio engine device format:";
		self.device_hertz = None;
		log_note(line)
	}
}

/// What a line of Soloist's log says, if it is one of the lines the app cares about.
///
/// Lines look like `2026-12-12 01:53:48.675: client expires in 89 days`.
pub fn log_note(line: &str) -> Option<LogNote> {
	let text = log_message(line).trim();
	if let Some(rest) = text.strip_prefix("FileStreamer file average bitrate: ") {
		// Files read ahead for later songs say 0.
		return rest
			.trim()
			.parse()
			.ok()
			.filter(|b| *b > 0)
			.map(LogNote::AverageBitrate);
	}
	if let Some(rest) = text.strip_prefix("Create GainCalculator with loudness: ") {
		return rest
			.split("dB")
			.next()?
			.trim()
			.parse()
			.ok()
			.map(LogNote::Loudness);
	}
	if text.starts_with("Audio@") {
		if text.ends_with(" is not buffering") {
			return Some(LogNote::Buffering(false));
		}
		if text.ends_with(" is buffering") {
			return Some(LogNote::Buffering(true));
		}
	}
	if let Some(reason) = text.strip_prefix("login failed:") {
		return Some(LogNote::LoginFailed(reason.trim().to_owned()));
	}
	if let Some(codec) = text.strip_prefix("codec: ") {
		return Some(LogNote::Codec(codec.trim().to_owned()));
	}
	if let Some(rest) = text.strip_prefix("bitrate: ") {
		return rest
			.strip_suffix("bits/s")?
			.trim()
			.parse()
			.ok()
			.map(LogNote::Bitrate);
	}
	if let Some(rest) = text.strip_prefix("sample rate: ") {
		return rest
			.strip_suffix("Hz")?
			.trim()
			.parse()
			.ok()
			.map(LogNote::SampleRate);
	}
	if let Some(rest) = text.strip_prefix("client expires in ") {
		return rest
			.split_whitespace()
			.next()?
			.parse()
			.ok()
			.map(LogNote::ExpiresIn);
	}
	let version = text.strip_prefix("soloist ")?.split_whitespace().next()?;
	version
		.chars()
		.all(|c| c.is_ascii_digit() || c == '.')
		.then(|| LogNote::Version(version.to_owned()))
}

/// A log line without its time and source.
///
/// Soloist writes `2026-12-12 01:53:48.675: text`, or with `--verbose`
/// `20:29:47.341 I [/f:128                          ] text`.
fn log_message(line: &str) -> &str {
	let bytes = line.as_bytes();
	let verbose =
		bytes.len() > 15 && bytes[2] == b':' && bytes[5] == b':' && bytes[8] == b'.' && bytes[12] == b' ';
	if verbose && let Some(end) = line.find("] ") {
		return &line[end + 2..];
	}
	line.split_once(": ").map_or(line, |(_, rest)| rest)
}

/// Follow Soloist's log in a thread of its own while `alive` says so, calling `note` for each line
/// [`log_note`] understands.
pub fn watch_log<A, N>(config: &Config, alive: A, note: N)
where
	A: Fn() -> bool + Send + 'static,
	N: Fn(LogNote) + Send + 'static,
{
	use std::io::{Read, Seek, SeekFrom};
	let path = config.soloist_data_dir().join("accessify.log");
	std::thread::spawn(move || {
		let mut offset = 0;
		let mut pending = Vec::new();
		let mut reader = LogReader::default();
		while alive() {
			if let Ok(mut file) = std::fs::File::open(&path) {
				// A new Soloist starts a new log.
				if file.metadata().map_or(0, |m| m.len()) < offset {
					offset = 0;
					pending.clear();
				}
				if file.seek(SeekFrom::Start(offset)).is_ok()
					&& let Ok(count) = file.read_to_end(&mut pending)
				{
					offset += count as u64;
				}
				// Only whole lines; a line still being written is read next time.
				while let Some(end) = pending.iter().position(|b| *b == b'\n') {
					let line: Vec<u8> = pending.drain(..=end).collect();
					let text = String::from_utf8_lossy(&line);
					if let Some(found) = reader.read(text.trim_end_matches(['\r', '\n'])) {
						note(found);
					}
				}
			}
			std::thread::sleep(LOG_POLL);
		}
	});
}

/// Why Soloist exited early.
fn exit_reason(status: std::process::ExitStatus, config: &Config) -> StartError {
	match status.code() {
		Some(EXIT_EXPIRED) => StartError::Expired,
		_ => StartError::Failed(format!(
			"Soloist stopped ({status}). The API key may be wrong, or another Soloist may be using its data \
			folder. Details are in accessify.log in {}.",
			config.soloist_data_dir().display()
		)),
	}
}

/// Pair again: start Soloist with `--pair` and wait until a Spotify app chooses the device.
///
/// Soloist replaces the stored session and exits. No other Soloist may use the data directory meanwhile.
pub fn pair(config: &Config) -> Result<(), StartError> {
	let mut child = spawn(config, Mode::Pair)?;
	let deadline = Instant::now() + Duration::from_secs(config.pair_timeout_seconds);
	loop {
		if let Some(status) = child.try_wait().map_err(|e| StartError::Failed(e.to_string()))? {
			return if status.success() {
				Ok(())
			} else {
				Err(exit_reason(status, config))
			};
		}
		if Instant::now() > deadline {
			let _ = child.kill();
			return Err(StartError::Failed(crate::strings::PAIR_TIMED_OUT.into()));
		}
		std::thread::sleep(POLL);
	}
}

/// Start Soloist with the WebSocket API on, and wait until it says where it listens.
///
/// Returns the running process (to stop when the client closes) and the address.
pub fn start(config: &Config) -> Result<(Child, SocketAddr), StartError> {
	let mut child = spawn(config, Mode::Daemon)?;
	let data_dir = config.soloist_data_dir();
	let deadline = Instant::now() + Duration::from_secs(config.start_timeout_seconds);
	loop {
		if let Some(status) = child.try_wait().map_err(|e| StartError::Failed(e.to_string()))? {
			return Err(exit_reason(status, config));
		}
		if let Some(address) = read_ws_address(&data_dir) {
			return Ok((child, address));
		}
		if Instant::now() > deadline {
			let _ = child.kill();
			return Err(StartError::Failed(
				"Soloist did not open its WebSocket in time.".into(),
			));
		}
		std::thread::sleep(POLL);
	}
}

#[cfg(windows)]
fn hide_console(command: &mut Command) {
	use std::os::windows::process::CommandExt;
	/// `CREATE_NO_WINDOW`: Soloist is a console program; no black window should appear.
	const CREATE_NO_WINDOW: u32 = 0x0800_0000;
	command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_console(_command: &mut Command) {}

/// Connect to Soloist at the address `find` gives, in a thread of its own, reconnecting when lost.
///
/// `report` is called from that thread for everything that happens. On connect the thread asks
/// whether Soloist is logged in; the app asks for the rest once it is.
pub fn connect<F, R>(find: F, report: R) -> Connection
where
	F: Fn() -> Option<SocketAddr> + Send + 'static,
	R: Fn(Report) + Send + 'static,
{
	let (commands, receiver) = channel::<String>();
	std::thread::spawn(move || {
		loop {
			let reason = match find() {
				Some(address) => match run(address, &receiver, &report) {
					Ok(()) => return,
					Err(reason) => reason,
				},
				None => "Soloist's WebSocket address is not there yet.".into(),
			};
			report(Report::Disconnected(reason));
			// Commands given while disconnected are stale by the time it reconnects.
			while receiver.try_recv().is_ok() {}
			std::thread::sleep(RECONNECT_DELAY);
		}
	});
	Connection { commands }
}

/// Run one connection until it fails (`Err` with the reason) or the client closes (`Ok`).
fn run<R: Fn(Report)>(address: SocketAddr, commands: &Receiver<String>, report: &R) -> Result<(), String> {
	let stream = TcpStream::connect_timeout(&address, Duration::from_secs(3)).map_err(|e| e.to_string())?;
	let (mut socket, _) =
		tungstenite::client(format!("ws://{address}/"), stream).map_err(|e| e.to_string())?;
	socket
		.get_ref()
		.set_read_timeout(Some(POLL))
		.map_err(|e| e.to_string())?;
	report(Report::Connected);
	// Only the sign-in state: Soloist refuses everything else until it is logged in to Spotify.
	// The app asks for the rest once it is.
	socket
		.send(tungstenite::Message::text(command("get_auth_state", &[])))
		.map_err(|e| e.to_string())?;
	loop {
		loop {
			match commands.try_recv() {
				Ok(message) => socket
					.send(tungstenite::Message::text(message))
					.map_err(|e| e.to_string())?,
				Err(TryRecvError::Empty) => break,
				Err(TryRecvError::Disconnected) => return Ok(()),
			}
		}
		match socket.read() {
			Ok(tungstenite::Message::Text(text)) => {
				if let Ok(event) = serde_json::from_str::<Event>(text.as_str()) {
					report(Report::Event(Box::new(event)));
				}
			}
			Ok(tungstenite::Message::Close(_)) => return Err("Soloist closed the connection.".into()),
			Ok(_) => {}
			Err(tungstenite::Error::Io(e))
				if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
			Err(e) => return Err(e.to_string()),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn event(text: &str) -> Event {
		serde_json::from_str(text).unwrap()
	}

	#[test]
	fn auth_state_is_read() {
		assert_eq!(
			event(r#"{"type":"auth_state","logged_in":true,"is_active":false,"device_name":"Kamar"}"#),
			Event::AuthState {
				logged_in: true,
				is_active: false,
				device_name: "Kamar".into()
			}
		);
	}

	#[test]
	fn playback_state_is_read_with_its_item() {
		let text = r#"{"type":"playback_state","status":"playing","volume":40,"is_active":true,
			"position":{"position_ms":1000,"timestamp_ms":5000,"speed":1.0},
			"options":{"shuffle":true,"repeat":"context","playback_speed":1.0,"modes":[]},
			"item":{"uri":"spotify:track:1","entity_type":"track","decorations":{
				"identity":{"name":"Lagu"},"creators":[{"decorations":{"identity":{"name":"Penyanyi"}}}],
				"playback":{"duration_ms":201000}}},
			"available_actions":[]}"#;
		let Event::PlaybackState(state) = event(text) else {
			panic!("not a playback state")
		};
		assert_eq!(state.status, "playing");
		assert_eq!(state.volume, Some(40.0));
		let item = state.item.unwrap();
		assert_eq!(item.name(), "Lagu");
		assert_eq!(item.creators(), "Penyanyi");
		assert_eq!(item.duration_ms(), Some(201_000));
		assert_eq!(state.options.unwrap().repeat, "context");
	}

	#[test]
	fn creators_may_be_plain_names_or_entities() {
		let entity = Entity {
			decorations: json!({"creators": ["A", {"name": "B"}, {"entity": {"decorations": {"identity": {"name": "C"}}}}]}),
			..Entity::default()
		};
		assert_eq!(entity.creators(), "A, B, C");
	}

	#[test]
	fn queue_and_errors_are_read() {
		let Event::QueueChanged { upcoming, previous } = event(
			r#"{"type":"queue_changed","previous":[],"upcoming":[{"uid":"u","source":"queue",
				"item":{"uri":"spotify:track:2","entity_type":"track","decorations":{"identity":{"name":"Next"}}}}]}"#,
		) else {
			panic!("not a queue")
		};
		assert_eq!(previous, []);
		assert_eq!(upcoming[0].item.as_ref().unwrap().name(), "Next");
		assert_eq!(
			event(r#"{"type":"error","message":"nope"}"#),
			Event::Error {
				message: "nope".into()
			}
		);
		assert_eq!(event(r#"{"type":"something_new","x":1}"#), Event::Unknown);
	}

	#[test]
	fn position_counts_on_from_the_report() {
		let position = Position {
			position_ms: 1000.0,
			timestamp_ms: 5000.0,
			speed: 1.0,
		};
		assert_eq!(position.at(7000.0), 3000);
		assert_eq!(
			Position {
				speed: 0.0,
				..position
			}
			.at(7000.0),
			1000
		);
		assert_eq!(position.at(4000.0), 1000);
	}

	#[test]
	fn commands_are_built_as_soloist_expects() {
		let message: Value = serde_json::from_str(&command("seek", &[("position_ms", json!(5000))])).unwrap();
		assert_eq!(
			message,
			json!({"type": "command", "command": "seek", "position_ms": 5000})
		);
	}

	#[test]
	fn repeat_modes_turn_the_other_mode_off_first() {
		let names = |mode| {
			repeat_commands(mode)
				.iter()
				.map(|m| {
					let v: Value = serde_json::from_str(m).unwrap();
					format!("{}={}", v["command"].as_str().unwrap(), v["enabled"])
				})
				.collect::<Vec<_>>()
		};
		assert_eq!(
			names("context"),
			["set_repeat_track=false", "set_repeat_context=true"]
		);
		assert_eq!(
			names("track"),
			["set_repeat_context=false", "set_repeat_track=true"]
		);
		assert_eq!(
			names("off"),
			["set_repeat_track=false", "set_repeat_context=false"]
		);
	}

	#[test]
	fn ws_address_files_are_combined() {
		assert_eq!(
			parse_ws_address("127.0.0.1\n", Some("9090\n")),
			"127.0.0.1:9090".parse().ok()
		);
		assert_eq!(
			parse_ws_address("127.0.0.1:9091", None),
			"127.0.0.1:9091".parse().ok()
		);
		assert_eq!(
			parse_ws_address("ws://127.0.0.1:9092/", None),
			"127.0.0.1:9092".parse().ok()
		);
		assert_eq!(
			parse_ws_address("0.0.0.0", Some("9093")),
			"127.0.0.1:9093".parse().ok()
		);
		assert_eq!(parse_ws_address("127.0.0.1", None), None);
	}

	#[test]
	fn daemon_arguments_follow_the_settings() {
		let config = Config {
			device_name: "Kamar".into(),
			data_dir: "D:\\data".into(),
			..Config::default()
		};
		assert_eq!(
			daemon_args(&config, Mode::Daemon),
			[
				"--device-name",
				"Kamar",
				"--data-dir",
				"D:\\data",
				"--ws",
				"127.0.0.1:0"
			]
		);
		let config = Config {
			cache_dir: "D:\\cache".into(),
			cache_size_mb: 50,
			initial_volume: Some(140),
			verbose_log: true,
			audio_device: "{0.0.0.00000000}.{abc}".into(),
			..config
		};
		assert_eq!(
			daemon_args(&config, Mode::Daemon),
			[
				"--device-name",
				"Kamar",
				"--data-dir",
				"D:\\data",
				"--cache-dir",
				"D:\\cache",
				"--cache-size",
				"100",
				"--verbose",
				"--initial-volume",
				"100",
				"--audio-device",
				"{0.0.0.00000000}.{abc}",
				"--ws",
				"127.0.0.1:0"
			]
		);
		// Without a starting volume, Soloist starts at the one it had last.
		let last = Config {
			initial_volume: None,
			last_volume: Some(62),
			..config.clone()
		};
		let args = daemon_args(&last, Mode::Daemon);
		let at = args.iter().position(|a| a == "--initial-volume").unwrap();
		assert_eq!(args[at + 1], "62");
		let pair = daemon_args(&config, Mode::Pair);
		assert_eq!(pair.last().map(String::as_str), Some("--pair"));
		assert!(
			!pair
				.iter()
				.any(|a| a == "--ws" || a == "--initial-volume" || a == "--audio-device")
		);
	}

	#[test]
	fn log_lines_tell_version_expiry_and_login_failures() {
		assert_eq!(
			log_note(
				"2026-12-12 01:53:48.675: soloist 2.0.0.23 build 1796990543 (20261211) (g9ed) (windows/x86_64)"
			),
			Some(LogNote::Version("2.0.0.23".into()))
		);
		assert_eq!(
			log_note("2026-12-12 01:53:48.677: client expires in 89 days"),
			Some(LogNote::ExpiresIn(89))
		);
		assert_eq!(
			log_note("2026-12-12 01:46:53.821: login failed: make sure the API key is valid\r\n"),
			Some(LogNote::LoginFailed("make sure the API key is valid".into()))
		);
		assert_eq!(
			log_note("1:     codec: flac"),
			Some(LogNote::Codec("flac".into()))
		);
		// With --verbose every line starts with the time, a level and the source.
		let verbose = |text: &str| format!("20:29:50.533 I [/f:347                          ] {text}");
		assert_eq!(
			log_note(&verbose("    codec: flac")),
			Some(LogNote::Codec("flac".into()))
		);
		assert_eq!(
			log_note(&verbose("client expires in 89 days")),
			Some(LogNote::ExpiresIn(89))
		);
		assert_eq!(
			log_note(&verbose("soloist 2.0.0.23 build 1796990543 (20261211)")),
			Some(LogNote::Version("2.0.0.23".into()))
		);
		assert_eq!(
			log_note(&verbose("login failed: make sure the API key is valid")),
			Some(LogNote::LoginFailed("make sure the API key is valid".into()))
		);
		assert_eq!(
			log_note(&verbose("FileStreamer file average bitrate: 896320")),
			Some(LogNote::AverageBitrate(896_320))
		);
		assert_eq!(log_note(&verbose("    sample format: 32-bit-float-pcm")), None);
		assert_eq!(log_note(&verbose("FileStreamer file average bitrate: 0")), None);
		assert_eq!(
			log_note(&verbose(
				"Create GainCalculator with loudness: -8.193059dB, true peak: -8.193059dB, is_speech: false"
			)),
			Some(LogNote::Loudness(-8.193_059))
		);
		assert_eq!(
			log_note(&verbose("Audio@000001795040B640 is buffering")),
			Some(LogNote::Buffering(true))
		);
		assert_eq!(
			log_note(&verbose("Audio@000001795040B640 is not buffering")),
			Some(LogNote::Buffering(false))
		);
	}

	#[test]
	fn the_output_device_format_is_read_from_its_block() {
		let mut reader = LogReader::default();
		let lines = [
			"20:29:50.585 I [/f:315   ] Audio engine mix format:",
			"      WAVEFORMATEXTENSIBLE {",
			"          nSamplesPerSec: 48000",
			"          wBitsPerSample: 32",
			"20:29:50.585 I [/f:315   ] Audio engine device format:",
			"      WAVEFORMATEXTENSIBLE {",
			"        Format (",
			"          nChannels: 2",
			"          nSamplesPerSec: 48000",
			"          wBitsPerSample: 16",
			"           wValidBitsPerSample / wSamplesPerBlock / wReserved: 16",
			"20:29:50.590 I [/f:315   ] Selected format for audio playback:",
			"          nSamplesPerSec: 44100",
			"          wBitsPerSample: 32",
		];
		let notes: Vec<LogNote> = lines.iter().filter_map(|line| reader.read(line)).collect();
		assert_eq!(
			notes,
			[LogNote::DeviceFormat {
				hertz: 48_000,
				bits: 16
			}]
		);
		assert_eq!(
			log_note("1:     bitrate: 1411200 bits/s"),
			Some(LogNote::Bitrate(1_411_200))
		);
		assert_eq!(
			log_note("1:     sample rate: 44100 Hz"),
			Some(LogNote::SampleRate(44_100))
		);
		assert_eq!(log_note("1:     bitrate: many bits/s"), None);
		assert_eq!(log_note("2026-12-12 01:53:49.005: running"), None);
		assert_eq!(log_note("2026-12-12 01:53:49.005: soloist is waiting"), None);
	}

	#[test]
	fn the_log_is_followed_line_by_line() {
		use std::io::Write;
		let dir = std::env::temp_dir().join(format!("accessify-log-{}", std::process::id()));
		std::fs::create_dir_all(&dir).unwrap();
		let config = Config {
			data_dir: dir.display().to_string(),
			..Config::default()
		};
		let mut log = std::fs::File::create(dir.join("accessify.log")).unwrap();
		write!(
			log,
			"1: soloist 2.0.0.23 build 1\n1: running\n1: login failed: no"
		)
		.unwrap();
		let (notes, received) = channel();
		let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
		let running = std::sync::Arc::clone(&stop);
		watch_log(
			&config,
			move || !running.load(std::sync::atomic::Ordering::Relaxed),
			move |n| notes.send(n).unwrap(),
		);
		let wait = Duration::from_secs(5);
		assert_eq!(
			received.recv_timeout(wait).unwrap(),
			LogNote::Version("2.0.0.23".into())
		);
		writeln!(log, " key").unwrap();
		assert_eq!(
			received.recv_timeout(wait).unwrap(),
			LogNote::LoginFailed("no key".into())
		);
		stop.store(true, std::sync::atomic::Ordering::Relaxed);
		drop(log);
		let _ = std::fs::remove_dir_all(&dir);
	}

	#[test]
	fn pairing_explains_a_missing_api_key() {
		let exe = std::env::current_exe().unwrap().display().to_string();
		let config = Config {
			soloist_path: exe,
			api_key: String::new(),
			..Config::default()
		};
		if std::env::var_os("SOLOIST_API_KEY").is_none() {
			assert_eq!(pair(&config).unwrap_err(), StartError::NoKey);
		}
	}

	#[test]
	fn start_explains_a_missing_executable() {
		let config = Config {
			soloist_path: String::new(),
			..Config::default()
		};
		assert_eq!(start(&config).unwrap_err(), StartError::NotInstalled);
		assert_eq!(StartError::Failed("x".into()).text(), "x");
	}

	#[test]
	fn connection_talks_to_a_websocket_server() {
		let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
		let address = listener.local_addr().unwrap();
		let server = std::thread::spawn(move || {
			let (stream, _) = listener.accept().unwrap();
			let mut socket = tungstenite::accept(stream).unwrap();
			socket
				.send(tungstenite::Message::text(
					r#"{"type":"auth_state","logged_in":true}"#,
				))
				.unwrap();
			let mut asked = Vec::new();
			while asked.len() < 2 {
				if let tungstenite::Message::Text(text) = socket.read().unwrap() {
					let v: Value = serde_json::from_str(text.as_str()).unwrap();
					asked.push(v["command"].as_str().unwrap().to_owned());
				}
			}
			asked
		});
		let (reports, received) = channel();
		let connection = connect(move || Some(address), move |r| reports.send(r).unwrap());
		connection.send(command("pause", &[]));
		assert_eq!(received.recv().unwrap(), Report::Connected);
		assert_eq!(
			received.recv().unwrap(),
			Report::Event(Box::new(Event::AuthState {
				logged_in: true,
				is_active: false,
				device_name: String::new()
			}))
		);
		assert_eq!(server.join().unwrap(), ["get_auth_state", "pause"]);
	}
}
