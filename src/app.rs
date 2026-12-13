//! The app: four panes drawn by speech alone, as in Delta. No Windows controls; every key comes here,
//! and everything the user hears goes out as an [`Effect`].
//!
//! Panes, in F6 order: the library (Search, Liked Songs, Playlists...), the main view (what was opened),
//! the now playing bar (Previous, Play, Next, Position, Volume...), and the queue panel when it is open.

use crate::config::Config;
use crate::effect::{Effect, Out, Sound, Source};
use crate::input::{Echo, TextField};
use crate::keys::KeyEvent;
use crate::list::{ListBox, ListKey};
use crate::model::{Item, Kind, Link, Page, duration};
use crate::playback::{Change, Playback, cycle_repeat, repeat_word};
use crate::settings::{self, Act, Applied, Ctl, Id, Setting};
use crate::soloist::{Report, StartError, command, repeat_commands};
use crate::strings as s;
use serde_json::json;

/// What reaches the app: keys, and answers from the background.
#[derive(Debug)]
pub enum Event {
	Key(KeyEvent),
	Soloist(Report),
	/// Soloist was started, or found running (`false`: not started by the client), or could not be.
	Started(Result<bool, StartError>),
	/// Soloist was downloaded: the path of its `soloist.exe`.
	Installed(Result<std::path::PathBuf, String>),
	Loaded {
		request: u64,
		result: Result<Page, String>,
	},
	SignedIn(Result<(), String>),
	Paired(Result<(), StartError>),
	/// Whether the firewall lets phones on the home network reach Soloist.
	FirewallChecked(bool),
	FirewallAllowed(Result<(), String>),
	/// The output devices, to choose from.
	AudioDevices(Result<Vec<crate::audio::Device>, String>),
	Notice(String),
	/// A media key of the keyboard, pressed in any window.
	Media(crate::keys::MediaKey),
	/// GitHub's answer about a newer Accessify; `manual` when the user asked.
	UpdateChecked {
		result: Result<Option<crate::updater::Release>, String>,
		manual: bool,
	},
	/// The new Accessify is in place (its path), or why not.
	Updated(Result<std::path::PathBuf, String>),
	/// Something Soloist wrote in its log.
	SoloistLog(crate::soloist::LogNote),
	/// The Web API's answer to `Effect::Web` or `Effect::WebAll`.
	Web {
		then: Box<Then>,
		result: Result<serde_json::Value, String>,
	},
	/// lrclib's answer for a song: its lyrics, none, or why it failed.
	Lyrics {
		uri: String,
		result: Result<Option<crate::lyrics::Lyrics>, String>,
	},
	/// A quarter of a second went by.
	Tick,
}

/// What was playing before Soloist restarted, to go on with.
#[derive(Debug, Clone)]
struct Resume {
	uri: String,
	context: Option<String>,
	position_ms: u64,
	/// The new Soloist is running, so its events are not the old one's.
	armed: bool,
}

/// How far Soloist got.
#[derive(Debug, Clone, PartialEq, Eq)]
enum SoloistState {
	Starting,
	Running,
	NotInstalled,
	Installing,
	NoKey,
	Failed(String),
}

/// The four panes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
	Library,
	Main,
	Player,
	Queue,
}

impl Pane {
	fn name(self) -> &'static str {
		match self {
			Self::Library => s::PANE_LIBRARY,
			Self::Main => s::PANE_MAIN,
			Self::Player => s::PANE_PLAYER,
			Self::Queue => s::PANE_QUEUE,
		}
	}
}

/// An entry of the library pane.
#[derive(Debug, Clone, PartialEq)]
enum LibEntry {
	Search,
	Liked,
	Playlists,
	Albums,
	Podcasts,
	Episodes,
	Audiobooks,
	Artists,
	Dj,
	Recent,
	TopTracks,
	TopArtists,
	NewReleases,
	SignIn,
	Setup,
	Pair,
	Settings,
	Help,
}

/// The parts of the search view, in Tab order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SearchPart {
	Field,
	Kind,
	Results,
}

/// What a row of a view's list is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
	Item(usize),
	More,
	Message,
}

/// A list in the main pane; Back returns to the one below.
struct View {
	title: String,
	/// `None` for the search view before anything was searched.
	source: Option<Source>,
	is_search: bool,
	items: Vec<Item>,
	next: Option<u32>,
	/// Stands in for the items: loading, empty, failed.
	message: Option<String>,
	request: u64,
	/// The next page is on its way.
	appending: bool,
	rows: Vec<Row>,
	list: ListBox,
	/// The item opened in this view (a playlist, album...).
	opened: Option<Item>,
	/// Enter plays the song and the ones after it (top songs, recently played).
	plays_through: bool,
}

impl View {
	fn new(title: &str, source: Option<Source>, is_search: bool) -> Self {
		let message = if source.is_some() {
			Some(s::LOADING.to_owned())
		} else {
			None
		};
		let mut view = Self {
			title: title.into(),
			source,
			is_search,
			items: Vec::new(),
			next: None,
			message,
			request: 0,
			appending: false,
			rows: Vec::new(),
			list: ListBox::default(),
			opened: None,
			plays_through: false,
		};
		view.rebuild();
		view
	}

	fn rebuild(&mut self) {
		let mut rows = Vec::new();
		let mut labels = Vec::new();
		if let Some(message) = &self.message {
			rows.push(Row::Message);
			labels.push(message.clone());
		}
		for (index, item) in self.items.iter().enumerate() {
			rows.push(Row::Item(index));
			labels.push(item.row());
		}
		if self.next.is_some() {
			rows.push(Row::More);
			labels.push(s::LOAD_MORE.into());
		}
		self.rows = rows;
		self.list.set_rows(labels);
	}

	fn current_item(&self) -> Option<&Item> {
		match self.rows.get(self.list.current()?)? {
			Row::Item(index) => self.items.get(*index),
			_ => None,
		}
	}

	/// The context songs of this view play in: its playlist, album or show.
	fn context(&self) -> Option<String> {
		match &self.source {
			Some(Source::Path { context, .. }) => context.clone(),
			_ => None,
		}
	}
}

/// The controls of the now playing bar, in Tab order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Control {
	NowPlaying,
	Previous,
	PlayPause,
	Next,
	Position,
	Volume,
	Shuffle,
	Repeat,
	Device,
	Output,
	Quality,
	SongInfo,
	Lyrics,
	SleepTimer,
	Devices,
	Queue,
}

const CONTROLS: [Control; 16] = [
	Control::NowPlaying,
	Control::Previous,
	Control::PlayPause,
	Control::Next,
	Control::Position,
	Control::Volume,
	Control::Shuffle,
	Control::Repeat,
	Control::Device,
	Control::Output,
	Control::Quality,
	Control::SongInfo,
	Control::Lyrics,
	Control::SleepTimer,
	Control::Devices,
	Control::Queue,
];

/// What an entry of a menu does.
#[derive(Debug, Clone)]
enum MenuAction {
	Play(Item),
	Open(Item),
	Queue(Item),
	Album(Link),
	Artist(Link),
	/// A line to read (help).
	Read,
	SetupInstall,
	SetupKeyPage,
	SetupPaste,
	SetupNetwork,
	SetupSignIn,
	SetupPair,
	/// Download and install the newer Accessify.
	UpdateNow,
	/// Read what changed in the newer Accessify.
	UpdateNotes,
	/// Play on this output device (`None`: the system's default), given as ID and name.
	Output(Option<(String, String)>),
	Close,
	/// Save, like or follow it, or the reverse.
	Toggle(Item),
	/// Choose a playlist to add these to.
	AddTo(actions::Adding),
	AddToPlaylist {
		playlist: Link,
		adding: actions::Adding,
	},
	NewPlaylist(Option<actions::Adding>),
	EditPlaylist(Item),
	RemoveFromPlaylist,
	Duplicates(Item),
	/// Ask first; `Confirmed` does it.
	Confirm(actions::Pending),
	Confirmed(actions::Pending),
	CopyLink(Item),
	Info(Item),
	Lyrics(Item),
	/// Go to this point of the song (a line of its lyrics).
	Seek(u64),
	SingAlong,
	Sleep(actions::Sleep),
	SleepOff,
	/// Move playback to the device with this id.
	Device(String),
	/// Open a list that plays through: top songs of a time range.
	Top {
		title: String,
		path: String,
	},
}

/// A menu over the panes: an item's actions, the help, or the setup.
struct Menu {
	list: ListBox,
	actions: Vec<MenuAction>,
	/// The setup's entries change as its steps are done.
	is_setup: bool,
	/// A song's lyrics, whose Sing along row changes.
	is_lyrics: bool,
}

/// The settings dialog: which tab and control, and the text being edited.
struct SettingsDialog {
	tab: usize,
	index: usize,
	editing: Option<(Id, TextField)>,
}

