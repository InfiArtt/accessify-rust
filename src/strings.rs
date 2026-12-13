//! Every text the app speaks, in one place, so it can be translated later.

// --- Panes and their parts ---------------------------------------------------
pub const PANE_LIBRARY: &str = "Library";
pub const PANE_MAIN: &str = "Main";
pub const PANE_PLAYER: &str = "Now playing bar";
pub const PANE_QUEUE: &str = "Queue panel";
pub const QUEUE_CLOSED: &str = "Queue panel closed";

// --- Library entries --------------------------------------------------------
pub const LIB_SEARCH: &str = "Search";
pub const LIB_LIKED: &str = "Liked Songs";
pub const LIB_PLAYLISTS: &str = "Playlists";
pub const LIB_ALBUMS: &str = "Albums";
pub const LIB_PODCASTS: &str = "Podcasts";
pub const LIB_ARTISTS: &str = "Artists";
pub const LIB_DJ: &str = "DJ";
pub const DJ_STARTING: &str = "Starting DJ";
pub const DJ_UNAVAILABLE: &str = "DJ isn't available on this Spotify account or in its country";
pub const LIB_SIGN_IN: &str = "Sign in to Spotify";
pub const LIB_PAIR: &str = "Pair the device again";
pub const LIB_SETTINGS: &str = "Settings";
pub const LIB_HELP: &str = "Keyboard help";

// --- Kinds of items ------------------------------------------------------------
pub const KIND_ALBUM: &str = "album";
pub const KIND_ARTIST: &str = "artist";
pub const KIND_PLAYLIST: &str = "playlist";
pub const KIND_PODCAST: &str = "podcast";
pub const KIND_AUDIOBOOK: &str = "audiobook";

/// Search types: Spotify's name, and what the user hears.
pub const SEARCH_KINDS: [(&str, &str); 7] = [
	("track", "Songs"),
	("album", "Albums"),
	("artist", "Artists"),
	("playlist", "Playlists"),
	("show", "Podcasts"),
	("episode", "Episodes"),
	("audiobook", "Audiobooks"),
];

// --- Lists ----------------------------------------------------------------------
pub const LOADING: &str = "Loading";
pub const EMPTY: &str = "Empty";
pub const LOAD_MORE: &str = "Load more";
pub const LOADING_MORE: &str = "Loading more";
pub const NO_MATCHES: &str = "No matches";
pub const FILTER_CLEARED: &str = "Filter cleared";
pub const NOTHING_BEFORE: &str = "No earlier view";
pub const QUEUE_EMPTY: &str = "The queue is empty";

// --- Search ---------------------------------------------------------------------
pub const SEARCH_FIELD: &str = "Search, edit";
pub const SEARCH_TYPE: &str = "Search type";
pub const SEARCH_RESULTS: &str = "Results";
pub const TYPE_SOMETHING: &str = "Type something to search for";
pub const ARROWS_CHANGE: &str = "left and right arrows change it";

// --- Now playing bar ------------------------------------------------------------
pub const NOTHING_PLAYING: &str = "Nothing playing";
pub const PLAYING: &str = "playing";
pub const PAUSED: &str = "paused";
pub const BUFFERING: &str = "loading";
pub const STOPPED: &str = "stopped";
pub const PREVIOUS: &str = "Previous";
pub const NEXT: &str = "Next";
pub const PLAY: &str = "Play";
pub const PAUSE: &str = "Pause";
pub const POSITION: &str = "Position";
pub const VOLUME: &str = "Volume";
pub const SHUFFLE: &str = "Shuffle";
pub const REPEAT: &str = "Repeat";
pub const ACTIVE_DEVICE: &str = "Active device";
pub const QUEUE: &str = "Queue";
pub const BUTTON: &str = "button";
pub const SLIDER: &str = "slider";
pub const CHECK_BOX: &str = "check box";
pub const CHECKED: &str = "checked";
pub const NOT_CHECKED: &str = "not checked";
pub const REPEAT_OFF: &str = "off";
pub const REPEAT_ALL: &str = "all";
pub const REPEAT_ONE: &str = "one song";
pub const SHUFFLE_ON: &str = "Shuffle on";
pub const SHUFFLE_OFF: &str = "Shuffle off";
pub const ACTIVATING: &str = "Making this the active device";
pub const DEACTIVATED: &str = "Device released";

