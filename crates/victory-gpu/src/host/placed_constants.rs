//! Constants that read a placed copy, captured at their place in the list.

use super::*;
use crate::shadow::Shadow;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::time::Instant;

fn enabled() -> &'static AtomicBool {
    static ON: OnceLock<AtomicBool> = OnceLock::new();
    // VICTORY_PLACED_CONSTANTS=1 (off by default): a constant buffer whose
    // bytes the last placed copy produced stays on the card. F1 changes it
    // live; diagnostics' existing VICTORY_AB can compare it automatically.
    ON.get_or_init(|| AtomicBool::new(crate::switch::on("VICTORY_PLACED_CONSTANTS")))
}

fn on() -> bool {
    #[cfg(feature = "diagnostics")]
    if let Some(on) = crate::ab::pick("VICTORY_PLACED_CONSTANTS") {
        return on;
    }
    enabled().load(Ordering::Relaxed)
}

pub(super) fn set(value: &str) {
    let on = value == "1";
    if enabled().swap(on, Ordering::Relaxed) != on {
        tracing::info!("live switch: VICTORY_PLACED_CONSTANTS = {}", u8::from(on));
    }
}

// Copies, bytes, all recording threads' elapsed time, refused matches,
// buffers reused and made. This time is not the frame's critical path.
static STATS: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];

// Every resource is 64 KiB (the physical heap's minimum anyway), so any
// admitted CBV fits. At most 8 MiB is kept free. A resource is taken out
// until its list is reset or dropped, under the same fence contract as
// `Deferred::kept` and the upload chunks. Heap descriptors may still hold a
// reference, but no command from that recording may run after that point.
static SPARE: Mutex<Vec<ID3D12Resource>> = Mutex::new(Vec::new());
const MOST_SPARE: usize = 128;

fn take(host: &Host) -> Option<ID3D12Resource> {
    let spare = { SPARE.lock().unwrap_or_else(|e| e.into_inner()).pop() };
    if let Some(buffer) = spare {
        STATS[4].fetch_add(1, Ordering::Relaxed);
        return Some(buffer);
    }
    // No pool or list lock held through allocation or the driver call.
    let buffer = host.list_uav_buffer(1 << 16)?;
    name(&buffer, || "constant after a placed copy".into());
    STATS[5].fetch_add(1, Ordering::Relaxed);
    Some(buffer)
}

/// The list's last submission has finished (or it was never submitted).
/// No GPU work is done here; releasing excess resources happens outside
/// the pool lock, just as for the existing upload-chunk pool.
pub(super) fn give(mut buffers: Vec<ID3D12Resource>) {
    if buffers.is_empty() {
        return;
    }
    {
        let mut spare = SPARE.lock().unwrap_or_else(|e| e.into_inner());
        while spare.len() < MOST_SPARE {
            let Some(buffer) = buffers.pop() else { break };
            spare.push(buffer);
        }
    }
    drop(buffers);
}

pub(super) fn log(frames: f64) {
    let t = STATS
        .each_ref()
        .map(|n| n.swap(0, Ordering::Relaxed) as f64 / frames);
    if on() || t[0] > 0.0 || t[3] > 0.0 {
        tracing::info!(
            "constants captured after placed copies, per frame (VICTORY_PLACED_CONSTANTS): {:.2} copies, {:.0} bytes, {:.3} ms making and recording them (all threads); {:.2} matches left to the existing fill; {:.2} buffers reused, {:.2} made",
            t[0],
            t[1],
            t[2] / 1000.0,
            t[3],
            t[4],
            t[5],
        );
    }
}

/// No intervening CPU copy, declared shader write, or unknown work may
/// change the bytes the placed copy produced. The lookup is deliberately
/// limited to the latest placed copy and 128 steps: other cases fall back.
fn unchanged(steps: &[Step], from: usize, to: usize) -> bool {
    steps.len() <= 128
        && !steps.iter().any(|s| match s {
            Step::Run(_) => true,
            &Step::Copy(at, _, len) | &Step::GpuWrite(_, at, len) => {
                at < to && from < at.saturating_add(len)
            }
            _ => false,
        })
}

fn source(deferred: &Deferred, at: usize, len: usize) -> Option<Arc<Shadow>> {
    if len == 0 || len > 64 << 10 || deferred.placed_constants >= 32 {
        return None;
    }
    let to = at.checked_add(len)?;
    let p = deferred.last_placed?;
    let Step::Placed(placed) = deferred.copies.get(p)? else {
        return None;
    };
    if at < placed.dst || to > placed.dst.checked_add(placed.len)? {
        return None;
    }
    if !unchanged(&deferred.copies[p + 1..], at, to) {
        STATS[3].fetch_add(1, Ordering::Relaxed);
        return None;
    }
    let (start, size) = placed.shadow.span();
    ((at as u64) >= start && (to as u64) <= start.checked_add(size)?).then(|| placed.shadow.clone())
}