/// The whole state of the app.
pub struct App {
	config: Config,
	out: Out,
	pane: Pane,
	queue_open: bool,
	library: ListBox,
	library_entries: Vec<LibEntry>,
	views: Vec<View>,
	search: TextField,
	search_kind: usize,
	search_part: SearchPart,
	control: usize,
	queue: ListBox,
	queue_items: Vec<Item>,
	menu: Option<Menu>,
	settings: Option<SettingsDialog>,
	playback: Playback,
	connected: bool,
	soloist_state: SoloistState,
	/// Whether phones on the home network may reach Soloist; `None` until checked.
	firewall_ok: Option<bool>,
	/// What to play again once Soloist restarted on another output device.
	resume: Option<Resume>,
	/// Why Soloist is not there, when it is not.
	soloist_note: Option<String>,
	/// The running Soloist's version and days left, from its log.
	soloist_version: Option<String>,
	soloist_days_left: Option<u32>,
	/// Spotify refused the API key at Soloist's last login.
	key_rejected: bool,
	/// The equalizer changed since Soloist last started: it takes it in when it starts again.
	eq_dirty: bool,
	/// What Soloist streams, from its log.
	codec: Option<String>,
	bitrate: Option<u32>,
	sample_rate: Option<u32>,
	/// The song's average bitrate, and the last one written (perhaps for a song read ahead).
	average_bitrate: Option<u32>,
	next_average: Option<u32>,
	/// The song's loudness, and the last one written.
	loudness: Option<f64>,
	next_loudness: Option<f64>,
	/// The output device's format in Windows: hertz and bits.
	device_format: Option<(u32, u32)>,
	/// When the sound opened for the song (to tell its first buffering from a stop), and the stops since.
	sound_opened_ms: f64,
	stalls: u32,
	/// DJ was asked for and hasn't started: Soloist going idle then means the account has no DJ.
	awaiting_dj: bool,
	/// The signed-in user's id, to know their own playlists.
	my_id: Option<String>,
	/// The lyrics of the song playing (or last asked for), and the last line Sing along spoke.
	lyrics: Option<crate::lyrics::Lyrics>,
	sung: Option<usize>,
	/// Show these lyrics when they arrive (the user asked for them).
	lyrics_to_show: Option<String>,
	sleep: Option<actions::Sleep>,
	/// The song taken out of a playlist last, to put back.
	undo: Option<actions::Removed>,
	form: Option<form::PlaylistForm>,
	/// The build expires soon: fetch the new one once nothing plays. Done at most once a run.
	soloist_update_due: bool,
	soloist_auto_updated: bool,
	/// A newer Accessify, when GitHub has one; and whether it is downloading.
	update: Option<crate::updater::Release>,
	updating: bool,
	signed_in: bool,
	pairing: bool,
	/// Soloist was started by the client, so the client can stop it to pair.
	owns_soloist: bool,
	request: u64,
	paste: Box<dyn Fn() -> Option<String>>,
	now: Box<dyn Fn() -> f64>,
}

impl App {
	/// The app for these settings; `paste` reads the clipboard, `now` gives milliseconds since 1970.
	pub fn new(
		config: Config,
		signed_in: bool,
		paste: Box<dyn Fn() -> Option<String>>,
		now: Box<dyn Fn() -> f64>,
	) -> Self {
		let mut app = Self {
			config,
			out: Out::default(),
			pane: Pane::Library,
			queue_open: false,
			library: ListBox::default(),
			library_entries: Vec::new(),
			views: vec![View::new(s::LIB_SEARCH, None, true)],
			search: TextField::default(),
			search_kind: 0,
			search_part: SearchPart::Field,
			control: 0,
			queue: ListBox::default(),
			queue_items: Vec::new(),
			menu: None,
			settings: None,
			playback: Playback::default(),
			connected: false,
			soloist_state: SoloistState::Starting,
			firewall_ok: None,
			resume: None,
			soloist_note: Some(s::CONNECTING.into()),
			soloist_version: None,
			soloist_days_left: None,
			key_rejected: false,
			eq_dirty: false,
			codec: None,
			bitrate: None,
			sample_rate: None,
			average_bitrate: None,
			next_average: None,
			loudness: None,
			next_loudness: None,
			device_format: None,
			sound_opened_ms: 0.0,
			stalls: 0,
			awaiting_dj: false,
			my_id: None,
			lyrics: None,
			sung: None,
			lyrics_to_show: None,
			sleep: None,
			undo: None,
			form: None,
			soloist_update_due: false,
			soloist_auto_updated: false,
			update: None,
			updating: false,
			signed_in,
			pairing: false,
			owns_soloist: false,
			request: 0,
			paste,
			now,
		};
		app.rebuild_library();
		app.refresh_queue();
		app
	}

	/// What to do first: name the window, greet, and load the library.
	pub fn start(&mut self) -> Vec<Effect> {
		self.out.push(Effect::Title(s::WELCOME.into()));
		self.out.say(format!(
			"{}. {}. {}",
			s::WELCOME,
			s::PANE_LIBRARY,
			self.library.describe()
		));
		if !self.signed_in {
			self.open_setup();
		}
		if self.config.check_for_updates {
			self.out.push(Effect::CheckForUpdate { manual: false });
		}
		self.ask_who_i_am();
		self.take()
	}

	fn take(&mut self) -> Vec<Effect> {
		std::mem::take(&mut self.out.0)
	}

	/// Handle one event and return what to do.
	pub fn handle(&mut self, event: Event) -> Vec<Effect> {
		match event {
			Event::Key(key) => self.key(&key),
			Event::Media(key) => self.media_key(key),
			Event::Soloist(report) => self.soloist_report(report),
			Event::Started(Ok(owned)) => {
				self.owns_soloist = owned;
				self.soloist_state = SoloistState::Running;
				if owned {
					self.out.push(Effect::CheckFirewall);
				}
				if let Some(resume) = self.resume.as_mut() {
					resume.armed = true;
				}
				self.refresh_setup();
			}
			Event::AudioDevices(Ok(devices)) => self.open_output_menu(&devices),
			Event::AudioDevices(Err(reason)) => {
				self.out.sound(Sound::Error);
				self.out.say_now(reason);
			}
			Event::FirewallChecked(allowed) => {
				self.firewall_ok = Some(allowed);
				let setup_open = self.menu.as_ref().is_some_and(|m| m.is_setup);
				if !allowed && !setup_open && self.settings.is_none() && !self.playback.logged_in {
					// Nobody paired yet and phones can't see the device: the setup explains.
					self.open_setup();
				} else {
					self.refresh_setup();
				}
			}
			Event::FirewallAllowed(Ok(())) => {
				self.firewall_ok = Some(true);
				self.out.sound(Sound::Loaded);
				self.out.say(s::FIREWALL_ALLOWED);
				self.refresh_setup();
			}
			Event::FirewallAllowed(Err(reason)) => {
				self.out.sound(Sound::Error);
				self.out.say(reason);
			}
			Event::Started(Err(error)) => self.start_failed(&error),
			Event::Installed(Ok(path)) => {
				self.config.soloist_path = path.display().to_string();
				self.save_config();
				self.soloist_state = SoloistState::Starting;
				self.out.sound(Sound::Loaded);
				self.out.say(s::INSTALLED);
				self.out.push(Effect::RestartSoloist);
				self.refresh_setup();
			}
			Event::Installed(Err(reason)) => {
				self.soloist_state = SoloistState::NotInstalled;
				self.out.sound(Sound::Error);
				self.out.say(s::failed(&reason));
				self.refresh_setup();
			}
			Event::Loaded { request, result } => self.loaded(request, result),
			Event::SignedIn(Ok(())) => {
				self.signed_in = true;
				self.out.say(s::SIGNED_IN);
				self.my_id = None;
				self.ask_who_i_am();
				self.rebuild_library();
				self.refresh_setup();
				self.refresh_settings();
			}
			Event::SignedIn(Err(reason)) | Event::Notice(reason) => self.out.say(reason),
			Event::SoloistLog(note) => self.soloist_log(note),
			Event::Web { then, result } => self.web_done(*then, result),
			Event::Lyrics { uri, result } => self.lyrics_arrived(&uri, result),
			Event::Tick => self.tick(),
			Event::UpdateChecked { result, manual } => self.update_checked(result, manual),
			Event::Updated(Ok(path)) => {
				self.out.sound(Sound::Loaded);
				self.out.say_now(s::UPDATED);
				self.out.push(Effect::Relaunch(path));
			}
			Event::Updated(Err(reason)) => {
				self.updating = false;
				self.out.sound(Sound::Error);
				self.out.say(s::update_failed(&reason));
			}
			Event::Paired(result) => {
				self.pairing = false;
				self.out.say(match result {
					Ok(()) => s::PAIRED.to_owned(),
					Err(error) => s::pair_failed(&error.text()),
				});
			}
		}
		self.take()
	}

	// --- Library ---------------------------------------------------------------------

	fn rebuild_library(&mut self) {
		let mut entries = vec![
			LibEntry::Search,
			LibEntry::Liked,
			LibEntry::Playlists,
			LibEntry::Albums,
			LibEntry::Podcasts,
			LibEntry::Episodes,
			LibEntry::Audiobooks,
			LibEntry::Artists,
			LibEntry::Dj,
			LibEntry::Recent,
			LibEntry::TopTracks,
			LibEntry::TopArtists,
			LibEntry::NewReleases,
		];
		if !self.signed_in {
			entries.push(LibEntry::SignIn);
		}
		entries.extend([
			LibEntry::Setup,
			LibEntry::Pair,
			LibEntry::Settings,
			LibEntry::Help,
		]);
		let rows = entries.iter().map(library_row).collect();
		self.library_entries = entries;
		self.library.set_rows(rows);
	}

	fn activate_library(&mut self, row: usize) {
		let Some(entry) = self.library_entries.get(row).cloned() else {
			return;
		};
		let path = |title: &str, path: &str| {
			(
				title.to_owned(),
				Source::Path {
					path: path.into(),
					context: None,
				},
			)
		};
		let opened = match entry {
			LibEntry::Search => {
				self.open_search();
				return;
			}
			LibEntry::Liked => path(s::LIB_LIKED, "me/tracks"),
			LibEntry::Playlists => path(s::LIB_PLAYLISTS, "me/playlists"),
			LibEntry::Albums => path(s::LIB_ALBUMS, "me/albums"),
			LibEntry::Podcasts => path(s::LIB_PODCASTS, "me/shows"),
			LibEntry::Artists => path(s::LIB_ARTISTS, "me/following"),
			LibEntry::Episodes => path(s::LIB_EPISODES, "me/episodes"),
			LibEntry::Audiobooks => path(s::LIB_AUDIOBOOKS, "me/audiobooks"),
			LibEntry::NewReleases => path(s::LIB_NEW_RELEASES, "browse/new-releases"),
			LibEntry::Dj => {
				self.play_dj();
				return;
			}
			LibEntry::Recent => {
				self.open_plays_through(s::LIB_RECENT, "me/player/recently-played");
				return;
			}
			LibEntry::TopTracks => {
				self.open_top("tracks");
				return;
			}
			LibEntry::TopArtists => {
				self.open_top("artists");
				return;
			}
			LibEntry::SignIn => {
				self.sign_in();
				return;
			}
			LibEntry::Setup => {
				self.open_setup();
				return;
			}
			LibEntry::Pair => {
				self.pair();
				return;
			}
			LibEntry::Settings => {
				self.open_settings();
				return;
			}
			LibEntry::Help => {
				self.open_help();
				return;
			}
		};
		self.open_view(&opened.0, opened.1);
	}

