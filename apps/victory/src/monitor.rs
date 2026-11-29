//! Connected Windows display outputs for future dynamic settings.
//!
//! The stock Monitor row is still presentation-only. Its setter and value
//! storage have not been reverse-engineered, so this enumeration is not
//! attached to that row. It is kept here as the verified source for a future
//! dynamic setting and for output-selection callers that own a safe setter.

use victory_core::settings::{DynamicChoice, DynamicOption};

#[derive(Clone, Copy, Debug, Default)]
#[allow(dead_code)] // Exposed only to a future verified native Monitor setter.
pub struct ConnectedMonitors;

impl DynamicChoice for ConnectedMonitors {
    type Value = u32;

    fn choices(&self) -> Vec<DynamicOption<Self::Value>> {
        connected()
    }
}

#[cfg(windows)]
#[allow(dead_code)] // The stock Monitor row remains read-only until its setter is verified.
fn connected() -> Vec<DynamicOption<u32>> {
    use windows_sys::Win32::Graphics::Gdi::{
        DISPLAY_DEVICE_ACTIVE, DISPLAY_DEVICE_ATTACHED, DISPLAY_DEVICEW, EnumDisplayDevicesW,
    };

    let mut choices = Vec::new();
    for index in 0.. {
        let mut device = DISPLAY_DEVICEW {
            cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        // SAFETY: the structure is sized as required by EnumDisplayDevicesW,
        // and Windows writes only into this caller-owned buffer.
        let present = unsafe { EnumDisplayDevicesW(std::ptr::null(), index, &mut device, 0) };
        if present == 0 {
            break;
        }
        if device.StateFlags & DISPLAY_DEVICE_ACTIVE == 0
            || device.StateFlags & DISPLAY_DEVICE_ATTACHED == 0
        {
            continue;
        }
        let name = utf16(&device.DeviceString);
        let label = if name.is_empty() {
            format!("Display {}", index + 1)
        } else {
            name
        };
        choices.push(DynamicOption { value: index, label });
    }
    choices
}

#[cfg(not(windows))]
#[allow(dead_code)]
fn connected() -> Vec<DynamicOption<u32>> {
    Vec::new()
}

#[allow(dead_code)] // Used by the Windows enumerator and its platform-independent test.
fn utf16(value: &[u16]) -> String {
    let end = value.iter().position(|&unit| unit == 0).unwrap_or(value.len());
    String::from_utf16_lossy(&value[..end])
}

#[cfg(test)]
mod tests {
    use super::utf16;

    #[test]
    fn display_names_stop_at_the_terminator() {
        assert_eq!(utf16(&[b'A' as u16, b'B' as u16, 0, b'C' as u16]), "AB");
    }
}
