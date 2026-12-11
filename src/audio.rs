//! Which speakers or headphones Soloist plays through.
//!
//! Soloist has no device choice of its own on Windows: it plays on the system's default output.
//! Windows can send one program to another device ("App volume and device preferences"); the client
//! uses the same interface as that page (and `EarTrumpet`) to route `soloist.exe`. That interface is
//! not documented by Microsoft, so a Windows update could change it; failures are reported, not hidden.

use std::ffi::c_void;
use windows_sys::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree};
use windows_sys::core::GUID;

windows_targets::link!("combase.dll" "system" fn RoGetActivationFactory(class: *mut c_void, iid: *const GUID, factory: *mut *mut c_void) -> i32);
windows_targets::link!("combase.dll" "system" fn WindowsCreateString(source: *const u16, length: u32, string: *mut *mut c_void) -> i32);
windows_targets::link!("combase.dll" "system" fn WindowsDeleteString(string: *mut c_void) -> i32);

static CLSID_MM_DEVICE_ENUMERATOR: GUID = GUID::from_u128(0xbcde0395_e52f_467c_8e3d_c4579291692e);
static IID_IMM_DEVICE_ENUMERATOR: GUID = GUID::from_u128(0xa95664d2_9614_4f35_a746_de8db63617e6);
/// `PKEY_Device_FriendlyName`.
static FRIENDLY_NAME: PropertyKey = PropertyKey {
	fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
	pid: 14,
};
/// The policy interface since Windows 10 21H2 (build 21390), and before it.
const POLICY_IIDS: [GUID; 2] = [
	GUID::from_u128(0xab3d4648_e242_459f_b02f_541c70306324),
	GUID::from_u128(0x2a59116d_6c4f_45e0_a74f_707e3fef9258),
];
const POLICY_CLASS: &str = "Windows.Media.Internal.AudioPolicyConfig";
/// Positions in the vtables of the COM objects used here.
const RELEASE: usize = 2;
const ENUM_AUDIO_ENDPOINTS: usize = 3;
const GET_DEFAULT_AUDIO_ENDPOINT: usize = 4;
const COLLECTION_GET_COUNT: usize = 3;
const COLLECTION_ITEM: usize = 4;
const DEVICE_OPEN_PROPERTY_STORE: usize = 4;
const DEVICE_GET_ID: usize = 5;
const STORE_GET_VALUE: usize = 5;
const SET_PERSISTED_DEFAULT_AUDIO_ENDPOINT: usize = 25;
/// `eRender`, `DEVICE_STATE_ACTIVE`, `eConsole` and `eMultimedia`, `CLSCTX_ALL`, `VT_LPWSTR`.
const RENDER: i32 = 0;
const ACTIVE: u32 = 1;
const ROLES: [i32; 2] = [0, 1];
const CLSCTX_ALL: u32 = 23;
const VT_LPWSTR: u16 = 31;

#[repr(C)]
struct PropertyKey {
	fmtid: GUID,
	pid: u32,
}

/// Enough of a `PROPVARIANT` to read a string from it.
#[repr(C)]
struct PropVariant {
	vt: u16,
	reserved: [u16; 3],
	value: *mut u16,
	padding: usize,
}

/// An output device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
	/// The endpoint ID, as `IMMDevice::GetId` gives it.
	pub id: String,
	pub name: String,
	pub is_default: bool,
}

/// The function at `index` in a COM object's vtable.
///
/// # Safety
/// `object` must be a live COM object whose vtable has a function of type `F` at `index`.
unsafe fn method<F: Copy>(object: *mut c_void, index: usize) -> F {
	// SAFETY: guaranteed by the caller.
	unsafe {
		let vtable = *object.cast::<*const usize>();
		std::mem::transmute_copy(&*vtable.add(index))
	}
}

