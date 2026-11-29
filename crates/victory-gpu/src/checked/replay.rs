//! Which command made `Close` fail: the runtime is asked about each.
//!
//! `Close` says only that a command was invalid. What it looks at of a
//! command is the descriptions of the resources and the numbers of the call
//! (the measurement behind `crate::checked` found nothing else), and the
//! ring ([`super::ring`]) holds exactly those. So each entry is recorded
//! alone into a list of its own, on resources made from its descriptions,
//! and that list is closed: the entries that fail there are the ones that
//! failed the title's list. No pointer of the failed list is touched (its
//! resources may be gone), and the device is as usable after a failed
//! `Close` as before (measured). The guard's oracle test replays every one of
//! its cases this way too and expects the answer the original gave.
//!
//! The debug layer would say the same and more; it does not start on every
//! machine.

use super::ring::Entry;
use super::{Cmd, Loc, Res};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_SAMPLE_DESC};
use windows::core::Interface;

/// Resources made for a replay, by description: commands of one list name
/// the same few over and over.
#[derive(Default)]
pub(crate) struct Made(Vec<(Res, ID3D12Resource)>);

/// The most a stand-in resource may take, in bytes (estimated): a replay
/// runs when something already went wrong, perhaps for want of memory.
const LARGEST: u64 = 1 << 30;
/// Stand-ins kept at a time.
const KEPT: usize = 8;

impl Made {
    /// A resource `Close` cannot tell from the one described.
    fn resource(&mut self, device: &ID3D12Device, res: &Res) -> Option<ID3D12Resource> {
        if let Some((_, made)) = self.0.iter().find(|(r, _)| r == res) {
            return Some(made.clone());
        }
        let buffer = res.dim == 1;
        if !(1..=4).contains(&res.dim) {
            return None;
        }
        let texels = res.width.checked_mul(u64::from(res.height.max(1)))?.checked_mul(u64::from(res.depth.max(1)))?;
        let texel = if buffer { 1 } else { crate::resource::element(res.format).map_or(4, |(bytes, block)| bytes / (block * block).min(bytes)) };
        if texels.checked_mul(texel.max(1))?.checked_mul(u64::from(res.samples.max(1)))? > LARGEST {
            return None;
        }
        let mut desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION(i32::from(res.dim)),
            Width: res.width,
            Height: res.height,
            DepthOrArraySize: res.depth,
            MipLevels: res.mips,
            Format: DXGI_FORMAT(res.format as i32),
            SampleDesc: DXGI_SAMPLE_DESC { Count: u32::from(res.samples.max(1)), Quality: 0 },
            Layout: if buffer { D3D12_TEXTURE_LAYOUT_ROW_MAJOR } else { D3D12_TEXTURE_LAYOUT_UNKNOWN },
            Flags: D3D12_RESOURCE_FLAGS(i32::from(res.flags)),
            ..Default::default()
        };
        // A buffer in an upload or read-back heap is in the one state it may have.
        let (heap, state) = match res.heap {
            2 if buffer => (D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ),
            3 if buffer => (D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST),
            _ => (D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COMMON),
        };
        let mut made: Option<ID3D12Resource> = None;
        // SAFETY: plain creation from a description of ours; a refusal is an error value.
        unsafe {
            if res.placed {
                // In a heap, as far as `Close` cares: one without memory.
                if !buffer {
                    desc.Layout = D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE;
                }
                device.CreateReservedResource(&desc, state, None, &mut made).ok()?;
            } else {
                let heap = D3D12_HEAP_PROPERTIES { Type: heap, ..Default::default() };
                device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut made).ok()?;
            }
        }
        let made = made?;
        if res.placed {
            super::mark_placed(&made);
        }
        if self.0.len() >= KEPT {
            self.0.remove(0);
        }
        self.0.push((*res, made.clone()));
        Some(made)
    }
}

fn borrowed(resource: &ID3D12Resource) -> std::mem::ManuallyDrop<Option<ID3D12Resource>> {
    // SAFETY: a borrowed pointer the location or barrier never releases.
    unsafe { std::mem::transmute_copy(resource) }
}