	/// Start Spotify's DJ on Soloist. Not every account has DJ; Soloist then goes idle instead.
	fn play_dj(&mut self) {
		self.out.sound(Sound::Enter);
		self.out.say_now(s::DJ_STARTING);
		self.awaiting_dj = true;
		self.soloist(command("play", &[("uri", json!(DJ_URI))]));
	}

	// --- Main view --------------------------------------------------------------------

	fn top(&self) -> &View {
		self.views.last().expect("the search view is never removed")
	}

	fn top_mut(&mut self) -> &mut View {
		self.views.last_mut().expect("the search view is never removed")
	}

	/// The search field has the keyboard: text keys belong to it.
	fn in_text(&self) -> bool {
		self.menu.is_none()
			&& self.pane == Pane::Main
			&& self.top().is_search
			&& self.search_part == SearchPart::Field
	}

	/// Open a list in the main pane and load it.
	fn open_view(&mut self, title: &str, source: Source) {
		self.out.sound(Sound::Open);
		self.views.push(View::new(title, Some(source), false));
		self.load(false);
		self.pane = Pane::Main;
		self.out.say_now(format!("{title}. {}", s::LOADING));
	}

	fn open_search(&mut self) {
		if !self.top().is_search {
			self.out.sound(Sound::Open);
			// The search view is reused: back to it rather than piling up searches.
			let at = self.views.iter().rposition(|v| v.is_search).unwrap_or(0);
			self.views.truncate(at + 1);
		}
		self.pane = Pane::Main;
		self.search_part = SearchPart::Field;
		self.out.say_now(self.search_part_words());
	}

	fn open_item(&mut self, item: &Item) {
		let (path, context) = match item.kind {
			Kind::Playlist => (format!("playlists/{}/items", item.id), Some(item.uri.clone())),
			Kind::Album => (format!("albums/{}/tracks", item.id), Some(item.uri.clone())),
			Kind::Artist => (format!("artists/{}/albums", item.id), None),
			Kind::Show => (format!("shows/{}/episodes", item.id), Some(item.uri.clone())),
			Kind::Audiobook => (format!("audiobooks/{}/chapters", item.id), Some(item.uri.clone())),
			_ => return,
		};
		self.open_view(&item.name, Source::Path { path, context });
		self.top_mut().opened = Some(item.clone());
	}

	/// Load the first page of the top view, or (append) its next page.
	fn load(&mut self, append: bool) {
		self.request += 1;
		let request = self.request;
		let view = self.top_mut();
		let Some(source) = view.source.clone() else { return };
		let offset = if append { view.next.unwrap_or(0) } else { 0 };
		view.request = request;
		view.appending = append;
		self.out.push(Effect::Load {
			request,
			source,
			offset,
		});
	}

	fn loaded(&mut self, request: u64, result: Result<Page, String>) {
		let Some(index) = self
			.views
			.iter()
			.position(|v| v.request == request && request != 0)
		else {
			return;
		};
		let is_top = index + 1 == self.views.len();
		let view = &mut self.views[index];
		let appending = view.appending;
		view.appending = false;
		match result {
			Ok(page) => {
				let first_new = view.items.len();
				view.next = page.next_offset;
				if appending {
					view.items.extend(page.items);
				} else {
					view.items = page.items;
				}
				view.message = view.items.is_empty().then(|| s::EMPTY.to_owned());
				view.rebuild();
				let row = if appending {
					view.rows.iter().position(|r| *r == Row::Item(first_new))
				} else {
					Some(0)
				};
				view.list.select(row.unwrap_or(0));
				if is_top && self.pane == Pane::Main && self.menu.is_none() {
					self.out.sound(Sound::Loaded);
					let describe = if view.is_search && self.search_part != SearchPart::Results {
						format!("{}. {}", s::SEARCH_RESULTS, view.list.describe())
					} else {
						view.list.describe()
					};
					if appending {
						self.out.say_now(describe);
					} else {
						self.out.say(describe);
					}
				}
			}
			Err(reason) => {
				if !appending {
					view.items.clear();
					view.next = None;
					view.message = Some(s::failed(&reason));
					view.rebuild();
				}
				self.out.sound(Sound::Error);
				self.out.say(s::failed(&reason));
			}
		}
	}

	fn back(&mut self) {
		if self.views.len() < 2 {
			self.out.sound(Sound::Edge);
			self.out.say_now(s::NOTHING_BEFORE);
			return;
		}
		self.views.pop();
		self.out.sound(Sound::Close);
		self.pane = Pane::Main;
		self.out.say_now(self.main_words());
	}

	fn search_part_words(&self) -> String {
		match self.search_part {
			SearchPart::Field => format!("{}, {}", s::SEARCH_FIELD, self.search.spoken()),
			SearchPart::Kind => {
				format!(
					"{}: {}, {}",
					s::SEARCH_TYPE,
					s::SEARCH_KINDS[self.search_kind].1,
					s::ARROWS_CHANGE
				)
			}
			SearchPart::Results => format!("{}. {}", s::SEARCH_RESULTS, self.top().list.describe()),
		}
	}

	/// What the main pane shows where the user is.
	fn main_words(&self) -> String {
		let view = self.top();
		if view.is_search {
			format!("{}. {}", view.title, self.search_part_words())
		} else {
			format!("{}. {}", view.title, view.list.describe())
		}
	}

	fn run_search(&mut self) {
		let query = self.search.text().trim().to_owned();
		if query.is_empty() {
			self.out.sound(Sound::Edge);
			self.out.say_now(s::TYPE_SOMETHING);
			return;
		}
		let (kind, name) = s::SEARCH_KINDS[self.search_kind];
		self.out.sound(Sound::Enter);
		let view = self.top_mut();
		view.title = s::search_results(name, &query);
		view.source = Some(Source::Search {
			query,
			kind: kind.into(),
		});
		view.items.clear();
		view.next = None;
		view.message = Some(s::LOADING.into());
		view.rebuild();
		self.search_part = SearchPart::Results;
		self.load(false);
		self.out.say_now(s::LOADING);
	}

	fn main_key(&mut self, key: &KeyEvent) -> bool {
		if self.top().is_search {
			if key.plain() && key.name == "tab" {
				let parts = [SearchPart::Field, SearchPart::Kind, SearchPart::Results];
				let at = parts.iter().position(|p| *p == self.search_part).unwrap_or(0);
				let step = if key.shift { parts.len() - 1 } else { 1 };
				self.search_part = parts[(at + step) % parts.len()];
				self.out.sound(Sound::Move);
				self.out.say_now(self.search_part_words());
				return true;
			}
			match self.search_part {
				SearchPart::Field => {
					if key.plain() && !key.shift && matches!(key.name.as_str(), "return" | "enter") {
						self.run_search();
						return true;
					}
					let echo = Echo::from_setting(&self.config.typing_echo);
					return self.search.key(key, echo, self.paste.as_ref(), &mut self.out);
				}
				SearchPart::Kind => {
					if key.plain() {
						let step = match key.name.as_str() {
							"left" | "up" => Some(SEARCH_KINDS_LEN - 1),
							"right" | "down" => Some(1),
							_ => None,
						};
						if let Some(step) = step {
							self.search_kind = (self.search_kind + step) % SEARCH_KINDS_LEN;
							self.out.sound(Sound::Move);
							self.out.say_now(s::SEARCH_KINDS[self.search_kind].1);
							return true;
						}
						if matches!(key.name.as_str(), "return" | "enter") {
							self.run_search();
							return true;
						}
					}
				}
				SearchPart::Results => {}
			}
			if self.search_part == SearchPart::Kind {
				return false;
			}
		}
		self.list_key(key)
	}

	/// Keys of the list in the main pane.
	fn list_key(&mut self, key: &KeyEvent) -> bool {
		let wrap = self.config.wrap_lists;
		if key.is("return", false, true, false) {
			if let Some(item) = self.top().current_item().cloned() {
				self.queue_item(&item);
			}
			return true;
		}
		if (key.name == "apps" && key.plain()) || key.is("f10", false, true, false) {
			self.show_item_menu();
			return true;
		}
		if key.alt && !key.ctrl && !key.shift && self.move_key(&key.name) {
			return true;
		}
		if key.plain() && !key.shift && key.name == "delete" && self.own_playlist_view().is_some() {
			self.remove_current();
			return true;
		}
		if key.is("z", true, false, false) && self.undo.is_some() {
			self.undo_remove();
			return true;
		}
		let mut out = Out::default();
		let result = self.top_mut().list.key(key, wrap, &mut out);
		self.out.0.append(&mut out.0);
		match result {
			ListKey::Handled => true,
			ListKey::Activate(row) => {
				self.activate_row(row);
				true
			}
			ListKey::Unhandled => {
				if key.plain() && !key.shift && matches!(key.name.as_str(), "backspace" | "escape") {
					self.back();
					return true;
				}
				false
			}
		}
	}

	fn activate_row(&mut self, row: usize) {
		match self.top().rows.get(row).copied() {
			Some(Row::More) => {
				self.out.say_now(s::LOADING_MORE);
				self.load(true);
			}
			Some(Row::Item(index)) => {
				let item = self.top().items[index].clone();
				if item.unplayable.is_none() && self.play_through(index) {
					return;
				}
				if item.kind.opens() {
					self.open_item(&item);
				} else {
					self.play_item(&item);
				}
			}
			Some(Row::Message) | None => {}
		}
	}