/// Release a COM object.
///
/// # Safety
/// `object` must be a live COM object this code holds a reference to.
unsafe fn release(object: *mut c_void) {
	if !object.is_null() {
		// SAFETY: guaranteed by the caller; Release is the third function of every COM object.
		unsafe { method::<unsafe extern "system" fn(*mut c_void) -> u32>(object, RELEASE)(object) };
	}
}

fn check(hresult: i32, what: &str) -> Result<(), String> {
	if hresult < 0 {
		Err(format!("{what} failed (0x{hresult:08x})"))
	} else {
		Ok(())
	}
}

/// Read a COM-allocated wide string and free it.
///
/// # Safety
/// `text` must be null or a NUL-terminated string allocated with `CoTaskMemAlloc`.
unsafe fn take_string(text: *mut u16) -> String {
	if text.is_null() {
		return String::new();
	}
	// SAFETY: guaranteed by the caller.
	unsafe {
		let mut length = 0;
		while *text.add(length) != 0 {
			length += 1;
		}
		let value = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
		CoTaskMemFree(text.cast());
		value
	}
}

/// The active output devices, the default one first marked.
pub fn output_devices() -> Result<Vec<Device>, String> {
	type EnumEndpoints = unsafe extern "system" fn(*mut c_void, i32, u32, *mut *mut c_void) -> i32;
	type DefaultEndpoint = unsafe extern "system" fn(*mut c_void, i32, i32, *mut *mut c_void) -> i32;
	type GetCount = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;
	type GetItem = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32;
	// SAFETY: COM calls on objects created here, each released when done; the vtable positions
	// are those of IMMDeviceEnumerator, IMMDeviceCollection and IMMDevice in mmdeviceapi.h.
	unsafe {
		CoInitializeEx(std::ptr::null(), 0);
		let mut enumerator = std::ptr::null_mut();
		check(
			CoCreateInstance(
				&raw const CLSID_MM_DEVICE_ENUMERATOR,
				std::ptr::null_mut(),
				CLSCTX_ALL,
				&raw const IID_IMM_DEVICE_ENUMERATOR,
				&raw mut enumerator,
			),
			"Listing audio devices",
		)?;
		let mut default_id = String::new();
		let mut default = std::ptr::null_mut();
		if method::<DefaultEndpoint>(enumerator, GET_DEFAULT_AUDIO_ENDPOINT)(
			enumerator,
			RENDER,
			1,
			&raw mut default,
		) >= 0
		{
			default_id = device_id(default);
			release(default);
		}
		let mut collection = std::ptr::null_mut();
		let listed = method::<EnumEndpoints>(enumerator, ENUM_AUDIO_ENDPOINTS)(
			enumerator,
			RENDER,
			ACTIVE,
			&raw mut collection,
		);
		release(enumerator);
		check(listed, "Listing audio devices")?;
		let mut count = 0;
		method::<GetCount>(collection, COLLECTION_GET_COUNT)(collection, &raw mut count);
		let mut devices = Vec::new();
		for index in 0..count {
			let mut device = std::ptr::null_mut();
			if method::<GetItem>(collection, COLLECTION_ITEM)(collection, index, &raw mut device) < 0 {
				continue;
			}
			let id = device_id(device);
			let name = friendly_name(device).unwrap_or_else(|| id.clone());
			release(device);
			devices.push(Device {
				is_default: id == default_id,
				id,
				name,
			});
		}
		release(collection);
		Ok(devices)
	}
}

/// An `IMMDevice`'s endpoint ID.
///
/// # Safety
/// `device` must be a live `IMMDevice`.
unsafe fn device_id(device: *mut c_void) -> String {
	type GetId = unsafe extern "system" fn(*mut c_void, *mut *mut u16) -> i32;
	let mut id = std::ptr::null_mut();
	// SAFETY: GetId is IMMDevice's sixth function; the string it returns is ours to free.
	unsafe {
		if method::<GetId>(device, DEVICE_GET_ID)(device, &raw mut id) < 0 {
			return String::new();
		}
		take_string(id)
	}
}

