//! Inspect a suspect pipeline without instrumenting thousands of unrelated
//! shaders. A reset restores the device default. Set the command-list mode
//! again before binding each title pipeline on the list.

use std::sync::OnceLock;
use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

fn target() -> Option<&'static str> {
    static TARGET: OnceLock<Option<String>> = OnceLock::new();
    TARGET.get_or_init(|| {
        if !crate::switch::on("VICTORY_D3D12_DEBUG") || !crate::switch::on("VICTORY_D3D12_GBV") {
            return None;
        }
        std::env::var("VICTORY_D3D12_GBV_SHADER").ok().filter(|s| !s.is_empty())
    }).as_deref()
}

pub(super) fn configure(device: &ID3D12Device) -> windows::core::Result<()> {
    let Some(shader) = target() else { return Ok(()) };
    let debug: ID3D12DebugDevice1 = device.cast()?;
    let settings = D3D12_DEBUG_DEVICE_GPU_BASED_VALIDATION_SETTINGS {
        MaxMessagesPerCommandList: 64,
        DefaultShaderPatchMode: D3D12_GPU_BASED_VALIDATION_SHADER_PATCH_MODE_NONE,
        PipelineStateCreateFlags: D3D12_GPU_BASED_VALIDATION_PIPELINE_STATE_CREATE_FLAG_NONE,
    };
    // SAFETY: the parameter tag, structure and byte count match, and the
    // call copies the settings before any pipelines or lists are created.
    unsafe { debug.SetDebugParameter(D3D12_DEBUG_DEVICE_PARAMETER_GPU_BASED_VALIDATION_SETTINGS,
        std::ptr::from_ref(&settings).cast(), size_of_val(&settings) as u32)? };
    tracing::info!(shader, "GPU-based validation restricted to matching pipelines");
    Ok(())
}

pub(crate) fn select(list: &ID3D12GraphicsCommandList, p: &crate::pipeline::host::HostPipeline) {
    let Some(target) = target() else { return };
    let selected = p.stages.iter().any(|s| s.shader.hash.eq_ignore_ascii_case(target));
    let settings = D3D12_DEBUG_COMMAND_LIST_GPU_BASED_VALIDATION_SETTINGS {
        ShaderPatchMode: if selected { D3D12_GPU_BASED_VALIDATION_SHADER_PATCH_MODE_GUARDED_VALIDATION }
            else { D3D12_GPU_BASED_VALIDATION_SHADER_PATCH_MODE_NONE },
    };
    let result = list.cast::<ID3D12DebugCommandList1>().and_then(|debug| {
        // SAFETY: the open list takes this structure by value for subsequent commands.
        unsafe { debug.SetDebugParameter(D3D12_DEBUG_COMMAND_LIST_PARAMETER_GPU_BASED_VALIDATION_SETTINGS,
            std::ptr::from_ref(&settings).cast(), size_of_val(&settings) as u32) }
    });
    static REPORTED: std::sync::Once = std::sync::Once::new();
    if let Err(e) = result {
        REPORTED.call_once(|| tracing::error!(%e, "could not select GPU shader validation mode"));
    } else if selected {
        static FIRST: std::sync::Once = std::sync::Once::new();
        FIRST.call_once(|| tracing::info!(target, "bound a pipeline with guarded GPU-based validation"));
    }
}
