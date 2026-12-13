//! Spotify's Web API: signing in with the user's own Client ID, and search, playlists and the library.
//!
//! Soloist only plays and controls; finding something to play goes through the Web API.
//! Sign-in uses Authorization Code with PKCE and a redirect to `http://127.0.0.1:<port>/login`,
//! so no client secret is needed. The token is kept in `%APPDATA%\accessify\token.json`.

use crate::config::Config;
use crate::http;
use crate::model::Page;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::{ErrorKind, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The permissions the client asks for. A token without all of them counts as signed out, so the
/// user signs in once more when a version needs a new one.
const SCOPES: &str = "user-read-playback-state user-modify-playback-state user-read-currently-playing \
	user-read-private playlist-read-private playlist-read-collaborative playlist-modify-public \
	playlist-modify-private user-library-read user-library-modify user-follow-read user-follow-modify \
	user-top-read user-read-recently-played user-read-playback-position";
/// How long one HTTP request may take.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
/// Renew the access token this long before Spotify says it expires.
const EXPIRY_MARGIN_SECS: u64 = 60;
/// The most items one page of a library list may hold (a Web API limit).
const MAX_PAGE: u32 = 50;
/// What a listing's path may set in its own query.
const OWN_QUERY_KEYS: [&str; 1] = ["time_range"];

/// What sign-in produced: the access token and how to renew it.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Token {
	pub access_token: String,
	pub refresh_token: String,
	/// Seconds since 1970 when the access token stops working.
	pub expires_at: u64,
	/// The Client ID the token was given to.
	#[serde(default)]
	pub client_id: String,
	/// The permissions Spotify granted, space-separated.
	#[serde(default)]
	pub scope: String,
}

impl Token {
	/// Whether the token carries every permission the client asks for.
	fn has_all_scopes(&self) -> bool {
		SCOPES
			.split_whitespace()
			.all(|wanted| self.scope.split_whitespace().any(|has| has == wanted))
	}
}

/// The Web API, signed in as the user. Shared between threads.
pub struct WebApi {
	config: Config,
	token_path: PathBuf,
	token: Mutex<Option<Token>>,
	/// Held while a sign-in runs, so two requests don't open two browser tabs.
	sign_in: Mutex<()>,
	api_base: String,
	accounts_base: String,
	open_browser: Box<dyn Fn(&str) + Send + Sync>,
}

impl WebApi {
	/// A Web API client for the settings, keeping its token in `token_path`.
	pub fn new(config: Config, token_path: PathBuf, open_browser: Box<dyn Fn(&str) + Send + Sync>) -> Self {
		// A token belongs to the Client ID it was given to; after switching IDs, sign in again.
		let token = std::fs::read_to_string(&token_path)
			.ok()
			.and_then(|text| serde_json::from_str::<Token>(&text).ok())
			.filter(|t| t.client_id.is_empty() || t.client_id == config.effective_client_id());
		Self {
			config,
			token_path,
			token: Mutex::new(token),
			sign_in: Mutex::new(()),
			api_base: "https://api.spotify.com/v1".into(),
			accounts_base: "https://accounts.spotify.com".into(),
			open_browser,
		}
	}

	/// Use other addresses than Spotify's (for tests).
	#[cfg(test)]
	fn with_bases(mut self, api: &str, accounts: &str) -> Self {
		self.api_base = api.into();
		self.accounts_base = accounts.into();
		self
	}

	/// Whether a token with every permission is stored, so requests won't need the browser.
	pub fn is_signed_in(&self) -> bool {
		self.token
			.lock()
			.is_ok_and(|t| t.as_ref().is_some_and(Token::has_all_scopes))
	}

	/// A token is stored but lacks permissions a newer Accessify asks for: sign in again.
	pub fn needs_new_permissions(&self) -> bool {
		self.token
			.lock()
			.is_ok_and(|t| t.as_ref().is_some_and(|t| !t.has_all_scopes()))
	}

	/// Send any request to the Web API (`path` under `/v1`), and give back Spotify's answer.
	pub fn request(
		&self,
		method: &str,
		path: &str,
		query: &[(&str, String)],
		body: Option<&Value>,
	) -> Result<Value, String> {
		self.call(method, path, query, body)
	}

