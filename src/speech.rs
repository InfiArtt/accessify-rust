//! Speaking through NVDA, when its controller client DLL is next to the program.
//!
//! `nvdaControllerClient.dll` (64-bit) comes with NVDA's controller client package. Without it
//! nothing is spoken: the app has no other voice, as in Delta.

use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

type SpeakText = unsafe extern "system" fn(*const u16) -> u32;
type CancelSpeech = unsafe extern "system" fn() -> u32;

/// NVDA's speech, if its controller client could be loaded.
pub struct Speech {
	speak: Option<SpeakText>,
	cancel: Option<CancelSpeech>,
}

impl Speech {
	/// Load the controller client from the program's folder.
	pub fn load() -> Self {
		use std::os::windows::ffi::OsStrExt;
		let folder = std::env::current_exe()
			.ok()
			.and_then(|p| p.parent().map(std::path::Path::to_path_buf));
		for name in ["nvdaControllerClient.dll", "nvdaControllerClient64.dll"] {
			let Some(path) = folder.as_ref().map(|f| f.join(name)) else {
				break;
			};
			if !path.exists() {
				continue;
			}
			let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
			// SAFETY: a NUL-terminated wide path; the library stays loaded for the program's life.
			let module = unsafe { LoadLibraryW(wide.as_ptr()) };
			if module.is_null() {
				continue;
			}
			// SAFETY: the names are NUL-terminated, and the functions have these signatures
			// in NVDA's controller client (nvdaController.h).
			unsafe {
				let speak = GetProcAddress(module, c"nvdaController_speakText".as_ptr().cast());
				let cancel = GetProcAddress(module, c"nvdaController_cancelSpeech".as_ptr().cast());
				return Self {
					speak: speak.map(|f| std::mem::transmute::<_, SpeakText>(f)),
					cancel: cancel.map(|f| std::mem::transmute::<_, CancelSpeech>(f)),
				};
			}
		}
		Self {
			speak: None,
			cancel: None,
		}
	}

	/// Speak `text`, silencing what NVDA was saying first when `interrupt`. False when NVDA could not be reached.
	pub fn say(&self, text: &str, interrupt: bool) -> bool {
		let Some(speak) = self.speak else { return false };
		if interrupt && let Some(cancel) = self.cancel {
			// SAFETY: a function of the loaded controller client without arguments.
			unsafe { cancel() };
		}
		let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
		// SAFETY: a NUL-terminated wide string that lives through the call.
		unsafe { speak(wide.as_ptr()) == 0 }
	}
}