/// The source holds the placed copy's result on the card at this position.
/// One GPU-to-GPU copy of `len` bytes replaces a CPU read of title memory
/// followed by an upload of those bytes; no read-back or extra refresh is
/// added. The private buffer is read only by this constant's shaders and
/// survives through this recording's fence, even if later commands overwrite
/// the source. This runs on a list-recording thread; the allocation and
/// commands are outside the deferred-work lock.
fn capture(
    list: &HostList,
    host: &Host,
    from: &ID3D12Resource,
    offset: u64,
    len: usize,
) -> Option<(ID3D12Resource, u64)> {
    if !place::enhanced(host) {
        return None;
    }
    let commands = list.list.cast::<ID3D12GraphicsCommandList7>().ok()?;
    let buffer = take(host)?;
    list.deferred().constant_buffers.push(buffer.clone());
    // SAFETY: an open list; the caller checked the source range, and the
    // new buffer has at least `len` bytes. The list keeps both resources.
    let gpu = unsafe {
        place::wait_for_all(host, &list.list);
        list.list
            .CopyBufferRegion(&buffer, 0, from, offset, len as u64);
        let ready = [D3D12_BUFFER_BARRIER {
            SyncBefore: D3D12_BARRIER_SYNC_COPY,
            SyncAfter: D3D12_BARRIER_SYNC_ALL_SHADING,
            AccessBefore: D3D12_BARRIER_ACCESS_COPY_DEST,
            AccessAfter: D3D12_BARRIER_ACCESS_CONSTANT_BUFFER,
            // Borrowed, like `transition`: this barrier never releases it.
            pResource: std::mem::transmute_copy(&buffer),
            Offset: 0,
            Size: u64::MAX,
        }];
        commands.Barrier(&[D3D12_BARRIER_GROUP {
            Type: D3D12_BARRIER_TYPE_BUFFER,
            NumBarriers: 1,
            Anonymous: D3D12_BARRIER_GROUP_0 {
                pBufferBarriers: ready.as_ptr(),
            },
        }]);
        buffer.GetGPUVirtualAddress()
    };
    Some((buffer, gpu))
}

impl HostList {
    /// A private GPU copy for a constant whose bytes the latest placed copy
    /// produced; otherwise the existing submission-time fill remains due.
    pub(crate) fn place_constants(&self, at: usize, len: usize) -> Option<(ID3D12Resource, u64)> {
        if !on() {
            return None;
        }
        self.capture_constants(at, len)
    }

