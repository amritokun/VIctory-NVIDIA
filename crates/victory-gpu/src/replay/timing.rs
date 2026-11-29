//! Timestamp the original drawing queue as part of each captured submission.
//! The recorder already drains that queue before taking the next memory delta.
//! Measure work within submissions so those capture stalls are excluded.

use std::ffi::c_void;
use std::fmt::Write as _;
use std::path::Path;

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::{Interface, Result};

use super::gpu;

const FILE: &str = "gpu-timing.txt";
const VERSION: &str = "VICTORY-GPU-TIMING 1";

pub(super) fn adapter(device: &ID3D12Device) -> u64 {
    // SAFETY: a live device.
    let id = unsafe { device.GetAdapterLuid() };
    (u64::from(id.HighPart as u32) << 32) | u64::from(id.LowPart)
}

pub(super) struct Markers {
    _allocator: ID3D12CommandAllocator,
    before: ID3D12GraphicsCommandList,
    after: ID3D12GraphicsCommandList,
    _heap: ID3D12QueryHeap,
    _readback: ID3D12Resource,
    data: usize,
    frequency: f64,
    adapter: u64,
    pending: bool,
}

impl Markers {
    pub(super) fn new(device: &ID3D12Device, queue: &ID3D12CommandQueue) -> Result<Self> {
        // SAFETY: these objects belong to the drawing queue's device. Both
        // lists are closed here and only executed again after a queue drain.
        unsafe {
            let allocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)?;
            let desc = D3D12_QUERY_HEAP_DESC {
                Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP,
                Count: 2,
                NodeMask: 0,
            };
            let mut heap = None;
            device.CreateQueryHeap(&desc, &mut heap)?;
            let heap: ID3D12QueryHeap = heap.ok_or_else(windows::core::Error::empty)?;
            let (readback, data) = gpu::buffer(device, D3D12_HEAP_TYPE_READBACK, 16, D3D12_RESOURCE_FLAG_NONE)?;
            let before: ID3D12GraphicsCommandList =
                device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)?;
            before.EndQuery(&heap, D3D12_QUERY_TYPE_TIMESTAMP, 0);
            before.Close()?;
            let after: ID3D12GraphicsCommandList =
                device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)?;
            after.EndQuery(&heap, D3D12_QUERY_TYPE_TIMESTAMP, 1);
            after.ResolveQueryData(&heap, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &readback, 0);
            after.Close()?;
            Ok(Self {
                _allocator: allocator, before, after, _heap: heap, _readback: readback,
                data: data as usize, frequency: queue.GetTimestampFrequency()? as f64,
                adapter: adapter(device), pending: false,
            })
        }
    }

    pub(super) fn adapter(&self) -> u64 {
        self.adapter
    }

    pub(super) fn mark(&mut self, lists: &[*mut c_void]) -> Vec<*mut c_void> {
        self.pending = true;
        let mut marked = Vec::with_capacity(lists.len() + 2);
        marked.push(self.before.as_raw());
        marked.extend_from_slice(lists);
        marked.push(self.after.as_raw());
        marked
    }

    pub(super) fn completed(&mut self) -> Option<f64> {
        if !std::mem::take(&mut self.pending) {
            return None;
        }
        self.sample()
    }

    pub(super) fn bracket(&self, lists: &mut Vec<Option<ID3D12CommandList>>) -> Result<()> {
        lists.insert(0, Some(self.before.cast()?));
        lists.push(Some(self.after.cast()?));
        Ok(())
    }

    pub(super) fn sample(&self) -> Option<f64> {
        // SAFETY: the caller drained the queue containing the resolve. The
        // mapped readback resource is kept alive by this struct.
        let [start, end] = unsafe { (self.data as *const [u64; 2]).read_unaligned() };
        let ticks = end.checked_sub(start)?;
        (start > 0 && self.frequency > 0.0).then(|| ticks as f64 * 1000.0 / self.frequency)
    }
}

pub(super) fn write(folder: &Path, adapter: u64, samples: &[f64]) -> std::io::Result<()> {
    let mut contents = format!("{VERSION}\n{adapter}\n");
    for ms in samples {
        let _ = writeln!(contents, "{ms:.9}");
    }
    std::fs::write(folder.join(FILE), contents)
}

pub(super) fn reference(folder: &Path, adapter: u64, submissions: usize) -> Option<f64> {
    let file = folder.join(FILE);
    if std::fs::metadata(&file).ok()?.len() > submissions.saturating_mul(32).saturating_add(64) as u64 {
        return None;
    }
    let text = std::fs::read_to_string(file).ok()?;
    let mut lines = text.lines();
    if lines.next()? != VERSION || lines.next()?.parse::<u64>().ok()? != adapter {
        return None;
    }
    let mut total = 0.0;
    for _ in 0..submissions {
        let ms = lines.next()?.parse::<f64>().ok()?;
        if !ms.is_finite() || ms < 0.0 {
            return None;
        }
        total += ms;
    }
    (lines.next().is_none() && total.is_finite() && total > 0.0).then_some(total)
}
