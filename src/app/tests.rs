use super::*;
use crate::soloist::{Entity, Event as SoloistEvent, Options, PlaybackState, Position, QueueEntry};

fn app() -> App {
	let config = Config {
		soloist_path: "C:\\soloist.exe".into(),
		device_name: "Room".into(),
		api_key: "k".repeat(32),
		..Config::default()
	};
	let mut app = App::new(config, true, Box::new(|| Some("clip".into())), Box::new(|| 0.0));
	app.start();
	app
}

fn press(app: &mut App, key: &str) -> Vec<Effect> {
	app.handle(Event::Key(KeyEvent::parse(key)))
}

fn type_text(app: &mut App, text: &str) {
	for c in text.chars() {
		app.handle(Event::Key(KeyEvent::typed(c)));
	}
}

fn spoken(effects: &[Effect]) -> Vec<String> {
	effects
		.iter()
		.filter_map(|e| match e {
			Effect::Say { text, .. } => Some(text.clone()),
			_ => None,
		})
		.collect()
}

fn said(effects: &[Effect]) -> String {
	spoken(effects).join(" | ")
}

fn soloist_commands(effects: &[Effect]) -> Vec<String> {
	effects
		.iter()
		.filter_map(|e| match e {
			Effect::Soloist(message) => {
				let value: serde_json::Value = serde_json::from_str(message).unwrap();
				Some(value["command"].as_str().unwrap().to_owned())
			}
			_ => None,
		})
		.collect()
}

fn load_request(effects: &[Effect]) -> (u64, Source, u32) {
	effects
		.iter()
		.find_map(|e| match e {
			Effect::Load {
				request,
				source,
				offset,
			} => Some((*request, source.clone(), *offset)),
			_ => None,
		})
		.expect("a load")
}

fn song(name: &str) -> Item {
	Item {
		kind: Kind::Track,
		uri: format!("spotify:track:{name}"),
		id: name.into(),
		name: name.into(),
		by: "Singer".into(),
		duration_ms: Some(180_000),
		album: Some(Link {
			id: "al".into(),
			uri: "spotify:album:al".into(),
			name: "Record".into(),
		}),
		..Item::default()
	}
}

fn playlist(name: &str) -> Item {
	Item {
		kind: Kind::Playlist,
		uri: format!("spotify:playlist:{name}"),
		id: name.into(),
		name: name.into(),
		..Item::default()
	}
}

fn playing(app: &mut App) {
	app.handle(Event::Soloist(Report::Connected));
	app.handle(Event::Soloist(Report::Event(Box::new(
		SoloistEvent::PlaybackState(PlaybackState {
			status: "playing".into(),
			item: Some(Entity {
				uri: "spotify:track:1".into(),
				entity_type: "track".into(),
				decorations: json!({"identity": {"name": "Tune"}, "creators": [{"name": "Band"}],
				"playback": {"duration_ms": 200_000}}),
			}),
			position: Some(Position {
				position_ms: 60_000.0,
				timestamp_ms: 0.0,
				speed: 0.0,
			}),
			volume: Some(50.0),
			context: None,
			is_active: true,
			options: Some(Options {
				shuffle: false,
				repeat: "off".into(),
			}),
		}),
	))));
}

#[test]
fn start_greets_and_loads_the_library() {
	let config = Config::default();
	let mut app = App::new(config, true, Box::new(|| None), Box::new(|| 0.0));
	let effects = app.start();
	assert_eq!(said(&effects), "Accessify. Library. Search, 1 of 17");
	assert!(effects.contains(&Effect::Title("Accessify".into())));
}

#[test]
fn signed_out_offers_sign_in() {
	let config = Config {
		api_key: "k".repeat(32),
		..Config::default()
	};
	let mut app = App::new(config, false, Box::new(|| None), Box::new(|| 0.0));
	let effects = app.start();
	// The setup opens on the first step not done: signing in.
	assert!(said(&effects).ends_with(
		"Setup. Step 5, Spotify sign-in: not signed in. Press Enter to sign in in the browser, 5 of 7"
	));
	press(&mut app, "escape");
	press(&mut app, "end");
	for _ in 0..3 {
		press(&mut app, "up");
	}
	let effects = press(&mut app, "up");
	assert_eq!(said(&effects), "Sign in to Spotify, 14 of 18");
	let effects = press(&mut app, "return");
	assert!(effects.contains(&Effect::SignIn));
	let effects = app.handle(Event::SignedIn(Ok(())));
	assert_eq!(spoken(&effects), [s::SIGNED_IN]);
	assert_eq!(app.library.rows().len(), 17);
}

fn saved_config(effects: &[Effect]) -> Option<Config> {
	effects.iter().rev().find_map(|e| match e {
		Effect::SaveConfig(config) => Some((**config).clone()),
		_ => None,
	})
}