// --- Menus ----------------------------------------------------------------------
pub const MENU_ACTIONS: &str = "Actions";
pub const MENU_PLAY: &str = "Play";
pub const MENU_OPEN: &str = "Open";
pub const MENU_QUEUE: &str = "Add to queue";
pub const MENU_ALBUM: &str = "Go to album";
pub const MENU_ARTIST: &str = "Go to artist";
pub const MENU_CLOSED: &str = "Closed";
pub const CANT_PLAY: &str = "This can't be played directly; open it first";
pub const ONLY_SONGS_QUEUE: &str = "Only songs can be added to the queue";

// --- Text fields ----------------------------------------------------------------
pub const BLANK: &str = "blank";
pub const SELECTED_ALL: &str = "Selected all";
pub const COPIED: &str = "Copied";
pub const CUT: &str = "Cut";
pub const PASTED: &str = "Pasted";
pub const NOTHING_TO_COPY: &str = "Nothing to copy";
pub const CLIPBOARD_ERROR: &str = "Clipboard error";

// --- Device, sign-in and the rest -------------------------------------------------
pub const WELCOME: &str = "Accessify";
pub const CONNECTING: &str = "Connecting to Soloist";
pub const CONNECTION_LOST: &str = "Connection to Soloist lost";
pub const OPENING_BROWSER: &str = "Opening the browser to sign in to Spotify";
pub const SIGNED_IN: &str = "Signed in to Spotify";
pub const NOT_SIGNED_IN: &str = "Not signed in to Spotify";
pub const SIGNED_OUT: &str = "Signed out of Spotify";
pub const ALREADY_PAIRING: &str = "Pairing is already running";
pub const PAIR_NOT_OURS: &str = "This Soloist was not started by the client. Close it first, then try again.";
pub const PAIRED: &str = "Paired. Soloist is starting again.";
pub const PAIR_TIMED_OUT: &str = "Pairing timed out: the device was not chosen in a Spotify app.";
pub const PLAYED_ALONE: &str = "Played on its own, not in its list";
pub const SOLOIST_NOT_INSTALLED: &str = "Soloist is not installed yet";
pub const SOLOIST_NO_KEY: &str = "Soloist needs its API key";
pub const SOLOIST_EXPIRED: &str = "This Soloist build has expired; builds last 90 days";
pub const INSTALLING: &str = "Downloading Soloist from Spotify";
pub const ALREADY_INSTALLING: &str = "Soloist is already downloading";
pub const INSTALLED: &str = "Soloist installed. Starting it.";
pub const EXPIRED_UPDATING: &str = "This Soloist build expired. Downloading the new one from Spotify.";
pub const RESTARTING: &str = "Starting Soloist again";
pub const KEY_SAVED: &str = "API key saved. Starting Soloist.";
pub const NO_KEY_ON_CLIPBOARD: &str = "The clipboard holds no API key. Copy the key on Spotify's page first.";
pub const OPENING_KEY_PAGE: &str = "Opening Spotify's page. Sign in, create a Soloist API key and copy it, then come \
	back and press Enter on Paste the API key.";
/// Where Soloist API keys are made.
pub const API_KEY_PAGE: &str = "https://developer.spotify.com/dashboard/soloist";

// --- Settings ---------------------------------------------------------------------------
pub const SETTINGS_TITLE: &str = "Settings";
pub const SETTINGS_KEYS: &str = "Control+Tab changes the tab, Tab and the arrows move, Left and Right change, Enter \
	presses, Escape closes.";
pub const TAB_PLAYBACK: &str = "Playback";
pub const TAB_EQUALIZER: &str = "Equalizer";
pub const EQ_ON: &str = "Equalizer";
pub const EQ_PRESET: &str = "Preset";
pub const EQ_MANUAL: &str = "Manual";
pub const EQ_SAVE_AS: &str = "Save as a preset of your own, type a name";
pub const EQ_APPLY: &str = "Apply now and listen";
pub const EQ_APPLYING: &str = "Equalizer applied. Soloist restarts, and the song goes on where it was.";
pub const EQ_NAME_TAKEN: &str = "A preset has that name already. Choose another name.";
pub const EQ_NOTHING_TO_APPLY: &str = "The equalizer is already in use as it is.";

pub fn eq_saved(name: &str) -> String {
	format!("Saved as {name}.")
}

