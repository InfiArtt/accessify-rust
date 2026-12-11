//! The window and the keyboard, as in Delta: one plain window with no controls in it. Keys are read
//! from `WM_KEYDOWN` and turned into [`KeyEvent`]s; the app speaks everything itself.

use crate::keys::{KeyEvent, MediaKey};
use std::cell::RefCell;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{BLACK_BRUSH, GetStockObject, HBRUSH};
use windows_sys::Win32::System::DataExchange::{
	CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
	GetKeyState, GetKeyboardState, MOD_NOREPEAT, RegisterHotKey, SetFocus, ToUnicode, UnregisterHotKey,
	VK_CONTROL, VK_MENU, VK_SHIFT,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
	CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, IDC_ARROW,
	LoadCursorW, MSG, PostMessageW, PostQuitMessage, RegisterClassW, SW_SHOW, SetForegroundWindow,
	SetWindowTextW, ShowWindow, WM_APP, WM_CHAR, WM_CLOSE, WM_DESTROY, WM_HOTKEY, WM_KEYDOWN, WM_SYSCHAR,
	WM_SYSKEYDOWN, WNDCLASSW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};

/// Posted by [`Waker::wake`] when background work has something for the app.
const WM_WAKE: u32 = WM_APP + 1;
/// `CF_UNICODETEXT`.
const CF_UNICODETEXT: u32 = 13;
/// The media keys and their virtual keys; their hotkey IDs are their positions plus `MEDIA_HOTKEY_ID`.
const MEDIA_KEYS: [(MediaKey, u32); 4] = [
	(MediaKey::PlayPause, 0xB3),
	(MediaKey::Next, 0xB0),
	(MediaKey::Previous, 0xB1),
	(MediaKey::Stop, 0xB2),
];
const MEDIA_HOTKEY_ID: i32 = 0x4D00;
/// The same, as `WM_HOTKEY` gives it.
const MEDIA_HOTKEY_FIRST: usize = 0x4D00;

/// What the window reports.
pub enum WinEvent {
	Key(KeyEvent),
	/// A media key, pressed in any window.
	Media(MediaKey),
	/// Background work is waiting.
	Wake,
	/// The window is asked to close.
	Quit,
}

thread_local! {
	static EVENTS: RefCell<Vec<WinEvent>> = const { RefCell::new(Vec::new()) };
}

fn push(event: WinEvent) {
	EVENTS.with(|events| events.borrow_mut().push(event));
}