#[test]
fn setup_walks_through_install_key_sign_in_and_pairing() {
	let key = "0123456789abcdef0123456789abcdef";
	let mut app = App::new(
		Config::default(),
		false,
		Box::new(move || Some(key.into())),
		Box::new(|| 0.0),
	);
	app.start();
	// Soloist is missing: the setup says so and offers the download.
	let effects = app.handle(Event::Started(Err(StartError::NotInstalled)));
	assert_eq!(spoken(&effects), Vec::<String>::new());
	let menu = app.menu.as_ref().unwrap();
	assert_eq!(
		menu.list.rows()[0],
		"Step 1, Soloist: not installed. Press Enter to download it from Spotify"
	);
	press(&mut app, "home");
	let effects = press(&mut app, "return");
	assert!(effects.contains(&Effect::InstallSoloist));
	assert_eq!(said(&press(&mut app, "return")), s::ALREADY_INSTALLING);
	let effects = app.handle(Event::Installed(Ok("C:\\soloist\\soloist.exe".into())));
	assert_eq!(
		saved_config(&effects).unwrap().soloist_path,
		"C:\\soloist\\soloist.exe"
	);
	assert!(effects.contains(&Effect::RestartSoloist));
	assert_eq!(
		app.menu.as_ref().unwrap().list.rows()[0],
		"Step 1, Soloist: installed"
	);
	// Soloist wants its key: the page opens, and the key comes from the clipboard.
	app.handle(Event::Started(Err(StartError::NoKey)));
	let effects = press(&mut app, "down");
	assert!(said(&effects).starts_with("Step 2, Soloist API key: not set"));
	assert!(press(&mut app, "return").contains(&Effect::OpenUrl(s::API_KEY_PAGE.into())));
	press(&mut app, "down");
	let effects = press(&mut app, "return");
	assert_eq!(saved_config(&effects).unwrap().api_key, key);
	assert!(effects.contains(&Effect::RestartSoloist));
	assert_eq!(
		app.menu.as_ref().unwrap().list.rows()[1],
		"Step 2, Soloist API key: set"
	);
	// Once Soloist runs, the firewall is checked; a blocked one is allowed after a UAC prompt.
	let effects = app.handle(Event::Started(Ok(true)));
	assert!(effects.contains(&Effect::CheckFirewall));
	assert_eq!(
		app.menu.as_ref().unwrap().list.rows()[3],
		"Step 4, home network: checking"
	);
	app.handle(Event::FirewallChecked(false));
	assert!(
		said(&press(&mut app, "down")).starts_with("Step 4, home network: Windows Firewall blocks Soloist")
	);
	let effects = press(&mut app, "return");
	assert!(effects.contains(&Effect::AllowFirewall));
	assert_eq!(said(&effects), s::FIREWALL_ALLOWING);
	assert_eq!(
		said(&app.handle(Event::FirewallAllowed(Err(s::FIREWALL_DECLINED.into())))),
		s::FIREWALL_DECLINED
	);
	assert_eq!(
		said(&app.handle(Event::FirewallAllowed(Ok(())))),
		s::FIREWALL_ALLOWED
	);
	assert_eq!(
		app.menu.as_ref().unwrap().list.rows()[3],
		"Step 4, home network: Soloist is allowed"
	);
	assert_eq!(
		said(&press(&mut app, "return")),
		"Step 4, home network: Soloist is allowed"
	);
	// Sign in, then pair: the setup says when everything is done.
	press(&mut app, "down");
	assert!(press(&mut app, "return").contains(&Effect::SignIn));
	app.handle(Event::Soloist(Report::Connected));
	press(&mut app, "down");
	assert!(
		said(&press(&mut app, "return")).starts_with("If \"Accessify\" isn't in the phone's device list")
	);
	app.handle(Event::SignedIn(Ok(())));
	let effects = app.handle(Event::Soloist(Report::Event(Box::new(SoloistEvent::AuthState {
		logged_in: true,
		is_active: true,
		device_name: "Accessify".into(),
	}))));
	assert!(said(&effects).ends_with(s::SETUP_DONE));
	assert_eq!(
		app.menu.as_ref().unwrap().list.rows()[5],
		"Step 6, pairing: paired as Accessify"
	);
	press(&mut app, "end");
	press(&mut app, "return");
	assert!(app.menu.is_none());
}

#[test]
fn a_clipboard_without_a_key_is_refused_and_expired_builds_update_themselves() {
	let mut app = App::new(
		Config::default(),
		false,
		Box::new(|| Some("not a key".into())),
		Box::new(|| 0.0),
	);
	app.start();
	app.menu.as_mut().unwrap().list.select(2);
	let effects = press(&mut app, "return");
	assert_eq!(said(&effects), s::NO_KEY_ON_CLIPBOARD);
	assert_eq!(saved_config(&effects), None);
	let effects = app.handle(Event::Started(Err(StartError::Expired)));
	assert!(effects.contains(&Effect::InstallSoloist));
	assert!(said(&effects).starts_with(s::EXPIRED_UPDATING));
	let effects = app.handle(Event::Installed(Err("offline".into())));
	assert_eq!(said(&effects), "Couldn't load: offline");
	let effects = app.handle(Event::Started(Err(StartError::Failed("bad key".into()))));
	assert_eq!(said(&effects), "bad key");
}

#[test]
fn settings_change_and_save_at_once() {
	let mut app = app();
	let effects = press(&mut app, "ctrl+p");
	assert!(
		said(&effects).starts_with("Settings. Playback tab, 1 of 6. Announce new songs, check box, checked.")
	);
	let effects = press(&mut app, "space");
	assert!(!saved_config(&effects).unwrap().announce_tracks);
	assert_eq!(said(&effects), "Announce new songs, check box, not checked");
	assert_eq!(said(&press(&mut app, "down")), "Sing along, check box, not checked");
	assert_eq!(
		said(&press(&mut app, "down")),
		"Sing along reads lines ahead by, slider, 1000 milliseconds"
	);
	assert_eq!(said(&press(&mut app, "down")), "Volume step, slider, 5 percent");
	let effects = press(&mut app, "right");
	assert_eq!(saved_config(&effects).unwrap().volume_step, 6);
	assert_eq!(said(&effects), "Volume step, slider, 6 percent");
	assert!(press(&mut app, "home").contains(&Effect::Sound(Sound::Edge)) || app.config.volume_step == 1);
	assert_eq!(
		said(&press(&mut app, "ctrl+tab")),
		"Equalizer tab, 2 of 6. Equalizer, check box, not checked"
	);
	assert_eq!(
		said(&press(&mut app, "ctrl+tab")),
		"Interface tab, 3 of 6. Interface sounds, check box, checked"
	);
	press(&mut app, "ctrl+shift+tab");
	assert_eq!(
		said(&press(&mut app, "ctrl+shift+tab")),
		"Playback tab, 1 of 6. Announce new songs, check box, not checked"
	);
	press(&mut app, "ctrl+tab");
	press(&mut app, "ctrl+tab");
	press(&mut app, "ctrl+tab");
	// Soloist tab: renaming the device restarts Soloist with the new name.
	assert_eq!(
		said(&press(&mut app, "return")),
		"Editing Device name. Room. Enter saves, Escape cancels."
	);
	for _ in 0..4 {
		press(&mut app, "backspace");
	}
	type_text(&mut app, "Desk");
	let effects = press(&mut app, "return");
	assert_eq!(saved_config(&effects).unwrap().device_name, "Desk");
	assert!(effects.contains(&Effect::RestartSoloist));
	press(&mut app, "return");
	assert_eq!(said(&press(&mut app, "escape")), s::CANCELLED);
	press(&mut app, "down");
	assert_eq!(
		said(&press(&mut app, "down")),
		"Cache size: No limit, left and right arrows change it"
	);
	assert!(press(&mut app, "right").contains(&Effect::RestartSoloist));
	press(&mut app, "down");
	assert_eq!(said(&press(&mut app, "down")), "Soloist");
	press(&mut app, "down");
	assert!(press(&mut app, "return").contains(&Effect::InstallSoloist));
	// Account tab: signing out.
	press(&mut app, "ctrl+tab");
	assert_eq!(said(&press(&mut app, "down")), "Sign in again, button");
	press(&mut app, "down");
	let effects = press(&mut app, "return");
	assert!(effects.contains(&Effect::SignOut));
	assert!(!app.signed_in);
	assert!(said(&press(&mut app, "escape")).starts_with("Closed."));
	assert!(app.settings.is_none());
}