	/// Play an item: a song or episode within its list when it has one, anything else by its URI.
	fn play_item(&mut self, item: &Item) {
		if !item.kind.playable() {
			self.out.sound(Sound::Error);
			self.out.say_now(s::CANT_PLAY);
			return;
		}
		if let Some(why) = &item.unplayable {
			self.out.sound(Sound::Error);
			self.out.say_now(s::cant_play(&item.name, why));
			return;
		}
		self.out.sound(Sound::Enter);
		let context = if item.kind.opens() {
			None
		} else {
			self.top().context()
		};
		match context {
			Some(context) if self.signed_in => self.out.push(Effect::PlayInContext {
				context,
				uri: item.uri.clone(),
			}),
			_ => self
				.out
				.push(Effect::Soloist(command("play", &[("uri", json!(item.uri))]))),
		}
	}

	fn queue_item(&mut self, item: &Item) {
		if item.kind.queueable() {
			self.out.push(Effect::Soloist(command(
				"add_to_queue",
				&[("uri", json!(item.uri))],
			)));
			self.out.sound(Sound::Enter);
			self.out.say_now(s::added_to_queue(&item.name));
		} else {
			self.out.sound(Sound::Error);
			self.out.say_now(s::ONLY_SONGS_QUEUE);
		}
	}

	// --- Menus ------------------------------------------------------------------------

	fn open_help(&mut self) {
		let entries = s::HELP
			.iter()
			.map(|line| ((*line).to_owned(), MenuAction::Read))
			.collect();
		self.open_menu(s::LIB_HELP, entries);
	}

	/// The changelog, a row per change, over the settings.
	fn open_changelog(&mut self) {
		let entries = crate::updater::changelog_rows(crate::updater::CHANGELOG)
			.into_iter()
			.map(|row| (row, MenuAction::Read))
			.collect();
		self.open_menu(s::CHANGELOG_TITLE, entries);
	}

	fn open_menu(&mut self, title: &str, entries: Vec<(String, MenuAction)>) {
		let (labels, actions): (Vec<String>, Vec<MenuAction>) = entries.into_iter().unzip();
		let list = ListBox::new(labels);
		self.out.sound(Sound::Open);
		self.out.say_now(format!("{title}. {}", list.describe()));
		self.menu = Some(Menu {
			list,
			actions,
			is_setup: false,
			is_lyrics: false,
		});
	}

	fn close_menu(&mut self) {
		self.menu = None;
		self.out.sound(Sound::Close);
		// A menu opened from the settings goes back to them.
		let under = self
			.current_setting()
			.map_or_else(|| self.pane_words(), |setting| setting.words());
		self.out.say_now(format!("{}. {under}", s::MENU_CLOSED));
	}

	// --- Output device ----------------------------------------------------------------------

	/// Ask for the output devices; the menu opens when they arrive.
	fn choose_output(&mut self) {
		self.out.push(Effect::ListAudioDevices);
	}

	fn open_output_menu(&mut self, devices: &[crate::audio::Device]) {
		let mark = |name: &str, current: bool, default: bool| {
			let mut label = name.to_owned();
			if default {
				label.push_str(&format!(", {}", s::DEFAULT_MARK));
			}
			if current {
				label.push_str(&format!(", {}", s::CURRENT_MARK));
			}
			label
		};
		let mut entries = vec![(
			mark(s::SYSTEM_DEFAULT, self.config.audio_device.is_empty(), false),
			MenuAction::Output(None),
		)];
		for device in devices {
			let current = device.id == self.config.audio_device;
			entries.push((
				mark(&device.name, current, device.is_default),
				MenuAction::Output(Some((device.id.clone(), device.name.clone()))),
			));
		}
		let current = entries
			.iter()
			.position(|(_, action)| match action {
				MenuAction::Output(Some((id, _))) => *id == self.config.audio_device,
				_ => self.config.audio_device.is_empty(),
			})
			.unwrap_or(0);
		let (labels, actions): (Vec<String>, Vec<MenuAction>) = entries.into_iter().unzip();
		let mut list = ListBox::new(labels);
		list.select(current);
		self.out.sound(Sound::Open);
		self.out
			.say_now(format!("{}. {}", s::OUTPUT_DEVICE, list.describe()));
		self.menu = Some(Menu {
			list,
			actions,
			is_setup: false,
			is_lyrics: false,
		});
	}

	/// Play on another device: remember it, restart Soloist there, and go on with the song.
	fn set_output(&mut self, device: Option<(String, String)>) {
		let (id, name) = device.unwrap_or_default();
		if id == self.config.audio_device {
			self.out.say_now(s::output_device(&name));
			return;
		}
		self.config.audio_device = id;
		self.config.audio_device_name.clone_from(&name);
		self.save_config();
		self.keep_playing_after_restart();
		self.out.say_now(s::output_changed(if name.is_empty() {
			s::SYSTEM_DEFAULT
		} else {
			&name
		}));
		self.restart_soloist();
		self.refresh_settings();
	}

	/// Restart Soloist so it takes in the equalizer, going on with the song.
	fn apply_equalizer(&mut self) {
		self.eq_dirty = false;
		self.keep_playing_after_restart();
		self.out.say_now(s::EQ_APPLYING);
		self.restart_soloist();
	}

	/// Leaving the equalizer (another tab, or closing the settings) puts its changes to use.
	fn leave_equalizer(&mut self) {
		if self.eq_dirty {
			self.apply_equalizer();
		}
	}

	/// Soloist is about to restart: note what plays and where, to go on with it afterwards.
	fn keep_playing_after_restart(&mut self) {
		if let Some(item) = self.playback.item.as_ref().filter(|_| self.playback.is_playing()) {
			self.resume = Some(Resume {
				uri: item.uri.clone(),
				context: self
					.playback
					.context
					.as_ref()
					.and_then(crate::soloist::context_uri),
				position_ms: self.playback.position_ms((self.now)()),
				armed: false,
			});
		}
	}

	/// Once the restarted Soloist is signed in to Spotify again, play what was playing.
	fn go_on_playing(&mut self) {
		if !self.playback.logged_in || !self.resume.as_ref().is_some_and(|r| r.armed) {
			return;
		}
		let Some(resume) = self.resume.take() else { return };
		if self.signed_in {
			self.out.push(Effect::Resume {
				context: resume.context,
				uri: resume.uri,
				position_ms: resume.position_ms,
			});
		} else {
			let uri = resume.context.unwrap_or(resume.uri);
			self.soloist(command("play", &[("uri", json!(uri))]));
		}
	}

	fn menu_key(&mut self, key: &KeyEvent) {
		let Some(menu) = self.menu.as_mut() else { return };
		if key.plain() && key.name == "escape" && !menu.list.has_filter() {
			self.close_menu();
			return;
		}
		if key.is("c", true, false, false) {
			if let Some(row) = menu.list.current().map(|r| menu.list.rows()[r].clone()) {
				self.out.push(Effect::SetClipboard(row));
				self.out.say_now(s::COPIED);
			}
			return;
		}
		let mut out = Out::default();
		let result = menu.list.key(key, true, &mut out);
		self.out.0.append(&mut out.0);
		if let ListKey::Activate(row) = result {
			let action = menu.actions[row].clone();
			match action {
				MenuAction::Read => {
					self.out.say_now(menu.list.rows()[row].clone());
					return;
				}
				MenuAction::SetupInstall => return self.install_soloist(),
				MenuAction::SetupKeyPage => return self.open_key_page(),
				MenuAction::SetupPaste => return self.paste_api_key(),
				MenuAction::SetupNetwork => return self.allow_network(),
				MenuAction::SetupSignIn => return self.sign_in(),
				MenuAction::SetupPair => return self.pair_status(),
				MenuAction::UpdateNotes => return self.read_update_notes(),
				MenuAction::UpdateNow => {
					self.menu = None;
					return self.install_update();
				}
				MenuAction::Close => return self.close_menu(),
				// Lyrics stay open: a line goes there in the song, Sing along flips.
				MenuAction::Seek(at) => return self.seek_to(at),
				MenuAction::SingAlong => return self.toggle_sing_along(),
				MenuAction::Output(device) => {
					self.menu = None;
					return self.set_output(device);
				}
				_ => {}
			}
			self.menu = None;
			match action {
				MenuAction::Play(item) => self.play_item(&item),
				MenuAction::Open(item) => self.open_item(&item),
				MenuAction::Queue(item) => self.queue_item(&item),
				MenuAction::Album(link) => {
					let item = Item {
						kind: Kind::Album,
						id: link.id,
						uri: link.uri,
						name: link.name,
						..Item::default()
					};
					self.open_item(&item);
				}
				MenuAction::Artist(link) => {
					let item = Item {
						kind: Kind::Artist,
						id: link.id,
						uri: link.uri,
						name: link.name,
						..Item::default()
					};
					self.open_item(&item);
				}
				other => {
					self.item_action(other);
				}
			}
		}
	}

	// --- Setup --------------------------------------------------------------------------------

	fn installed(&self) -> bool {
		!matches!(
			self.soloist_state,
			SoloistState::NotInstalled | SoloistState::Installing
		)
	}

	fn setup_complete(&self) -> bool {
		self.installed()
			&& !self.config.effective_api_key().is_empty()
			&& self.firewall_ok != Some(false)
			&& self.signed_in
			&& self.playback.logged_in
	}

	/// Ask Windows to let phones reach Soloist.
	fn allow_network(&mut self) {
		if self.firewall_ok == Some(true) {
			self.out.say_now(s::setup_network(Some(true)));
			return;
		}
		if !self.installed() {
			self.out.say_now(s::SOLOIST_NOT_INSTALLED);
			return;
		}
		self.out.say_now(s::FIREWALL_ALLOWING);
		self.out.push(Effect::AllowFirewall);
	}

	/// Enter on the pairing step: what stands in the way, or what to check on the phone.
	fn pair_status(&mut self) {
		let text = if self.playback.logged_in {
			s::setup_pair(true, &self.config.device_name)
		} else if !self.connected || self.soloist_state != SoloistState::Running {
			self.soloist_note.clone().unwrap_or_else(|| s::CONNECTING.into())
		} else if self.firewall_ok == Some(false) {
			s::setup_network(Some(false))
		} else {
			s::pair_help(&self.config.device_name)
		};
		self.out.say_now(text);
	}