	/// Sign in through the browser now, even when a token is stored.
	pub fn sign_in(&self) -> Result<(), String> {
		self.interactive_sign_in().map(|_| ())
	}

	/// Forget the sign-in: the token in memory and on disk.
	pub fn sign_out(&self) {
		if let Ok(mut token) = self.token.lock() {
			*token = None;
		}
		let _ = std::fs::remove_file(&self.token_path);
	}

	/// Search for `query` among items of `kind` (`track`, `album`, `artist`, `playlist`, `show`, `episode`, `audiobook`).
	///
	/// No `market=from_token`: on search, Spotify refuses it ("Insufficient client scope") unless the
	/// token has `user-read-private`, which tokens from earlier versions lack.
	pub fn search(&self, query: &str, kind: &str, offset: u32) -> Result<Page, String> {
		let limit = self.config.effective_search_limit();
		let reply = self.get(
			"search",
			&[
				("q", query.into()),
				("type", kind.into()),
				("limit", limit.to_string()),
				("offset", offset.to_string()),
			],
		)?;
		Ok(Page::from_json(&reply[format!("{kind}s")]))
	}

	/// One page of a listing at `path` (`me/playlists`, `playlists/<id>/items`...). The path may
	/// carry a query of its own (`me/top/tracks?time_range=short_term`).
	pub fn list(&self, path: &str, offset: u32) -> Result<Page, String> {
		let (path, own_query) = path.split_once('?').unwrap_or((path, ""));
		let limit = self.config.page_size.clamp(1, MAX_PAGE);
		if path == "me/player/recently-played" {
			// Pages by time, not offset; the first page is the list.
			let reply = self.get(path, &[("limit", limit.to_string())])?;
			let mut page = Page::from_json(&reply);
			page.next_offset = None;
			return Ok(page);
		}
		if path == "me/following" {
			// Followed artists page by cursor, not offset; the first page is the list.
			let reply = self.get(path, &[("type", "artist".into()), ("limit", limit.to_string())])?;
			let mut page = Page::from_json(&reply["artists"]);
			page.next_offset = None;
			return Ok(page);
		}
		let mut query = vec![("limit", limit.to_string()), ("offset", offset.to_string())];
		// With a market Spotify also says what this account can't play.
		if ["playlists/", "shows/", "albums/", "audiobooks/", "artists/"]
			.iter()
			.any(|p| path.starts_with(p))
			|| path == "me/tracks"
		{
			query.push(("market", "from_token".into()));
		}
		if path.starts_with("artists/") && path.ends_with("/albums") {
			query.push(("include_groups", "album,single".into()));
		}
		for pair in own_query.split('&').filter(|p| !p.is_empty()) {
			let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
			if let Some(key) = OWN_QUERY_KEYS.iter().find(|k| **k == key) {
				query.push((key, value.to_owned()));
			}
		}
		let reply = self.get(path, &query)?;
		// New releases come as {"albums": page}; an artist's top songs as {"tracks": [...]}.
		let paging = if reply.get("items").is_none() {
			["albums", "tracks", "artists", "playlists"]
				.iter()
				.find_map(|key| reply.get(*key))
				.map_or_else(
					|| reply.clone(),
					|inner| {
						if inner.is_array() {
							json!({"items": inner})
						} else {
							inner.clone()
						}
					},
				)
		} else {
			reply
		};
		Ok(Page::from_json(&paging))
	}

	/// Every entry of a paged listing, raw, page after page.
	pub fn all_items(&self, path: &str) -> Result<Value, String> {
		let mut items = Vec::new();
		let mut offset = 0_u32;
		loop {
			let reply = self.get(
				path,
				&[("limit", MAX_PAGE.to_string()), ("offset", offset.to_string())],
			)?;
			let page = reply["items"].as_array().cloned().unwrap_or_default();
			let count = u32::try_from(page.len()).unwrap_or(u32::MAX);
			items.extend(page);
			if reply["next"].is_null() || count == 0 {
				return Ok(Value::Array(items));
			}
			offset += count;
		}
	}

	/// Play `uris` from the one at `offset` on the Soloist device.
	pub fn play_uris(&self, device_name: &str, uris: &[String], offset: usize) -> Result<(), String> {
		let device = self.device_id(device_name)?;
		let body = json!({"uris": uris, "offset": {"position": offset}});
		self.call("PUT", "me/player/play", &[("device_id", device)], Some(&body))
			.map(|_| ())
	}