#[test]
fn a_new_client_id_signs_out_and_a_secret_key_is_never_read() {
	let mut app = app();
	press(&mut app, "ctrl+p");
	press(&mut app, "ctrl+shift+tab");
	press(&mut app, "ctrl+shift+tab");
	// Up from the first control goes round to the last.
	assert_eq!(
		said(&press(&mut app, "up")),
		"Own Client ID, optional, edit, blank"
	);
	press(&mut app, "return");
	type_text(&mut app, "0123456789abcdef0123456789abcdef");
	let effects = press(&mut app, "return");
	assert!(effects.contains(&Effect::SignOut));
	assert_eq!(
		saved_config(&effects).unwrap().client_id,
		"0123456789abcdef0123456789abcdef"
	);
	app.config.api_key = "secret-key".into();
	let tabs = app.settings_tabs();
	let key = tabs[4].1.iter().find(|s| s.id == Id::ApiKey).unwrap();
	assert_eq!(key.words(), "Soloist API key, edit, set");
}

#[test]
fn f6_goes_round_the_panes() {
	let mut app = app();
	assert_eq!(said(&press(&mut app, "f6")), "Main. Search. Search, edit, blank");
	assert!(press(&mut app, "f6").contains(&Effect::Sound(Sound::Pane)));
	assert_eq!(app.pane, Pane::Player);
	assert_eq!(said(&press(&mut app, "f6")), "Library. Search, 1 of 17");
	assert_eq!(
		said(&press(&mut app, "shift+f6")),
		"Now playing bar. Connecting to Soloist"
	);
	press(&mut app, "ctrl+e");
	assert_eq!(app.pane, Pane::Queue);
	assert_eq!(said(&press(&mut app, "f6")), "Library. Search, 1 of 17");
	assert_eq!(
		said(&press(&mut app, "shift+f6")),
		"Queue panel. The queue is empty, 1 of 1"
	);
	assert_eq!(
		said(&press(&mut app, "ctrl+3")),
		"Now playing bar. Connecting to Soloist"
	);
}

#[test]
fn dj_plays_from_the_library_or_says_the_account_has_none() {
	let mut app = app();
	playing(&mut app);
	press(&mut app, "end");
	assert_eq!(said(&press(&mut app, "home")), "Search, 1 of 17");
	press(&mut app, "home");
	for _ in 0..7 {
		press(&mut app, "down");
	}
	assert_eq!(said(&press(&mut app, "down")), "DJ, 9 of 17");
	let effects = press(&mut app, "return");
	assert_eq!(said(&effects), "Starting DJ");
	assert!(effects.contains(&Effect::Soloist(command(
		"play",
		&[("uri", json!("spotify:playlist:37i9dQZF1EYkqdzj48dyYq"))]
	))));
	// Soloist goes idle when the account has no DJ.
	let effects = app.handle(Event::Soloist(Report::Event(Box::new(
		SoloistEvent::PlaybackChanged {
			status: "idle".into(),
		},
	))));
	assert_eq!(said(&effects), s::DJ_UNAVAILABLE);
	assert!(effects.contains(&Effect::Sound(Sound::Error)));
	// Once DJ starts, going idle later is no longer about DJ.
	press(&mut app, "return");
	app.handle(Event::Soloist(Report::Event(Box::new(
		SoloistEvent::TrackChanged {
			item: Some(Entity {
				uri: "spotify:media:0".into(),
				entity_type: "unknown".into(),
				..Entity::default()
			}),
		},
	))));
	let effects = app.handle(Event::Soloist(Report::Event(Box::new(
		SoloistEvent::PlaybackChanged {
			status: "idle".into(),
		},
	))));
	assert!(!said(&effects).contains(s::DJ_UNAVAILABLE));
}

#[test]
fn what_spotify_wont_play_says_why_and_is_not_sent() {
	let mut app = app();
	press(&mut app, "end");
	press(&mut app, "page up");
	press(&mut app, "home");
	press(&mut app, "down");
	press(&mut app, "down");
	let (request, _, _) = load_request(&press(&mut app, "return"));
	let chapter = Item {
		kind: Kind::Chapter,
		uri: "spotify:episode:c1".into(),
		id: "c1".into(),
		name: "Chapter 1".into(),
		unplayable: Some(s::unplayable(Some("payment_required"))),
		..Item::default()
	};
	let effects = app.handle(Event::Loaded {
		request,
		result: Ok(Page {
			items: vec![chapter],
			next_offset: None,
		}),
	});
	assert_eq!(
		said(&effects),
		"Chapter 1, not playable: it has to be bought on Spotify, 1 of 1"
	);
	let effects = press(&mut app, "return");
	assert_eq!(
		said(&effects),
		"Chapter 1, not playable: it has to be bought on Spotify"
	);
	assert!(effects.contains(&Effect::Sound(Sound::Error)));
	assert!(
		!effects
			.iter()
			.any(|e| matches!(e, Effect::PlayInContext { .. } | Effect::Soloist(_)))
	);
}

#[test]
fn the_library_lists_playlists_and_opens_them() {
	let mut app = app();
	press(&mut app, "end");
	assert_eq!(said(&press(&mut app, "home")), "Search, 1 of 17");
	// The playlists are a list of their own, as the albums are.
	press(&mut app, "home");
	press(&mut app, "down");
	assert_eq!(said(&press(&mut app, "down")), "Playlists, 3 of 17");
	let effects = press(&mut app, "return");
	let (request, source, _) = load_request(&effects);
	assert_eq!(
		source,
		Source::Path {
			path: "me/playlists".into(),
			context: None
		}
	);
	app.handle(Event::Loaded {
		request,
		result: Ok(Page {
			items: vec![playlist("Chill"), playlist("Run")],
			next_offset: None,
		}),
	});
	let effects = press(&mut app, "return");
	assert_eq!(said(&effects), "Chill. Loading");
	let (request, source, offset) = load_request(&effects);
	assert_eq!(
		source,
		Source::Path {
			path: "playlists/Chill/items".into(),
			context: Some("spotify:playlist:Chill".into())
		}
	);
	assert_eq!(offset, 0);
	assert_eq!(app.pane, Pane::Main);
	let effects = app.handle(Event::Loaded {
		request,
		result: Ok(Page {
			items: vec![song("One"), song("Two")],
			next_offset: Some(2),
		}),
	});
	assert_eq!(said(&effects), "One by Singer, 3:00, 1 of 3");
	assert!(effects.contains(&Effect::Sound(Sound::Loaded)));
	// A song in a playlist plays within it.
	let effects = press(&mut app, "return");
	assert!(effects.contains(&Effect::PlayInContext {
		context: "spotify:playlist:Chill".into(),
		uri: "spotify:track:One".into()
	}));
	// Load more, then back to the search view.
	press(&mut app, "end");
	let effects = press(&mut app, "return");
	let (request, _, offset) = load_request(&effects);
	assert_eq!(offset, 2);
	let effects = app.handle(Event::Loaded {
		request,
		result: Ok(Page {
			items: vec![song("Three")],
			next_offset: None,
		}),
	});
	assert_eq!(said(&effects), "Three by Singer, 3:00, 3 of 3");
	assert!(said(&press(&mut app, "alt+left")).starts_with("Playlists."));
	assert_eq!(said(&press(&mut app, "alt+left")), "Search. Search, edit, blank");
	assert_eq!(said(&press(&mut app, "alt+left")), s::NOTHING_BEFORE);
}