	fn setup_entries(&self) -> Vec<(String, MenuAction)> {
		let install = match self.soloist_state {
			SoloistState::NotInstalled => s::SETUP_NOT_INSTALLED,
			SoloistState::Installing => s::SETUP_INSTALLING,
			_ => s::SETUP_INSTALLED,
		};
		let has_key = !self.config.effective_api_key().is_empty();
		vec![
			(s::setup_install(install), MenuAction::SetupInstall),
			(s::setup_key(has_key, self.key_rejected), MenuAction::SetupKeyPage),
			(s::SETUP_PASTE.into(), MenuAction::SetupPaste),
			(s::setup_network(self.firewall_ok), MenuAction::SetupNetwork),
			(s::setup_sign_in(self.signed_in), MenuAction::SetupSignIn),
			(
				s::setup_pair(self.playback.logged_in, &self.config.device_name),
				MenuAction::SetupPair,
			),
			(s::SETUP_CLOSE.into(), MenuAction::Close),
		]
	}

	/// Open the setup, on the first step not done yet.
	fn open_setup(&mut self) {
		self.settings = None;
		let entries = self.setup_entries();
		let first_open = [
			!self.installed(),
			self.config.effective_api_key().is_empty() || self.key_rejected,
			self.config.effective_api_key().is_empty(),
			self.firewall_ok == Some(false),
			!self.signed_in,
			!self.playback.logged_in,
		]
		.iter()
		.position(|missing| *missing)
		.unwrap_or(entries.len() - 1);
		let (labels, actions): (Vec<String>, Vec<MenuAction>) = entries.into_iter().unzip();
		let mut list = ListBox::new(labels);
		list.select(first_open);
		self.out.sound(Sound::Open);
		self.out
			.say_now(format!("{}. {}", s::SETUP_TITLE, list.describe()));
		self.menu = Some(Menu {
			list,
			actions,
			is_setup: true,
			is_lyrics: false,
		});
	}

	/// Bring the open setup up to date with what was done.
	fn refresh_setup(&mut self) {
		let labels: Vec<String> = self.setup_entries().into_iter().map(|e| e.0).collect();
		if let Some(menu) = self.menu.as_mut().filter(|m| m.is_setup) {
			menu.list.set_rows(labels);
		}
	}

	fn install_soloist(&mut self) {
		if self.soloist_state == SoloistState::Installing {
			self.out.say_now(s::ALREADY_INSTALLING);
		} else {
			self.soloist_state = SoloistState::Installing;
			self.out.say_now(s::INSTALLING);
			self.out.push(Effect::InstallSoloist);
			self.refresh_setup();
		}
	}

	fn open_key_page(&mut self) {
		self.out.push(Effect::OpenUrl(s::API_KEY_PAGE.into()));
		self.out.say_now(s::OPENING_KEY_PAGE);
	}

	/// Take the API key from the clipboard, save it, and start Soloist with it.
	fn paste_api_key(&mut self) {
		let key = (self.paste)().unwrap_or_default().trim().to_owned();
		if key.len() < 16 || key.chars().any(char::is_whitespace) {
			self.out.sound(Sound::Error);
			self.out.say_now(s::NO_KEY_ON_CLIPBOARD);
			return;
		}
		self.config.api_key = key;
		self.save_config();
		self.out.sound(Sound::Enter);
		self.key_rejected = false;
		self.out.say_now(s::KEY_SAVED);
		self.restart_soloist();
		self.refresh_setup();
		self.refresh_settings();
	}

	fn sign_in(&mut self) {
		self.out.say_now(s::OPENING_BROWSER);
		self.out.push(Effect::SignIn);
	}

	fn restart_soloist(&mut self) {
		if self.installed() {
			self.soloist_state = SoloistState::Starting;
			self.out.push(Effect::RestartSoloist);
		}
	}

	/// Soloist could not start: show the setup where the user can fix it, or fetch a new build.
	fn start_failed(&mut self, error: &StartError) {
		self.soloist_note = Some(error.text());
		match error {
			StartError::Expired => {
				self.out.say(s::EXPIRED_UPDATING);
				self.soloist_state = SoloistState::NotInstalled;
				self.install_soloist();
				return;
			}
			StartError::NotInstalled => self.soloist_state = SoloistState::NotInstalled,
			StartError::NoKey => self.soloist_state = SoloistState::NoKey,
			StartError::Failed(reason) => {
				self.soloist_state = SoloistState::Failed(reason.clone());
				self.out.sound(Sound::Error);
				self.out.say(reason.clone());
			}
		}
		if self.menu.is_none() && self.settings.is_none() && !matches!(error, StartError::Failed(_)) {
			self.open_setup();
		} else {
			self.refresh_setup();
		}
	}

	/// News from Soloist's log: its build, and a login Spotify refused.
	fn soloist_log(&mut self, note: crate::soloist::LogNote) {
		use crate::soloist::LogNote;
		match note {
			LogNote::Version(version) => self.soloist_version = Some(version),
			// The average comes just before the sound opens for the song; files read ahead for the
			// next song write theirs too, so it counts only once the sound opens.
			LogNote::AverageBitrate(bits) => self.next_average = Some(bits),
			LogNote::Loudness(db) => self.next_loudness = Some(db),
			LogNote::Codec(codec) => {
				self.codec = Some(codec);
				self.average_bitrate = self.next_average.take();
				self.loudness = self.next_loudness.take();
				self.sound_opened_ms = (self.now)();
				self.stalls = 0;
			}
			LogNote::DeviceFormat { hertz, bits } => self.device_format = Some((hertz, bits)),
			LogNote::Buffering(true) => {
				// Every song buffers as its sound opens; later, the sound stopped for data.
				if (self.now)() - self.sound_opened_ms > STARTUP_BUFFERING_MS {
					self.stalls += 1;
					self.out.say(s::STALLED);
				}
			}
			LogNote::Buffering(false) => {}
			LogNote::Bitrate(bits) => self.bitrate = Some(bits),
			LogNote::SampleRate(hertz) => self.sample_rate = Some(hertz),
			LogNote::ExpiresIn(days) => {
				self.soloist_days_left = Some(days);
				if days <= SOLOIST_UPDATE_DAYS && !self.soloist_auto_updated {
					self.soloist_update_due = true;
					self.update_soloist_when_quiet();
				} else if days <= EXPIRY_WARNING_DAYS {
					self.out.say(s::expires_soon(days));
				}
			}
			LogNote::LoginFailed(reason) => {
				let text = if reason.to_lowercase().contains("api key") {
					self.key_rejected = true;
					s::KEY_REJECTED.to_owned()
				} else {
					s::login_failed(&reason)
				};
				self.soloist_note = Some(text.clone());
				self.out.sound(Sound::Error);
				self.out.say(text);
				if self.menu.is_none() && self.settings.is_none() {
					self.open_setup();
				} else {
					self.refresh_setup();
				}
			}
		}
		self.refresh_settings();
	}