	/// Move playback to the device with this id, playing there.
	pub fn transfer(&self, device_id: &str) -> Result<(), String> {
		let body = json!({"device_ids": [device_id], "play": true});
		self.call("PUT", "me/player", &[], Some(&body)).map(|_| ())
	}

	/// The id of the account's device with this name.
	fn device_id(&self, device_name: &str) -> Result<String, String> {
		let devices = self.get("me/player/devices", &[])?;
		devices["devices"]
			.as_array()
			.and_then(|list| list.iter().find(|d| d["name"].as_str() == Some(device_name)))
			.and_then(|d| d["id"].as_str())
			.map(str::to_owned)
			.ok_or_else(|| format!("The device \"{device_name}\" is not on this account."))
	}

	/// Play `item_uri` within `context_uri` (a song of a playlist or album) on the Soloist device.
	pub fn play_in_context(
		&self,
		device_name: &str,
		context_uri: &str,
		item_uri: &str,
	) -> Result<(), String> {
		self.play_at(device_name, Some(context_uri), item_uri, 0)
	}

	/// Play `item_uri` from `position_ms` on the Soloist device, within `context_uri` when given.
	pub fn play_at(
		&self,
		device_name: &str,
		context_uri: Option<&str>,
		item_uri: &str,
		position_ms: u64,
	) -> Result<(), String> {
		let device = self.device_id(device_name)?;
		let mut body = match context_uri {
			Some(context) => json!({"context_uri": context, "offset": {"uri": item_uri}}),
			None => json!({"uris": [item_uri]}),
		};
		if position_ms > 0 {
			body["position_ms"] = json!(position_ms);
		}
		self.call("PUT", "me/player/play", &[("device_id", device)], Some(&body))
			.map(|_| ())
	}

	fn get(&self, path: &str, query: &[(&str, String)]) -> Result<Value, String> {
		self.call("GET", path, query, None)
	}

	/// Send a request, renewing the token once if Spotify says it expired.
	fn call(
		&self,
		method: &str,
		path: &str,
		query: &[(&str, String)],
		body: Option<&Value>,
	) -> Result<Value, String> {
		let mut token = self.access_token()?;
		let mut renewed = false;
		loop {
			let url = format!("{}/{path}{}", self.api_base, query_string(query));
			let auth = format!("Bearer {token}");
			let json = body.map(Value::to_string);
			let content = json.as_deref().map(|text| ("application/json", text.as_bytes()));
			// PUT and POST without a body still need a length, which WinHTTP sends for an empty one.
			let content = content.or((method != "GET").then_some(("application/json", &b""[..])));
			let reply = http::request(
				method,
				&url,
				&[("Authorization", &auth)],
				content,
				REQUEST_TIMEOUT,
			)
			.map_err(|e| format!("Could not reach Spotify: {e}"))?;
			let http::Response {
				status,
				body: text,
				retry_after,
			} = reply;
			match status {
				200..=299 => return Ok(serde_json::from_str(&text).unwrap_or(Value::Null)),
				401 if !renewed => {
					renewed = true;
					token = self.renew()?;
				}
				429 => {
					return Err(format!(
						"Spotify asks to wait {} seconds: too many requests.",
						retry_after.unwrap_or_else(|| "a few".into())
					));
				}
				_ => return Err(error_message(status, &text)),
			}
		}
	}

	/// A working access token: the stored one, a renewed one, or one from signing in.
	fn access_token(&self) -> Result<String, String> {
		let stored = self.token.lock().map_err(|e| e.to_string())?.clone();
		match stored {
			Some(token) if token.expires_at > now_secs() + EXPIRY_MARGIN_SECS => Ok(token.access_token),
			Some(_) => self.renew(),
			None => self.interactive_sign_in(),
		}
	}

	/// Renew the access token with the refresh token, or sign in again if Spotify refuses.
	fn renew(&self) -> Result<String, String> {
		let refresh = self
			.token
			.lock()
			.map_err(|e| e.to_string())?
			.as_ref()
			.map(|t| t.refresh_token.clone());
		let Some(refresh) = refresh.filter(|r| !r.is_empty()) else {
			return self.interactive_sign_in();
		};
		let reply = self.token_request(&[
			("grant_type", "refresh_token"),
			("refresh_token", &refresh),
			("client_id", self.config.effective_client_id()),
		]);
		match reply? {
			Ok(token) => self.store(&token, &refresh),
			// Spotify no longer takes the refresh token (revoked, expired): sign in again.
			Err(_) => self.interactive_sign_in(),
		}
	}

