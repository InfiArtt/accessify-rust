# Changelog

Each version gets a `## Version <version>` section; pushing a new version in `Cargo.toml` to `main`
publishes it as a GitHub release with that section as its notes. Changes not released yet go under
`## Unreleased`.

## Version 0.4.0

Everything Accessify Play could do, in Accessify. Spotify asks you to sign in once more, for the new
permissions: playlists, saving, following, your top songs and what you played.

* DJ in the library: Spotify's DJ, voice and all. When the account has no DJ, Accessify says so.
* More in the library: Saved Episodes, Audiobooks, Recently Played, Top Songs and Top Artists (the last
  4 weeks, 6 months or all time), and New Releases. A song of Top Songs or Recently Played plays with
  the ones after it.
* The Applications key on any item offers what fits it: like or save it, follow, add a song or a whole
  album to one of your playlists, song info, lyrics, go to the album or each artist, an artist's top
  songs, and copy the link.
* In the now playing bar, the Applications key does the same for what plays, and new buttons open Song
  info, Lyrics, the Sleep timer and Devices. Nothing playing? They say so.
* Your playlists: make one (name, description, public) or edit its details in a form; move songs with
  Alt and the arrows, Home or End; Delete takes a song out and Control+Z puts it back; remove
  duplicates, clear or delete a playlist, each after asking.
* Song info: album, number on it, length, popularity, release date, label, copyright, the artist's
  genres and followers. Spotify keeps songwriters and producers to itself.
* Lyrics from lrclib.net; Enter on a line goes there in the song. Sing along reads each line a second
  before it is sung; how early is a setting.
* Sleep timer: 10 to 120 minutes, or the end of the song or episode.
* Devices: move playback to your phone or another device, and back.
* Control+O plays the Spotify link on the clipboard.
* Shortcuts for what plays: Control+Shift with L (like), P (add to playlist), F (follow the artist),
  C (copy link), I (song info), N (what's next), Y (lyrics), A (Sing along), T (sleep timer) and
  D (devices).

## Version 0.3.2

* What Spotify won't play for your account now says why, in the list and when you press Enter: an
  audiobook that has to be bought, a song not available in your country or with your subscription,
  explicit content that is turned off. Nothing is sent to Soloist then. Albums and audiobooks are
  now loaded for your country, so Spotify can say so there too.

## Version 0.3.1

Bug fixes:

* Searching failed with "Spotify refused (403): Insufficient client scope": Spotify no longer
  takes the market setting on a search without an extra permission. Search now leaves it out, so it
  works without signing in again.

## Version 0.3.0

* An equalizer for Spotify only: Spotify's own six-band equalizer, which Soloist carries inside, so
  NVDA and the rest of the computer sound as before. Settings, Equalizer tab:
  * Spotify's presets, from Flat, Acoustic, Bass booster and Bass reducer to Treble reducer and Vocal
    booster, with the gains of Spotify's desktop app. They can't be deleted.
  * The six bands, 60 Hz to 15 kHz, from -12 to +12 dB in half-decibel steps. Changing one makes the
    equalizer Manual.
  * Manual can be saved under a name of your own; your own presets come after Spotify's, and only they
    can be deleted.
  * Soloist takes the equalizer in when it starts, so leaving the tab, closing the settings or Apply
    now restarts it, and the song goes on where it was.

## Version 0.2.1

* Audio quality says more: each song's loudness, and the format Windows runs the output device at
  ("Windows plays it at 48 kHz, 16-bit"), so you know whether a lossless song reaches the speakers as
  it is. The bitrate is the song's own average now, not the codec's stated figure.
* When the sound stops in the middle of a song to wait for data, Accessify says "Buffering", and Audio
  quality counts how often it happened during the song.

Bug fixes:

* Audio quality stayed at "Soloist says it when the next song starts" and never said the quality.
  With Soloist's detailed log on, Accessify could not read the log at all, so it also missed a refused
  API key, Soloist's version and the days its build has left.

## Version 0.2.0

* The library is tidier: your playlists are under Playlists, as your albums are under Albums, instead of
  all being listed in the library itself.
* The keyboard's media keys (Play/Pause, Next, Previous and Stop) control Accessify from any window, as
  in Spotify's app. Settings, Interface tab, turns this off.
* Soloist starts at the volume it had last, instead of quietly again. A starting volume chosen in
  Settings, Playback tab, still wins.
* Audio quality in the now playing bar: the codec, bitrate and sample rate Soloist streams, such as
  "FLAC, 1,412 kbps, 44.1 kHz". Soloist reports them only with its detailed log on; Enter on Audio
  quality turns it on, and the song goes on after Soloist restarts.
* A new About tab in the settings: Accessify's version and who made it, the changelog to read change
  by change, and the update settings, which moved here from the Interface tab.

## Version 0.1.0

The first release.

* A speech-first Spotify client on Spotify Soloist, drawn like Delta: one window, speech through NVDA,
  and the Library, Main, Now playing and Queue panes with Spotify's keys.
* Setup from inside the app: downloading Soloist, the API key, the home network, signing in and pairing.
* Search, liked songs, albums, podcasts, artists and playlists, through Spotify's Web API.
* Settings in four tabs: Playback, Interface, Soloist and Account.
* Output device: Soloist plays on the speakers or headphones you choose, and the song goes on where it was.
* When Spotify refuses the Soloist API key, Accessify says so and opens the setup on the key step.
* Soloist's version and the days its build has left show in the settings. Three days before a build
  stops working, Accessify fetches the new one, waiting until nothing plays.
* Accessify looks for a new version of itself at start, and updates itself on your word.