pub fn eq_delete(name: &str) -> String {
	format!("Delete the preset {name}")
}

pub fn eq_deleted(name: &str) -> String {
	format!("{name} deleted. The equalizer is Flat now.")
}
pub const TAB_INTERFACE: &str = "Interface";
pub const TAB_SOLOIST: &str = "Soloist";
pub const TAB_ACCOUNT: &str = "Account";
pub const TAB_ABOUT: &str = "About";
pub const CHANGELOG_TITLE: &str = "Changelog";
pub const CHANGELOG: &str = "Changelog: what changed in each version";

pub fn about(version: &str) -> String {
	format!("Accessify version {version}, created by Rafli")
}
pub const ANNOUNCE_TRACKS: &str = "Announce new songs";
pub const VOLUME_STEP: &str = "Volume step";
pub const SEEK_STEP: &str = "Seek step";
pub const STARTING_VOLUME: &str = "Starting volume";
pub const SYSTEM_VOLUME: &str = "Last used";
pub const UI_SOUNDS: &str = "Interface sounds";
pub const WRAP_LISTS: &str = "Lists wrap around";
pub const TYPING_ECHO: &str = "Typing echo";
pub const ECHO_NAMES: [&str; 4] = ["Characters", "Words", "Both", "Off"];
pub const SEARCH_LIMIT: &str = "Results per search";
pub const DEVICE_NAME: &str = "Device name";
pub const CACHE_SIZE: &str = "Cache size";
pub const CACHE_NAMES: [&str; 5] = ["No limit", "500 MB", "1 GB", "2 GB", "5 GB"];
pub const VERBOSE_LOG: &str = "Detailed Soloist log";
pub const UPDATE_SOLOIST: &str = "Update Soloist now";
pub const KEY_REJECTED: &str = "Spotify rejected the Soloist API key, so Soloist can't log in. Check the key on \
	Spotify's page or create a new one, copy it, and paste it in step 3.";

pub fn login_failed(reason: &str) -> String {
	format!("Soloist could not log in to Spotify: {reason}")
}

/// The Soloist build and how long it still runs, for the settings.
pub fn soloist_build(version: Option<&str>, days_left: Option<u32>) -> String {
	let version = version.map_or_else(|| "Soloist".to_owned(), |v| format!("Soloist {v}"));
	match days_left {
		Some(1) => format!("{version}, expires in 1 day"),
		Some(days) => format!("{version}, expires in {days} days"),
		None => version,
	}
}

fn days(count: u32) -> String {
	if count == 1 {
		"1 day".to_owned()
	} else {
		format!("{count} days")
	}
}

pub fn expires_soon(count: u32) -> String {
	format!(
		"This Soloist build stops working in {}. Accessify fetches the new one 3 days before.",
		days(count)
	)
}

pub fn soloist_auto_update(count: u32) -> String {
	format!(
		"This Soloist build stops working in {}, so Accessify is fetching the new one.",
		days(count)
	)
}

// --- Accessify's own updates --------------------------------------------------------------
pub const STOP_DONE: &str = "Stopped";
pub const MEDIA_KEYS: &str = "Media keys control Accessify from any window";
pub const MEDIA_KEYS_TAKEN: &str = "Another program holds the keyboard's media keys, so they don't reach Accessify. \
	Close it, then turn Media keys off and on again in Settings, Interface tab.";
pub const CHECK_UPDATES: &str = "Check for updates when Accessify starts";
pub const UPDATE_NOW: &str = "Update now";
pub const WHATS_NEW: &str = "What's new";
pub const LATER: &str = "Later";
pub const NO_NOTES: &str = "The release says nothing about what changed.";
pub const CHECKING_UPDATES: &str = "Checking for updates";
pub const UPDATED: &str = "Accessify is updated. It starts again now.";

pub fn check_updates_now(version: &str) -> String {
	format!("Check for updates now, you have Accessify {version}")
}

pub fn update_to(version: &str) -> String {
	format!("Update to Accessify {version}")
}

pub fn update_available(version: &str, current: &str) -> String {
	format!("Accessify {version} is available. You have {current}.")
}

pub fn up_to_date(version: &str) -> String {
	format!("Accessify {version} is the latest version.")
}

pub fn updating(version: &str) -> String {
	format!("Downloading Accessify {version}")
}

pub fn update_failed(reason: &str) -> String {
	format!("Accessify could not be updated: {reason}")
}

