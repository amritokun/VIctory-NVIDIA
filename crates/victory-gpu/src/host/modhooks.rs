//! The mods folder's `victory_mod_present` ([`crate::mods`]): once a frame a mod may record
//! onto the back buffer, with our device and the present's own command list, after the F3
//! panel and under our notices and the F1 menu, which stay on top. The frame captures are
//! taken before, so saved frames keep the title's picture. With no mod asking, a present
//! loads one flag.
//!
//! What a mod gets besides the device and the list is what our own panels use: the list's
//! keep-alive, a render target view from our ring, and upload memory from our pool.

use std::ffi::c_void;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;
use windows::core::{IUnknown, Interface};

use super::{Host, HostList};

/// What the three functions below are lent for one call.
struct Lent<'a> {
    host: &'a Host,
    list: &'a HostList,
}

/// # Safety
/// `lent` is the [`Lent`] of the present being called, `object` a live COM object.
unsafe extern "C" fn keep(lent: *const c_void, object: *mut c_void) {
    // SAFETY: per this function's contract.
    let (lent, object) = unsafe { (&*lent.cast::<Lent>(), IUnknown::from_raw_borrowed(&object)) };
    if let Some(object) = object {
        lent.list.keep(object);
    }
}

/// # Safety
/// `lent` is the [`Lent`] of the present being called, `resource` a live `ID3D12Resource`.
unsafe extern "C" fn rtv(lent: *const c_void, resource: *mut c_void) -> usize {
    // SAFETY: per this function's contract.
    let (lent, resource) = unsafe { (&*lent.cast::<Lent>(), ID3D12Resource::from_raw_borrowed(&resource)) };
    lent.host.rtv(resource, None).ptr
}

/// # Safety
/// `lent` is the [`Lent`] of the present being called; `resource` and `data` are writable.
unsafe extern "C" fn upload(lent: *const c_void, bytes: u64, resource: *mut *mut c_void, data: *mut *mut u8) -> bool {
    // SAFETY: per this function's contract.
    let lent = unsafe { &*lent.cast::<Lent>() };
    let Some((buffer, mapped)) = lent.host.upload_buffer(bytes) else {
        return false;
    };
    // The list holds it until it has run, so the pointer handed out stays good that long.
    lent.list.keep(&buffer);
    // SAFETY: per this function's contract.
    unsafe {
        *resource = buffer.as_raw();
        *data = mapped;
    }
    true
}

/// Calls the mods' `victory_mod_present` for `back` (a swap chain buffer `width` by `height` of
/// `format`, in the copy-destination state, where it must be left).
pub(super) fn draw(host: &Host, list: &HostList, back: &ID3D12Resource, (width, height): (u32, u32), format: DXGI_FORMAT) {
    if !crate::mods::presents() {
        return;
    }
    let lent = Lent { host, list };
    crate::mods::present(&crate::mods::Present {
        size: size_of::<crate::mods::Present>() as u32,
        width,
        height,
        format: format.0 as u32,
        state: D3D12_RESOURCE_STATE_COPY_DEST.0 as u32,
        device: host.device.as_raw(),
        list: list.list.as_raw(),
        back: back.as_raw(),
        host: (&raw const lent).cast(),
        keep,
        rtv,
        upload,
    });
}