/// An `IMMDevice`'s name as Windows shows it ("Headphones (Realtek Audio)").
///
/// # Safety
/// `device` must be a live `IMMDevice`.
unsafe fn friendly_name(device: *mut c_void) -> Option<String> {
	type OpenStore = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32;
	type GetValue = unsafe extern "system" fn(*mut c_void, *const PropertyKey, *mut PropVariant) -> i32;
	// SAFETY: the store is opened read-only (STGM_READ = 0) and released; a VT_LPWSTR value is
	// freed with CoTaskMemFree, as PropVariantClear would.
	unsafe {
		let mut store = std::ptr::null_mut();
		if method::<OpenStore>(device, DEVICE_OPEN_PROPERTY_STORE)(device, 0, &raw mut store) < 0 {
			return None;
		}
		let mut value: PropVariant = std::mem::zeroed();
		let read =
			method::<GetValue>(store, STORE_GET_VALUE)(store, &raw const FRIENDLY_NAME, &raw mut value);
		release(store);
		(read >= 0 && value.vt == VT_LPWSTR).then(|| take_string(value.value))
	}
}

/// The ID the policy interface wants for an endpoint ID.
pub fn policy_device_id(endpoint: &str) -> String {
	format!(r"\\?\SWD#MMDEVAPI#{endpoint}#{{e6327cad-dcec-4949-ae8a-991e976a79d2}}")
}

/// Send process `pid`'s sound to the device `endpoint`, or back to the system default (`None`).
pub fn route(pid: u32, endpoint: Option<&str>) -> Result<(), String> {
	type SetPersisted = unsafe extern "system" fn(*mut c_void, u32, i32, i32, *mut c_void) -> i32;
	let class: Vec<u16> = POLICY_CLASS.encode_utf16().collect();
	let device: Vec<u16> = endpoint.map_or_default(policy_device_id).encode_utf16().collect();
	// SAFETY: the strings are created and deleted here; the factory is released; the vtable
	// position is that of SetPersistedDefaultAudioEndpoint in Windows' audio policy factory.
	unsafe {
		CoInitializeEx(std::ptr::null(), 0);
		let mut class_string = std::ptr::null_mut();
		check(
			WindowsCreateString(
				class.as_ptr(),
				u32::try_from(class.len()).unwrap_or(0),
				&raw mut class_string,
			),
			"Creating a string",
		)?;
		let mut factory = std::ptr::null_mut();
		let found = POLICY_IIDS.iter().any(|iid| {
			RoGetActivationFactory(class_string, iid, &raw mut factory) >= 0 && !factory.is_null()
		});
		WindowsDeleteString(class_string);
		if !found {
			return Err(crate::strings::AUDIO_ROUTING_UNAVAILABLE.into());
		}
		let mut device_string = std::ptr::null_mut();
		if !device.is_empty() {
			WindowsCreateString(
				device.as_ptr(),
				u32::try_from(device.len()).unwrap_or(0),
				&raw mut device_string,
			);
		}
		let mut result = Ok(());
		for role in ROLES {
			let set = method::<SetPersisted>(factory, SET_PERSISTED_DEFAULT_AUDIO_ENDPOINT);
			if let Err(error) = check(
				set(factory, pid, RENDER, role, device_string),
				"Choosing the output device",
			) {
				result = Err(error);
			}
		}
		if !device_string.is_null() {
			WindowsDeleteString(device_string);
		}
		release(factory);
		result
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn endpoint_ids_take_the_policy_form() {
		assert_eq!(
			policy_device_id("{0.0.0.00000000}.{abc}"),
			r"\\?\SWD#MMDEVAPI#{0.0.0.00000000}.{abc}#{e6327cad-dcec-4949-ae8a-991e976a79d2}"
		);
	}

	#[test]
	fn listing_devices_answers() {
		// A machine may have no speakers; the call must still answer rather than crash.
		if let Ok(devices) = output_devices() {
			assert!(devices.iter().filter(|d| d.is_default).count() <= 1);
			assert!(devices.iter().all(|d| !d.id.is_empty()));
		}
	}
}
