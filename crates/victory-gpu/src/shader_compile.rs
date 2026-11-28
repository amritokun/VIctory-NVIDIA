//! Opt-in compilation of small host-owned HLSL shaders with Microsoft's DXC.
//!
//! Captured DXIL still goes through `victory-shader`; this module is only for
//! HLSL owned by the host. D3DCompile remains the default and fallback.

use std::ffi::CStr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use windows::core::PCSTR;

static NEXT: AtomicU64 = AtomicU64::new(0);

/// Compiles an opt-in host shader with DXC and validates it with `dxv.exe`.
/// An explicitly configured or colocated compiler without a validator is
/// rejected so the experimental path cannot silently bypass DXIL validation.
pub(crate) fn try_compile(source: &str, entry: PCSTR, target: PCSTR) -> Option<Vec<u8>> {
    if std::env::var_os("VICTORY_INTERNAL_DXC").as_deref() != Some(std::ffi::OsStr::new("1")) {
        return None;
    }
    let dxc = std::env::var_os("VICTORY_DXC").map(PathBuf::from)?;
    if !dxc.is_file() {
        tracing::warn!(path = %dxc.display(), "configured DXC does not exist; using D3DCompile");
        return None;
    }
    let entry = cstr(entry)?;
    let target = cstr(target)?;
    let target = dxc_target(&target)?;
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("victory-dxc-{}-{id}", std::process::id()));
    if std::fs::create_dir(&dir).is_err() {
        return None;
    }
    let hlsl = dir.join("shader.hlsl");
    let dxil = dir.join("shader.dxil");
    let result = (|| {
        std::fs::write(&hlsl, source).ok()?;
        let status = std::process::Command::new(&dxc)
            .args(["-nologo", "-T"])
            .arg(&target)
            .args(["-E"])
            .arg(&entry)
            .args(["-O3", "-Fo"])
            .arg(&dxil)
            .arg(&hlsl)
            .status()
            .ok()?;
        if !status.success() {
            tracing::warn!(
                target,
                "DXC rejected an experimental host shader; using D3DCompile"
            );
            return None;
        }
        let validator = std::env::var_os("VICTORY_DXIL_VALIDATOR")
            .map(PathBuf::from)
            .or_else(|| dxc.parent().map(|p| p.join("dxv.exe")))?;
        if !validator.is_file() {
            tracing::warn!(path = %validator.display(), target, "DXIL validator is unavailable; using D3DCompile");
            return None;
        }
        let status = std::process::Command::new(validator)
            .arg(&dxil)
            .status()
            .ok()?;
        if !status.success() {
            tracing::warn!(target, "DXIL validation failed; using D3DCompile");
            return None;
        }
        let bytes = std::fs::read(&dxil).ok()?;
        (!bytes.is_empty()).then_some(bytes)
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

fn cstr(value: PCSTR) -> Option<String> {
    let bytes = unsafe { CStr::from_ptr(value.as_ptr().cast()) };
    bytes.to_str().ok().map(str::to_owned)
}

fn dxc_target(target: &str) -> Option<String> {
    let (stage, model) = target.split_once('_')?;
    if model == "5_1" {
        Some(format!("{stage}_6_0"))
    } else if model.starts_with("6_") {
        Some(target.to_owned())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::dxc_target;

    #[test]
    fn legacy_host_profiles_are_mapped_to_sm6() {
        assert_eq!(dxc_target("cs_5_1").as_deref(), Some("cs_6_0"));
        assert_eq!(dxc_target("vs_5_1").as_deref(), Some("vs_6_0"));
    }

    #[test]
    fn explicit_sm6_profiles_are_preserved() {
        assert_eq!(dxc_target("cs_6_6").as_deref(), Some("cs_6_6"));
        assert_eq!(dxc_target("ms_6_5").as_deref(), Some("ms_6_5"));
        assert_eq!(dxc_target("cs_5_0"), None);
    }
}