pub fn check_failed(reason: &str) -> String {
	format!("Could not check for updates: {reason}")
}
pub const SIGN_IN_AGAIN: &str = "Sign in again";
pub const SIGN_OUT: &str = "Sign out";
pub const API_KEY: &str = "Soloist API key";
pub const PASTE_API_KEY: &str = "Paste the API key from the clipboard";
pub const GET_API_KEY: &str = "Open Spotify's page to get an API key";
pub const OWN_CLIENT_ID: &str = "Own Client ID, optional";
pub const UNIT_PERCENT: &str = "percent";
pub const UNIT_SECONDS: &str = "seconds";
pub const UNIT_RESULTS: &str = "results";
pub const EDIT: &str = "edit";
pub const SET: &str = "set";
pub const CANCELLED: &str = "Cancelled";

pub fn settings_reset(reason: &str) -> String {
	format!(
		"The settings could not be read, so they were reset. The old file is kept as config.broken.json. {reason}"
	)
}

pub fn tab_of(name: &str, index: usize, count: usize) -> String {
	format!("{name} tab, {index} of {count}")
}

pub fn editing(label: &str, value: &str) -> String {
	format!("Editing {label}. {value}. Enter saves, Escape cancels.")
}

// --- Setup ------------------------------------------------------------------------------
pub const SETUP_TITLE: &str = "Setup";
pub const SETUP_CLOSE: &str = "Close setup";
pub const SETUP_DONE: &str = "Setup is done. Enjoy the music.";
pub const LIB_SETUP: &str = "Setup";

pub fn setup_install(state: &str) -> String {
	format!("Step 1, Soloist: {state}")
}
pub const SETUP_NOT_INSTALLED: &str = "not installed. Press Enter to download it from Spotify";
pub const SETUP_INSTALLING: &str = "downloading";
pub const SETUP_INSTALLED: &str = "installed";

pub fn setup_key(set: bool, rejected: bool) -> String {
	if rejected {
		"Step 2, Soloist API key: rejected by Spotify. Press Enter to open Spotify's page, check the key or create \
		a new one, and copy it"
			.into()
	} else if set {
		"Step 2, Soloist API key: set".into()
	} else {
		"Step 2, Soloist API key: not set. Press Enter to open Spotify's page, sign in, create a key and copy it".into()
	}
}
pub const SETUP_PASTE: &str = "Step 3, paste the API key: copy the key, then press Enter here";

pub fn setup_network(allowed: Option<bool>) -> String {
	match allowed {
		Some(true) => "Step 4, home network: Soloist is allowed".into(),
		Some(false) => {
			"Step 4, home network: Windows Firewall blocks Soloist, so phones can't find it. Press Enter \
			to allow it; Windows asks for permission"
				.into()
		}
		None => "Step 4, home network: checking".into(),
	}
}

pub fn setup_sign_in(signed_in: bool) -> String {
	if signed_in {
		"Step 5, Spotify sign-in: signed in".into()
	} else {
		"Step 5, Spotify sign-in: not signed in. Press Enter to sign in in the browser".into()
	}
}

pub fn setup_pair(paired: bool, device: &str) -> String {
	if paired {
		format!("Step 6, pairing: paired as {device}")
	} else {
		format!(
			"Step 6, pairing: not paired yet. Nothing to press here: on your phone, open Spotify, play something, \
			open the device list and choose \"{device}\". You'll hear when it worked. Press Enter if it isn't there"
		)
	}
}

/// What to check when the device does not show up on the phone.
pub fn pair_help(device: &str) -> String {
	format!(
		"If \"{device}\" isn't in the phone's device list: the phone must be on the same Wi-Fi as this computer, \
		not on mobile data. A VPN on this computer, such as Cloudflare WARP, can hide it; pause it and try again. \
		Step 4 must say Soloist is allowed."
	)
}

pub const FIREWALL_ALLOWING: &str = "Asking Windows to allow Soloist on your home network. Accept the prompt with \
	Alt+Y.";
pub const FIREWALL_ALLOWED: &str =
	"Soloist is allowed on your home network. Look for the device on your phone now.";
pub const FIREWALL_DECLINED: &str = "Windows was not allowed to change the firewall.";
pub const ALLOW_NETWORK: &str = "Allow Soloist on your home network";

