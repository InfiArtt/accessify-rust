//! HTTP(S) requests through Windows' own `WinHTTP`: certificates, proxies and TLS come from Windows.

use std::time::Duration;
use windows_sys::Win32::Networking::WinHttp::{
	WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_CUSTOM,
	WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen,
	WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData,
	WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
};

/// What a server answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
	pub status: u16,
	pub body: String,
	pub retry_after: Option<String>,
}

/// The parts of a URL `WinHTTP` needs.
#[derive(Debug, PartialEq, Eq)]
struct Target<'a> {
	secure: bool,
	host: &'a str,
	port: u16,
	path: &'a str,
}

fn parse(url: &str) -> Result<Target<'_>, String> {
	let (secure, rest) = if let Some(rest) = url.strip_prefix("https://") {
		(true, rest)
	} else if let Some(rest) = url.strip_prefix("http://") {
		(false, rest)
	} else {
		return Err(format!("Unknown address: {url}"));
	};
	let (authority, path) = rest.find('/').map_or((rest, "/"), |i| (&rest[..i], &rest[i..]));
	let (host, port) = match authority.rsplit_once(':') {
		Some((host, port)) => (host, port.parse().map_err(|_| format!("Invalid port: {url}"))?),
		None => (authority, if secure { 443 } else { 80 }),
	};
	Ok(Target {
		secure,
		host,
		port,
		path,
	})
}

