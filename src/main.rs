//! Accessify: a Spotify client for blind users, built on Spotify Soloist, Spotify's official headless player.
//!
//! As in Delta, the window has no controls: the app reads every key and speaks through NVDA.
//! Soloist plays the audio and is controlled over its local WebSocket API; search, playlists and
//! the library come from Spotify's Web API. Setup and settings happen inside the app.

#![cfg_attr(not(test), windows_subsystem = "windows")]

mod app;
mod audio;
mod config;
mod effect;
mod equalizer;
mod firewall;
mod http;
mod input;
mod installer;
mod keys;
mod list;
mod lyrics;
mod model;
mod platform;
mod playback;
mod settings;
mod soloist;
mod sounds;
mod speech;
mod strings;
mod updater;
mod webapi;

use app::{App, Event};
use config::Config;
use effect::{Effect, Source};
use platform::{WinEvent, Window};
use serde_json::json;
use soloist::{Connection, command};
use std::process::Child;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use strings as s;
use webapi::WebApi;

/// How often the app hears the time go by.
const TICK: std::time::Duration = std::time::Duration::from_millis(250);

fn now_ms() -> f64 {
	SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.map_or(0.0, |d| d.as_secs_f64() * 1000.0)
}

/// Hands events from background threads to the app, and wakes the window.
#[derive(Clone)]
struct Poster {
	sender: Sender<Event>,
	waker: platform::Waker,
}

impl Poster {
	fn post(&self, event: Event) {
		if self.sender.send(event).is_ok() {
			self.waker.wake();
		}
	}
}

/// The Web API client for these settings, with the token kept in the app folder.
fn web_api(config: &Config) -> Arc<WebApi> {
	Arc::new(WebApi::new(
		config.clone(),
		config::app_dir().join("token.json"),
		Box::new(platform::open),
	))
}

/// What carries out the app's effects.
struct World {
	config: Config,
	api: Arc<WebApi>,
	soloist: Connection,
	/// The Soloist the client started, to stop on exit, for pairing and for restarts.
	child: Arc<Mutex<Option<Child>>>,
	speech: speech::Speech,
	sounds: Option<sounds::Sounds>,
	poster: Poster,
}

/// Start Soloist with `config` in this thread, keep the process, and tell the app how it went.
///
/// When Soloist won't start on the chosen output device (unplugged, say), it starts on the system
/// default instead, and the app says so.
fn start_and_report(config: &Config, child: &Arc<Mutex<Option<Child>>>, poster: &Poster) {
	// Soloist takes in the equalizer as it starts.
	let gains = config.eq_enabled.then_some(config.eq_gains);
	if let Err(reason) = equalizer::write(&config.soloist_data_dir(), gains) {
		poster.post(Event::Notice(s::failed(&reason)));
	}
	let mut result = soloist::start(config);
	let mut used = config.clone();
	if matches!(result, Err(soloist::StartError::Failed(_))) && !config.audio_device.is_empty() {
		used.audio_device.clear();
		result = soloist::start(&used);
		if result.is_ok() {
			poster.post(Event::Notice(s::output_device_failed(&config.audio_device_name)));
		}
	}
	let result = result.map(|(process, _)| {
		let pid = process.id();
		if let Ok(mut slot) = child.lock() {
			*slot = Some(process);
		}
		// Follow its log while this Soloist runs, for what its WebSocket doesn't tell.
		let running = Arc::clone(child);
		let log_poster = poster.clone();
		soloist::watch_log(
			&used,
			move || {
				running
					.lock()
					.is_ok_and(|slot| slot.as_ref().is_some_and(|p| p.id() == pid))
			},
			move |note| log_poster.post(Event::SoloistLog(note)),
		);
		true
	});
	poster.post(Event::Started(result));
}

impl World {
	/// Start Soloist in the background, unless one already listens.
	fn start_soloist(&self) {
		let config = self.config.clone();
		let child = Arc::clone(&self.child);
		let poster = self.poster.clone();
		std::thread::spawn(move || {
			let running = soloist::read_ws_address(&config.soloist_data_dir()).is_some_and(|a| {
				std::net::TcpStream::connect_timeout(&a, std::time::Duration::from_secs(1)).is_ok()
			});
			if running {
				poster.post(Event::Started(Ok(false)));
			} else {
				start_and_report(&config, &child, &poster);
			}
		});
	}

	fn stop_soloist(&self) {
		if let Ok(mut slot) = self.child.lock()
			&& let Some(mut process) = slot.take()
		{
			let _ = process.kill();
			let _ = process.wait();
		}
	}

	/// Run `work` in a thread of its own and hand its answer to the app.
	fn background(&self, work: impl FnOnce(&WebApi) -> Event + Send + 'static) {
		let api = Arc::clone(&self.api);
		let poster = self.poster.clone();
		std::thread::spawn(move || poster.post(work(&api)));
	}

