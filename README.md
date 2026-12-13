# Accessify

A Spotify client for blind users, built on **Spotify Soloist**, Spotify's official headless player.

Like Delta, the window has no controls in it: the app reads every key itself and speaks through NVDA,
with short interface sounds. Everything, from installing Soloist to every setting, happens inside the
app. There is no file to edit and nothing to restart.

## What you need

* Windows 10 or later, 64-bit, NVDA, and Spotify Premium.
* The zip of the latest release from [Releases](https://github.com/InfiArtt/accessify-rust/releases),
  unpacked into a folder of its own. It holds `accessify.exe` and NVDA's `nvdaControllerClient.dll`,
  which must stay next to it: without it the app is silent.

## First start

The app opens **Setup** by itself and lands on the first step not done yet. Up and Down move between
the steps, Enter does one; each step says when it is done.

1. **Soloist**: Enter downloads the official Windows build from Spotify and installs it. Spotify's
   builds last 90 days; three days before one stops working, the app fetches the new one by itself,
   once nothing plays.
2. **Soloist API key**: Enter opens Spotify's page. Sign in, create a key and copy it.
3. **Paste the API key**: back in the app, Enter takes the key from the clipboard and starts Soloist.
4. **Spotify sign-in**: Enter opens the browser to sign in. No app of your own is needed.
5. **Pairing**: in the Spotify app on your phone or computer, choose "Accessify" in the device
   list and play something. The setup says when it worked. This is needed only once.

Setup stays in the library to come back to.

## The panes

F6 and Shift+F6 move between them; Control+1 to Control+4 jump to one.

* **Library**: Search, Liked Songs, Playlists, Albums, Podcasts, Saved Episodes, Audiobooks, Artists,
  DJ, Recently Played, Top Songs, Top Artists and New Releases, then Setup, Pair the device again,
  Settings and Keyboard help. Top Songs and Top Artists ask for a time range: the last 4 weeks, the
  last 6 months or all time. A song of Top Songs or Recently Played plays with the ones after it.
* **Main**: what you opened. In the search, Tab moves between the search field, the search type and the
  results.
* **Now playing bar**: what plays, Previous, Play or Pause, Next, Position, Volume, Shuffle, Repeat,
  Active device, Output device, Audio quality, Song info, Lyrics, Sleep timer, Devices and Queue. Tab,
  Up and Down move; Left and Right change; Enter or Space presses. The Applications key there opens
  the actions of what plays.
* **Queue panel**: the songs up next, opened and closed with Control+E. Enter plays a song now.

Every list says "item, 3 of 12". Typing letters filters a list; Backspace removes a letter and Escape
clears the filter.

## Settings

Control+P, or Settings in the library. Control+Tab changes the tab; Tab and the arrows move; Left and
Right change a value; Enter presses a button or edits text. Every change is saved and used at once, and
Soloist restarts by itself when a change needs it.

* **Playback**: announce new songs, Sing along and how early it reads a line, volume step, seek step,
  starting volume.
* **Equalizer**: on or off, preset, the six bands, save as a preset of your own, delete it, apply now.
* **Interface**: interface sounds, lists wrap around, media keys, typing echo, results per search.
* **Soloist**: device name, output device, cache size, detailed log, the build's version and the days
  it has left, update Soloist now, allow Soloist on the home network, pair again.
* **Account**: sign in again, sign out, the Soloist API key, and an own Client ID for when the shared
  one is busy.
* **About**: Accessify's version, the changelog, and updates.

## Output device

Soloist plays on Windows' default output unless told otherwise, for example music on headphones while
NVDA stays on the speakers. Output device in the now playing bar or in the settings lists the devices;
Enter on one restarts Soloist there (Soloist's own `--audio-device` option) and goes on with the song
from where it was. If the device is gone the next time, Soloist plays on the system default and
Accessify says so.

## What Soloist's log tells

Accessify follows Soloist's log for what its WebSocket doesn't say. When Spotify refuses the API key,
it says so and opens the setup on the key step. The settings show the build's version and the days it
has left; a week before it stops working Accessify says so, and three days before it fetches the new
build.

## Updates

At start Accessify asks GitHub whether a newer version is out. If one is, it says so and offers
Update now, What's new and Later. Update now downloads the release, checks it against the checksum
GitHub gives, puts the new files in place and starts the new version. Settings, About tab: the version,
the changelog, check for updates at start (on by default), and Check for updates now, which turns into
Update to Accessify <version> once one is known.

## Equalizer

Settings, Equalizer tab: Spotify's own six-band equalizer, inside Soloist, so only Spotify's sound
changes. Choose one of Spotify's presets, or set the six bands (60 Hz to 15 kHz, -12 to +12 dB); a
changed band makes it Manual, which can be saved under a name of your own. Spotify's presets can't be
deleted; your own can. Soloist reads the equalizer from its preferences when it starts, so leaving the
tab, closing the settings or Apply now restarts it and goes on with the song.

## Media keys and volume

The keyboard's Play/Pause, Next, Previous and Stop keys control Accessify from any window, as in
Spotify's app (Settings, Interface tab, turns this off). Soloist starts at the volume it had last,
unless a starting volume is chosen in Settings, Playback tab.

## Actions on items

The Applications key (or Shift+F10) on an item opens what can be done with it; in the now playing bar
it does the same for what plays. Only what fits the item is offered:

* Play, Add to queue, Song info, Lyrics.
* Like or unlike a song; save an album, podcast, episode or audiobook to your library or remove it;
  follow or unfollow an artist or someone else's playlist. Accessify asks Spotify first, so it always
  does the opposite of what is now.
* Add to playlist, for a song or a whole album. Only your own playlists are offered, with New playlist
  first. Songs already in the playlist are skipped; when all of them are there, Accessify asks first.
* Go to the album, go to each artist, follow the artist, an artist's top songs.
* Copy link: the song's page on open.spotify.com, to share.

Control+O plays (or opens) the Spotify link on the clipboard.

## Your playlists

* **New playlist** (in Add to playlist) and **Edit details** open a form: name, description, public.
  Tab moves, typing goes into the field, Enter saves, Escape cancels.
* In your own playlist, Alt with Up, Down, Home or End moves a song; Delete takes it out, and
  Control+Z puts it back where it was.
* **Remove duplicates** says how many copies there are and asks first; **Clear playlist** and **Delete
  playlist** ask first too. For someone else's playlist, Follow or unfollow takes their place.

## Song info and lyrics

* **Song info**: the song, its artists, album, number on the album, length, popularity, release date,
  label and copyright, the artist's genres and followers, and the audio quality when it plays. A line
  per row; Control+C copies one. Spotify does not give songwriters or producers to other apps.
* **Lyrics** come from lrclib.net. Enter on a line goes to that moment of the song. **Sing along**, the
  first row (or Control+Shift+A), reads each line a moment before it is sung, a second by default;
  Settings, Playback, changes how early.

## Sleep timer and devices

* **Sleep timer** stops playback after 10 to 120 minutes, or at the end of the song or episode. It says
  how long is left, and can be turned off.
* **Devices** lists the devices of your Spotify account; Enter moves playback there, or back to
  Accessify.

## Audio quality

Audio quality in the now playing bar says what Soloist streams: codec, the song's average bitrate,
sample rate and loudness, and the format Windows runs the output device at. When the sound stops in
the middle of a song to wait for data, Accessify says "Buffering" and counts it. Soloist
writes them in its log only when its detailed log is on; Enter on Audio quality turns that on. The
quality itself is chosen in the Spotify app on the phone (Settings, Audio quality, Spotify Connect).

## Keys

Press F1 in the app for the full list. The main ones follow Spotify's desktop app:

* Space: play or pause
* Control+Right / Control+Left: next / previous song
* Shift+Right / Shift+Left: forward / back by the seek step
* Control+Up / Control+Down: volume
* Control+S: shuffle. Control+R: repeat mode
* Control+L or Control+K: search
* Alt+Left or Backspace: back
* Enter: open or play. Shift+Enter: add a song to the queue
* Applications key or Shift+F10: actions on the item, or on what plays in the now playing bar
* Control+E: queue panel. Control+D: active device. Control+I: what is playing. Control+P: settings
* Control+Shift+L: like. Control+Shift+P: add to playlist. Control+Shift+F: follow the artist
* Control+Shift+C: copy the link. Control+Shift+I: song info. Control+Shift+N: what plays next
* Control+Shift+Y: lyrics. Control+Shift+A: Sing along. Control+Shift+T: sleep timer
* Control+Shift+D: devices. Control+O: play the link on the clipboard

## What Soloist does not offer

* Its WebSocket API only controls playback and the queue; search and the library use the Web API.
* `add_to_queue` takes songs only.
* There is no logout; to change accounts, pair the device again.

## Building

Needs Rust (`stable-x86_64-pc-windows-gnu` is enough):

```powershell
.\build.ps1
```

It copies NVDA's controller client from `third_party\nvda` (LGPL 2.1, see its `license.txt`) next to
the program.

GitHub builds every push to `main` (`.github/workflows/build.yml`, with the Cargo build cached): format,
clippy, tests, a release build and the zip. When the `version` in `Cargo.toml` has no release yet, it
publishes one, with that version's section of `CHANGELOG.md` as its notes; the app's updater finds it
there. So, to release: raise the version, add its `## Version` section, and push.

Tests: `cargo test`; lint: `cargo clippy --all-targets`; format: `cargo fmt`. The dependencies avoid
`raw-dylib` (windows-sys 0.59, tungstenite 0.24) and HTTPS goes through Windows' own WinHTTP, because the
GNU toolchain's `dlltool` ships without an assembler.

The code: `app.rs` is the whole app (panes, setup, keys, what is said) and returns `effect::Effect`s
that `main.rs` carries out; `settings.rs` is the settings table; `list.rs` and `input.rs` are the
virtual list and text field; `installer.rs` downloads Soloist; `updater.rs` updates Accessify; `platform.rs` is the window and keyboard;
`strings.rs` holds the texts the app speaks. Settings are kept in `%APPDATA%\accessify\config.json`
by the app itself.
