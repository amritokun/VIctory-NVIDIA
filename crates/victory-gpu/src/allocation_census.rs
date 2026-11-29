use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D::ID3DDestructionNotifier;
use windows::Win32::Graphics::Direct3D12::{ID3D12Device, ID3D12Resource};
use windows::core::Interface;

type Key = (&'static str, u64);
static LIVE: Mutex<BTreeMap<Key, u64>> = Mutex::new(BTreeMap::new());
static FAILED: AtomicU64 = AtomicU64::new(0);

pub(crate) fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("VICTORY_ALLOCATION_CENSUS").is_some_and(|v| v == "1"))
}

pub(crate) fn watch(object: &impl Interface, source: &'static str, bytes: u64) {
    if !(16 << 20..u64::MAX).contains(&bytes) || !enabled() {
        return;
    }
    let Ok(notifier) = object.cast::<ID3DDestructionNotifier>() else {
        FAILED.fetch_add(1, Relaxed);
        return;
    };
    let key = (source, bytes);
    let data = Box::into_raw(Box::new(key));
    // SAFETY: the callback owns data after successful registration. The
    // borrowed object and notifier keep the object alive through registration.
    if unsafe { notifier.RegisterDestructionCallback(Some(destroyed), data.cast()) }.is_ok() {
        *LIVE.lock().unwrap_or_else(|e| e.into_inner()).entry(key).or_default() += 1;
    } else {
        // SAFETY: registration failed and the callback will never take data.
        drop(unsafe { Box::from_raw(data) });
        FAILED.fetch_add(1, Relaxed);
    }
}

pub(crate) fn texture(device: &ID3D12Device, resource: &ID3D12Resource, source: &'static str) {
    if enabled() {
        // SAFETY: desc comes from this resource on this device.
        let bytes = unsafe { device.GetResourceAllocationInfo(0, &[resource.GetDesc()]).SizeInBytes };
        watch(resource, source, bytes);
    }
}

pub(crate) fn buffer(resource: &ID3D12Resource, source: &'static str, width: u64) {
    if let Some(rounded) = width.checked_next_multiple_of(64 << 10) {
        watch(resource, source, rounded);
    }
}

unsafe extern "system" fn destroyed(data: *mut c_void) {
    // SAFETY: successful registration transfers this box to the callback.
    let key = *unsafe { Box::from_raw(data.cast::<Key>()) };
    let mut live = LIVE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(count) = live.get_mut(&key) {
        *count -= 1;
        if *count == 0 {
            live.remove(&key);
        }
    }
}

pub(crate) fn log(label: &'static str) {
    if !enabled() {
        return;
    }
    let mut sources = BTreeMap::<&str, (u64, u64, u64, u64)>::new();
    for (&(source, bytes), &count) in LIVE.lock().unwrap_or_else(|e| e.into_inner()).iter() {
        let sum = sources.entry(source).or_default();
        sum.0 += count;
        sum.1 += bytes * count;
        sum.2 += count * u64::from(bytes == 32 << 20);
        sum.3 += count * u64::from(bytes == 64 << 20);
    }
    tracing::info!(target: "victory_gpu::copystat", label, failed = FAILED.load(Relaxed), "D3D12 allocation census");
    for (source, (live, bytes, blocks_32_mib, blocks_64_mib)) in sources {
        tracing::info!(target: "victory_gpu::copystat", label, source, live, mib = bytes >> 20, blocks_32_mib, blocks_64_mib, "D3D12 allocation census");
    }
}
