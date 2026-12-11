//! Updating Accessify itself from its GitHub releases.
//!
//! Each release carries `accessify-<version>-windows-x64.zip`, built by the repository's workflow.
//! The app asks GitHub for the latest release, and on the user's word downloads the zip, checks it
//! against the digest GitHub gives, and swaps its own files. A running program can't be overwritten
//! on Windows but can be renamed, so the files in use become `*.old` (removed at the next start) and
//! the new ones take their names. Then the app starts again.

use crate::http;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Where the releases are.
pub const REPOSITORY: &str = "InfiArtt/accessify-rust";
/// This build's version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// How long asking GitHub may take, and downloading the zip.
const CHECK_TIMEOUT: Duration = Duration::from_secs(20);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(300);
/// The end of the release zip's name.
const ASSET_SUFFIX: &str = "-windows-x64.zip";
/// What files in use are renamed to while the new ones take their place.
const OLD_SUFFIX: &str = ".old";

/// A release newer than this build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
	pub version: String,
	/// What changed, as the release's notes say.
	pub notes: String,
	/// The zip to download.
	pub url: String,
	/// Its SHA-256 in hex, when GitHub gives it.
	pub sha256: Option<String>,
}

#[derive(Deserialize)]
struct GitHubRelease {
	tag_name: String,
	#[serde(default)]
	body: Option<String>,
	#[serde(default)]
	draft: bool,
	#[serde(default)]
	prerelease: bool,
	#[serde(default)]
	assets: Vec<GitHubAsset>,
}

#[derive(Deserialize)]
struct GitHubAsset {
	name: String,
	browser_download_url: String,
	#[serde(default)]
	digest: Option<String>,
}

/// A version's numbers: "v1.2.10" is [1, 2, 10].
fn numbers(version: &str) -> Vec<u64> {
	version
		.trim()
		.trim_start_matches(['v', 'V'])
		.split(['.', '-', '+'])
		.map_while(|part| part.parse().ok())
		.collect()
}

/// Whether `candidate` is a later version than `current`.
pub fn is_newer(candidate: &str, current: &str) -> bool {
	let (mut a, mut b) = (numbers(candidate), numbers(current));
	let length = a.len().max(b.len());
	a.resize(length, 0);
	b.resize(length, 0);
	!a.is_empty() && a > b
}

/// The release GitHub describes in `json`, when it is newer than `current` and has a zip for Windows.
pub fn parse_latest(json: &str, current: &str) -> Result<Option<Release>, String> {
	let release: GitHubRelease =
		serde_json::from_str(json).map_err(|e| format!("GitHub's answer could not be read: {e}"))?;
	if release.draft || release.prerelease || !is_newer(&release.tag_name, current) {
		return Ok(None);
	}
	let Some(asset) = release.assets.iter().find(|a| a.name.ends_with(ASSET_SUFFIX)) else {
		return Ok(None);
	};
	Ok(Some(Release {
		version: release.tag_name.trim_start_matches(['v', 'V']).to_owned(),
		notes: release.body.unwrap_or_default(),
		url: asset.browser_download_url.clone(),
		sha256: asset
			.digest
			.as_deref()
			.and_then(|d| d.strip_prefix("sha256:"))
			.map(str::to_ascii_lowercase),
	}))
}

/// Ask GitHub for a release newer than this build.
pub fn check() -> Result<Option<Release>, String> {
	let url = format!("https://api.github.com/repos/{REPOSITORY}/releases/latest");
	let response = http::request(
		"GET",
		&url,
		&[
			("Accept", "application/vnd.github+json"),
			("X-GitHub-Api-Version", "2022-11-28"),
		],
		None,
		CHECK_TIMEOUT,
	)?;
	match response.status {
		200 => parse_latest(&response.body, VERSION),
		// No release yet.
		404 => Ok(None),
		status => Err(format!("GitHub answered {status}.")),
	}
}

/// The release notes as plain text to read out: no Markdown marks.
pub fn plain_notes(notes: &str) -> String {
	let lines: Vec<String> = notes
		.lines()
		.map(|line| {
			line.trim()
				.trim_start_matches(['#', '*', '-', ' '])
				.replace("**", "")
				.replace('`', "")
		})
		.filter(|line| !line.is_empty())
		.collect();
	lines.join(". ").replace("..", ".")
}

/// This build's changelog, as it was when it was built.
pub const CHANGELOG: &str = include_str!("../CHANGELOG.md");

/// A changelog as rows to read one by one: "Version 0.2.0", then each change, newest version first.
/// The introduction before the first version is left out, and a change written over several lines
/// is one row.
pub fn changelog_rows(text: &str) -> Vec<String> {
	let mut rows: Vec<String> = Vec::new();
	let mut started = false;
	let mut in_item = false;
	for line in text.lines() {
		let trimmed = line.trim();
		if let Some(heading) = trimmed.strip_prefix("## ") {
			started = true;
			in_item = false;
			rows.push(heading.trim().to_owned());
		} else if !started || trimmed.is_empty() {
			in_item = false;
		} else if let Some(item) = trimmed.strip_prefix("* ").or_else(|| trimmed.strip_prefix("- ")) {
			rows.push(item.replace('`', ""));
			in_item = true;
		} else if in_item && let Some(last) = rows.last_mut() {
			last.push(' ');
			last.push_str(&trimmed.replace('`', ""));
		} else {
			rows.push(trimmed.replace('`', ""));
		}
	}
	rows
}