	/// Sign in through the browser and return the new access token.
	fn interactive_sign_in(&self) -> Result<String, String> {
		let _only_one = self.sign_in.lock().map_err(|e| e.to_string())?;
		let verifier = random_text(64)?;
		let state = random_text(16)?;
		let listener = TcpListener::bind(("127.0.0.1", self.config.redirect_port))
			.map_err(|e| format!("Port {} for signing in is in use: {e}", self.config.redirect_port))?;
		(self.open_browser)(&self.authorize_url(&challenge(&verifier), &state));
		let redirect_path = if self.config.has_own_client_id() {
			crate::config::OWN_REDIRECT_PATH
		} else {
			crate::config::SHARED_REDIRECT_PATH
		};
		let code = wait_for_code(
			&listener,
			redirect_path,
			&state,
			Duration::from_secs(self.config.sign_in_timeout_seconds),
		)?;
		let redirect = self.config.redirect_uri();
		let reply = self.token_request(&[
			("grant_type", "authorization_code"),
			("code", &code),
			("redirect_uri", &redirect),
			("client_id", self.config.effective_client_id()),
			("code_verifier", &verifier),
		])??;
		let mut reply = reply;
		// Spotify names the granted permissions; if it ever doesn't, they are the ones asked for.
		if reply.get("scope").and_then(Value::as_str).is_none() {
			reply["scope"] = json!(SCOPES);
		}
		self.store(&reply, "")
	}

	/// The page of Spotify's that asks the user to allow the client.
	fn authorize_url(&self, challenge: &str, state: &str) -> String {
		format!(
			"{}/authorize{}",
			self.accounts_base,
			query_string(&[
				("client_id", self.config.effective_client_id().into()),
				("response_type", "code".into()),
				("redirect_uri", self.config.redirect_uri()),
				("code_challenge_method", "S256".into()),
				("code_challenge", challenge.into()),
				("scope", SCOPES.into()),
				("state", state.into()),
			])
		)
	}

	/// Ask Spotify's accounts service for a token. The outer error means Spotify could not be
	/// reached; the inner one that it refused.
	fn token_request(&self, form: &[(&str, &str)]) -> Result<Result<Value, String>, String> {
		let body = http::form(form);
		let reply = http::request(
			"POST",
			&format!("{}/api/token", self.accounts_base),
			&[],
			Some(("application/x-www-form-urlencoded", body.as_bytes())),
			REQUEST_TIMEOUT,
		)
		.map_err(|e| format!("Could not reach Spotify: {e}"))?;
		Ok(if (200..300).contains(&reply.status) {
			serde_json::from_str(&reply.body).map_err(|e| e.to_string())
		} else {
			Err(error_message(reply.status, &reply.body))
		})
	}

	/// Keep a token reply in memory and on disk; `old_refresh` stays when Spotify sends no new one.
	fn store(&self, reply: &Value, old_refresh: &str) -> Result<String, String> {
		let access = reply["access_token"]
			.as_str()
			.ok_or("Spotify sent no token.")?
			.to_owned();
		let token = Token {
			access_token: access.clone(),
			refresh_token: reply["refresh_token"].as_str().unwrap_or(old_refresh).to_owned(),
			expires_at: now_secs() + reply["expires_in"].as_u64().unwrap_or(3600),
			client_id: self.config.effective_client_id().to_owned(),
			scope: reply["scope"].as_str().map_or_else(
				|| {
					// A renewed token keeps the permissions of the one it renews.
					self.token
						.lock()
						.ok()
						.and_then(|t| t.as_ref().map(|t| t.scope.clone()))
						.unwrap_or_default()
				},
				str::to_owned,
			),
		};
		if let Some(dir) = self.token_path.parent() {
			let _ = std::fs::create_dir_all(dir);
		}
		let _ = std::fs::write(
			&self.token_path,
			serde_json::to_string(&token).unwrap_or_default(),
		);
		*self.token.lock().map_err(|e| e.to_string())? = Some(token);
		Ok(access)
	}
}