	/// Keep Soloist's volume, so the next start begins where this one ended.
	fn remember_volume(&mut self) {
		let Some(volume) = self.playback.volume else {
			return;
		};
		#[expect(
			clippy::cast_possible_truncation,
			clippy::cast_sign_loss,
			reason = "clamped to 0..=100"
		)]
		let volume = volume.round().clamp(0.0, 100.0) as u8;
		if self.config.last_volume != Some(volume) {
			self.config.last_volume = Some(volume);
			self.out.push(Effect::RememberVolume(volume));
		}
	}

	/// What Soloist streams, or why it isn't known.
	fn quality_words(&self) -> String {
		let bitrate = self.average_bitrate.or(self.bitrate);
		let known = s::quality(self.codec.as_deref(), bitrate, self.sample_rate);
		let more = s::quality_more(self.loudness, self.device_format, self.stalls);
		if !known.is_empty() && !more.is_empty() {
			format!("{known}; {more}")
		} else if !known.is_empty() {
			known
		} else if self.config.verbose_log {
			s::QUALITY_WAITING.into()
		} else {
			s::QUALITY_OFF.into()
		}
	}

	/// Enter on Audio quality: say it, or turn on the detailed log Soloist reports it in.
	fn report_quality(&mut self) {
		if self.config.verbose_log {
			self.out
				.say_now(format!("{}: {}", s::QUALITY, self.quality_words()));
			return;
		}
		self.config.verbose_log = true;
		self.save_config();
		self.keep_playing_after_restart();
		self.out.say_now(s::QUALITY_TURNED_ON);
		self.restart_soloist();
		self.refresh_settings();
	}

	/// Fetch the new Soloist build when one is due and nothing plays, so no song is cut off.
	fn update_soloist_when_quiet(&mut self) {
		if !self.soloist_update_due
			|| self.playback.is_playing()
			|| self.soloist_state == SoloistState::Installing
		{
			return;
		}
		self.soloist_update_due = false;
		self.soloist_auto_updated = true;
		self.install_soloist();
		self.out
			.say(s::soloist_auto_update(self.soloist_days_left.unwrap_or(0)));
	}

	// --- Accessify's own updates -------------------------------------------------------------

	fn update_checked(&mut self, result: Result<Option<crate::updater::Release>, String>, manual: bool) {
		match result {
			Ok(Some(release)) => {
				let text = s::update_available(&release.version, crate::updater::VERSION);
				self.update = Some(release);
				self.refresh_settings();
				if manual || (self.menu.is_none() && self.settings.is_none()) {
					self.open_update_menu(&text);
				} else {
					// The setup or a menu is open: say it, and leave the update in the settings.
					self.out.say(text);
				}
			}
			Ok(None) if manual => self.out.say_now(s::up_to_date(crate::updater::VERSION)),
			Err(reason) if manual => {
				self.out.sound(Sound::Error);
				self.out.say_now(s::check_failed(&reason));
			}
			Ok(None) | Err(_) => {}
		}
	}

	fn open_update_menu(&mut self, text: &str) {
		let mut list = ListBox::new(vec![s::UPDATE_NOW.into(), s::WHATS_NEW.into(), s::LATER.into()]);
		list.select(0);
		self.settings = None;
		self.out.sound(Sound::Open);
		self.out.say_now(format!("{text} {}", list.describe()));
		self.menu = Some(Menu {
			list,
			actions: vec![MenuAction::UpdateNow, MenuAction::UpdateNotes, MenuAction::Close],
			is_setup: false,
			is_lyrics: false,
		});
	}

	fn read_update_notes(&mut self) {
		let notes = self
			.update
			.as_ref()
			.map_or_default(|r| crate::updater::plain_notes(&r.notes));
		self.out.say_now(if notes.is_empty() {
			s::NO_NOTES.to_owned()
		} else {
			notes
		});
	}

	/// The Update button in the settings: install the update GitHub has, or ask it first.
	fn update_app(&mut self) {
		if self.update.is_some() {
			self.install_update();
		} else {
			self.out.say_now(s::CHECKING_UPDATES);
			self.out.push(Effect::CheckForUpdate { manual: true });
		}
	}

	fn install_update(&mut self) {
		let Some(release) = self.update.clone() else {
			return;
		};
		if self.updating {
			return;
		}
		self.updating = true;
		self.out.say_now(s::updating(&release.version));
		self.out.push(Effect::InstallUpdate(Box::new(release)));
	}

	fn save_config(&mut self) {
		self.out.push(Effect::SaveConfig(Box::new(self.config.clone())));
	}

	// --- Settings ------------------------------------------------------------------------------

	fn settings_tabs(&self) -> Vec<(&'static str, Vec<Setting>)> {
		let soloist = s::soloist_build(self.soloist_version.as_deref(), self.soloist_days_left);
		let update = self.update.as_ref().map(|r| r.version.as_str());
		settings::tabs(&self.config, self.signed_in, &soloist, update)
	}

	fn current_setting(&self) -> Option<Setting> {
		let dialog = self.settings.as_ref()?;
		self.settings_tabs().get(dialog.tab)?.1.get(dialog.index).cloned()
	}

	fn open_settings(&mut self) {
		self.menu = None;
		self.settings = Some(SettingsDialog {
			tab: 0,
			index: 0,
			editing: None,
		});
		let tabs = self.settings_tabs();
		self.out.sound(Sound::Open);
		self.out.say_now(format!(
			"{}. {}. {}. {}",
			s::SETTINGS_TITLE,
			s::tab_of(tabs[0].0, 1, tabs.len()),
			tabs[0].1[0].words(),
			s::SETTINGS_KEYS
		));
	}

	/// Keep the dialog on a control that still exists after the tabs changed (signing in or out).
	fn refresh_settings(&mut self) {
		let tabs = self.settings_tabs();
		if let Some(dialog) = self.settings.as_mut() {
			dialog.tab = dialog.tab.min(tabs.len() - 1);
			dialog.index = dialog.index.min(tabs[dialog.tab].1.len() - 1);
		}
	}

	fn settings_key(&mut self, key: &KeyEvent) {
		let tabs = self.settings_tabs();
		let Some(dialog) = self.settings.as_mut() else {
			return;
		};
		if let Some((id, field)) = dialog.editing.as_mut() {
			let id = *id;
			if key.plain() && matches!(key.name.as_str(), "return" | "enter") {
				let text = field.text().trim().to_owned();
				dialog.editing = None;
				self.commit_text(id, text);
			} else if key.plain() && key.name == "escape" {
				dialog.editing = None;
				self.out.sound(Sound::Close);
				self.out.say_now(s::CANCELLED);
			} else {
				let echo = Echo::from_setting(&self.config.typing_echo);
				field.key(key, echo, self.paste.as_ref(), &mut self.out);
			}
			return;
		}
		let count = tabs[dialog.tab].1.len();
		match (key.name.as_str(), key.ctrl, key.alt) {
			("tab", true, false) => {
				let leaving_equalizer = tabs[dialog.tab].0 == s::TAB_EQUALIZER;
				dialog.tab = if key.shift {
					(dialog.tab + tabs.len() - 1) % tabs.len()
				} else {
					(dialog.tab + 1) % tabs.len()
				};
				dialog.index = 0;
				self.out.sound(Sound::Pane);
				let (name, list) = &tabs[dialog.tab];
				self.out.say_now(format!(
					"{}. {}",
					s::tab_of(name, dialog.tab + 1, tabs.len()),
					list[0].words()
				));
				if leaving_equalizer {
					self.leave_equalizer();
				}
			}
			("tab" | "up" | "down", false, false) => {
				let back = key.name == "up" || (key.name == "tab" && key.shift);
				dialog.index = if back {
					(dialog.index + count - 1) % count
				} else {
					(dialog.index + 1) % count
				};
				self.out.sound(Sound::Move);
				self.out.say_now(tabs[dialog.tab].1[dialog.index].words());
			}
			("escape", false, false) => {
				self.settings = None;
				self.out.sound(Sound::Close);
				self.out
					.say_now(format!("{}. {}", s::MENU_CLOSED, self.pane_words()));
				self.leave_equalizer();
			}
			("left" | "right" | "home" | "end" | "return" | "enter" | "space", false, false) => {
				let act = match key.name.as_str() {
					"left" => Act::Left,
					"right" => Act::Right,
					"home" => Act::Home,
					"end" => Act::End,
					_ => Act::Press,
				};
				let setting = tabs[dialog.tab].1[dialog.index].clone();
				self.act_on_setting(&setting, act);
			}
			_ => {}
		}
	}

	fn act_on_setting(&mut self, setting: &Setting, act: Act) {
		match (&setting.ctl, act) {
			(Ctl::Button, Act::Press) => return self.press_setting(setting.id),
			(Ctl::Text { value, secret }, Act::Press) => {
				let mut field = TextField::default();
				if !secret {
					field.set_text(value);
				}
				let shown = if *secret || value.is_empty() {
					s::BLANK
				} else {
					value.as_str()
				};
				self.out.say_now(s::editing(&setting.label, shown));
				if let Some(dialog) = self.settings.as_mut() {
					dialog.editing = Some((setting.id, field));
				}
				return;
			}
			_ => {}
		}
		match settings::change(&mut self.config, setting.id, act) {
			Applied::Nothing => {
				self.out.sound(Sound::Edge);
				self.out.say_now(setting.words());
			}
			applied => {
				self.save_config();
				if setting.id.is_equalizer() {
					self.eq_dirty = true;
				}
				if setting.id == Id::SingAlong {
					self.lyrics_for_playing();
				}
				if setting.id == Id::MediaKeys {
					self.out.push(Effect::MediaKeys(self.config.media_keys));
				}
				if applied == Applied::Restart {
					self.restart_soloist();
				}
				if let Some(now) = self.current_setting() {
					self.out.say_now(now.words());
				}
			}
		}
	}

	fn press_setting(&mut self, id: Id) {
		match id {
			Id::UpdateSoloist => self.install_soloist(),
			Id::EqApply => {
				if self.eq_dirty {
					self.apply_equalizer();
				} else {
					self.out.say_now(s::EQ_NOTHING_TO_APPLY);
				}
			}
			Id::EqDelete => {
				let name = std::mem::take(&mut self.config.eq_preset);
				self.config.eq_custom.retain(|p| p.name != name);
				settings::choose_preset(&mut self.config, "flat");
				self.save_config();
				self.eq_dirty = true;
				self.refresh_settings();
				self.out.say_now(s::eq_deleted(&name));
			}
			Id::UpdateApp => self.update_app(),
			Id::Changelog => self.open_changelog(),
			Id::AllowNetwork => self.allow_network(),
			Id::OutputDevice => self.choose_output(),
			Id::PairAgain => self.pair(),
			Id::SignIn => self.sign_in(),
			Id::SignOut => {
				self.signed_in = false;
				self.out.push(Effect::SignOut);
				self.rebuild_library();
				self.refresh_settings();
				self.out.say_now(s::SIGNED_OUT);
			}
			Id::PasteApiKey => self.paste_api_key(),
			Id::GetApiKey => self.open_key_page(),
			_ => {}
		}
	}

	/// Save a text setting after editing.
	fn commit_text(&mut self, id: Id, text: String) {
		match id {
			Id::EqSaveAs if !text.is_empty() => {
				let taken = crate::equalizer::PRESETS
					.iter()
					.any(|p| p.name.eq_ignore_ascii_case(&text) || p.key == text)
					|| self
						.config
						.eq_custom
						.iter()
						.any(|p| p.name.eq_ignore_ascii_case(&text));
				if taken {
					self.out.sound(Sound::Error);
					self.out.say_now(s::EQ_NAME_TAKEN);
					return;
				}
				self.config.eq_custom.push(crate::equalizer::CustomPreset {
					name: text.clone(),
					gains: self.config.eq_gains,
				});
				self.config.eq_preset.clone_from(&text);
				self.save_config();
				self.refresh_settings();
				self.out.sound(Sound::Enter);
				self.out.say_now(s::eq_saved(&text));
			}
			Id::DeviceName if !text.is_empty() && text != self.config.device_name => {
				self.config.device_name = text;
				self.save_config();
				self.out.say_now(s::RESTARTING);
				self.restart_soloist();
			}
			Id::ApiKey if !text.is_empty() && text != self.config.api_key => {
				self.config.api_key = text;
				self.save_config();
				self.key_rejected = false;
				self.out.say_now(s::KEY_SAVED);
				self.restart_soloist();
			}
			Id::OwnClient if text != self.config.client_id => {
				self.config.client_id = text;
				self.save_config();
				// Tokens belong to their Client ID: sign in again with the new one.
				self.signed_in = false;
				self.out.push(Effect::SignOut);
				self.rebuild_library();
				self.refresh_settings();
				if let Some(now) = self.current_setting() {
					self.out.say_now(now.words());
				}
			}
			_ => {
				self.out.sound(Sound::Close);
				self.out.say_now(s::CANCELLED);
			}
		}
	}

	// --- Now playing bar ----------------------------------------------------------------

	fn control_words(&self, control: Control) -> String {
		let check = |label: &str, on: bool| {
			format!(
				"{label}, {}, {}",
				s::CHECK_BOX,
				if on { s::CHECKED } else { s::NOT_CHECKED }
			)
		};
		let now = (self.now)();
		match control {
			Control::NowPlaying => self.now_playing(),
			Control::Previous => format!("{}, {}", s::PREVIOUS, s::BUTTON),
			Control::PlayPause => {
				format!(
					"{}, {}",
					if self.playback.is_playing() {
						s::PAUSE
					} else {
						s::PLAY
					},
					s::BUTTON
				)
			}
			Control::Next => format!("{}, {}", s::NEXT, s::BUTTON),
			Control::Position => format!(
				"{}, {}, {}",
				s::POSITION,
				s::SLIDER,
				self.playback.position_text(now)
			),
			Control::Volume => format!(
				"{}, {}, {}",
				s::VOLUME,
				s::SLIDER,
				s::percent(self.playback.volume_percent())
			),
			Control::Shuffle => check(s::SHUFFLE, self.playback.options.shuffle),
			Control::Repeat => {
				format!(
					"{}: {}, {}",
					s::REPEAT,
					repeat_word(&self.playback.options.repeat),
					s::ARROWS_CHANGE
				)
			}
			Control::Device => check(s::ACTIVE_DEVICE, self.playback.is_active),
			Control::Output => format!(
				"{}, {}",
				s::output_device(&self.config.audio_device_name),
				s::BUTTON
			),
			Control::Quality => format!("{}: {}", s::QUALITY, self.quality_words()),
			Control::SongInfo | Control::Lyrics => {
				let label = if control == Control::SongInfo {
					s::SONG_INFO
				} else {
					s::LYRICS
				};
				if self.playback.item.as_ref().is_some_and(|e| !e.uri.is_empty()) {
					format!("{label}, {}", s::BUTTON)
				} else {
					format!("{label}, {}, {}", s::BUTTON, s::NOTHING_PLAYING)
				}
			}
			Control::SleepTimer => format!(
				"{}, {}{}",
				s::SLEEP_TIMER,
				s::BUTTON,
				self.sleep_words().map_or_else(String::new, |w| format!(", {w}"))
			),
			Control::Devices => format!("{}, {}", s::DEVICES, s::BUTTON),
			Control::Queue => format!("{}, {}", s::QUEUE, s::BUTTON),
		}
	}

	/// What plays, or why nothing can.
	fn now_playing(&self) -> String {
		if !self.connected {
			return self.soloist_note.clone().unwrap_or_else(|| s::CONNECTING.into());
		}
		if !self.playback.logged_in {
			return self.playback.device_text();
		}
		self.playback.now_line((self.now)())
	}

	fn player_key(&mut self, key: &KeyEvent) -> bool {
		if (key.name == "apps" && key.plain()) || key.is("f10", false, true, false) {
			self.show_playing_menu();
			return true;
		}
		if !key.plain() {
			return false;
		}
		let control = CONTROLS[self.control];
		let count = CONTROLS.len();
		match key.name.as_str() {
			"tab" | "up" | "down" => {
				let back = key.name == "up" || (key.name == "tab" && key.shift);
				self.control = if back {
					(self.control + count - 1) % count
				} else {
					(self.control + 1) % count
				};
				self.out.sound(Sound::Move);
				self.out.say_now(self.control_words(CONTROLS[self.control]));
			}
			"left" | "right" | "home" | "end" => {
				let forward = matches!(key.name.as_str(), "right" | "end");
				let to_end = matches!(key.name.as_str(), "home" | "end");
				match control {
					Control::Position if to_end => {
						let target = if forward {
							self.playback.duration_ms().unwrap_or(0).saturating_sub(5000)
						} else {
							0
						};
						self.seek_to(target);
					}
					Control::Position => self.seek(forward),
					Control::Volume if to_end => self.set_volume(if forward { 100 } else { 0 }),
					Control::Volume => self.change_volume(forward),
					Control::Repeat if !to_end => self.cycle_repeat(if forward { 1 } else { -1 }),
					_ => {
						self.out.sound(Sound::Edge);
						self.out.say_now(self.control_words(control));
					}
				}
			}
			"return" | "enter" | "space" => self.press(control),
			_ => return false,
		}
		true
	}

	fn press(&mut self, control: Control) {
		match control {
			Control::NowPlaying => self.out.say_now(self.now_playing()),
			Control::Previous => self.soloist(command("skip_prev", &[])),
			Control::PlayPause => self.play_pause(),
			Control::Next => self.soloist(command("skip_next", &[])),
			Control::Position | Control::Volume => self.out.say_now(self.control_words(control)),
			Control::Shuffle => self.toggle_shuffle(),
			Control::Repeat => self.cycle_repeat(1),
			Control::Device => self.toggle_device(),
			Control::Output => self.choose_output(),
			Control::Quality => self.report_quality(),
			Control::SongInfo => self.playing_info(),
			Control::Lyrics => self.playing_lyrics(),
			Control::SleepTimer => self.open_sleep_timer(),
			Control::Devices => self.list_devices(),
			Control::Queue => self.toggle_queue(),
		}
	}

	// --- Playback commands -----------------------------------------------------------------

	fn soloist(&mut self, message: String) {
		self.out.push(Effect::Soloist(message));
	}

	fn play_pause(&mut self) {
		let playing = self.playback.is_playing();
		self.soloist(command(if playing { "pause" } else { "play" }, &[]));
		// Say what was done at once; Soloist's own event follows.
		self.playback.status = if playing {
			"paused".into()
		} else {
			"playing".into()
		};
		self.out.say_now(if playing { s::PAUSE } else { s::PLAY });
	}

	fn seek(&mut self, forward: bool) {
		let at = self.playback.position_ms((self.now)());
		let step = u64::from(self.config.seek_step_seconds) * 1000;
		self.seek_to(if forward {
			at + step
		} else {
			at.saturating_sub(step)
		});
	}

	fn seek_to(&mut self, target: u64) {
		let target = self
			.playback
			.duration_ms()
			.map_or(target, |length| target.min(length));
		self.soloist(command("seek", &[("position_ms", json!(target))]));
		self.out.say_now(duration(target));
	}

	fn change_volume(&mut self, up: bool) {
		let step = i16::from(self.config.volume_step);
		let volume = i16::from(self.playback.volume_percent()) + if up { step } else { -step };
		self.set_volume(u8::try_from(volume.clamp(0, 100)).unwrap_or(0));
	}

	fn set_volume(&mut self, volume: u8) {
		self.playback.volume = Some(f64::from(volume));
		self.soloist(command("set_volume", &[("volume", json!(volume))]));
		self.out.say_now(s::volume(volume));
	}

	fn toggle_shuffle(&mut self) {
		let on = !self.playback.options.shuffle;
		self.playback.options.shuffle = on;
		self.soloist(command("set_shuffle", &[("enabled", json!(on))]));
		self.out.say_now(if on { s::SHUFFLE_ON } else { s::SHUFFLE_OFF });
	}

	fn cycle_repeat(&mut self, step: i32) {
		let mode = cycle_repeat(&self.playback.options.repeat, step);
		self.playback.options.repeat = mode.into();
		for message in repeat_commands(mode) {
			self.soloist(message);
		}
		self.out.say_now(s::repeat_mode(repeat_word(mode)));
	}

	fn toggle_device(&mut self) {
		if self.playback.is_active {
			self.soloist(command("deactivate", &[]));
			self.out.say_now(s::DEACTIVATED);
		} else {
			self.soloist(command("activate", &[]));
			self.out.say_now(s::ACTIVATING);
		}
	}

	// --- Queue panel -------------------------------------------------------------------------

	fn refresh_queue(&mut self) {
		self.queue_items = self.playback.queue_items();
		let rows = if self.queue_items.is_empty() {
			vec![s::QUEUE_EMPTY.to_owned()]
		} else {
			self.queue_items.iter().map(Item::row).collect()
		};
		self.queue.set_rows(rows);
	}

	fn toggle_queue(&mut self) {
		if self.queue_open {
			self.queue_open = false;
			self.out.sound(Sound::Close);
			if self.pane == Pane::Queue {
				self.pane = Pane::Player;
			}
			self.out.say_now(format!(
				"{}. {}. {}",
				s::QUEUE_CLOSED,
				self.pane.name(),
				self.pane_words()
			));
		} else {
			self.queue_open = true;
			self.soloist(command("get_queue", &[("limit", json!(0))]));
			self.pane = Pane::Queue;
			self.out.sound(Sound::Open);
			self.out
				.say_now(format!("{}. {}", s::PANE_QUEUE, self.queue.describe()));
		}
	}

	fn queue_key(&mut self, key: &KeyEvent) -> bool {
		if key.plain() && key.name == "escape" && !self.queue.has_filter() {
			self.toggle_queue();
			return true;
		}
		let mut out = Out::default();
		let result = self.queue.key(key, self.config.wrap_lists, &mut out);
		self.out.0.append(&mut out.0);
		match result {
			ListKey::Activate(row) => {
				if let Some(item) = self.queue_items.get(row).cloned() {
					self.out.sound(Sound::Enter);
					self.soloist(command("play", &[("uri", json!(item.uri))]));
				}
				true
			}
			ListKey::Handled => true,
			ListKey::Unhandled => false,
		}
	}

	// --- Panes and keys ------------------------------------------------------------------------

	fn panes(&self) -> Vec<Pane> {
		let mut panes = vec![Pane::Library, Pane::Main, Pane::Player];
		if self.queue_open {
			panes.push(Pane::Queue);
		}
		panes
	}

	/// What the focused pane shows where the user is.
	fn pane_words(&self) -> String {
		match self.pane {
			Pane::Library => self.library.describe(),
			Pane::Main => self.main_words(),
			Pane::Player => self.control_words(CONTROLS[self.control]),
			Pane::Queue => self.queue.describe(),
		}
	}

	fn go_to_pane(&mut self, pane: Pane) {
		if pane == Pane::Queue && !self.queue_open {
			self.toggle_queue();
			return;
		}
		self.pane = pane;
		self.out.sound(Sound::Pane);
		self.out
			.say_now(format!("{}. {}", pane.name(), self.pane_words()));
	}

	fn cycle_pane(&mut self, back: bool) {
		let panes = self.panes();
		let at = panes.iter().position(|p| *p == self.pane).unwrap_or(0);
		let next = if back {
			(at + panes.len() - 1) % panes.len()
		} else {
			(at + 1) % panes.len()
		};
		self.go_to_pane(panes[next]);
	}

	fn key(&mut self, key: &KeyEvent) {
		// A menu may sit over the settings (the output devices), so it comes first.
		if self.menu.is_some() {
			self.menu_key(key);
			return;
		}
		if self.form.is_some() {
			self.form_key(key);
			return;
		}
		if self.settings.is_some() {
			self.settings_key(key);
			return;
		}
		if self.global_key(key) {
			return;
		}
		let handled = match self.pane {
			Pane::Library => self.library_key(key),
			Pane::Main => self.main_key(key),
			Pane::Player => self.player_key(key),
			Pane::Queue => self.queue_key(key),
		};
		if !handled && key.plain() && key.name == "space" {
			self.play_pause();
		}
	}

	/// A media key: works whatever is open, and from any window.
	fn media_key(&mut self, key: crate::keys::MediaKey) {
		use crate::keys::MediaKey;
		match key {
			MediaKey::PlayPause => self.play_pause(),
			MediaKey::Next => self.soloist(command("skip_next", &[])),
			MediaKey::Previous => self.soloist(command("skip_prev", &[])),
			MediaKey::Stop => {
				if self.playback.is_playing() {
					self.soloist(command("pause", &[]));
					self.playback.status = "paused".into();
				}
				self.out.say_now(s::STOP_DONE);
			}
		}
	}

	fn library_key(&mut self, key: &KeyEvent) -> bool {
		let mut out = Out::default();
		let result = self.library.key(key, self.config.wrap_lists, &mut out);
		self.out.0.append(&mut out.0);
		match result {
			ListKey::Activate(row) => {
				self.activate_library(row);
				true
			}
			ListKey::Handled => true,
			ListKey::Unhandled => false,
		}
	}

	/// Shortcuts that work in every pane, as in Spotify's desktop app. True when handled.
	fn global_key(&mut self, key: &KeyEvent) -> bool {
		let text = self.in_text();
		let (ctrl, shift, alt) = (key.ctrl, key.shift, key.alt);
		match key.name.as_str() {
			"f6" if !ctrl && !alt => self.cycle_pane(shift),
			"1" | "2" | "3" | "4" if ctrl && !shift && !alt => {
				let pane = [Pane::Library, Pane::Main, Pane::Player, Pane::Queue]
					[usize::from(key.name.as_bytes()[0] - b'1')];
				self.go_to_pane(pane);
			}
			"f1" if !ctrl && !alt && !shift => self.open_help(),
			"right" if ctrl && !shift && !alt && !text => self.soloist(command("skip_next", &[])),
			"left" if ctrl && !shift && !alt && !text => self.soloist(command("skip_prev", &[])),
			"right" | "left" if shift && !ctrl && !alt && !text => self.seek(key.name == "right"),
			"left" if alt && !ctrl && !shift => self.back(),
			"up" | "down" if ctrl && !shift && !alt => self.change_volume(key.name == "up"),
			"s" if ctrl && !shift && !alt => self.toggle_shuffle(),
			"r" if ctrl && !shift && !alt => self.cycle_repeat(1),
			"l" | "k" if ctrl && !shift && !alt => self.open_search(),
			"e" if ctrl && !shift && !alt => self.toggle_queue(),
			"d" if ctrl && !shift && !alt => self.toggle_device(),
			"i" if ctrl && !shift && !alt => self.out.say_now(self.now_playing()),
			"p" if ctrl && !shift && !alt => self.open_settings(),
			"l" if ctrl && shift && !alt => self.like_playing(),
			"p" if ctrl && shift && !alt => self.add_playing(),
			"f" if ctrl && shift && !alt => self.follow_playing(),
			"c" if ctrl && shift && !alt => self.copy_playing_link(),
			"n" if ctrl && shift && !alt => self.say_next_in_queue(),
			"i" if ctrl && shift && !alt => self.playing_info(),
			"y" if ctrl && shift && !alt => self.playing_lyrics(),
			"a" if ctrl && shift && !alt => self.toggle_sing_along(),
			"t" if ctrl && shift && !alt => self.open_sleep_timer(),
			"d" if ctrl && shift && !alt => self.list_devices(),
			"o" if ctrl && !shift && !alt => self.play_from_link(),
			_ => return false,
		}
		true
	}

	fn pair(&mut self) {
		let text = if self.pairing {
			s::ALREADY_PAIRING.to_owned()
		} else if !self.installed() {
			s::SOLOIST_NOT_INSTALLED.to_owned()
		} else if self.config.effective_api_key().is_empty() {
			s::SOLOIST_NO_KEY.to_owned()
		} else if !self.owns_soloist && self.soloist_state == SoloistState::Running {
			s::PAIR_NOT_OURS.to_owned()
		} else {
			self.pairing = true;
			self.out.push(Effect::Pair);
			s::pairing(&self.config.device_name)
		};
		self.out.say_now(text);
	}

	// --- Soloist events ---------------------------------------------------------------------------

	fn soloist_report(&mut self, report: Report) {
		match report {
			Report::Connected => {
				self.connected = true;
				self.soloist_note = None;
			}
			Report::Disconnected(reason) => {
				if self.connected {
					self.out.sound(Sound::Error);
					self.out.say(s::CONNECTION_LOST);
				}
				self.connected = false;
				if !self.pairing {
					self.soloist_note = Some(s::not_connected(&reason));
				}
			}
			Report::Event(event) => {
				let was_logged_in = self.playback.logged_in;
				self.soloist_event(*event);
				if !was_logged_in && self.playback.logged_in {
					self.soloist(command("get_state", &[]));
					self.soloist(command("get_queue", &[("limit", json!(0))]));
				}
			}
		}
		self.go_on_playing();
	}

	fn soloist_event(&mut self, event: crate::soloist::Event) {
		match self.playback.apply(event) {
			Change::Status if self.awaiting_dj && self.playback.status == "idle" => {
				self.awaiting_dj = false;
				self.out.sound(Sound::Error);
				self.out.say(s::DJ_UNAVAILABLE);
			}
			Change::Track => {
				self.awaiting_dj = false;
				self.item_ended();
				self.lyrics_for_playing();
				let title = self.playback.title();
				if self.config.announce_tracks
					&& let Some(title) = &title
				{
					self.out.say(title.clone());
				}
				let window = title.map_or_else(|| s::WELCOME.into(), |t| format!("{t} - {}", s::WELCOME));
				self.out.push(Effect::Title(window));
			}
			Change::Device(text) => {
				let setup_open = self.menu.as_ref().is_some_and(|m| m.is_setup);
				self.refresh_setup();
				if setup_open && self.setup_complete() {
					self.out.sound(Sound::Loaded);
					self.out.say(format!("{text}. {}", s::SETUP_DONE));
				} else {
					self.out.say(text);
				}
			}
			Change::Refused(text) => self.out.say(text),
			Change::Queue => self.refresh_queue(),
			Change::Volume => self.remember_volume(),
			Change::Status | Change::Options | Change::Nothing => {}
		}
		self.update_soloist_when_quiet();
	}
}