// --- Output device ------------------------------------------------------------------------
pub const OUTPUT_DEVICE: &str = "Output device";
pub const SYSTEM_DEFAULT: &str = "System default";
pub const DEFAULT_MARK: &str = "Windows default";
pub const CURRENT_MARK: &str = "current";

pub fn output_device_failed(name: &str) -> String {
	format!("Soloist could not start on {name}, so it plays on the system default this time.")
}

pub fn output_device(name: &str) -> String {
	format!(
		"{OUTPUT_DEVICE}: {}",
		if name.is_empty() { SYSTEM_DEFAULT } else { name }
	)
}

pub const QUALITY: &str = "Audio quality";
pub const QUALITY_OFF: &str = "not reported. Soloist says it only with its detailed log on; press Enter to turn \
	it on";
pub const QUALITY_WAITING: &str = "Soloist says it when the next song starts";
pub const QUALITY_TURNED_ON: &str = "Soloist's detailed log is on. Soloist restarts, the song goes on, and the \
	quality is known from the next song on.";

/// A number with commas between thousands: 1411 is "1,411".
fn thousands(number: u64) -> String {
	let digits = number.to_string();
	let mut grouped = String::new();
	for (index, digit) in digits.chars().enumerate() {
		if index > 0 && (digits.len() - index).is_multiple_of(3) {
			grouped.push(',');
		}
		grouped.push(digit);
	}
	grouped
}

/// What Soloist streams: "FLAC, 1,411 kbps, 44.1 kHz".
pub fn quality(codec: Option<&str>, bitrate: Option<u32>, sample_rate: Option<u32>) -> String {
	let mut parts = Vec::new();
	if let Some(codec) = codec {
		parts.push(codec.to_uppercase());
	}
	if let Some(bits) = bitrate {
		parts.push(format!("{} kbps", thousands(u64::from(bits.div_ceil(1000)))));
	}
	if let Some(hertz) = sample_rate {
		let khz = f64::from(hertz) / 1000.0;
		parts.push(if hertz % 1000 == 0 {
			format!("{khz:.0} kHz")
		} else {
			format!("{khz:.1} kHz")
		});
	}
	parts.join(", ")
}

pub const STALLED: &str = "Buffering: the sound waits for data from Spotify";

/// The rest of the audio quality: loudness, the output device's format, and stops to buffer.
pub fn quality_more(loudness: Option<f64>, device: Option<(u32, u32)>, stalls: u32) -> String {
	let mut parts = Vec::new();
	if let Some(db) = loudness {
		parts.push(format!("loudness {db:.1} dB"));
	}
	if let Some((hertz, bits)) = device {
		let khz = f64::from(hertz) / 1000.0;
		let rate = if hertz % 1000 == 0 {
			format!("{khz:.0}")
		} else {
			format!("{khz:.1}")
		};
		parts.push(format!("Windows plays it at {rate} kHz, {bits}-bit"));
	}
	match stalls {
		0 => {}
		1 => parts.push("stopped once to buffer".into()),
		count => parts.push(format!("stopped {count} times to buffer")),
	}
	parts.join("; ")
}

pub fn output_changed(name: &str) -> String {
	format!("Soloist now plays on {name}. It restarts, and the song goes on where it was.")
}

pub fn pairing(device: &str) -> String {
	format!(
		"Pairing. Open the Spotify app on another device on the same network, choose \"{device}\" in the device \
		list, and play something."
	)
}

pub fn pair_failed(reason: &str) -> String {
	format!("{reason} Soloist is starting again with the old session.")
}

pub fn not_connected(reason: &str) -> String {
	format!("Not connected to Soloist: {reason}")
}

pub fn device_not_paired(name: &str) -> String {
	format!(
		"{name} is not connected to a Spotify account yet. In the Spotify app, choose \"{name}\" in the device list \
		and play something."
	)
}

pub fn device_active(name: &str) -> String {
	format!("{name} is the active device")
}

pub fn device_inactive(name: &str) -> String {
	format!("{name} is connected but not active")
}

// --- Composed texts -----------------------------------------------------------------

/// "Song by Artist", or just the name when nobody is credited.
/// Why Spotify won't play something, from its restriction reason.
pub fn unplayable(reason: Option<&str>) -> String {
	match reason {
		Some("payment_required") => "not playable: it has to be bought on Spotify".into(),
		Some("market") => "not playable: not available in your country".into(),
		Some("product") => "not playable with your subscription".into(),
		Some("explicit") => "not playable: explicit content is turned off".into(),
		_ => "not playable".into(),
	}
}

