//! What the app asks the outside world to do: speak, play a sound, talk to Soloist or Spotify.
//!
//! The app itself never touches Windows, NVDA or the network; it returns these, and `main` carries
//! them out. That keeps every key and every event testable.

/// A short interface sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sound {
	/// Moving to the next item.
	Move,
	/// Moving past the end to the other end.
	Wrap,
	/// Trying to move past the end.
	Edge,
	/// A menu or view opened.
	Open,
	/// A menu or view closed, or going back.
	Close,
	/// Enter on an item.
	Enter,
	/// Another pane got the focus.
	Pane,
	/// Something went wrong.
	Error,
	/// A list finished loading.
	Loaded,
}

/// Where the items of a list come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
	Search {
		query: String,
		kind: String,
	},
	/// A Web API listing (`me/tracks`, `playlists/<id>/items`...), and the context its songs play in.
	Path {
		path: String,
		context: Option<String>,
	},
}

/// A request to the Web API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebCall {
	pub method: &'static str,
	/// Under `/v1`, without a query: `me/library`, `playlists/<id>/items`...
	pub path: String,
	pub query: Vec<(&'static str, String)>,
	pub body: Option<serde_json::Value>,
}

impl WebCall {
	pub fn get(path: impl Into<String>) -> Self {
		Self::new("GET", path)
	}

	pub fn new(method: &'static str, path: impl Into<String>) -> Self {
		Self {
			method,
			path: path.into(),
			query: Vec::new(),
			body: None,
		}
	}

	#[must_use]
	pub fn query(mut self, key: &'static str, value: impl Into<String>) -> Self {
		self.query.push((key, value.into()));
		self
	}

	#[must_use]
	pub fn body(mut self, body: serde_json::Value) -> Self {
		self.body = Some(body);
		self
	}
}

/// One thing to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
	/// Speak, cutting off what was being said when `interrupt`.
	Say {
		text: String,
		interrupt: bool,
	},
	Sound(Sound),
	/// The window title, which the screen reader reads on focus.
	Title(String),
	/// A command message for Soloist.
	Soloist(String),
	/// Load a page of a list; the answer comes back as `Event::Loaded` with the same request.
	Load {
		request: u64,
		source: Source,
		offset: u32,
	},
	/// Send a request to the Web API; the answer comes back as `Event::Web` with `then`.
	Web {
		call: WebCall,
		then: crate::app::Then,
	},
	/// Every entry of a paged listing (`playlists/<id>/items`), as one JSON array; the answer comes
	/// back as `Event::Web` with `then`.
	WebAll {
		path: String,
		then: crate::app::Then,
	},
	/// Play these songs, from the one at `offset`, on the Soloist device.
	PlayUris {
		uris: Vec<String>,
		offset: usize,
	},
	/// Move playback to another of the account's devices (`play` it there).
	Transfer(String),
	/// Look up the lyrics of a song; the answer comes back as `Event::Lyrics`.
	FetchLyrics(crate::lyrics::Query),
	/// Play a song within its playlist or album through the Web API.
	PlayInContext {
		context: String,
		uri: String,
	},
	SignIn,
	SignOut,
	Pair,
	/// Save the settings, and use them from now on.
	SaveConfig(Box<crate::config::Config>),
	/// Stop Soloist if the client started it, and start it again with the current settings.
	RestartSoloist,
	/// Download the latest Soloist build; the answer comes back as `Event::Installed`.
	InstallSoloist,
	/// See whether the firewall lets phones reach Soloist; the answer comes back as `Event::FirewallChecked`.
	CheckFirewall,
	/// Allow Soloist through the firewall (UAC prompt); the answer comes back as `Event::FirewallAllowed`.
	AllowFirewall,
	/// List the output devices; the answer comes back as `Event::AudioDevices`.
	ListAudioDevices,
	/// Play `uri` from `position_ms`, within `context` when there is one: after Soloist restarted.
	Resume {
		context: Option<String>,
		uri: String,
		position_ms: u64,
	},
	/// Take the media keys from any window, or give them back.
	MediaKeys(bool),
	/// Keep Soloist's volume for the next start.
	RememberVolume(u8),
	OpenUrl(String),
	SetClipboard(String),
	/// Ask GitHub for a newer Accessify; the answer comes back as `Event::UpdateChecked`.
	CheckForUpdate {
		manual: bool,
	},
	/// Download and put in place a newer Accessify; the answer comes back as `Event::Updated`.
	InstallUpdate(Box<crate::updater::Release>),
	/// Start the program at this path and close this one.
	Relaunch(std::path::PathBuf),
}

/// Collects effects while a key or event is handled.
#[derive(Debug, Default)]
pub struct Out(pub Vec<Effect>);

impl Out {
	/// Speak after what is being said.
	pub fn say(&mut self, text: impl Into<String>) {
		let text = text.into();
		if !text.trim().is_empty() {
			self.0.push(Effect::Say {
				text,
				interrupt: false,
			});
		}
	}

	/// Speak at once, cutting off what was being said: the answer to a key press.
	pub fn say_now(&mut self, text: impl Into<String>) {
		let text = text.into();
		if !text.trim().is_empty() {
			self.0.push(Effect::Say {
				text,
				interrupt: true,
			});
		}
	}

	pub fn sound(&mut self, sound: Sound) {
		self.0.push(Effect::Sound(sound));
	}

	pub fn push(&mut self, effect: Effect) {
		self.0.push(effect);
	}

	/// Everything spoken, in order (for tests).
	#[cfg(test)]
	pub fn spoken(&self) -> Vec<String> {
		self.0
			.iter()
			.filter_map(|e| match e {
				Effect::Say { text, .. } => Some(text.clone()),
				_ => None,
			})
			.collect()
	}

	/// Every sound, in order (for tests).
	#[cfg(test)]
	pub fn sounds(&self) -> Vec<Sound> {
		self.0
			.iter()
			.filter_map(|e| match e {
				Effect::Sound(s) => Some(*s),
				_ => None,
			})
			.collect()
	}
}