fn location(resource: &ID3D12Resource, at: &Loc) -> Option<D3D12_TEXTURE_COPY_LOCATION> {
    Some(match *at {
        Loc::Sub(index) => D3D12_TEXTURE_COPY_LOCATION {
            pResource: borrowed(resource),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: index },
        },
        Loc::Footprint { offset, format, width, height, depth, pitch } => D3D12_TEXTURE_COPY_LOCATION {
            pResource: borrowed(resource),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: offset,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                        Format: DXGI_FORMAT(format as i32),
                        Width: width,
                        Height: height,
                        Depth: depth,
                        RowPitch: pitch,
                    },
                },
            },
        },
        Loc::Unknown(_) => return None,
    })
}

/// Records `cmd` alone into a new list, unjudged, and closes it: whether
/// `Close` took it. `None` if it cannot be asked: a resource too large to
/// stand in for, one the device refuses to make, or a command naming none.
pub(crate) fn alone(device: &ID3D12Device, made: &mut Made, cmd: &Cmd) -> Option<bool> {
    // The resources first: nothing is recorded if one is missing.
    let mut get = |res: &Res| made.resource(device, res);
    // SAFETY: plain creation; an open list of ours and live resources of
    // ours; whatever the command is, the runtime answers at `Close`.
    unsafe {
        let record: Box<dyn Fn(&ID3D12GraphicsCommandList)> = match *cmd {
            Cmd::CopyTexture { dst, dst_at, at, src, src_at, src_box } => {
                let (to, from) = (get(&dst)?, get(&src)?);
                let (to_at, from_at) = (location(&to, &dst_at)?, location(&from, &src_at)?);
                let src_box = src_box.map(|[left, top, front, right, bottom, back]| D3D12_BOX { left, top, front, right, bottom, back });
                Box::new(move |list| {
                    // (`to` and `from` live as long as the locations that borrow them.)
                    let _held = (&to, &from);
                    list.CopyTextureRegion(&to_at, at[0], at[1], at[2], &from_at, src_box.as_ref().map(std::ptr::from_ref));
                })
            }
            Cmd::CopyBuffer { dst, at, src, from, len } => {
                let (to, source) = (get(&dst)?, get(&src)?);
                Box::new(move |list| list.CopyBufferRegion(&to, at, &source, from, len))
            }
            Cmd::Resolve { dst, dst_sub, src, src_sub, format, region } => {
                let (to, from) = (get(&dst)?, get(&src)?);
                Box::new(move |list| match region {
                    None => list.ResolveSubresource(&to, dst_sub, &from, src_sub, DXGI_FORMAT(format as i32)),
                    Some(([x, y], rect)) => {
                        let rect = rect.map(|[left, top, right, bottom]| RECT { left, top, right, bottom });
                        if let Ok(list1) = list.cast::<ID3D12GraphicsCommandList1>() {
                            list1.ResolveSubresourceRegion(
                                &to,
                                dst_sub,
                                x,
                                y,
                                &from,
                                src_sub,
                                rect.as_ref().map(std::ptr::from_ref),
                                DXGI_FORMAT(format as i32),
                                D3D12_RESOLVE_MODE_AVERAGE,
                            );
                        }
                    }
                })
            }
            Cmd::Transition { res, sub, before, after, flags } => {
                let resource = get(&res)?;
                Box::new(move |list| {
                    list.ResourceBarrier(&[D3D12_RESOURCE_BARRIER {
                        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
                        Flags: D3D12_RESOURCE_BARRIER_FLAGS(flags as i32),
                        Anonymous: D3D12_RESOURCE_BARRIER_0 {
                            Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                                pResource: borrowed(&resource),
                                Subresource: sub,
                                StateBefore: D3D12_RESOURCE_STATES(before as i32),
                                StateAfter: D3D12_RESOURCE_STATES(after as i32),
                            }),
                        },
                    }]);
                })
            }
            Cmd::Uav { res, flags } => {
                let resource = match res {
                    Some(res) => Some(get(&res)?),
                    None => None,
                };
                Box::new(move |list| {
                    list.ResourceBarrier(&[D3D12_RESOURCE_BARRIER {
                        Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
                        Flags: D3D12_RESOURCE_BARRIER_FLAGS(flags as i32),
                        Anonymous: D3D12_RESOURCE_BARRIER_0 {
                            UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER {
                                pResource: resource.as_ref().map_or(std::mem::ManuallyDrop::new(None), borrowed),
                            }),
                        },
                    }]);
                })
            }
            Cmd::Aliasing { before, after, flags } => {
                let mut side = |res: Option<Res>| match res {
                    Some(res) => get(&res).map(Some),
                    None => Some(None),
                };
                let (before, after) = (side(before)?, side(after)?);
                Box::new(move |list| {
                    list.ResourceBarrier(&[D3D12_RESOURCE_BARRIER {
                        Type: D3D12_RESOURCE_BARRIER_TYPE_ALIASING,
                        Flags: D3D12_RESOURCE_BARRIER_FLAGS(flags as i32),
                        Anonymous: D3D12_RESOURCE_BARRIER_0 {
                            Aliasing: std::mem::ManuallyDrop::new(D3D12_RESOURCE_ALIASING_BARRIER {
                                pResourceBefore: before.as_ref().map_or(std::mem::ManuallyDrop::new(None), borrowed),
                                pResourceAfter: after.as_ref().map_or(std::mem::ManuallyDrop::new(None), borrowed),
                            }),
                        },
                    }]);
                })
            }
            // A barrier of no known type, or a transition of no resource:
            // nothing to ask (the guard refuses both).
            Cmd::BadBarrier { .. } => return None,
        };
        let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).ok()?;
        let list: ID3D12GraphicsCommandList =
            device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None).ok()?;
        record(&list);
        Some(list.Close().is_ok())
    }
}