fn wide(text: &str) -> Vec<u16> {
	text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Wakes the window from another thread.
#[derive(Clone, Copy)]
pub struct Waker(isize);

impl Waker {
	pub fn wake(self) {
		// SAFETY: PostMessageW may be called from any thread; a closed window drops it.
		unsafe { PostMessageW(self.0 as HWND, WM_WAKE, 0, 0) };
	}
}

/// The app's window.
pub struct Window {
	hwnd: HWND,
}

impl Window {
	/// Create and show the window, and give it the keyboard.
	pub fn create(title: &str) -> Option<Self> {
		let class = wide("AccessifyWindow");
		let title = wide(title);
		// SAFETY: plain window creation with NUL-terminated strings that outlive the calls.
		unsafe {
			let instance = GetModuleHandleW(std::ptr::null());
			let window_class = WNDCLASSW {
				lpfnWndProc: Some(window_proc),
				hInstance: instance,
				lpszClassName: class.as_ptr(),
				hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
				hbrBackground: GetStockObject(BLACK_BRUSH) as HBRUSH,
				..std::mem::zeroed()
			};
			RegisterClassW(&raw const window_class);
			let hwnd = CreateWindowExW(
				0,
				class.as_ptr(),
				title.as_ptr(),
				WS_OVERLAPPEDWINDOW | WS_VISIBLE,
				CW_USEDEFAULT,
				CW_USEDEFAULT,
				640,
				480,
				std::ptr::null_mut(),
				std::ptr::null_mut(),
				instance,
				std::ptr::null(),
			);
			if hwnd.is_null() {
				return None;
			}
			ShowWindow(hwnd, SW_SHOW);
			SetForegroundWindow(hwnd);
			SetFocus(hwnd);
			Some(Self { hwnd })
		}
	}

	pub fn waker(&self) -> Waker {
		Waker(self.hwnd as isize)
	}

	/// The window title, which the screen reader reads when the window gets the focus.
	pub fn set_title(&self, title: &str) {
		let title = wide(title);
		// SAFETY: a NUL-terminated string that lives through the call.
		unsafe { SetWindowTextW(self.hwnd, title.as_ptr()) };
	}

	/// Take the keyboard's media keys from anywhere in Windows (`on`), or give them back. False when
	/// another program holds one of them.
	pub fn media_keys(&self, on: bool) -> bool {
		let mut all = true;
		for (index, (_, vk)) in (0..).zip(MEDIA_KEYS) {
			let id = MEDIA_HOTKEY_ID + index;
			// SAFETY: hotkeys of this thread's own window.
			unsafe {
				UnregisterHotKey(self.hwnd, id);
				if on && RegisterHotKey(self.hwnd, id, MOD_NOREPEAT, vk) == 0 {
					all = false;
				}
			}
		}
		all
	}

	/// Close the window, as the user would: the loop gets `WinEvent::Quit`.
	pub fn close(&self) {
		// SAFETY: posts a message to this thread's own window.
		unsafe { PostMessageW(self.hwnd, WM_CLOSE, 0, 0) };
	}

	/// Run until `handle` returns false or the window is gone. `handle` gets every event.
	pub fn run(&self, mut handle: impl FnMut(WinEvent) -> bool) {
		// SAFETY: the standard message loop of this thread's window.
		unsafe {
			let mut msg: MSG = std::mem::zeroed();
			while GetMessageW(&raw mut msg, std::ptr::null_mut(), 0, 0) > 0 {
				// No TranslateMessage: characters come from ToUnicode in the key handler, as in Delta.
				DispatchMessageW(&raw const msg);
				let events = EVENTS.with(|events| std::mem::take(&mut *events.borrow_mut()));
				for event in events {
					if !handle(event) {
						DestroyWindow(self.hwnd);
						break;
					}
				}
			}
		}
	}
}

fn key_down(key: u16) -> bool {
	// SAFETY: reads this thread's keyboard state.
	unsafe { GetKeyState(i32::from(key)) < 0 }
}

/// The character a key types with the current keyboard layout and Shift state.
fn typed_char(vk: u32, scan: u32) -> Option<char> {
	let mut state = [0_u8; 256];
	let mut buffer = [0_u16; 8];
	// SAFETY: both buffers have the sizes passed; flag 4 keeps the keyboard state (dead keys) intact.
	let count = unsafe {
		GetKeyboardState(state.as_mut_ptr());
		ToUnicode(vk, scan, state.as_ptr(), buffer.as_mut_ptr(), 8, 4)
	};
	if count != 1 {
		return None;
	}
	char::from_u32(u32::from(buffer[0])).filter(|c| !c.is_control())
}

/// The app's name for a virtual key.
pub fn vk_name(vk: u32) -> String {
	let name = match vk {
		0x08 => "backspace",
		0x09 => "tab",
		0x0D => "return",
		0x1B => "escape",
		0x20 => "space",
		0x21 => "page up",
		0x22 => "page down",
		0x23 => "end",
		0x24 => "home",
		0x25 => "left",
		0x26 => "up",
		0x27 => "right",
		0x28 => "down",
		0x2D => "insert",
		0x2E => "delete",
		0x5D => "apps",
		0x30..=0x39 | 0x41..=0x5A => {
			return char::from_u32(vk).map_or_default(|c| c.to_ascii_lowercase().to_string());
		}
		0x70..=0x87 => return format!("f{}", vk - 0x6F),
		_ => "",
	};
	name.to_owned()
}

unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
	match message {
		WM_KEYDOWN | WM_SYSKEYDOWN => {
			let vk = u32::try_from(wparam & 0xFFFF).unwrap_or(0);
			let scan = u32::try_from((lparam >> 16) & 0xFF).unwrap_or(0);
			let (ctrl, shift, alt) = (key_down(VK_CONTROL), key_down(VK_SHIFT), key_down(VK_MENU));
			let name = vk_name(vk);
			if alt && name == "f4" {
				push(WinEvent::Quit);
				return 0;
			}
			// Typing needs the character; Enter, Tab and the like are named keys, not characters.
			let ch = if !ctrl && !alt && (name.len() == 1 || name == "space" || name.is_empty()) {
				typed_char(vk, scan)
			} else {
				None
			};
			if !name.is_empty() || ch.is_some() {
				let name = if name.is_empty() {
					ch.map_or_default(|c| c.to_lowercase().to_string())
				} else {
					name
				};
				push(WinEvent::Key(KeyEvent {
					name,
					ctrl,
					shift,
					alt,
					ch,
				}));
			}
			return 0;
		}
		// No characters arrive (no TranslateMessage), and Alt keys must not beep.
		WM_CHAR | WM_SYSCHAR => return 0,
		WM_WAKE => {
			push(WinEvent::Wake);
			return 0;
		}
		WM_HOTKEY => {
			let index = wparam.wrapping_sub(MEDIA_HOTKEY_FIRST);
			if let Some((key, _)) = MEDIA_KEYS.get(index) {
				push(WinEvent::Media(*key));
			}
			return 0;
		}
		WM_CLOSE => {
			push(WinEvent::Quit);
			return 0;
		}
		WM_DESTROY => {
			// SAFETY: ends this thread's message loop.
			unsafe { PostQuitMessage(0) };
			return 0;
		}
		_ => {}
	}
	// SAFETY: the default handling of our own window's messages.
	unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

/// Open `target` (a web address or a file) with the program Windows uses for it.
pub fn open(target: &str) {
	open_with(target, "");
}

/// Run `program` (or open a document) with `arguments`.
pub fn open_with(program: &str, arguments: &str) {
	let (verb, program, arguments) = (wide("open"), wide(program), wide(arguments));
	// SAFETY: NUL-terminated strings that live through the call.
	unsafe {
		ShellExecuteW(
			std::ptr::null_mut(),
			verb.as_ptr(),
			program.as_ptr(),
			if arguments.len() > 1 {
				arguments.as_ptr()
			} else {
				std::ptr::null()
			},
			std::ptr::null(),
			SW_SHOW,
		);
	}
}

/// The text on the clipboard.
pub fn clipboard_text() -> Option<String> {
	// SAFETY: the clipboard is opened, read through a locked handle, and closed again.
	unsafe {
		if OpenClipboard(std::ptr::null_mut()) == 0 {
			return None;
		}
		let handle = GetClipboardData(CF_UNICODETEXT);
		let text = if handle.is_null() {
			None
		} else {
			let pointer = GlobalLock(handle).cast::<u16>();
			if pointer.is_null() {
				None
			} else {
				let mut length = 0;
				while *pointer.add(length) != 0 {
					length += 1;
				}
				let text = String::from_utf16_lossy(std::slice::from_raw_parts(pointer, length));
				GlobalUnlock(handle);
				Some(text)
			}
		};
		CloseClipboard();
		text
	}
}

/// Put `text` on the clipboard. False when the clipboard could not be opened.
pub fn set_clipboard_text(text: &str) -> bool {
	let wide = wide(text);
	// SAFETY: a movable block as large as the text is filled and handed to the clipboard, which owns it.
	unsafe {
		if OpenClipboard(std::ptr::null_mut()) == 0 {
			return false;
		}
		EmptyClipboard();
		let bytes = wide.len() * 2;
		let memory = GlobalAlloc(GMEM_MOVEABLE, bytes);
		let ok = !memory.is_null() && {
			let pointer = GlobalLock(memory).cast::<u16>();
			if !pointer.is_null() {
				std::ptr::copy_nonoverlapping(wide.as_ptr(), pointer, wide.len());
				GlobalUnlock(memory);
			}
			!pointer.is_null() && !SetClipboardData(CF_UNICODETEXT, memory).is_null()
		};
		CloseClipboard();
		ok
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn virtual_keys_have_the_apps_names() {
		assert_eq!(vk_name(0x28), "down");
		assert_eq!(vk_name(0x75), "f6");
		assert_eq!(vk_name(0x41), "a");
		assert_eq!(vk_name(0x31), "1");
		assert_eq!(vk_name(0x5D), "apps");
		assert_eq!(vk_name(0xFF), "");
	}
}