#[test]
fn library_entries_open_saved_lists() {
	let mut app = app();
	for (row, path) in [
		(1, "me/tracks"),
		(2, "me/playlists"),
		(3, "me/albums"),
		(4, "me/shows"),
		(5, "me/episodes"),
		(6, "me/audiobooks"),
		(7, "me/following"),
		(12, "browse/new-releases"),
	] {
		app.pane = Pane::Library;
		app.library.select(row);
		let (_, source, _) = load_request(&press(&mut app, "return"));
		assert_eq!(
			source,
			Source::Path {
				path: path.into(),
				context: None
			}
		);
	}
}

#[test]
fn searching_types_tabs_and_loads_results() {
	let mut app = app();
	assert_eq!(said(&press(&mut app, "ctrl+l")), "Search, edit, blank");
	assert_eq!(said(&press(&mut app, "return")), s::TYPE_SOMETHING);
	type_text(&mut app, "lofi");
	// Space types in the field rather than pausing.
	let effects = press(&mut app, "space");
	assert_eq!(soloist_commands(&effects), Vec::<String>::new());
	press(&mut app, "backspace");
	assert_eq!(
		said(&press(&mut app, "tab")),
		"Search type: Songs, left and right arrows change it"
	);
	assert_eq!(said(&press(&mut app, "right")), "Albums");
	assert_eq!(said(&press(&mut app, "left")), "Songs");
	assert_eq!(said(&press(&mut app, "shift+tab")), "Search, edit, lofi");
	let effects = press(&mut app, "return");
	let (request, source, _) = load_request(&effects);
	assert_eq!(
		source,
		Source::Search {
			query: "lofi".into(),
			kind: "track".into()
		}
	);
	let effects = app.handle(Event::Loaded {
		request,
		result: Ok(Page {
			items: vec![song("Lo")],
			next_offset: None,
		}),
	});
	assert_eq!(said(&effects), "Lo by Singer, 3:00, 1 of 1");
	assert_eq!(app.top().title, "Songs for \"lofi\"");
	// A song from search results plays on its own.
	let effects = press(&mut app, "return");
	assert_eq!(soloist_commands(&effects), ["play"]);
	// Searching again from elsewhere comes back to the same search view.
	press(&mut app, "shift+enter");
	assert_eq!(app.views.len(), 1);
	app.views.push(View::new("Other", None, false));
	assert_eq!(said(&press(&mut app, "ctrl+k")), "Search, edit, lofi");
	assert_eq!(app.views.len(), 1);
}

#[test]
fn failed_loads_say_why_in_the_list() {
	let mut app = app();
	app.library.select(1);
	let (request, _, _) = load_request(&press(&mut app, "return"));
	let effects = app.handle(Event::Loaded {
		request,
		result: Err("Spotify refused (403)".into()),
	});
	assert_eq!(said(&effects), "Couldn't load: Spotify refused (403)");
	assert_eq!(
		app.top().list.describe(),
		"Couldn't load: Spotify refused (403), 1 of 1"
	);
	// An answer for a view that is gone is dropped.
	let effects = app.handle(Event::Loaded {
		request: 999,
		result: Ok(Page::default()),
	});
	assert_eq!(effects, []);
}

#[test]
fn the_item_menu_offers_what_fits() {
	let mut app = app();
	app.library.select(1);
	let (request, _, _) = load_request(&press(&mut app, "return"));
	app.handle(Event::Loaded {
		request,
		result: Ok(Page {
			items: vec![song("One")],
			next_offset: None,
		}),
	});
	assert_eq!(said(&press(&mut app, "apps")), "Actions. Play, 1 of 8");
	assert_eq!(
		app.menu.as_ref().unwrap().list.rows(),
		[
			"Play",
			"Add to queue",
			"Song info",
			"Lyrics",
			"Like or unlike",
			"Add to playlist",
			"Go to album: Record",
			"Copy link"
		]
	);
	press(&mut app, "down");
	let effects = press(&mut app, "return");
	assert_eq!(soloist_commands(&effects), ["add_to_queue"]);
	assert_eq!(said(&effects), "One added to the queue");
	assert!(app.menu.is_none());
	press(&mut app, "apps");
	assert_eq!(
		said(&press(&mut app, "escape")),
		"Closed. Liked Songs. One by Singer, 3:00, 1 of 1"
	);
	press(&mut app, "shift+f10");
	for _ in 0..6 {
		press(&mut app, "down");
	}
	let effects = press(&mut app, "return");
	let (_, source, _) = load_request(&effects);
	assert_eq!(
		source,
		Source::Path {
			path: "albums/al/tracks".into(),
			context: Some("spotify:album:al".into())
		}
	);
	// No menu on a list that is still loading.
	assert!(press(&mut app, "apps").contains(&Effect::Sound(Sound::Edge)));
	assert!(app.menu.is_none());
}

