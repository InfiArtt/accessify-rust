//! Letting phones on the home network reach Soloist: a Windows Firewall rule for `soloist.exe`.
//!
//! Spotify apps find Soloist on the local network and connect to it. Windows blocks that until the
//! program is allowed; its own prompt is easy to miss with a screen reader, so the setup adds the rule,
//! for private (home) networks only, after a UAC prompt.

use std::path::Path;
use std::process::Command;

/// The rule's name, also used to replace it.
pub const RULE: &str = "Soloist (Accessify)";
/// The rule's name from when the app was called Soloist Client; still honoured, and replaced.
pub const OLD_RULE: &str = "Soloist (Soloist Client)";

/// The netsh arguments that replace the rule (and the old-named one) with one allowing `exe` on
/// private networks.
pub fn rule_commands(exe: &Path) -> String {
	format!(
		"/c netsh advfirewall firewall delete rule name=\"{OLD_RULE}\" >nul 2>&1 & netsh advfirewall firewall \
		delete rule name=\"{RULE}\" >nul 2>&1 & netsh advfirewall firewall add rule name=\"{RULE}\" dir=in \
		action=allow program=\"{}\" enable=yes profile=private",
		exe.display()
	)
}

/// Whether a rule exists for this `soloist.exe`. Reading rules needs no administrator rights.
pub fn allowed(exe: &Path) -> bool {
	[RULE, OLD_RULE].iter().any(|name| {
		let mut netsh = Command::new("netsh");
		netsh.args([
			"advfirewall",
			"firewall",
			"show",
			"rule",
			&format!("name={name}"),
			"verbose",
		]);
		hide_console(&mut netsh);
		netsh.output().is_ok_and(|out| {
			out.status.success() && shows_program(&String::from_utf8_lossy(&out.stdout), exe)
		})
	})
}

/// Whether netsh's description of the rule names this program (labels differ by Windows language).
fn shows_program(output: &str, exe: &Path) -> bool {
	output
		.to_lowercase()
		.contains(&exe.display().to_string().to_lowercase())
}

/// Add the rule, asking for administrator rights; waits for the answer.
pub fn allow(exe: &Path) -> Result<(), String> {
	use windows_sys::Win32::Foundation::CloseHandle;
	use windows_sys::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
	use windows_sys::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
	use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;
	let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain(std::iter::once(0)).collect() };
	let (verb, file, parameters) = (wide("runas"), wide("cmd.exe"), wide(&rule_commands(exe)));
	// SAFETY: the structure is zeroed, sized and filled with strings that outlive the call; the
	// process handle it returns is waited on and closed.
	unsafe {
		let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
		info.cbSize = u32::try_from(std::mem::size_of::<SHELLEXECUTEINFOW>()).unwrap_or(0);
		info.fMask = SEE_MASK_NOCLOSEPROCESS;
		info.lpVerb = verb.as_ptr();
		info.lpFile = file.as_ptr();
		info.lpParameters = parameters.as_ptr();
		info.nShow = SW_HIDE;
		if ShellExecuteExW(&raw mut info) == 0 {
			let error = std::io::Error::last_os_error();
			// 1223: the user said no to the UAC prompt.
			return Err(if error.raw_os_error() == Some(1223) {
				crate::strings::FIREWALL_DECLINED.into()
			} else {
				error.to_string()
			});
		}
		if info.hProcess.is_null() {
			return Ok(());
		}
		WaitForSingleObject(info.hProcess, INFINITE);
		let mut code = 0_u32;
		GetExitCodeProcess(info.hProcess, &raw mut code);
		CloseHandle(info.hProcess);
		if code == 0 {
			Ok(())
		} else {
			Err(format!("netsh failed ({code})."))
		}
	}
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

	#[test]
	fn the_rule_replaces_itself_for_private_networks_only() {
		let commands = rule_commands(Path::new("C:\\Soloist\\current\\soloist.exe"));
		assert!(
			commands
				.starts_with("/c netsh advfirewall firewall delete rule name=\"Soloist (Soloist Client)\"")
		);
		assert!(commands.contains("add rule name=\"Soloist (Accessify)\""));
		assert!(commands.contains("program=\"C:\\Soloist\\current\\soloist.exe\""));
		assert!(commands.ends_with("profile=private"));
	}

	#[test]
	fn the_program_is_found_whatever_the_language() {
		let exe = Path::new("C:\\Users\\Me\\soloist.exe");
		assert!(shows_program(
			"Programm:                            c:\\users\\me\\soloist.exe\r\n",
			exe
		));
		assert!(!shows_program("No rules match the specified criteria.", exe));
	}

	#[test]
	fn a_missing_rule_is_not_allowed() {
		assert!(!allowed(Path::new("C:\\does\\not\\exist\\soloist.exe")));
	}
}
