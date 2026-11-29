//! Relative input for a foreground, captured RMB hold in the legacy pad route.

use std::mem::size_of;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, GetLastError, HWND};
use windows_sys::Win32::UI::Input::{
    GetRawInputData, GetRegisteredRawInputDevices, HRAWINPUT, MOUSE_MOVE_ABSOLUTE,
    RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RIDEV_REMOVE, RID_INPUT, RIM_TYPEMOUSE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{RI_MOUSE_RIGHT_BUTTON_DOWN, RI_MOUSE_RIGHT_BUTTON_UP};

const DESKTOP: u16 = 1;
const MOUSE: u16 = 2;

#[derive(Default, PartialEq, Eq)]
enum Hold {
    #[default]
    Idle,
    Cursor,
    Relative,
}

#[derive(Default)]
pub(super) struct Aim {
    device: Option<usize>,
    hold: Hold,
    pending: (i64, i64),
}

impl Aim {
    pub(super) fn reset(&mut self) -> bool {
        let used_relative = self.hold == Hold::Relative;
        *self = Self::default();
        used_relative
    }

    fn observe(&mut self, device: usize, motion: Option<(i32, i32)>, rmb: bool, pressed: bool, released: bool) {
        if released || !rmb {
            // Preserve button order even if both edges arrive before a poll.
            self.pending = (0, 0);
            self.device = None;
            return;
        }
        let Some((x, y)) = motion else {
            self.pending = (0, 0);
            self.device = None;
            return;
        };
        if pressed {
            // A single RAWMOUSE carries button flags and motion without
            // specifying their order. Take motion from following reports.
            self.device = Some(device);
            self.pending = (0, 0);
            return;
        }
        // The previous poll was either up or already using relative input.
        // A hold that has sampled the cursor keeps it until the next release.
        if self.can_use_relative() && self.device == Some(device) {
            self.pending.0 = self.pending.0.saturating_add(i64::from(x));
            self.pending.1 = self.pending.1.saturating_add(i64::from(y));
        }
    }

    pub(super) fn can_use_relative(&self) -> bool {
        self.hold != Hold::Cursor && self.device.is_some()
    }

    /// The source stays fixed for the hold unless relative input is lost.
    pub(super) fn sample(&mut self, rmb: bool, owns_registration: bool) -> (Option<(i64, i64)>, bool) {
        let was_relative = self.hold == Hold::Relative;
        if !rmb {
            self.hold = Hold::Idle;
            self.device = None;
        } else if !owns_registration || self.device.is_none() {
            self.hold = Hold::Cursor;
            if !owns_registration { self.device = None; }
        } else if self.hold == Hold::Idle {
            self.hold = Hold::Relative;
        }
        let pending = std::mem::take(&mut self.pending);
        let relative = self.hold == Hold::Relative;
        (relative.then_some(pending), relative != was_relative)
    }

    pub(super) fn on_input(&mut self, lparam: isize, rmb: bool) {
        let mut data = RAWINPUT::default();
        let mut size = size_of::<RAWINPUT>() as u32;
        // SAFETY: the caller is dispatching this WM_INPUT and the buffer is aligned and writable.
        let bytes = unsafe {
            GetRawInputData(lparam as HRAWINPUT, RID_INPUT, (&mut data as *mut RAWINPUT).cast(),
                &mut size, size_of::<RAWINPUTHEADER>() as u32)
        };
        if bytes != size_of::<RAWINPUT>() as u32 || data.header.dwType != RIM_TYPEMOUSE {
            return;
        }
        // SAFETY: a complete mouse packet was returned.
        let mouse = unsafe { data.data.mouse };
        let motion = (mouse.usFlags & MOUSE_MOVE_ABSOLUTE == 0).then_some((mouse.lLastX, mouse.lLastY));
        // SAFETY: these are the button flags in this RAWMOUSE.
        let buttons = unsafe { u32::from(mouse.Anonymous.Anonymous.usButtonFlags) };
        self.observe(data.header.hDevice as usize, motion, rmb,
            buttons & RI_MOUSE_RIGHT_BUTTON_DOWN != 0, buttons & RI_MOUSE_RIGHT_BUTTON_UP != 0);
    }
}

#[derive(Default)]
pub(super) struct OwnershipCheck(Option<(Instant, bool)>);

impl OwnershipCheck {
    // Registration is process-wide. Recheck during an active hold so an
    // external takeover is detected without querying Win32 on every poll.
    const INTERVAL: Duration = Duration::from_millis(250);

    pub(super) fn current(&mut self, now: Instant, check: impl FnOnce() -> bool) -> bool {
        if let Some((last, owned)) = self.0
            && now.saturating_duration_since(last) < Self::INTERVAL
        {
            return owned;
        }
        let owned = check();
        self.0 = Some((now, owned));
        owned
    }

    pub(super) fn clear(&mut self) {
        self.0 = None;
    }
}

fn registrations_match(mut matches: impl FnMut(&RAWINPUTDEVICE) -> bool) -> Option<bool> {
    let stride = size_of::<RAWINPUTDEVICE>() as u32;
    let mut local = [RAWINPUTDEVICE::default(); 16];
    let mut count = local.len() as u32;
    // SAFETY: count and the output array are writable.
    let copied = unsafe { GetRegisteredRawInputDevices(local.as_mut_ptr(), &mut count, stride) };
    if copied <= local.len() as u32 {
        return Some(local[..copied as usize].iter().any(matches));
    }
    // SAFETY: reads the error from the immediately preceding Win32 call.
    if unsafe { GetLastError() } != ERROR_INSUFFICIENT_BUFFER || count <= local.len() as u32 {
        return None;
    }
    let mut devices = vec![RAWINPUTDEVICE::default(); count as usize];
    // SAFETY: buffer holds count entries.
    let copied = unsafe { GetRegisteredRawInputDevices(devices.as_mut_ptr(), &mut count, stride) };
    (copied <= devices.len() as u32).then(|| devices[..copied as usize].iter().any(&mut matches))
}

pub(super) fn owns(hwnd: HWND) -> bool {
    registrations_match(|r| r.usUsagePage == DESKTOP && r.usUsage == MOUSE
        && r.hwndTarget == hwnd && r.dwFlags == 0) == Some(true)
}

fn register(hwnd: HWND, flags: u32) -> bool {
    let entry = RAWINPUTDEVICE { usUsagePage: DESKTOP, usUsage: MOUSE, dwFlags: flags, hwndTarget: hwnd };
    // SAFETY: entry is a valid one-element input array. Removal supplies a null target.
    unsafe { windows_sys::Win32::UI::Input::RegisterRawInputDevices(&entry, 1, size_of::<RAWINPUTDEVICE>() as u32) != 0 }
}

pub(super) fn register_if_free(hwnd: HWND) -> bool {
    let occupied = registrations_match(|r| r.usUsagePage == DESKTOP && matches!(r.usUsage, 0 | MOUSE));
    occupied == Some(false) && register(hwnd, 0)
}

pub(super) fn unregister_if_owned(hwnd: HWND) {
    if owns(hwnd) { register(std::ptr::null_mut(), RIDEV_REMOVE); }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verified_relative_hold_consumes_each_delta_once_and_keeps_empty_polls() {
        let mut aim = Aim::default();
        aim.observe(3, Some((50, 50)), true, true, false);
        assert_eq!(aim.sample(true, true), (Some((0, 0)), true));
        aim.observe(3, Some((7, -3)), true, false, false);
        aim.observe(3, Some((-2, -1)), true, false, false);
        assert_eq!(aim.sample(true, true), (Some((5, -4)), false));
        assert_eq!(aim.sample(true, true), (Some((0, 0)), false));
        aim.observe(3, Some((8, 2)), true, false, false);
        aim.observe(3, Some((0, 0)), true, false, true);
        assert_eq!(aim.sample(true, true), (None, true));
        assert_eq!(aim.sample(false, false), (None, false));
        assert_eq!(aim.sample(false, false), (None, false));
    }

    #[test]
    fn fallback_holds_are_exclusive_and_focus_reset_drops_all_queued_motion() {
        let mut aim = Aim::default();
        assert_eq!(aim.sample(true, true), (None, false));
        aim.observe(3, Some((5, -4)), true, true, false);
        assert_eq!(aim.sample(true, true), (None, false));
        assert_eq!(aim.sample(false, false), (None, false));
        aim.observe(3, Some((0, 0)), true, true, false);
        assert_eq!(aim.sample(true, true), (Some((0, 0)), true));
        aim.observe(3, Some((8, 2)), true, false, false);
        aim.observe(4, None, true, false, false);
        assert_eq!(aim.sample(true, true), (None, true));
        aim.sample(false, false);
        aim.observe(3, Some((7, -4)), true, true, false);
        aim.sample(true, true);
        aim.observe(3, Some((9, 1)), true, false, false);
        assert!(aim.reset());
        assert_eq!(aim.sample(true, true), (None, false));
        assert_eq!(aim.sample(true, false), (None, false));
    }

    #[test]
    fn first_poll_keeps_motion_after_raw_button_down() {
        let mut aim = Aim::default();
        assert_eq!(aim.sample(false, false), (None, false));
        aim.observe(3, Some((40, 40)), true, true, false);
        aim.observe(3, Some((2, -1)), true, false, false);
        aim.observe(3, Some((3, -2)), true, false, false);
        assert_eq!(aim.sample(true, true), (Some((5, -3)), true));
        assert_eq!(aim.sample(true, true), (Some((0, 0)), false));

        let mut fallback = Aim::default();
        assert_eq!(fallback.sample(true, false), (None, false));
        fallback.observe(3, Some((40, 40)), true, true, false);
        fallback.observe(3, Some((2, -1)), true, false, false);
        fallback.observe(3, Some((3, -2)), true, false, false);
        assert_eq!(fallback.sample(true, true), (None, false));
    }

    #[test]
    fn ownership_queries_are_coalesced_until_recheck_or_release() {
        let mut check = OwnershipCheck::default();
        let start = Instant::now();
        assert!(check.current(start, || true));
        for ms in (8..250).step_by(8) {
            assert!(check.current(start + Duration::from_millis(ms), || panic!("early query")));
        }
        assert!(!check.current(start + OwnershipCheck::INTERVAL, || false));
        check.clear();
        assert!(check.current(start + OwnershipCheck::INTERVAL, || true));
    }

    #[test]
    fn registration_loss_discards_the_old_source_before_fallback() {
        let mut aim = Aim::default();
        aim.observe(3, Some((5, 4)), true, true, false);
        assert_eq!(aim.sample(true, true), (Some((0, 0)), true));
        aim.observe(3, Some((8, 2)), true, false, false);
        assert_eq!(aim.sample(true, false), (None, true));
        assert_eq!(aim.sample(true, true), (None, false));
    }
}