#[test]
fn the_now_playing_bar_reads_and_changes_its_controls() {
	let mut app = app();
	playing(&mut app);
	assert_eq!(
		said(&press(&mut app, "ctrl+3")),
		"Now playing bar. Tune by Band, 1:00 of 3:20"
	);
	assert_eq!(said(&press(&mut app, "down")), "Previous, button");
	assert_eq!(soloist_commands(&press(&mut app, "return")), ["skip_prev"]);
	assert_eq!(said(&press(&mut app, "tab")), "Pause, button");
	let effects = press(&mut app, "space");
	assert_eq!(
		(soloist_commands(&effects), said(&effects)),
		(vec!["pause".to_owned()], "Pause".to_owned())
	);
	press(&mut app, "down");
	assert_eq!(said(&press(&mut app, "down")), "Position, slider, 1:00 of 3:20");
	let effects = press(&mut app, "right");
	assert_eq!(
		(soloist_commands(&effects), said(&effects)),
		(vec!["seek".to_owned()], "1:10".to_owned())
	);
	assert_eq!(said(&press(&mut app, "end")), "3:15");
	assert_eq!(said(&press(&mut app, "down")), "Volume, slider, 50 percent");
	assert_eq!(said(&press(&mut app, "right")), "Volume 55 percent");
	assert_eq!(said(&press(&mut app, "home")), "Volume 0 percent");
	assert_eq!(said(&press(&mut app, "down")), "Shuffle, check box, not checked");
	assert_eq!(said(&press(&mut app, "space")), "Shuffle on");
	assert_eq!(
		said(&press(&mut app, "down")),
		"Repeat: off, left and right arrows change it"
	);
	let effects = press(&mut app, "right");
	assert_eq!(
		soloist_commands(&effects),
		["set_repeat_track", "set_repeat_context"]
	);
	assert_eq!(said(&effects), "Repeat all");
	assert_eq!(said(&press(&mut app, "left")), "Repeat off");
	assert_eq!(
		said(&press(&mut app, "down")),
		"Active device, check box, checked"
	);
	assert_eq!(soloist_commands(&press(&mut app, "return")), ["deactivate"]);
	assert_eq!(
		said(&press(&mut app, "down")),
		"Output device: System default, button"
	);
	assert!(press(&mut app, "return").contains(&Effect::ListAudioDevices));
	assert_eq!(
		said(&press(&mut app, "down")),
		format!("{}: {}", s::QUALITY, s::QUALITY_OFF)
	);
	assert_eq!(said(&press(&mut app, "down")), "Song info, button");
	assert_eq!(said(&press(&mut app, "down")), "Lyrics, button");
	assert_eq!(said(&press(&mut app, "down")), "Sleep timer, button");
	assert_eq!(said(&press(&mut app, "down")), "Devices, button");
	assert_eq!(said(&press(&mut app, "down")), "Queue, button");
	assert_eq!(
		said(&press(&mut app, "down")),
		"Tune by Band, 1:00 of 3:20, paused"
	);
	assert!(press(&mut app, "left").contains(&Effect::Sound(Sound::Edge)));
	assert_eq!(said(&press(&mut app, "up")), "Queue, button");
	assert_eq!(
		said(&press(&mut app, "return")),
		"Queue panel. The queue is empty, 1 of 1"
	);
}

fn devices() -> Vec<crate::audio::Device> {
	vec![
		crate::audio::Device {
			id: "{speakers}".into(),
			name: "Speakers".into(),
			is_default: true,
		},
		crate::audio::Device {
			id: "{headset}".into(),
			name: "Headset".into(),
			is_default: false,
		},
	]
}

#[test]
fn choosing_an_output_device_restarts_soloist_and_goes_on_playing() {
	let mut app = app();
	playing(&mut app);
	app.handle(Event::Started(Ok(true)));
	let effects = app.handle(Event::AudioDevices(Ok(devices())));
	assert_eq!(said(&effects), "Output device. System default, current, 1 of 3");
	assert_eq!(
		app.menu.as_ref().unwrap().list.rows(),
		["System default, current", "Speakers, Windows default", "Headset"]
	);
	press(&mut app, "end");
	let effects = press(&mut app, "return");
	let saved = saved_config(&effects).unwrap();
	assert_eq!(
		(saved.audio_device.as_str(), saved.audio_device_name.as_str()),
		("{headset}", "Headset")
	);
	assert!(effects.contains(&Effect::RestartSoloist));
	assert!(said(&effects).starts_with("Soloist now plays on Headset."));
	assert!(app.menu.is_none());
	// Events of the old Soloist don't resume anything; the restarted one, signed in again, does.
	let auth = || {
		Event::Soloist(Report::Event(Box::new(SoloistEvent::AuthState {
			logged_in: true,
			is_active: true,
			device_name: "Room".into(),
		})))
	};
	assert!(
		!app.handle(auth())
			.iter()
			.any(|e| matches!(e, Effect::Resume { .. }))
	);
	app.handle(Event::Started(Ok(true)));
	let effects = app.handle(auth());
	assert!(effects.contains(&Effect::Resume {
		context: None,
		uri: "spotify:track:1".into(),
		position_ms: 60_000
	}));
	assert!(
		!app.handle(auth())
			.iter()
			.any(|e| matches!(e, Effect::Resume { .. }))
	);
	// The menu marks the current device, and choosing it again changes nothing.
	app.handle(Event::AudioDevices(Ok(devices())));
	assert_eq!(app.menu.as_ref().unwrap().list.rows()[2], "Headset, current");
	assert_eq!(app.menu.as_ref().unwrap().list.current(), Some(2));
	let effects = press(&mut app, "return");
	assert_eq!(saved_config(&effects), None);
	assert_eq!(said(&effects), "Output device: Headset");
	assert_eq!(
		said(&app.handle(Event::AudioDevices(Err("no audio".into())))),
		"no audio"
	);
}

#[test]
fn the_output_device_is_also_in_the_settings() {
	let mut app = app();
	press(&mut app, "ctrl+p");
	press(&mut app, "ctrl+tab");
	press(&mut app, "ctrl+tab");
	press(&mut app, "ctrl+tab");
	assert_eq!(
		said(&press(&mut app, "down")),
		"Output device: System default, button"
	);
	assert!(press(&mut app, "return").contains(&Effect::ListAudioDevices));
	app.handle(Event::AudioDevices(Ok(devices())));
	// Escape goes back to the settings, where the menu was opened from.
	assert_eq!(
		said(&press(&mut app, "escape")),
		"Closed. Output device: System default, button"
	);
	assert!(app.settings.is_some());
}

#[test]
fn global_shortcuts_follow_spotify() {
	let mut app = app();
	playing(&mut app);
	for (key, expected) in [
		("ctrl+right", "skip_next"),
		("ctrl+left", "skip_prev"),
		("shift+right", "seek"),
		("ctrl+up", "set_volume"),
		("ctrl+s", "set_shuffle"),
		("ctrl+d", "deactivate"),
		("space", "pause"),
	] {
		assert_eq!(soloist_commands(&press(&mut app, key)), [expected], "{key}");
	}
	assert_eq!(
		said(&press(&mut app, "ctrl+i")),
		"Tune by Band, 1:00 of 3:20, paused"
	);
	assert!(said(&press(&mut app, "f1")).starts_with("Keyboard help. F6 and Shift+F6"));
	assert_eq!(said(&press(&mut app, "escape")), "Closed. Search, 1 of 17");
	assert!(said(&press(&mut app, "ctrl+p")).starts_with("Settings."));
}