/// From how many days before a Soloist build stops working the app says so.
const EXPIRY_WARNING_DAYS: u32 = 7;
/// How long after a song's sound opens its buffering is the usual start, not a stop for data.
const STARTUP_BUFFERING_MS: f64 = 3000.0;
/// How many days before a Soloist build stops working the app fetches the new one by itself.
const SOLOIST_UPDATE_DAYS: u32 = 3;

const SEARCH_KINDS_LEN: usize = s::SEARCH_KINDS.len();
/// Spotify's DJ: a playlist made for each account, with a voice between the songs.
const DJ_URI: &str = "spotify:playlist:37i9dQZF1EYkqdzj48dyYq";

fn library_row(entry: &LibEntry) -> String {
	match entry {
		LibEntry::Search => s::LIB_SEARCH.into(),
		LibEntry::Liked => s::LIB_LIKED.into(),
		LibEntry::Playlists => s::LIB_PLAYLISTS.into(),
		LibEntry::Albums => s::LIB_ALBUMS.into(),
		LibEntry::Podcasts => s::LIB_PODCASTS.into(),
		LibEntry::Artists => s::LIB_ARTISTS.into(),
		LibEntry::Dj => s::LIB_DJ.into(),
		LibEntry::Episodes => s::LIB_EPISODES.into(),
		LibEntry::Audiobooks => s::LIB_AUDIOBOOKS.into(),
		LibEntry::Recent => s::LIB_RECENT.into(),
		LibEntry::TopTracks => s::LIB_TOP_TRACKS.into(),
		LibEntry::TopArtists => s::LIB_TOP_ARTISTS.into(),
		LibEntry::NewReleases => s::LIB_NEW_RELEASES.into(),
		LibEntry::SignIn => s::LIB_SIGN_IN.into(),
		LibEntry::Setup => s::LIB_SETUP.into(),
		LibEntry::Pair => s::LIB_PAIR.into(),
		LibEntry::Settings => s::LIB_SETTINGS.into(),
		LibEntry::Help => s::LIB_HELP.into(),
	}
}

mod actions;
mod form;
pub use actions::Then;

#[cfg(test)]
mod tests;