/// What to say about a failed request: Spotify's own message when it sent one.
fn error_message(status: u16, text: &str) -> String {
	let reply: Value = serde_json::from_str(text).unwrap_or(Value::Null);
	let message = reply
		.pointer("/error/message")
		.or_else(|| reply.get("error_description"))
		.or_else(|| reply.get("error"))
		.and_then(Value::as_str);
	match (status, message) {
		(403, Some(m)) if m.to_lowercase().contains("premium") => "This needs Spotify Premium.".into(),
		(404, Some(m)) if m.to_lowercase().contains("device") => "The Soloist device is not active.".into(),
		(_, Some(m)) => format!("Spotify refused ({status}): {m}"),
		(_, None) => format!("Spotify refused ({status})."),
	}
}

/// Wait for the browser to come back to the redirect URI, and return the code it brings.
fn wait_for_code(
	listener: &TcpListener,
	path: &str,
	state: &str,
	timeout: Duration,
) -> Result<String, String> {
	listener.set_nonblocking(true).map_err(|e| e.to_string())?;
	let deadline = Instant::now() + timeout;
	loop {
		match listener.accept() {
			Ok((mut stream, _)) => {
				let _ = stream.set_nonblocking(false);
				let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
				let mut buffer = [0_u8; 8192];
				let read = stream.read(&mut buffer).unwrap_or(0);
				let request = String::from_utf8_lossy(&buffer[..read]);
				let target = request.split_whitespace().nth(1).unwrap_or_default().to_owned();
				if !target.starts_with(path) {
					let _ = stream.write_all(
						b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
					);
					continue;
				}
				let result = parse_redirect(&target, state);
				let page = match &result {
					Ok(_) => "<!doctype html><html lang=\"en\"><title>Accessify</title><h1>Signed in</h1>\
						<p>You can close this tab and go back to Accessify.</p></html>"
						.to_owned(),
					Err(reason) => format!(
						"<!doctype html><html lang=\"en\"><title>Accessify</title><h1>Sign-in failed</h1><p>{}</p></html>",
						reason.replace('<', "&lt;")
					),
				};
				let _ = write!(
					stream,
					"HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
					page.len()
				);
				return result;
			}
			Err(e) if e.kind() == ErrorKind::WouldBlock => {
				if Instant::now() > deadline {
					return Err(
						"Sign-in timed out. Try again with Sign in to Spotify in the library.".into(),
					);
				}
				std::thread::sleep(Duration::from_millis(200));
			}
			Err(e) => return Err(e.to_string()),
		}
	}
}

/// Read the code from the redirect's path and query, checking that `state` came back unchanged.
pub fn parse_redirect(target: &str, state: &str) -> Result<String, String> {
	let query = target.split_once('?').map_or_default(|(_, q)| q);
	let mut code = None;
	let mut returned_state = None;
	for pair in query.split('&') {
		let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
		let value = percent_decode(value);
		match key {
			"code" => code = Some(value),
			"state" => returned_state = Some(value),
			"error" => return Err(format!("Spotify did not allow signing in: {value}")),
			_ => {}
		}
	}
	if returned_state.as_deref() != Some(state) {
		return Err("The sign-in answer does not match this request.".into());
	}
	code.filter(|c| !c.is_empty())
		.ok_or_else(|| "Spotify sent no sign-in code.".into())
}

/// The PKCE code challenge of a verifier: SHA-256, base64url without padding.
pub fn challenge(verifier: &str) -> String {
	URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// Random URL-safe text from `bytes` random bytes.
fn random_text(bytes: usize) -> Result<String, String> {
	use windows_sys::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
	let mut buffer = vec![0_u8; bytes];
	let length = u32::try_from(bytes).map_err(|e| e.to_string())?;
	// SAFETY: fills exactly `length` bytes of the buffer with the system's random generator.
	let status = unsafe {
		BCryptGenRandom(
			std::ptr::null_mut(),
			buffer.as_mut_ptr(),
			length,
			BCRYPT_USE_SYSTEM_PREFERRED_RNG,
		)
	};
	if status != 0 {
		return Err(format!("Windows gave no random numbers ({status:#x})."));
	}
	Ok(URL_SAFE_NO_PAD.encode(buffer))
}

/// `?a=1&b=2`, percent-encoded, or nothing for no pairs.
pub fn query_string(pairs: &[(&str, String)]) -> String {
	if pairs.is_empty() {
		return String::new();
	}
	let joined = pairs
		.iter()
		.map(|(k, v)| format!("{}={}", percent_encode(k), percent_encode(v)))
		.collect::<Vec<_>>();
	format!("?{}", joined.join("&"))
}

/// Percent-encode everything but unreserved characters.
pub fn percent_encode(text: &str) -> String {
	let mut out = String::with_capacity(text.len());
	for byte in text.bytes() {
		if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
			out.push(char::from(byte));
		} else {
			out.push_str(&format!("%{byte:02X}"));
		}
	}
	out
}