	/// Use new settings: save them, and renew what depends on them.
	fn use_config(&mut self, config: Config) {
		let _ = config::save_to(&config::config_path(), &config);
		if config.effective_client_id() != self.config.effective_client_id() {
			self.api.sign_out();
		}
		if config.ui_sounds && self.sounds.is_none() {
			self.sounds = Some(sounds::Sounds::load());
		} else if !config.ui_sounds {
			self.sounds = None;
		}
		self.api = web_api(&config);
		self.config = config;
	}

	/// Carry out effects.
	#[expect(
		clippy::too_many_lines,
		reason = "one match over every effect reads best whole"
	)]
	fn carry_out(&mut self, window: &Window, effects: Vec<Effect>) {
		for effect in effects {
			match effect {
				Effect::Say { text, interrupt } => {
					self.speech.say(&text, interrupt);
				}
				Effect::Sound(sound) => {
					if let Some(sounds) = &self.sounds {
						sounds.play(sound);
					}
				}
				Effect::Title(title) => window.set_title(&title),
				Effect::Soloist(message) => self.soloist.send(message),
				Effect::Load {
					request,
					source,
					offset,
				} => self.background(move |api| Event::Loaded {
					request,
					result: match &source {
						Source::Search { query, kind } => api.search(query, kind, offset),
						Source::Path { path, .. } => api.list(path, offset),
					},
				}),
				Effect::Web { call, then } => self.background(move |api| {
					let query: Vec<(&str, String)> =
						call.query.iter().map(|(k, v)| (*k, v.clone())).collect();
					Event::Web {
						then: Box::new(then),
						result: api.request(call.method, &call.path, &query, call.body.as_ref()),
					}
				}),
				Effect::WebAll { path, then } => self.background(move |api| Event::Web {
					then: Box::new(then),
					result: api.all_items(&path),
				}),
				Effect::PlayUris { uris, offset } => {
					let device = self.config.device_name.clone();
					self.background(move |api| match api.play_uris(&device, &uris, offset) {
						Ok(()) => Event::Notice(String::new()),
						Err(reason) => Event::Notice(s::failed(&reason)),
					});
				}
				Effect::Transfer(device) => self.background(move |api| match api.transfer(&device) {
					Ok(()) => Event::Notice(String::new()),
					Err(reason) => Event::Notice(s::failed(&reason)),
				}),
				Effect::FetchLyrics(query) => {
					let poster = self.poster.clone();
					std::thread::spawn(move || {
						let result = lyrics::fetch(&query);
						poster.post(Event::Lyrics {
							uri: query.uri,
							result,
						});
					});
				}
				Effect::PlayInContext { context, uri } => {
					let device = self.config.device_name.clone();
					let soloist = self.soloist.clone();
					self.background(move |api| match api.play_in_context(&device, &context, &uri) {
						Ok(()) => Event::Notice(String::new()),
						Err(reason) => {
							// Soloist plays the song on its own when the Web API can't play it in its list.
							soloist.send(command("play", &[("uri", json!(uri))]));
							Event::Notice(format!("{}: {reason}", s::PLAYED_ALONE))
						}
					});
				}
				Effect::SignIn => self.background(|api| Event::SignedIn(api.sign_in())),
				Effect::SignOut => self.api.sign_out(),
				Effect::Pair => {
					self.stop_soloist();
					let config = self.config.clone();
					let poster = self.poster.clone();
					let child = Arc::clone(&self.child);
					std::thread::spawn(move || {
						poster.post(Event::Paired(soloist::pair(&config)));
						start_and_report(&config, &child, &poster);
					});
				}
				Effect::SaveConfig(config) => self.use_config(*config),
				Effect::RestartSoloist => {
					self.stop_soloist();
					let config = self.config.clone();
					let poster = self.poster.clone();
					let child = Arc::clone(&self.child);
					std::thread::spawn(move || start_and_report(&config, &child, &poster));
				}
				Effect::InstallSoloist => {
					self.stop_soloist();
					let poster = self.poster.clone();
					std::thread::spawn(move || {
						poster.post(Event::Installed(installer::install(&installer::builds_dir())));
					});
				}
				Effect::CheckFirewall => {
					let exe = std::path::PathBuf::from(&self.config.soloist_path);
					let poster = self.poster.clone();
					std::thread::spawn(move || poster.post(Event::FirewallChecked(firewall::allowed(&exe))));
				}
				Effect::AllowFirewall => {
					let exe = std::path::PathBuf::from(&self.config.soloist_path);
					let poster = self.poster.clone();
					std::thread::spawn(move || poster.post(Event::FirewallAllowed(firewall::allow(&exe))));
				}
				Effect::ListAudioDevices => {
					let poster = self.poster.clone();
					std::thread::spawn(move || poster.post(Event::AudioDevices(audio::output_devices())));
				}
				Effect::Resume {
					context,
					uri,
					position_ms,
				} => {
					let device = self.config.device_name.clone();
					let soloist = self.soloist.clone();
					self.background(move |api| {
						match api.play_at(&device, context.as_deref(), &uri, position_ms) {
							Ok(()) => Event::Notice(String::new()),
							Err(reason) => {
								soloist.send(command("play", &[("uri", json!(uri))]));
								Event::Notice(format!("{}: {reason}", s::PLAYED_ALONE))
							}
						}
					});
				}
				Effect::MediaKeys(on) => {
					if !window.media_keys(on) && on {
						self.speech.say(s::MEDIA_KEYS_TAKEN, false);
					}
				}
				Effect::RememberVolume(volume) => {
					self.config.last_volume = Some(volume);
					let _ = config::save_to(&config::config_path(), &self.config);
				}
				Effect::OpenUrl(url) => platform::open(&url),
				Effect::SetClipboard(text) => {
					if !platform::set_clipboard_text(&text) {
						self.speech.say(s::CLIPBOARD_ERROR, true);
					}
				}
				Effect::CheckForUpdate { manual } => {
					let poster = self.poster.clone();
					std::thread::spawn(move || {
						poster.post(Event::UpdateChecked {
							result: updater::check(),
							manual,
						});
					});
				}
				Effect::InstallUpdate(release) => {
					let poster = self.poster.clone();
					std::thread::spawn(move || {
						let result = updater::install_dir().and_then(|dir| updater::install(&release, &dir));
						poster.post(Event::Updated(result));
					});
				}
				Effect::Relaunch(program) => {
					self.stop_soloist();
					match std::process::Command::new(&program).spawn() {
						Ok(_) => window.close(),
						Err(e) => {
							self.speech.say(&s::update_failed(&e.to_string()), false);
							self.start_soloist();
						}
					}
				}
			}
		}
	}
}