#[test]
fn the_queue_panel_follows_soloist() {
	let mut app = app();
	press(&mut app, "ctrl+e");
	let entry = |name: &str| QueueEntry {
		item: Some(Entity {
			uri: format!("spotify:track:{name}"),
			entity_type: "track".into(),
			decorations: json!({"identity": {"name": name}}),
		}),
		..QueueEntry::default()
	};
	app.handle(Event::Soloist(Report::Event(Box::new(
		SoloistEvent::QueueChanged {
			previous: vec![],
			upcoming: vec![entry("A"), entry("B")],
		},
	))));
	assert_eq!(said(&press(&mut app, "down")), "B, 2 of 2");
	let effects = press(&mut app, "return");
	assert_eq!(soloist_commands(&effects), ["play"]);
	assert_eq!(
		said(&press(&mut app, "escape")),
		"Queue panel closed. Now playing bar. Connecting to Soloist"
	);
	assert_eq!(app.pane, Pane::Player);
}

#[test]
fn soloist_events_are_announced() {
	let mut app = app();
	let effects = app.handle(Event::Soloist(Report::Event(Box::new(
		SoloistEvent::TrackChanged {
			item: Some(Entity {
				uri: "spotify:track:9".into(),
				entity_type: "track".into(),
				decorations: json!({"identity": {"name": "New"}}),
			}),
		},
	))));
	assert_eq!(said(&effects), "New");
	assert!(effects.contains(&Effect::Title("New - Accessify".into())));
	app.handle(Event::Soloist(Report::Connected));
	let effects = app.handle(Event::Soloist(Report::Disconnected("gone".into())));
	assert_eq!(said(&effects), s::CONNECTION_LOST);
	assert_eq!(said(&press(&mut app, "ctrl+i")), "Not connected to Soloist: gone");
	let effects = app.handle(Event::Soloist(Report::Event(Box::new(SoloistEvent::Error {
		message: "nope".into(),
	}))));
	assert_eq!(said(&effects), "nope");
	let effects = app.handle(Event::Started(Err(StartError::Failed("crashed".into()))));
	assert_eq!(said(&effects), "crashed");
}

#[test]
fn soloist_not_logged_in_says_how_to_connect_and_state_follows_login() {
	let mut app = app();
	app.handle(Event::Soloist(Report::Connected));
	let effects = app.handle(Event::Soloist(Report::Event(Box::new(SoloistEvent::Error {
		message: "command requires authentication".into(),
	}))));
	assert!(said(&effects).starts_with("Soloist is not connected to a Spotify account yet."));
	let auth = |logged_in| {
		Event::Soloist(Report::Event(Box::new(SoloistEvent::AuthState {
			logged_in,
			is_active: false,
			device_name: "Room".into(),
		})))
	};
	assert_eq!(soloist_commands(&app.handle(auth(false))), Vec::<String>::new());
	assert_eq!(
		soloist_commands(&app.handle(auth(true))),
		["get_state", "get_queue"]
	);
	assert_eq!(soloist_commands(&app.handle(auth(true))), Vec::<String>::new());
}

#[test]
fn pairing_needs_a_soloist_the_client_started() {
	let mut app = app();
	let pair_row = app.library.rows().iter().position(|r| r == s::LIB_PAIR).unwrap();
	app.library.select(pair_row);
	// A Soloist someone else started can't be stopped to pair.
	app.handle(Event::Started(Ok(false)));
	assert_eq!(said(&press(&mut app, "return")), s::PAIR_NOT_OURS);
	app.handle(Event::Started(Ok(true)));
	let effects = press(&mut app, "return");
	assert!(effects.contains(&Effect::Pair));
	assert!(said(&effects).starts_with("Pairing."));
	assert_eq!(said(&press(&mut app, "return")), s::ALREADY_PAIRING);
	assert_eq!(said(&app.handle(Event::Paired(Ok(())))), s::PAIRED);
	assert_eq!(
		said(&app.handle(Event::Paired(Err(StartError::Failed("Timed out.".into()))))),
		"Timed out. Soloist is starting again with the old session."
	);
	assert_eq!(said(&app.handle(Event::Notice("hello".into()))), "hello");
}

fn log(note: crate::soloist::LogNote) -> Event {
	Event::SoloistLog(note)
}

#[test]
fn soloist_log_tells_the_build_and_a_rejected_key() {
	use crate::soloist::LogNote;
	let config = Config {
		soloist_path: "C:\\soloist.exe".into(),
		api_key: "k".repeat(32),
		..Config::default()
	};
	let mut app = App::new(config, true, Box::new(|| Some("n".repeat(32))), Box::new(|| 0.0));
	app.start();
	app.handle(Event::Started(Ok(true)));
	app.handle(log(LogNote::Version("2.0.0.23".into())));
	assert_eq!(
		spoken(&app.handle(log(LogNote::ExpiresIn(89)))),
		Vec::<String>::new()
	);
	let tabs = app.settings_tabs();
	assert!(
		tabs[3]
			.1
			.iter()
			.any(|s| s.words() == "Soloist 2.0.0.23, expires in 89 days")
	);
	assert!(
		said(&app.handle(log(LogNote::ExpiresIn(5))))
			.starts_with("This Soloist build stops working in 5 days.")
	);
	// Spotify refuses the key: the app says so and opens the setup on the key step.
	let effects = app.handle(log(LogNote::LoginFailed("make sure the API key is valid".into())));
	assert!(said(&effects).starts_with(s::KEY_REJECTED));
	let menu = app.menu.as_ref().unwrap();
	assert!(menu.is_setup);
	assert!(menu.list.rows()[1].starts_with("Step 2, Soloist API key: rejected by Spotify."));
	assert_eq!(menu.list.current(), Some(1));
	// A new key clears it.
	press(&mut app, "down");
	press(&mut app, "return");
	assert_eq!(
		app.menu.as_ref().unwrap().list.rows()[1],
		"Step 2, Soloist API key: set"
	);
	// Other login failures are read as they are.
	press(&mut app, "escape");
	let effects = app.handle(log(LogNote::LoginFailed("network down".into())));
	assert!(said(&effects).starts_with("Soloist could not log in to Spotify: network down"));
}

fn status_event(status: &str) -> Event {
	Event::Soloist(Report::Event(Box::new(SoloistEvent::PlaybackChanged {
		status: status.into(),
	})))
}

#[test]
fn soloist_is_updated_three_days_before_it_expires_once_nothing_plays() {
	use crate::soloist::LogNote;
	let mut app = app();
	app.handle(Event::Started(Ok(true)));
	app.handle(status_event("playing"));
	// A song plays: the update waits rather than cut it off.
	let effects = app.handle(log(LogNote::ExpiresIn(3)));
	assert!(!effects.contains(&Effect::InstallSoloist));
	let effects = app.handle(status_event("paused"));
	assert!(effects.contains(&Effect::InstallSoloist));
	assert!(
		said(&effects)
			.ends_with("This Soloist build stops working in 3 days, so Accessify is fetching the new one.")
	);
	// Once a run: a new build that still expires soon is not fetched again and again.
	app.handle(Event::Installed(Ok("C:\\soloist.exe".into())));
	app.handle(Event::Started(Ok(true)));
	let effects = app.handle(log(LogNote::ExpiresIn(2)));
	assert!(!effects.contains(&Effect::InstallSoloist));
	assert!(said(&effects).starts_with("This Soloist build stops working in 2 days."));
}

