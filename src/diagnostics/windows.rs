//! Windows: which PlayStation 3 pads run on DsHidMini, from the device
//! manager's list of what is plugged in and the registry.

use std::ffi::c_void;

use super::platform::DsHidMini;

const CR_SUCCESS: u32 = 0;
const CM_GETIDLIST_FILTER_ENUMERATOR: u32 = 0x1;
const CM_GETIDLIST_FILTER_PRESENT: u32 = 0x100;
/// `HKEY_LOCAL_MACHINE`: `0x8000_0002`, sign-extended as Windows does.
const HKEY_LOCAL_MACHINE: isize = -0x7fff_fffe;
const RRF_RT_REG_SZ: u32 = 0x2;
/// The PlayStation 3 pad's ids, in device ids.
const DUALSHOCK_3: &str = "VID_054C&PID_0268";
/// The HID device DsHidMini's XInput mode makes, in device ids.
const XBOX_HID: &str = "HID\\VID_045E&PID_02FF";

#[link(name = "cfgmgr32")]
unsafe extern "system" {
    fn CM_Get_Device_ID_List_SizeW(len: *mut u32, filter: *const u16, flags: u32) -> u32;
    fn CM_Get_Device_ID_ListW(filter: *const u16, buffer: *mut u16, len: u32, flags: u32) -> u32;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegGetValueW(
        key: isize,
        subkey: *const u16,
        value: *const u16,
        flags: u32,
        kind: *mut u32,
        data: *mut c_void,
        len: *mut u32,
    ) -> i32;
}

/// The PlayStation 3 pads on DsHidMini plugged in, by cable or (through
/// BthPS3) Bluetooth, and whether one is in XInput mode: then DsHidMini
/// gives it an Xbox pad's HID device (`045e:02ff`) as its child.
pub(super) fn dshidmini() -> DsHidMini {
    let pads: Vec<String> = ["USB", "BTHPS3BUS"]
        .into_iter()
        .flat_map(present)
        .filter(|id| id.to_ascii_uppercase().contains(DUALSHOCK_3))
        .filter(|id| registry_text(id, "Mfg").is_some_and(|m| m.contains("Nefarius")))
        .collect();
    if pads.is_empty() {
        return DsHidMini::default();
    }
    let xbox_children: Vec<String> = present("HID")
        .into_iter()
        .map(|id| id.to_ascii_uppercase())
        .filter(|id| id.starts_with(XBOX_HID))
        .collect();
    let as_xinput = pads.iter().any(|pad| {
        registry_text(pad, "ParentIdPrefix").is_some_and(|prefix| {
            let prefix = format!("\\{}", prefix.to_ascii_uppercase());
            xbox_children.iter().any(|child| child.contains(&prefix))
        })
    });
    DsHidMini {
        ps3: true,
        as_xinput,
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// The ids of the devices plugged in under `enumerator`.
fn present(enumerator: &str) -> Vec<String> {
    let filter = wide(enumerator);
    let flags = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
    let mut len = 0;
    // SAFETY: `filter` is NUL-terminated and `len` is written.
    if unsafe { CM_Get_Device_ID_List_SizeW(&raw mut len, filter.as_ptr(), flags) } != CR_SUCCESS {
        return Vec::new();
    }
    let mut buffer = vec![0_u16; usize::try_from(len).unwrap_or(0)];
    // SAFETY: `buffer` holds `len` characters, which is all that is
    // written; a device plugged in meanwhile makes it fail, not overrun.
    if unsafe { CM_Get_Device_ID_ListW(filter.as_ptr(), buffer.as_mut_ptr(), len, flags) }
        != CR_SUCCESS
    {
        return Vec::new();
    }
    buffer
        .split(|&c| c == 0)
        .filter(|id| !id.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

/// A text value of device `id`'s registry key, such as its manufacturer
/// (`Mfg`).
fn registry_text(id: &str, value: &str) -> Option<String> {
    let key = wide(&format!("SYSTEM\\CurrentControlSet\\Enum\\{id}"));
    let name = wide(value);
    let mut buffer = [0_u16; 256];
    let mut len = u32::try_from(size_of_val(&buffer)).ok()?;
    // SAFETY: `key` and `name` are NUL-terminated; `buffer` holds `len`
    // bytes, which the call does not exceed, and `len` is written.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &raw mut len,
        )
    };
    if status != 0 {
        return None;
    }
    let chars = (usize::try_from(len).ok()? / 2).min(buffer.len());
    Some(
        String::from_utf16_lossy(&buffer[..chars])
            .trim_end_matches('\0')
            .to_owned(),
    )
}
