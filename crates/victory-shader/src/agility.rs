//! The D3D12 Agility SDK in this crate's test executables.
//!
//! Windows 10's in-box D3D12 stops at shader model 6.5, so the tests that run
//! translated shaders on a host device found no SM 6.6 one (`the device
//! supports SM 0x65 only`, WARP `0x62`). D3D12 uses the runtime an executable
//! names when `D3D12SDKVersion` and `D3D12SDKPath` are exported from it, as
//! `victory.exe` does (`apps/victory/build.rs`); `scripts/get-d3d12.ps1`
//! fetches the 1.614.1 runtime into `target\<profile>\D3D12\`.
//!
//! The exports are only linked in when that runtime is staged (`build.rs`
//! sets `cfg(agility_runtime)` then), and unexported they are inert. The
//! linker directive below lives in this test-only module, so it reaches the
//! crate's unit-test executable and not the integration tests, which do not
//! link these symbols.
#![allow(non_upper_case_globals)]

/// The runtime's SDK version: the minor number of the package, 614.
#[unsafe(no_mangle)]
pub static D3D12SDKVersion: u32 = 614;

/// A C string pointer D3D12 reads once at device creation.
#[repr(transparent)]
pub struct SdkPath(*const std::ffi::c_char);

// SAFETY: points at a static, immutable C string.
unsafe impl Sync for SdkPath {}

/// Where `D3D12Core.dll` is, relative to the executable: test executables are
/// in `<profile>\deps\`, the runtime in `<profile>\D3D12\`.
#[unsafe(no_mangle)]
pub static D3D12SDKPath: SdkPath = SdkPath(c"..\\D3D12\\".as_ptr());

/// The linker directive that exports the two statics above.
#[cfg(agility_runtime)]
#[used]
#[unsafe(link_section = ".drectve")]
static EXPORTS: [u8; 56] = *b" /EXPORT:D3D12SDKVersion,DATA /EXPORT:D3D12SDKPath,DATA ";