/// What [`name`] found.
#[derive(Debug, Default)]
pub(crate) struct Named {
    /// Entries of the list in the rings, and those of them that went into it.
    pub(crate) held: usize,
    pub(crate) recorded: usize,
    /// Recorded entries that fail `Close` alone.
    pub(crate) culprits: Vec<Entry>,
    /// Recorded entries that could not be asked.
    pub(crate) unasked: usize,
}

/// Names the commands that made the host list at address `list` fail to
/// close, among those noted at `since` or later, and logs what it finds
/// ("close failure: ...").
pub(crate) fn name(device: &ID3D12Device, list: usize, since: u64) -> Named {
    let (entries, lost) = super::ring::of(list, since);
    let mut named = Named { held: entries.len(), ..Default::default() };
    let mut made = Made::default();
    let mut kinds = [0usize; 3];
    for entry in &entries {
        kinds[match entry.cmd {
            Cmd::CopyTexture { .. } | Cmd::Resolve { .. } => 1,
            Cmd::CopyBuffer { .. } => 2,
            _ => 0,
        }] += 1;
        if !entry.recorded {
            continue;
        }
        named.recorded += 1;
        match alone(device, &mut made, &entry.cmd) {
            Some(false) => {
                // The same command again and again is one finding.
                if named.culprits.iter().all(|c| c.cmd != entry.cmd) {
                    if named.culprits.len() < 8 {
                        tracing::error!(
                            seq = entry.seq,
                            method = entry.cmd.method(),
                            guard = ?entry.refused,
                            command = ?entry.cmd,
                            "close failure: this command fails Close when recorded alone"
                        );
                    }
                    named.culprits.push(*entry);
                }
            }
            Some(true) => {}
            None => named.unasked += 1,
        }
    }
    tracing::error!(
        held = named.held,
        recorded = named.recorded,
        barriers = kinds[0],
        texture_copies_and_resolves = kinds[1],
        buffer_copies = kinds[2],
        culprits = named.culprits.len(),
        not_asked = named.unasked,
        ring_turned_over = ?lost,
        guard = ?super::mode(),
        refused_by_guard_so_far = super::refused(),
        "close failure: the list's copies, resolves and barriers in the ring were each recorded alone and closed"
    );
    if named.culprits.is_empty() {
        tracing::error!(
            "close failure: no command in the ring fails Close alone: the invalid one is of a kind the guard does not judge \
             (an enhanced barrier, a clear, a draw or a state call), or older than the ring holds"
        );
        // The last ones, for whoever reads the log.
        for entry in entries.iter().rev().take(12).rev() {
            tracing::warn!(seq = entry.seq, recorded = entry.recorded, guard = ?entry.refused, command = ?entry.cmd, "close failure: among the last commands of the list");
        }
    }
    named
}