    fn capture_constants(&self, at: usize, len: usize) -> Option<(ID3D12Resource, u64)> {
        let from = source(&self.deferred(), at, len)?;
        let host = host()?;
        let began = Instant::now();
        let result = capture(self, host, &from.buffer, from.offset(at as u64), len)?;
        self.deferred().placed_constants += 1;
        STATS[0].fetch_add(1, Ordering::Relaxed);
        STATS[1].fetch_add(len as u64, Ordering::Relaxed);
        STATS[2].fetch_add(began.elapsed().as_micros() as u64, Ordering::Relaxed);
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::s;

    #[test]
    fn intervening_writers_leave_the_old_fill_in_place() {
        assert!(unchanged(&[Step::Copy(200, 100, 4)], 100, 132));
        assert!(!unchanged(&[Step::Copy(131, 0, 4)], 100, 132));
        assert!(!unchanged(&[Step::Run(Box::new(|| {}))], 100, 132));
        assert!(unchanged(&[Step::Fill(0, 100, 32, None)], 100, 132));
        assert!(!unchanged(
            &(0..129)
                .map(|_| Step::Fill(0, 100, 32, None))
                .collect::<Vec<_>>(),
            100,
            132
        ));
    }

    #[test]
    fn shaders_see_each_placed_value_even_after_the_source_is_overwritten() {
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc,
        };
        let Some(host) = host() else { return };
        if cfg!(feature = "diagnostics") && crate::switch::on("VICTORY_D3D12_DEBUG") {
            assert!(
                host.messages.is_some(),
                "the requested D3D12 debug layer must be active"
            );
        }
        const SIZE: usize = 2 << 16;
        // SAFETY: test-only title memory, kept until the process ends.
        let title = unsafe {
            VirtualAlloc(
                std::ptr::null(),
                SIZE,
                MEM_COMMIT | MEM_RESERVE | 0x20_0000,
                PAGE_READWRITE,
            )
        }
        .cast::<u8>();
        assert!(!title.is_null());
        let src = title as usize;
        let dst = src + (1 << 16);
        crate::shadow::register(src, src as u64, 1 << 16);
        crate::shadow::register(dst, dst as u64, 1 << 16);
        let from = crate::shadow::find(src as u64, 64).unwrap();
        let to = crate::shadow::find(dst as u64, 64).unwrap();
        let (input, input_data) = host.shared_buffer(1 << 16).unwrap();
        let (out, out_data) = host.shared_buffer(1 << 16).unwrap();
        // SAFETY: mappings of 64 KiB; constructed patterns, no game bytes.
        unsafe {
            for i in 0..64 {
                *input_data.add(i) = (i as u8).wrapping_mul(7).wrapping_add(3);
            }
        }
        let code = compile(
            r#"cbuffer Values : register(b0) { uint4 a; uint4 b; }
RWByteAddressBuffer result : register(u0);
[RootSignature("CBV(b0), UAV(u0)")]
[numthreads(1,1,1)] void work() { result.Store4(0, a); result.Store4(16, b); }"#,
            s!("work"),
            s!("cs_5_1"),
        )
        .unwrap();
        // SAFETY: live device and bytecode; both objects outlive execution.
        let (root, pipeline): (ID3D12RootSignature, ID3D12PipelineState) = unsafe {
            let root: ID3D12RootSignature = host.device.CreateRootSignature(0, &code).unwrap();
            let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                CS: D3D12_SHADER_BYTECODE {
                    pShaderBytecode: code.as_ptr().cast(),
                    BytecodeLength: code.len(),
                },
                ..Default::default()
            };
            let pipeline = host.device.CreateComputePipelineState(&desc).unwrap();
            (root, pipeline)
        };
        let list = host.new_list().unwrap();
        // SAFETY: open list, live buffers, and in-bounds ranges.
        unsafe {
            list.list
                .CopyBufferRegion(&from.buffer, from.offset(src as u64), &input, 0, 64);
            place::wait_for_all(host, &list.list);
            list.list.SetComputeRootSignature(&root);
            list.list.SetPipelineState(&pipeline);
        }
        from.gpu_writes(&list, src as u64, 64);
        assert!(list.place_copy(dst, src, 32));
        assert!(
            list.capture_constants(dst + 16, 32).is_none(),
            "partial coverage falls back"
        );
        let (_first, first_gpu) = list.capture_constants(dst, 32).unwrap();
        assert!(list.place_copy(dst, src + 32, 32));
        let (_second, second_gpu) = list.capture_constants(dst, 32).unwrap();
        assert_ne!(
            _first.as_raw(),
            _second.as_raw(),
            "live snapshots cannot share a buffer"
        );
        // Overwrite the source again before either shader consumes it.
        assert!(list.place_copy(dst, src, 32));
        to.gpu_writes(&list, dst as u64, 32);
        assert!(
            list.capture_constants(dst, 32).is_none(),
            "a subsequent shader write falls back"
        );
        // SAFETY: every resource and root object is live; CBVs are aligned,
        // their buffers contain 256 bytes, and the output mapping is 64 KiB.
        unsafe {
            list.list.SetComputeRootConstantBufferView(0, first_gpu);
            list.list
                .SetComputeRootUnorderedAccessView(1, out.GetGPUVirtualAddress());
            list.list.Dispatch(1, 1, 1);
            place::wait_for_all(host, &list.list);
            list.list.SetComputeRootConstantBufferView(0, second_gpu);
            list.list
                .SetComputeRootUnorderedAccessView(1, out.GetGPUVirtualAddress() + 256);
            list.list.Dispatch(1, 1, 1);
        }
        list.close();
        host.execute(&[&list]);
        assert_eq!(host.log_messages(), None);
        // SAFETY: both mappings are 64 KiB; execution and its fence ended.
        unsafe {
            assert_eq!(
                std::slice::from_raw_parts(out_data, 32),
                std::slice::from_raw_parts(input_data, 32)
            );
            assert_eq!(
                std::slice::from_raw_parts(out_data.add(256), 32),
                std::slice::from_raw_parts(input_data.add(32), 32)
            );
        }
        // Reset is legal only after the fence above. Reuse one of those
        // buffers in a new execution and verify its fresh contents too.
        list.reset();
        assert!(list.place_copy(dst, src + 32, 32));
        let (reused, gpu) = list.capture_constants(dst, 32).unwrap();
        assert!([_first.as_raw(), _second.as_raw()].contains(&reused.as_raw()));
        // SAFETY: a reset, open list; the same live objects and mappings.
        unsafe {
            list.list.SetComputeRootSignature(&root);
            list.list.SetPipelineState(&pipeline);
            list.list.SetComputeRootConstantBufferView(0, gpu);
            list.list
                .SetComputeRootUnorderedAccessView(1, out.GetGPUVirtualAddress() + 512);
            list.list.Dispatch(1, 1, 1);
        }
        list.close();
        host.execute(&[&list]);
        assert_eq!(host.log_messages(), None);
        // SAFETY: mappings of 64 KiB, after the second execution's fence.
        unsafe {
            assert_eq!(
                std::slice::from_raw_parts(out_data.add(512), 32),
                std::slice::from_raw_parts(input_data.add(32), 32)
            );
        }
        crate::shadow::unregister(src, src as u64);
        crate::shadow::unregister(dst, dst as u64);
    }
}