/// Undo percent-encoding (and `+` for spaces).
pub fn percent_decode(text: &str) -> String {
	let bytes = text.as_bytes();
	let mut out = Vec::with_capacity(bytes.len());
	let mut i = 0;
	while i < bytes.len() {
		match bytes[i] {
			b'%' if i + 2 < bytes.len() => {
				let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
				match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
					Some(byte) => {
						out.push(byte);
						i += 3;
						continue;
					}
					None => out.push(b'%'),
				}
			}
			b'+' => out.push(b' '),
			byte => out.push(byte),
		}
		i += 1;
	}
	String::from_utf8_lossy(&out).into_owned()
}

fn now_secs() -> u64 {
	SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.map_or(0, |d| d.as_secs())
}

#[cfg(test)]
pub(crate) mod tests {
	use super::*;
	use std::sync::Arc;
	use std::sync::atomic::{AtomicUsize, Ordering};

	#[test]
	fn pkce_challenge_matches_the_rfc_example() {
		// RFC 7636, appendix B.
		assert_eq!(
			challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
			"E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
		);
	}

	#[test]
	fn query_strings_are_encoded_and_decoded() {
		assert_eq!(
			query_string(&[("q", "a b&c".into()), ("t", "é".into())]),
			"?q=a%20b%26c&t=%C3%A9"
		);
		assert_eq!(query_string(&[]), "");
		assert_eq!(percent_decode("a%20b+c%C3%A9%"), "a b cé%");
		assert_eq!(percent_decode("%zz"), "%zz");
	}

	#[test]
	fn redirects_give_the_code_only_for_our_state() {
		assert_eq!(parse_redirect("/login?code=abc&state=s1", "s1"), Ok("abc".into()));
		assert!(parse_redirect("/login?code=abc&state=other", "s1").is_err());
		assert!(
			parse_redirect("/login?error=access_denied&state=s1", "s1")
				.unwrap_err()
				.contains("access_denied")
		);
		assert!(parse_redirect("/login?state=s1", "s1").is_err());
	}