fn wide(text: &str) -> Vec<u16> {
	text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// A `WinHTTP` handle, closed when dropped.
struct Handle(*mut core::ffi::c_void);

impl Handle {
	fn new(raw: *mut core::ffi::c_void) -> Result<Self, String> {
		if raw.is_null() {
			Err(last_error())
		} else {
			Ok(Self(raw))
		}
	}
}

impl Drop for Handle {
	fn drop(&mut self) {
		// SAFETY: a handle WinHTTP gave and nothing else closes.
		unsafe { WinHttpCloseHandle(self.0) };
	}
}

fn last_error() -> String {
	let error = std::io::Error::last_os_error();
	match error.raw_os_error() {
		Some(12002) => "Timed out waiting for Spotify.".into(),
		Some(12007) => "Server name not found; is the internet connected?".into(),
		Some(12029) => "Could not connect to the server.".into(),
		_ => error.to_string(),
	}
}

fn check(ok: i32) -> Result<(), String> {
	if ok == 0 { Err(last_error()) } else { Ok(()) }
}

/// Send a request and read the whole answer as text. `body` is its content type and bytes.
pub fn request(
	method: &str,
	url: &str,
	headers: &[(&str, &str)],
	body: Option<(&str, &[u8])>,
	timeout: Duration,
) -> Result<Response, String> {
	let (status, bytes, retry_after) = exchange(method, url, headers, body, timeout)?;
	Ok(Response {
		status,
		body: String::from_utf8_lossy(&bytes).into_owned(),
		retry_after,
	})
}

/// Download a file: its bytes, or why not.
pub fn download(url: &str, timeout: Duration) -> Result<Vec<u8>, String> {
	let (status, bytes, _) = exchange("GET", url, &[], None, timeout)?;
	if (200..300).contains(&status) {
		Ok(bytes)
	} else {
		Err(format!("The download failed ({status})."))
	}
}

/// Send a request and read the status, the body's bytes and `Retry-After`.
fn exchange(
	method: &str,
	url: &str,
	headers: &[(&str, &str)],
	body: Option<(&str, &[u8])>,
	timeout: Duration,
) -> Result<(u16, Vec<u8>, Option<String>), String> {
	let target = parse(url)?;
	let mut header_text = String::new();
	for (name, value) in headers {
		header_text.push_str(&format!("{name}: {value}\r\n"));
	}
	if let Some((content_type, _)) = body {
		header_text.push_str(&format!("Content-Type: {content_type}\r\n"));
	}
	let bytes = body.map_or(&[][..], |(_, bytes)| bytes);
	let length = u32::try_from(bytes.len()).map_err(|_| "The request is too large.".to_owned())?;
	let millis = i32::try_from(timeout.as_millis()).unwrap_or(i32::MAX);
	// SAFETY: WinHTTP calls with NUL-terminated strings and buffers that outlive them; every
	// handle is closed by its guard, the request before the connection before the session.
	unsafe {
		let session = Handle::new(WinHttpOpen(
			wide(&format!("Accessify/{}", crate::updater::VERSION)).as_ptr(),
			WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
			std::ptr::null(),
			std::ptr::null(),
			0,
		))?;
		check(WinHttpSetTimeouts(session.0, millis, millis, millis, millis))?;
		let connection = Handle::new(WinHttpConnect(
			session.0,
			wide(target.host).as_ptr(),
			target.port,
			0,
		))?;
		let request = Handle::new(WinHttpOpenRequest(
			connection.0,
			wide(method).as_ptr(),
			wide(target.path).as_ptr(),
			std::ptr::null(),
			std::ptr::null(),
			std::ptr::null(),
			if target.secure { WINHTTP_FLAG_SECURE } else { 0 },
		))?;
		let header_wide = wide(&header_text);
		check(WinHttpSendRequest(
			request.0,
			if header_text.is_empty() {
				std::ptr::null()
			} else {
				header_wide.as_ptr()
			},
			u32::MAX,
			bytes.as_ptr().cast(),
			length,
			length,
			0,
		))?;
		check(WinHttpReceiveResponse(request.0, std::ptr::null_mut()))?;
		let mut status = 0_u32;
		let mut size = 4_u32;
		check(WinHttpQueryHeaders(
			request.0,
			WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
			std::ptr::null(),
			(&raw mut status).cast(),
			&raw mut size,
			std::ptr::null_mut(),
		))?;
		let mut retry = [0_u16; 64];
		let mut retry_size = u32::try_from(std::mem::size_of_val(&retry)).unwrap_or(0);
		let retry_after = (WinHttpQueryHeaders(
			request.0,
			WINHTTP_QUERY_CUSTOM,
			wide("Retry-After").as_ptr(),
			retry.as_mut_ptr().cast(),
			&raw mut retry_size,
			std::ptr::null_mut(),
		) != 0)
			.then(|| String::from_utf16_lossy(&retry[..retry_size as usize / 2]));
		let mut body = Vec::new();
		loop {
			let mut available = 0_u32;
			check(WinHttpQueryDataAvailable(request.0, &raw mut available))?;
			if available == 0 {
				break;
			}
			let start = body.len();
			body.resize(start + available as usize, 0);
			let mut read = 0_u32;
			check(WinHttpReadData(
				request.0,
				body[start..].as_mut_ptr().cast(),
				available,
				&raw mut read,
			))?;
			body.truncate(start + read as usize);
		}
		Ok((u16::try_from(status).unwrap_or(0), body, retry_after))
	}
}

/// A form body: `a=1&b=2`, percent-encoded.
pub fn form(pairs: &[(&str, &str)]) -> String {
	pairs
		.iter()
		.map(|(k, v)| {
			format!(
				"{}={}",
				crate::webapi::percent_encode(k),
				crate::webapi::percent_encode(v)
			)
		})
		.collect::<Vec<_>>()
		.join("&")
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::io::Write;

	#[test]
	fn urls_are_split_for_winhttp() {
		assert_eq!(
			parse("https://api.spotify.com/v1/search?q=a").unwrap(),
			Target {
				secure: true,
				host: "api.spotify.com",
				port: 443,
				path: "/v1/search?q=a"
			}
		);
		assert_eq!(
			parse("http://127.0.0.1:8080").unwrap(),
			Target {
				secure: false,
				host: "127.0.0.1",
				port: 8080,
				path: "/"
			}
		);
		assert!(parse("ftp://x").is_err());
		assert!(parse("http://x:port/").is_err());
	}

	#[test]
	fn a_request_reads_status_body_and_retry_after() {
		let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
		let url = format!("http://{}/path?x=1", listener.local_addr().unwrap());
		let server = std::thread::spawn(move || {
			let (mut stream, _) = listener.accept().unwrap();
			let seen = crate::webapi::tests::read_request(&mut stream);
			stream
				.write_all(b"HTTP/1.1 429 Too Many\r\nRetry-After: 5\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
				.unwrap();
			seen
		});
		let response = request(
			"POST",
			&url,
			&[("X-Test", "1")],
			Some(("text/plain", b"hi")),
			Duration::from_secs(5),
		)
		.unwrap();
		assert_eq!(
			response,
			Response {
				status: 429,
				body: "ok".into(),
				retry_after: Some("5".into())
			}
		);
		let seen = server.join().unwrap();
		assert!(seen.starts_with("POST /path?x=1 HTTP/1.1"), "{seen}");
		assert!(seen.contains("X-Test: 1") && seen.contains("Content-Type: text/plain"));
	}

	#[test]
	fn no_server_is_an_error() {
		let port = std::net::TcpListener::bind("127.0.0.1:0")
			.unwrap()
			.local_addr()
			.unwrap()
			.port();
		assert!(
			request(
				"GET",
				&format!("http://127.0.0.1:{port}/"),
				&[],
				None,
				Duration::from_secs(2)
			)
			.is_err()
		);
	}

	#[test]
	fn forms_are_encoded() {
		assert_eq!(form(&[("a", "1 2"), ("b", "x&y")]), "a=1%202&b=x%26y");
	}
}