/// The folder Accessify runs from.
pub fn install_dir() -> Result<PathBuf, String> {
	let exe = std::env::current_exe().map_err(|e| e.to_string())?;
	exe.parent()
		.map(Path::to_path_buf)
		.ok_or_else(|| "Accessify's folder is unknown.".to_owned())
}

/// Download `release`, check it, and put its files into `dir`. Returns the new program's path.
pub fn install(release: &Release, dir: &Path) -> Result<PathBuf, String> {
	let zip = http::download(&release.url, DOWNLOAD_TIMEOUT)?;
	verify(&zip, release.sha256.as_deref())?;
	apply(&zip, dir)
}

/// Check the download against the SHA-256 GitHub gave for it, if it gave one.
fn verify(zip: &[u8], expected: Option<&str>) -> Result<(), String> {
	let Some(expected) = expected else {
		return Ok(());
	};
	let actual = Sha256::digest(zip).iter().fold(String::new(), |mut hex, b| {
		let _ = write!(hex, "{b:02x}");
		hex
	});
	if actual == expected {
		Ok(())
	} else {
		Err("The download is damaged: its checksum doesn't match. Nothing was changed.".into())
	}
}

/// Unpack `zip` and move its files into `dir`, renaming the files they replace to `*.old`.
pub fn apply(zip: &[u8], dir: &Path) -> Result<PathBuf, String> {
	let unpacking = dir.join("update-unpacking");
	let _ = std::fs::remove_dir_all(&unpacking);
	crate::installer::unzip(zip, &unpacking)?;
	let result = swap_in(&unpacking, dir);
	let _ = std::fs::remove_dir_all(&unpacking);
	result?;
	Ok(dir.join("accessify.exe"))
}

/// Move every file of `from` (and its folders) into `to`.
fn swap_in(from: &Path, to: &Path) -> Result<(), String> {
	let entries = std::fs::read_dir(from).map_err(|e| e.to_string())?;
	let mut has_program = false;
	let files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
	for path in &files {
		if path
			.file_name()
			.is_some_and(|n| n.eq_ignore_ascii_case("accessify.exe"))
		{
			has_program = true;
		}
	}
	// A zip whose files sit in one folder: use that folder.
	if !has_program && files.len() == 1 && files[0].is_dir() {
		return swap_in(&files[0], to);
	}
	if !has_program {
		return Err("The update holds no accessify.exe. Nothing was changed.".into());
	}
	move_tree(from, to)
}

fn move_tree(from: &Path, to: &Path) -> Result<(), String> {
	std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
	for entry in std::fs::read_dir(from).map_err(|e| e.to_string())?.flatten() {
		let source = entry.path();
		let target = to.join(entry.file_name());
		if source.is_dir() {
			move_tree(&source, &target)?;
			continue;
		}
		if target.exists() {
			let mut old = target.clone().into_os_string();
			old.push(OLD_SUFFIX);
			let _ = std::fs::remove_file(&old);
			std::fs::rename(&target, &old).map_err(|e| format!("{}: {e}", target.display()))?;
		}
		std::fs::rename(&source, &target).map_err(|e| format!("{}: {e}", target.display()))?;
	}
	Ok(())
}