	#[test]
	fn error_messages_use_spotifys_words() {
		assert_eq!(
			error_message(400, r#"{"error":{"status":400,"message":"Invalid limit"}}"#),
			"Spotify refused (400): Invalid limit"
		);
		assert_eq!(
			error_message(
				403,
				r#"{"error":{"message":"Player command failed: Premium required"}}"#
			),
			"This needs Spotify Premium."
		);
		assert_eq!(
			error_message(404, r#"{"error":{"message":"Device not found"}}"#),
			"The Soloist device is not active."
		);
		assert_eq!(error_message(500, "oops"), "Spotify refused (500).");
	}

	/// Read a whole request, headers and body, so the client is done sending before the answer.
	pub(crate) fn read_request(stream: &mut std::net::TcpStream) -> String {
		let mut data = Vec::new();
		let mut buffer = [0_u8; 4096];
		loop {
			let read = stream.read(&mut buffer).unwrap_or(0);
			data.extend_from_slice(&buffer[..read]);
			let text = String::from_utf8_lossy(&data).into_owned();
			if let Some(end) = text.find("\r\n\r\n") {
				let length = text[..end]
					.lines()
					.find_map(|l| {
						l.to_ascii_lowercase()
							.strip_prefix("content-length:")
							.map(|v| v.trim().to_owned())
					})
					.and_then(|v| v.parse::<usize>().ok())
					.unwrap_or(0);
				if data.len() >= end + 4 + length {
					return text;
				}
			}
			if read == 0 {
				return text;
			}
		}
	}

	/// A tiny HTTP server answering each request with the next of `replies` (status, body).
	fn serve(replies: Vec<(u16, String)>) -> (String, Arc<Mutex<Vec<String>>>) {
		let listener = TcpListener::bind("127.0.0.1:0").unwrap();
		let base = format!("http://{}", listener.local_addr().unwrap());
		let seen = Arc::new(Mutex::new(Vec::new()));
		let record = Arc::clone(&seen);
		std::thread::spawn(move || {
			for (status, body) in replies {
				let (mut stream, _) = listener.accept().unwrap();
				let request = read_request(&mut stream);
				record
					.lock()
					.unwrap()
					.push(request.lines().next().unwrap_or_default().to_owned());
				write!(
					stream,
					"HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
					body.len()
				)
				.unwrap();
			}
		});
		(base, seen)
	}

	fn api(base: &str, token: Option<Token>) -> WebApi {
		let dir = std::env::temp_dir().join(format!("accessify-api-{}-{}", std::process::id(), now_nanos()));
		let path = dir.join("token.json");
		if let Some(token) = token {
			std::fs::create_dir_all(&dir).unwrap();
			std::fs::write(&path, serde_json::to_string(&token).unwrap()).unwrap();
		}
		let config = Config {
			client_id: "0123456789abcdef0123456789abcdef".into(),
			..Config::default()
		};
		WebApi::new(config, path, Box::new(|_| {})).with_bases(base, base)
	}

	fn now_nanos() -> u128 {
		SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
	}

	fn token(expires_at: u64) -> Token {
		Token {
			access_token: "old".into(),
			refresh_token: "refresh".into(),
			expires_at,
			client_id: String::new(),
			scope: SCOPES.into(),
		}
	}

	#[test]
	fn a_token_without_the_new_permissions_asks_to_sign_in_again() {
		let old = Token {
			scope: "user-read-playback-state user-library-read".into(),
			..token(u64::MAX)
		};
		let api = api("http://127.0.0.1:1", Some(old));
		assert!(!api.is_signed_in());
		assert!(api.needs_new_permissions());
		let api = api_with(Some(token(u64::MAX)));
		assert!(api.is_signed_in());
		assert!(!api.needs_new_permissions());
	}

	fn api_with(token: Option<Token>) -> WebApi {
		api("http://127.0.0.1:1", token)
	}

	#[test]
	fn search_reads_the_page_of_its_kind() {
		let reply = json!({"tracks": {"items": [{"type": "track", "name": "Lagu", "uri": "spotify:track:1"}], "offset": 0, "next": null}});
		let (base, seen) = serve(vec![(200, reply.to_string())]);
		let page = api(&base, Some(token(u64::MAX)))
			.search("new song", "track", 0)
			.unwrap();
		assert_eq!(page.items[0].name, "Lagu");
		let line = seen.lock().unwrap()[0].clone();
		assert!(
			line.starts_with("GET /search?q=new%20song&type=track&limit=10&offset=0 "),
			"{line}"
		);
		assert!(!line.contains("market"), "{line}");
	}

	#[test]
	fn an_expired_token_is_renewed_and_kept() {
		let (base, seen) = serve(vec![
			(
				200,
				json!({"access_token": "new", "expires_in": 3600}).to_string(),
			),
			(200, json!({"items": [], "next": null}).to_string()),
		]);
		let api = api(&base, Some(token(0)));
		assert_eq!(api.list("me/playlists", 0).unwrap(), Page::default());
		let stored: Token = serde_json::from_str(&std::fs::read_to_string(&api.token_path).unwrap()).unwrap();
		assert_eq!(
			(stored.access_token.as_str(), stored.refresh_token.as_str()),
			("new", "refresh")
		);
		let lines = seen.lock().unwrap().clone();
		assert!(lines[0].starts_with("POST /api/token"));
		assert!(lines[1].starts_with("GET /me/playlists?limit=50&offset=0"));
	}

	#[test]
	fn a_refused_token_is_renewed_once() {
		let (base, _) = serve(vec![
			(401, String::new()),
			(
				200,
				json!({"access_token": "new", "expires_in": 3600, "refresh_token": "r2"}).to_string(),
			),
			(200, json!({"items": [], "next": null}).to_string()),
		]);
		let api = api(&base, Some(token(u64::MAX)));
		assert!(api.list("me/tracks", 0).is_ok());
		assert_eq!(api.token.lock().unwrap().as_ref().unwrap().refresh_token, "r2");
	}

	#[test]
	fn rate_limits_say_how_long_to_wait() {
		let listener = TcpListener::bind("127.0.0.1:0").unwrap();
		let base = format!("http://{}", listener.local_addr().unwrap());
		std::thread::spawn(move || {
			let (mut stream, _) = listener.accept().unwrap();
			read_request(&mut stream);
			stream
				.write_all(
					b"HTTP/1.1 429 X\r\nRetry-After: 7\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
				)
				.unwrap();
		});
		let error = api(&base, Some(token(u64::MAX)))
			.list("me/tracks", 0)
			.unwrap_err();
		assert!(error.contains("7 seconds"), "{error}");
	}

	#[test]
	fn playing_in_context_finds_the_device_by_name() {
		let devices = json!({"devices": [{"id": "d1", "name": "Lain"}, {"id": "d2", "name": "Accessify"}]});
		let (base, seen) = serve(vec![(200, devices.to_string()), (204, String::new())]);
		api(&base, Some(token(u64::MAX)))
			.play_in_context("Accessify", "spotify:playlist:p", "spotify:track:t")
			.unwrap();
		assert!(seen.lock().unwrap()[1].starts_with("PUT /me/player/play?device_id=d2"));
		let (base, _) = serve(vec![(200, json!({"devices": []}).to_string())]);
		assert!(
			api(&base, Some(token(u64::MAX)))
				.play_in_context("X", "c", "t")
				.unwrap_err()
				.contains("\"X\"")
		);
	}

	#[test]
	fn sign_in_opens_the_browser_and_takes_the_code() {
		let (base, seen) = serve(vec![(
			200,
			json!({"access_token": "a", "refresh_token": "r", "expires_in": 60}).to_string(),
		)]);
		let dir = std::env::temp_dir().join(format!("accessify-signin-{}", now_nanos()));
		let opened = Arc::new(AtomicUsize::new(0));
		let count = Arc::clone(&opened);
		let config = Config {
			client_id: "0123456789abcdef0123456789abcdef".into(),
			redirect_port: free_port(),
			..Config::default()
		};
		let port = config.redirect_port;
		let open = move |url: &str| {
			count.fetch_add(1, Ordering::SeqCst);
			let state = url.split("state=").nth(1).unwrap().to_owned();
			std::thread::spawn(move || {
				let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
				write!(stream, "GET /favicon.ico HTTP/1.1\r\n\r\n").unwrap();
				let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
				write!(stream, "GET /login?code=c0de&state={state} HTTP/1.1\r\n\r\n").unwrap();
				let mut page = String::new();
				let _ = stream.read_to_string(&mut page);
			});
		};
		let api = WebApi::new(config, dir.join("token.json"), Box::new(open)).with_bases(&base, &base);
		assert!(!api.is_signed_in());
		api.sign_in().unwrap();
		assert!(api.is_signed_in());
		assert_eq!(opened.load(Ordering::SeqCst), 1);
		assert!(seen.lock().unwrap()[0].starts_with("POST /api/token"));
	}

	#[test]
	fn signing_out_forgets_the_token_and_other_client_ids_do_not_count() {
		let api = api("http://127.0.0.1:1", Some(token(u64::MAX)));
		assert!(api.is_signed_in());
		api.sign_out();
		assert!(!api.is_signed_in());
		assert!(!api.token_path.exists());
		let dir = std::env::temp_dir().join(format!("accessify-other-{}", now_nanos()));
		std::fs::create_dir_all(&dir).unwrap();
		let path = dir.join("token.json");
		let other = Token {
			client_id: "someone-else".into(),
			..token(u64::MAX)
		};
		std::fs::write(&path, serde_json::to_string(&other).unwrap()).unwrap();
		assert!(!WebApi::new(Config::default(), path, Box::new(|_| {})).is_signed_in());
	}

	fn free_port() -> u16 {
		TcpListener::bind("127.0.0.1:0")
			.unwrap()
			.local_addr()
			.unwrap()
			.port()
	}
}