/// What Enter says on something Spotify won't play: its name and why.
pub fn cant_play(name: &str, why: &str) -> String {
	format!("{name}, {why}")
}

pub fn song_by(name: &str, by: &str) -> String {
	if by.is_empty() {
		name.to_owned()
	} else {
		format!("{name} by {by}")
	}
}

/// "playlist by Owner", or just the kind.
pub fn kind_by(kind: &str, by: &str) -> String {
	if by.is_empty() {
		kind.to_owned()
	} else {
		format!("{kind} by {by}")
	}
}

pub fn songs_count(count: u64) -> String {
	if count == 1 {
		"1 song".into()
	} else {
		format!("{count} songs")
	}
}

pub fn time_of(at: &str, length: &str) -> String {
	format!("{at} of {length}")
}

pub fn from_context(name: &str) -> String {
	format!(", from {name}")
}

/// "label, 3 of 12".
pub fn position_in(label: &str, index: usize, count: usize) -> String {
	format!("{label}, {index} of {count}")
}

pub fn percent(value: u8) -> String {
	format!("{value} percent")
}

pub fn volume(value: u8) -> String {
	format!("Volume {value} percent")
}

pub fn repeat_mode(word: &str) -> String {
	format!("Repeat {word}")
}

pub fn added_to_queue(name: &str) -> String {
	format!("{name} added to the queue")
}

pub fn search_results(kind: &str, query: &str) -> String {
	format!("{kind} for \"{query}\"")
}

pub fn failed(reason: &str) -> String {
	format!("Couldn't load: {reason}")
}

/// How a character is spoken when typed or reviewed.
pub fn char_name(c: char) -> String {
	match c {
		' ' => "space".into(),
		'.' => "dot".into(),
		',' => "comma".into(),
		'-' => "dash".into(),
		'\'' => "apostrophe".into(),
		'"' => "quote".into(),
		'/' => "slash".into(),
		'\\' => "backslash".into(),
		':' => "colon".into(),
		';' => "semicolon".into(),
		'!' => "bang".into(),
		'?' => "question".into(),
		'&' => "and".into(),
		'(' => "left paren".into(),
		')' => "right paren".into(),
		_ => c.to_string(),
	}
}

/// The keyboard help, line by line.
pub const HELP: [&str; 29] = [
	"F6 and Shift+F6: move between the library, the main view, the now playing bar and the queue panel",
	"Control+1 to Control+4: go to the library, main view, now playing bar or queue panel",
	"Up and down arrows: move in a list. Home and End: first and last. Page Up and Page Down: ten at a time",
	"Type letters in a list to filter it; Backspace removes a letter, Escape clears the filter",
	"Enter: open or play. Shift+Enter: add a song to the queue",
	"Applications key or Shift+F10: actions for the item, such as Go to album",
	"Alt+Left arrow or Backspace: back to the previous view",
	"Space: play or pause",
	"The keyboard's Play/Pause, Next, Previous and Stop keys work from any window",
	"Control+Right and Control+Left: next and previous song",
	"Shift+Right and Shift+Left: forward and back by the seek step",
	"Control+Up and Control+Down: volume up and down",
	"Control+S: shuffle. Control+R: repeat mode",
	"Control+L or Control+K: search",
	"Control+E: open or close the queue panel",
	"Control+D: make this the active device, or release it",
	"Control+I: say what is playing",
	"Control+P: settings. In them, Control+Tab changes the tab; every change is saved at once",
	"F1: this help. Alt+F4: quit",
	"In the search: Tab moves between the search field, the search type and the results",
	"In the search field: Enter searches. Left and right read characters, Control with them reads words",
	"Up or Down in the search field reads what is typed",
	"Control+A selects everything, Control+C copies, Control+X cuts, Control+V pastes",
	"In the now playing bar: Tab, Up and Down move between controls",
	"Left and Right change the position, volume and repeat mode; Home and End go to their ends",
	"Enter or Space presses a button or flips a check box",
	"In the queue panel: Enter plays that song now. Escape closes the panel",
	"The library: Search, Liked Songs, Playlists, Albums, Podcasts, Artists and DJ; Enter opens one",
	"Setup, signing in, pairing again and the settings are at the end of the library",
];