/// Remove the `*.old` files an update left in `dir`.
pub fn clean_up(dir: &Path) {
	let Ok(entries) = std::fs::read_dir(dir) else {
		return;
	};
	for entry in entries.flatten() {
		let path = entry.path();
		if path.is_dir() {
			clean_up(&path);
		} else if entry.file_name().to_string_lossy().ends_with(OLD_SUFFIX) {
			let _ = std::fs::remove_file(path);
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn versions_compare_by_their_numbers() {
		assert!(is_newer("v0.2.0", "0.1.0"));
		assert!(is_newer("0.10.0", "0.9.9"));
		assert!(is_newer("1.0", "0.9.9"));
		assert!(!is_newer("v0.1.0", "0.1.0"));
		assert!(!is_newer("0.1", "0.1.0"));
		assert!(!is_newer("0.0.9", "0.1.0"));
		assert!(!is_newer("nightly", "0.1.0"));
	}

	#[test]
	fn the_latest_release_is_read() {
		let json = r#"{"tag_name":"v0.2.0","body":"New","draft":false,"prerelease":false,"assets":[
			{"name":"notes.txt","browser_download_url":"https://x/notes.txt"},
			{"name":"accessify-0.2.0-windows-x64.zip","browser_download_url":"https://x/a.zip",
			 "digest":"sha256:ABC123"}]}"#;
		assert_eq!(
			parse_latest(json, "0.1.0").unwrap(),
			Some(Release {
				version: "0.2.0".into(),
				notes: "New".into(),
				url: "https://x/a.zip".into(),
				sha256: Some("abc123".into()),
			})
		);
		assert_eq!(parse_latest(json, "0.2.0").unwrap(), None);
		let no_zip = r#"{"tag_name":"v0.3.0","assets":[]}"#;
		assert_eq!(parse_latest(no_zip, "0.1.0").unwrap(), None);
		let pre = r#"{"tag_name":"v0.3.0","prerelease":true,"assets":[]}"#;
		assert_eq!(parse_latest(pre, "0.1.0").unwrap(), None);
		assert!(parse_latest("nope", "0.1.0").is_err());
	}

	#[test]
	fn the_changelog_reads_row_by_row() {
		let text = "# Changelog\n\nAbout this file.\n\n## Version 0.2.0\n\n* One `thing`,\n  over two lines.\n* Two.\n\n## Version 0.1.0\n\nThe first.\n";
		assert_eq!(
			changelog_rows(text),
			[
				"Version 0.2.0",
				"One thing, over two lines.",
				"Two.",
				"Version 0.1.0",
				"The first."
			]
		);
		assert_eq!(changelog_rows(CHANGELOG)[0], format!("Version {VERSION}"));
	}

	#[test]
	fn notes_read_without_markdown() {
		assert_eq!(
			plain_notes("## Version 0.2.0\n\n* **Output device** uses `--audio-device`.\n- Faster."),
			"Version 0.2.0. Output device uses --audio-device. Faster."
		);
	}

	fn temp(name: &str) -> PathBuf {
		let dir = std::env::temp_dir().join(format!("accessify-update-{}-{name}", std::process::id()));
		let _ = std::fs::remove_dir_all(&dir);
		std::fs::create_dir_all(&dir).unwrap();
		dir
	}

	/// A zip of `files` (name, content) made with Windows' tar.
	fn zip(dir: &Path, folder: &str, files: &[(&str, &str)]) -> Vec<u8> {
		let source = dir.join("source");
		std::fs::create_dir_all(source.join(folder)).unwrap();
		for (name, content) in files {
			std::fs::write(source.join(folder).join(name), content).unwrap();
		}
		let archive = dir.join("made.zip");
		let status = std::process::Command::new(crate::installer::tar_path())
			.arg("-a")
			.arg("-cf")
			.arg(&archive)
			.arg("-C")
			.arg(source.join(folder))
			.arg(".")
			.status()
			.unwrap();
		assert!(status.success());
		std::fs::read(archive).unwrap()
	}

	#[test]
	fn an_update_replaces_the_files_and_keeps_the_old_ones_aside() {
		let dir = temp("apply");
		let app = dir.join("app");
		std::fs::create_dir_all(&app).unwrap();
		std::fs::write(app.join("accessify.exe"), "old exe").unwrap();
		std::fs::write(app.join("keep.txt"), "mine").unwrap();
		let update = zip(
			&dir,
			"new",
			&[("accessify.exe", "new exe"), ("nvdaControllerClient.dll", "dll")],
		);
		assert_eq!(apply(&update, &app).unwrap(), app.join("accessify.exe"));
		assert_eq!(
			std::fs::read_to_string(app.join("accessify.exe")).unwrap(),
			"new exe"
		);
		assert_eq!(
			std::fs::read_to_string(app.join("accessify.exe.old")).unwrap(),
			"old exe"
		);
		assert_eq!(
			std::fs::read_to_string(app.join("nvdaControllerClient.dll")).unwrap(),
			"dll"
		);
		assert_eq!(std::fs::read_to_string(app.join("keep.txt")).unwrap(), "mine");
		assert!(!app.join("update-unpacking").exists());
		clean_up(&app);
		assert!(!app.join("accessify.exe.old").exists());
		assert!(app.join("accessify.exe").exists());
	}

	#[test]
	fn an_update_without_the_program_changes_nothing() {
		let dir = temp("empty");
		let app = dir.join("app");
		std::fs::create_dir_all(&app).unwrap();
		std::fs::write(app.join("accessify.exe"), "old exe").unwrap();
		let update = zip(&dir, "new", &[("readme.txt", "hi")]);
		assert!(apply(&update, &app).is_err());
		assert_eq!(
			std::fs::read_to_string(app.join("accessify.exe")).unwrap(),
			"old exe"
		);
		assert!(!app.join("readme.txt").exists());
	}

	#[test]
	fn a_damaged_download_is_refused() {
		let release = Release {
			version: "9.0.0".into(),
			notes: String::new(),
			url: "https://127.0.0.1:1/none.zip".into(),
			sha256: Some("00".into()),
		};
		// Nothing listens there: the download fails before anything is touched.
		assert!(install(&release, &temp("damaged")).is_err());
		let sha_of_abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
		assert!(verify(b"abc", Some(sha_of_abc)).is_ok());
		assert!(verify(b"abd", Some(sha_of_abc)).is_err());
		assert!(verify(b"abd", None).is_ok());
	}
}