fn release(version: &str) -> crate::updater::Release {
	crate::updater::Release {
		version: version.into(),
		notes: "## Version 9.0.0\n* Faster.".into(),
		url: "https://example.invalid/a.zip".into(),
		sha256: None,
	}
}

#[test]
fn a_newer_accessify_is_offered_and_installed() {
	let mut app = app();
	assert!(app.start().contains(&Effect::CheckForUpdate { manual: false }));
	let effects = app.handle(Event::UpdateChecked {
		result: Ok(Some(release("9.0.0"))),
		manual: false,
	});
	assert!(said(&effects).starts_with(&format!(
		"Accessify 9.0.0 is available. You have {}. Update now",
		crate::updater::VERSION
	)));
	press(&mut app, "down");
	assert_eq!(said(&press(&mut app, "return")), "Version 9.0.0. Faster.");
	press(&mut app, "up");
	let effects = press(&mut app, "return");
	assert!(effects.contains(&Effect::InstallUpdate(Box::new(release("9.0.0")))));
	assert_eq!(said(&effects), "Downloading Accessify 9.0.0");
	assert!(app.menu.is_none());
	let program = std::path::PathBuf::from("C:\\app\\accessify.exe");
	let effects = app.handle(Event::Updated(Ok(program.clone())));
	assert!(effects.contains(&Effect::Relaunch(program)));
	assert!(said(&effects).starts_with(s::UPDATED));
	assert!(said(&app.handle(Event::Updated(Err("disk full".into())))).ends_with("disk full"));
}

#[test]
fn updates_are_checked_from_the_settings() {
	let mut app = app();
	let tabs = app.settings_tabs();
	let button = tabs[5].1.iter().find(|s| s.id == Id::UpdateApp).unwrap();
	assert_eq!(
		button.words(),
		format!(
			"Check for updates now, you have Accessify {}, button",
			crate::updater::VERSION
		)
	);
	app.update_app();
	assert!(app.take().contains(&Effect::CheckForUpdate { manual: true }));
	let effects = app.handle(Event::UpdateChecked {
		result: Ok(None),
		manual: true,
	});
	assert!(said(&effects).ends_with("is the latest version."));
	let effects = app.handle(Event::UpdateChecked {
		result: Err("offline".into()),
		manual: true,
	});
	assert_eq!(said(&effects), "Could not check for updates: offline");
	// Checks at start that fail stay quiet.
	let effects = app.handle(Event::UpdateChecked {
		result: Err("offline".into()),
		manual: false,
	});
	assert_eq!(spoken(&effects), Vec::<String>::new());
	// An update found while the settings are open is said, and the button installs it.
	press(&mut app, "ctrl+p");
	let effects = app.handle(Event::UpdateChecked {
		result: Ok(Some(release("9.0.0"))),
		manual: false,
	});
	assert!(said(&effects).starts_with("Accessify 9.0.0 is available."));
	assert!(app.settings.is_some());
	let tabs = app.settings_tabs();
	assert!(tabs[5].1.iter().any(|s| s.label == "Update to Accessify 9.0.0"));
	app.update_app();
	assert!(
		app.take()
			.contains(&Effect::InstallUpdate(Box::new(release("9.0.0"))))
	);
	// Pressing again while it downloads does nothing more.
	app.update_app();
	assert_eq!(app.take(), Vec::new());
}

#[test]
fn the_audio_quality_comes_from_soloists_log() {
	use crate::soloist::LogNote;
	let mut app = app();
	app.handle(Event::Started(Ok(true)));
	playing(&mut app);
	app.go_to_pane(Pane::Player);
	app.control = CONTROLS.iter().position(|c| *c == Control::Quality).unwrap();
	app.take();
	// Off: Enter turns Soloist's detailed log on, and the song goes on after the restart.
	let effects = press(&mut app, "return");
	assert!(saved_config(&effects).unwrap().verbose_log);
	assert!(effects.contains(&Effect::RestartSoloist));
	assert_eq!(said(&effects), s::QUALITY_TURNED_ON);
	assert!(app.resume.is_some());
	assert_eq!(
		said(&press(&mut app, "return")),
		format!("{}: {}", s::QUALITY, s::QUALITY_WAITING)
	);
	app.handle(log(LogNote::Loudness(-8.193)));
	app.handle(log(LogNote::AverageBitrate(896_320)));
	app.handle(log(LogNote::Codec("flac".into())));
	app.handle(log(LogNote::Bitrate(700_000)));
	app.handle(log(LogNote::SampleRate(44_100)));
	assert_eq!(
		said(&press(&mut app, "return")),
		"Audio quality: FLAC, 897 kbps, 44.1 kHz; loudness -8.2 dB"
	);
	app.handle(log(LogNote::DeviceFormat {
		hertz: 48_000,
		bits: 16,
	}));
	// Buffering as the sound opens is the usual start, not a stop.
	assert_eq!(
		spoken(&app.handle(log(LogNote::Buffering(true)))),
		Vec::<String>::new()
	);
	app.handle(log(LogNote::Buffering(false)));
	assert_eq!(
		said(&press(&mut app, "return")),
		"Audio quality: FLAC, 897 kbps, 44.1 kHz; loudness -8.2 dB; Windows plays it at 48 kHz, 16-bit"
	);
	// A song read ahead doesn't change what plays now; the next song's sound does.
	app.handle(log(LogNote::AverageBitrate(320_000)));
	assert!(said(&press(&mut app, "return")).contains("897 kbps"));
	app.handle(log(LogNote::Codec("vorbis".into())));
	app.handle(log(LogNote::Bitrate(1_411_200)));
	assert_eq!(
		said(&press(&mut app, "return")),
		"Audio quality: VORBIS, 320 kbps, 44.1 kHz; Windows plays it at 48 kHz, 16-bit"
	);
	app.handle(log(LogNote::SampleRate(48_000)));
	assert!(said(&press(&mut app, "return")).contains("320 kbps, 48 kHz;"));
}

#[test]
fn the_volume_is_kept_for_the_next_start() {
	let mut app = app();
	let volume = |volume| Event::Soloist(Report::Event(Box::new(SoloistEvent::VolumeChanged { volume })));
	let effects = app.handle(volume(62.4));
	assert!(effects.contains(&Effect::RememberVolume(62)));
	assert_eq!(app.config.last_volume, Some(62));
	// The same volume again is not saved again.
	assert!(
		!app.handle(volume(62.0))
			.iter()
			.any(|e| matches!(e, Effect::RememberVolume(_)))
	);
}