/// The settings, or the defaults when the file is unreadable (kept aside as `config.broken.json`).
fn load_config() -> (Config, Option<String>) {
	config::migrate_old_name();
	let path = config::config_path();
	match config::load_from(&path) {
		Ok((config, _)) => (config, None),
		Err(reason) => {
			let _ = std::fs::rename(&path, path.with_file_name("config.broken.json"));
			let config = Config::default();
			let _ = config::save_to(&path, &config);
			(config, Some(s::settings_reset(&reason)))
		}
	}
}

fn main() {
	// What the last update left behind.
	if let Ok(dir) = updater::install_dir() {
		std::thread::spawn(move || updater::clean_up(&dir));
	}
	let (config, notice) = load_config();
	let Some(window) = Window::create(s::WELCOME) else {
		return;
	};
	let (sender, receiver): (Sender<Event>, Receiver<Event>) = channel();
	let poster = Poster {
		sender,
		waker: window.waker(),
	};
	let data_dir = config.soloist_data_dir();
	let report = poster.clone();
	let mut world = World {
		api: web_api(&config),
		soloist: soloist::connect(
			move || soloist::read_ws_address(&data_dir),
			move |r| report.post(Event::Soloist(r)),
		),
		child: Arc::new(Mutex::new(None)),
		speech: speech::Speech::load(),
		sounds: config.ui_sounds.then(sounds::Sounds::load),
		poster,
		config: config.clone(),
	};
	let mut app = App::new(
		config,
		world.api.is_signed_in(),
		Box::new(platform::clipboard_text),
		Box::new(now_ms),
	);
	world.start_soloist();
	// A steady beat for what happens in time: lyrics sung along, the sleep timer.
	let ticker = world.poster.clone();
	std::thread::spawn(move || {
		loop {
			std::thread::sleep(TICK);
			ticker.post(Event::Tick);
		}
	});
	let mut first = app.start();
	if let Some(text) = notice {
		first.push(Effect::Say {
			text,
			interrupt: false,
		});
	}
	if world.api.needs_new_permissions() {
		first.push(Effect::Say {
			text: s::NEW_PERMISSIONS.into(),
			interrupt: false,
		});
	}
	if world.config.media_keys {
		first.push(Effect::MediaKeys(true));
	}
	world.carry_out(&window, first);
	window.run(|event| {
		match event {
			WinEvent::Key(key) => {
				let effects = app.handle(Event::Key(key));
				world.carry_out(&window, effects);
			}
			WinEvent::Media(key) => {
				let effects = app.handle(Event::Media(key));
				world.carry_out(&window, effects);
			}
			WinEvent::Wake => {
				while let Ok(event) = receiver.try_recv() {
					let effects = app.handle(event);
					world.carry_out(&window, effects);
				}
			}
			WinEvent::Quit => return false,
		}
		true
	});
	world.stop_soloist();
}
