# Changelog

Each version gets a `## Version <version>` section; pushing a new version in `Cargo.toml` to `main`
publishes it as a GitHub release with that section as its notes. Changes not released yet go under
`## Unreleased`.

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