#[test]
fn media_keys_work_whatever_is_open() {
	use crate::keys::MediaKey;
	let mut app = app();
	playing(&mut app);
	press(&mut app, "ctrl+p");
	let effects = app.handle(Event::Media(MediaKey::Next));
	assert_eq!(soloist_commands(&effects), ["skip_next"]);
	assert_eq!(
		soloist_commands(&app.handle(Event::Media(MediaKey::Previous))),
		["skip_prev"]
	);
	let effects = app.handle(Event::Media(MediaKey::Stop));
	assert_eq!(soloist_commands(&effects), ["pause"]);
	assert_eq!(said(&effects), s::STOP_DONE);
	let effects = app.handle(Event::Media(MediaKey::PlayPause));
	assert_eq!(soloist_commands(&effects), ["play"]);
	assert!(app.settings.is_some());
	// Turning them off in the settings gives them back to Windows.
	press(&mut app, "ctrl+tab");
	press(&mut app, "ctrl+tab");
	press(&mut app, "down");
	assert_eq!(
		said(&press(&mut app, "down")),
		"Media keys control Accessify from any window, check box, checked"
	);
	assert!(press(&mut app, "space").contains(&Effect::MediaKeys(false)));
}

#[test]
fn a_stop_to_buffer_mid_song_is_said_and_counted() {
	use crate::soloist::LogNote;
	let clock = std::rc::Rc::new(std::cell::Cell::new(0.0));
	let time = std::rc::Rc::clone(&clock);
	let mut app = App::new(
		Config::default(),
		true,
		Box::new(|| None),
		Box::new(move || time.get()),
	);
	app.start();
	app.handle(log(LogNote::Codec("flac".into())));
	clock.set(60_000.0);
	assert_eq!(said(&app.handle(log(LogNote::Buffering(true)))), s::STALLED);
	app.handle(log(LogNote::Buffering(false)));
	assert!(app.quality_words().ends_with("stopped once to buffer"));
	app.handle(log(LogNote::Buffering(true)));
	assert!(app.quality_words().ends_with("stopped 2 times to buffer"));
	// A new song starts counting again.
	app.handle(log(LogNote::Codec("flac".into())));
	assert_eq!(app.quality_words(), "FLAC");
}

#[test]
fn the_equalizer_takes_presets_bands_and_presets_of_ones_own() {
	let mut app = app();
	playing(&mut app);
	press(&mut app, "ctrl+p");
	assert_eq!(
		said(&press(&mut app, "ctrl+tab")),
		"Equalizer tab, 2 of 6. Equalizer, check box, not checked"
	);
	assert_eq!(
		said(&press(&mut app, "down")),
		"Preset: Flat, left and right arrows change it"
	);
	// Choosing a preset turns the equalizer on with its gains, as in Spotify.
	let effects = press(&mut app, "right");
	assert_eq!(
		said(&effects),
		"Preset: Acoustic, left and right arrows change it"
	);
	let saved = saved_config(&effects).unwrap();
	assert!(saved.eq_enabled);
	assert_eq!(saved.eq_gains, crate::equalizer::PRESETS[1].gains);
	assert_eq!(said(&press(&mut app, "down")), "60 Hz, slider, +4.9 dB");
	// Changing a band makes it Manual.
	let effects = press(&mut app, "right");
	assert_eq!(said(&effects), "60 Hz, slider, +5.4 dB");
	assert_eq!(saved_config(&effects).unwrap().eq_preset, "");
	assert_eq!(
		said(&press(&mut app, "up")),
		"Preset: Manual, left and right arrows change it"
	);
	// Manual can be saved under a name of one's own, which Spotify's names can't take.
	let save = app.settings_tabs()[1]
		.1
		.iter()
		.position(|s| s.id == Id::EqSaveAs)
		.unwrap();
	app.settings.as_mut().unwrap().index = save - 1;
	assert_eq!(
		said(&press(&mut app, "down")),
		"Save as a preset of your own, type a name, edit, blank"
	);
	press(&mut app, "return");
	type_text(&mut app, "rock");
	assert_eq!(said(&press(&mut app, "return")), s::EQ_NAME_TAKEN);
	press(&mut app, "return");
	type_text(&mut app, "Enak");
	let effects = press(&mut app, "return");
	assert_eq!(said(&effects), "Saved as Enak.");
	let saved = saved_config(&effects).unwrap();
	assert_eq!(saved.eq_preset, "Enak");
	assert_eq!(saved.eq_custom[0].gains[0], 540);
	// One's own preset is in the list after Spotify's, and can be deleted; Spotify's can't.
	let tabs = app.settings_tabs();
	let rows: Vec<String> = tabs[1].1.iter().map(Setting::words).collect();
	assert!(rows.contains(&"Delete the preset Enak, button".to_owned()));
	assert!(rows.contains(&"Preset: Enak, left and right arrows change it".to_owned()));
	let delete = tabs[1].1.iter().position(|s| s.id == Id::EqDelete).unwrap();
	app.settings.as_mut().unwrap().index = delete;
	let effects = press(&mut app, "return");
	assert_eq!(said(&effects), "Enak deleted. The equalizer is Flat now.");
	assert_eq!(saved_config(&effects).unwrap().eq_custom, Vec::new());
	assert!(app.settings_tabs()[1].1.iter().all(|s| s.id != Id::EqDelete));
	// Leaving the tab restarts Soloist with the equalizer, and the song goes on.
	let effects = press(&mut app, "ctrl+tab");
	assert!(effects.contains(&Effect::RestartSoloist));
	assert!(said(&effects).ends_with(s::EQ_APPLYING));
	assert!(app.resume.is_some());
	// Nothing changed since: closing the settings restarts nothing.
	assert!(!press(&mut app, "escape").contains(&Effect::RestartSoloist));
}

#[test]
fn the_equalizer_can_be_applied_at_once() {
	let mut app = app();
	press(&mut app, "ctrl+p");
	press(&mut app, "ctrl+tab");
	let apply = app.settings_tabs()[1]
		.1
		.iter()
		.position(|s| s.id == Id::EqApply)
		.unwrap();
	app.settings.as_mut().unwrap().index = apply;
	assert_eq!(said(&press(&mut app, "return")), s::EQ_NOTHING_TO_APPLY);
	app.settings.as_mut().unwrap().index = 0;
	press(&mut app, "space");
	app.settings.as_mut().unwrap().index = apply;
	let effects = press(&mut app, "return");
	assert!(effects.contains(&Effect::RestartSoloist));
	// Applied already: closing restarts nothing more.
	assert!(!press(&mut app, "escape").contains(&Effect::RestartSoloist));
}
