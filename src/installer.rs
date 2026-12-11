//! Getting Soloist: the official Windows build, downloaded from Spotify into the client's own folder.
//!
//! Spotify asks not to pass its archives around but to fetch them from its site; the client downloads
//! the build itself, on the user's machine, when they ask for it or when the installed build expired.

use crate::http;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// Spotify's download of the Windows build.
pub const DOWNLOAD_URL: &str = "https://soloist-builds.spotifycdn.com/soloist_release_windows_x86_64.zip";
/// How long the download may take.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(300);

/// Where the client keeps the builds it downloaded.
pub fn builds_dir() -> PathBuf {
	std::env::var_os("LOCALAPPDATA")
		.map_or_else(|| PathBuf::from("."), PathBuf::from)
		.join("accessify")
		.join("soloist")
}

/// Download the latest build into `dir` and return the path of its `soloist.exe`.
pub fn install(dir: &Path) -> Result<PathBuf, String> {
	let zip = http::download(DOWNLOAD_URL, DOWNLOAD_TIMEOUT)?;
	unpack(&zip, dir)
}

/// Unpack a Soloist zip into `dir\current`, replacing the build there, and return its `soloist.exe`.
///
/// The path stays the same from one build to the next, so the firewall's permission for it lasts.
/// Soloist must not be running while its build is replaced.
pub fn unpack(zip: &[u8], dir: &Path) -> Result<PathBuf, String> {
	let unpacking = dir.join("unpacking");
	let _ = std::fs::remove_dir_all(&unpacking);
	if unzip(zip, &unpacking).is_err() {
		let _ = std::fs::remove_dir_all(&unpacking);
		return Err("The Soloist download could not be unpacked.".into());
	}
	let found = find_exe(&unpacking);
	let Some(folder) = found.as_ref().and_then(|exe| exe.parent()) else {
		let _ = std::fs::remove_dir_all(&unpacking);
		return Err("The Soloist download holds no soloist.exe.".into());
	};
	let current = dir.join("current");
	if current.exists() && std::fs::remove_dir_all(&current).is_err() {
		let _ = std::fs::remove_dir_all(&unpacking);
		return Err("The old Soloist build is still in use; close Soloist and try again.".into());
	}
	std::fs::rename(folder, &current).map_err(|e| format!("{}: {e}", current.display()))?;
	let _ = std::fs::remove_dir_all(&unpacking);
	// Builds from before the fixed folder are no longer needed.
	if let Ok(entries) = std::fs::read_dir(dir) {
		for entry in entries.flatten() {
			if entry.file_name().to_string_lossy().starts_with("build-") {
				let _ = std::fs::remove_dir_all(entry.path());
			}
		}
	}
	Ok(current.join("soloist.exe"))
}

/// Windows' own tar (bsdtar, in Windows 10 and later), which unpacks zip files. Named in full, since
/// another tar on the PATH (Git's, say) may not read zips.
pub fn tar_path() -> PathBuf {
	std::env::var_os("SystemRoot")
		.map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
		.join("System32")
		.join("tar.exe")
}

/// Unpack `zip` into the new folder `into`.
pub fn unzip(zip: &[u8], into: &Path) -> Result<(), String> {
	std::fs::create_dir_all(into).map_err(|e| format!("{}: {e}", into.display()))?;
	let archive = into.with_extension("zip");
	std::fs::write(&archive, zip).map_err(|e| format!("{}: {e}", archive.display()))?;
	let mut tar = Command::new(tar_path());
	tar.arg("-xf").arg(&archive).arg("-C").arg(into);
	hide_console(&mut tar);
	let status = tar.status().map_err(|e| format!("tar: {e}"));
	let _ = std::fs::remove_file(&archive);
	if status?.success() {
		Ok(())
	} else {
		Err("The download could not be unpacked.".into())
	}
}

/// The `soloist.exe` in `dir` or a folder below it.
fn find_exe(dir: &Path) -> Option<PathBuf> {
	let entries: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).collect();
	entries
		.iter()
		.find(|p| {
			p.file_name()
				.is_some_and(|n| n.eq_ignore_ascii_case("soloist.exe"))
		})
		.cloned()
		.or_else(|| entries.iter().filter(|p| p.is_dir()).find_map(|p| find_exe(p)))
}

fn hide_console(command: &mut Command) {
	use std::os::windows::process::CommandExt;
	/// `CREATE_NO_WINDOW`.
	const CREATE_NO_WINDOW: u32 = 0x0800_0000;
	command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(test)]
mod tests {
	use super::*;

	fn temp(name: &str) -> PathBuf {
		let dir = std::env::temp_dir().join(format!("accessify-install-{}-{name}", std::process::id()));
		let _ = std::fs::remove_dir_all(&dir);
		std::fs::create_dir_all(&dir).unwrap();
		dir
	}

	/// A zip holding `soloist_release/soloist.exe`, made with tar as Windows has it.
	fn zip_with_exe(dir: &Path) -> Vec<u8> {
		let source = dir.join("source");
		std::fs::create_dir_all(source.join("soloist_release")).unwrap();
		std::fs::write(source.join("soloist_release").join("soloist.exe"), b"exe").unwrap();
		let zip = dir.join("made.zip");
		let status = Command::new(tar_path())
			.arg("-a")
			.arg("-cf")
			.arg(&zip)
			.arg("-C")
			.arg(&source)
			.arg("soloist_release")
			.status()
			.unwrap();
		assert!(status.success());
		std::fs::read(zip).unwrap()
	}

	#[test]
	fn a_zip_is_unpacked_and_older_builds_go() {
		let dir = temp("unpack");
		let zip = zip_with_exe(&dir);
		let builds = dir.join("builds");
		std::fs::create_dir_all(builds.join("build-1")).unwrap();
		let exe = unpack(&zip, &builds).unwrap();
		assert_eq!(exe, builds.join("current").join("soloist.exe"));
		assert_eq!(std::fs::read(&exe).unwrap(), b"exe");
		assert!(!builds.join("build-1").exists());
		assert!(!builds.join("unpacking.zip").exists());
		assert!(!builds.join("unpacking").exists());
		// An update lands in the same place.
		std::fs::write(builds.join("current").join("old.txt"), b"old").unwrap();
		assert_eq!(unpack(&zip, &builds).unwrap(), exe);
		assert!(!builds.join("current").join("old.txt").exists());
	}

	#[test]
	fn a_broken_download_is_reported() {
		let dir = temp("broken");
		assert!(unpack(b"not a zip", &dir).is_err());
	}
}
