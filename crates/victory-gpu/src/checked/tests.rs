//! The guard's rules against the D3D12 runtime itself, on the software
//! adapter: every case records one command into a fresh list and compares
//! what `Close` says with what [`judge`] said. The cases are those of the
//! measurement the rules came from (2026-11-29, 278 cases, the same result
//! on an RTX 5070 Ti and on WARP) and the ones added since to settle a rule.

use super::*;
use crate::indirect::tests::WarpHarness;
use std::cell::RefCell;
use std::mem::ManuallyDrop;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
use windows::core::Interface;

const RT: i32 = 1;
const DS: i32 = 2;
const UA: i32 = 4;
const NO_SRV: i32 = 8;

fn heap(kind: D3D12_HEAP_TYPE) -> D3D12_HEAP_PROPERTIES {
    D3D12_HEAP_PROPERTIES { Type: kind, ..Default::default() }
}

#[allow(clippy::too_many_arguments)]
fn tex_desc(w: u64, h: u32, mips: u16, fmt: i32, flags: i32, samples: u32, depth: u16, dim: i32) -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION(dim),
        Width: w,
        Height: h,
        DepthOrArraySize: depth,
        MipLevels: mips,
        Format: DXGI_FORMAT(fmt),
        SampleDesc: DXGI_SAMPLE_DESC { Count: samples, Quality: 0 },
        Flags: D3D12_RESOURCE_FLAGS(flags),
        ..Default::default()
    }
}

#[allow(clippy::too_many_arguments)]
fn tex(dev: &ID3D12Device, w: u64, h: u32, mips: u16, fmt: i32, flags: i32, samples: u32, depth: u16, dim: i32) -> ID3D12Resource {
    let d = tex_desc(w, h, mips, fmt, flags, samples, depth, dim);
    let mut r: Option<ID3D12Resource> = None;
    // SAFETY: plain creation of a committed texture.
    unsafe { dev.CreateCommittedResource(&heap(D3D12_HEAP_TYPE_DEFAULT), D3D12_HEAP_FLAG_NONE, &d, D3D12_RESOURCE_STATE_COMMON, None, &mut r) }
        .unwrap_or_else(|e| panic!("texture {w}x{h} format {fmt}: {e}"));
    r.unwrap()
}

fn t2(dev: &ID3D12Device, w: u64, h: u32, mips: u16, fmt: i32, flags: i32) -> ID3D12Resource {
    tex(dev, w, h, mips, fmt, flags, 1, 1, 3)
}

fn buf_in(dev: &ID3D12Device, size: u64, flags: i32, kind: D3D12_HEAP_TYPE, state: D3D12_RESOURCE_STATES) -> ID3D12Resource {
    let d = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: D3D12_RESOURCE_FLAGS(flags),
        ..Default::default()
    };
    let mut r: Option<ID3D12Resource> = None;
    // SAFETY: plain creation of a committed buffer.
    unsafe { dev.CreateCommittedResource(&heap(kind), D3D12_HEAP_FLAG_NONE, &d, state, None, &mut r) }.unwrap();
    r.unwrap()
}

fn buf(dev: &ID3D12Device, size: u64, flags: i32) -> ID3D12Resource {
    buf_in(dev, size, flags, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COMMON)
}

fn borrowed(r: &ID3D12Resource) -> ManuallyDrop<Option<ID3D12Resource>> {
    // SAFETY: a borrowed pointer the location or barrier never releases.
    unsafe { std::mem::transmute_copy(r) }
}

fn sub(r: &ID3D12Resource, i: u32) -> D3D12_TEXTURE_COPY_LOCATION {
    D3D12_TEXTURE_COPY_LOCATION {
        pResource: borrowed(r),
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: i },
    }
}

fn fp(r: &ID3D12Resource, off: u64, fmt: i32, w: u32, h: u32, d: u32, pitch: u32) -> D3D12_TEXTURE_COPY_LOCATION {
    D3D12_TEXTURE_COPY_LOCATION {
        pResource: borrowed(r),
        Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
            PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                Offset: off,
                Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: DXGI_FORMAT(fmt), Width: w, Height: h, Depth: d, RowPitch: pitch },
            },
        },
    }
}

fn bx(l: u32, t: u32, r: u32, b: u32) -> D3D12_BOX {
    D3D12_BOX { left: l, top: t, front: 0, right: r, bottom: b, back: 1 }
}

fn bxz(l: u32, t: u32, f: u32, r: u32, b: u32, k: u32) -> D3D12_BOX {
    D3D12_BOX { left: l, top: t, front: f, right: r, bottom: b, back: k }
}

fn tr(r: &ID3D12Resource, sub: u32, a: i32, b: i32) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            Transition: ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                pResource: borrowed(r),
                Subresource: sub,
                StateBefore: D3D12_RESOURCE_STATES(a),
                StateAfter: D3D12_RESOURCE_STATES(b),
            }),
        },
    }
}

fn flagged(mut b: D3D12_RESOURCE_BARRIER, flags: i32) -> D3D12_RESOURCE_BARRIER {
    b.Flags = D3D12_RESOURCE_BARRIER_FLAGS(flags);
    b
}

fn uav(r: Option<&ID3D12Resource>) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            UAV: ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER { pResource: r.map_or(ManuallyDrop::new(None), borrowed) }),
        },
    }
}

fn al(a: Option<&ID3D12Resource>, b: Option<&ID3D12Resource>) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_ALIASING,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            Aliasing: ManuallyDrop::new(D3D12_RESOURCE_ALIASING_BARRIER {
                pResourceBefore: a.map_or(ManuallyDrop::new(None), borrowed),
                pResourceAfter: b.map_or(ManuallyDrop::new(None), borrowed),
            }),
        },
    }
}

/// A fresh open list.
fn fresh(dev: &ID3D12Device) -> (ID3D12CommandAllocator, ID3D12GraphicsCommandList) {
    // SAFETY: plain creation.
    unsafe {
        let alloc: ID3D12CommandAllocator = dev.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
        let list: ID3D12GraphicsCommandList = dev.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None).unwrap();
        (alloc, list)
    }
}

/// Records commands as given (unjudged) and keeps what each was.
pub(crate) struct Probe<'a> {
    list: &'a ID3D12GraphicsCommandList,
    cmds: RefCell<Vec<Cmd>>,
}

type Location = D3D12_TEXTURE_COPY_LOCATION;

#[allow(non_snake_case)] // the methods' own names, so cases read as the calls they are
impl Probe<'_> {
    fn CopyTextureRegion(&self, dst: &Location, x: u32, y: u32, z: u32, src: &Location, b: Option<&D3D12_BOX>) {
        let b = b.map(std::ptr::from_ref);
        // SAFETY: an open list; live resources of the test.
        unsafe {
            self.cmds.borrow_mut().push(describe_copy_texture(dst, x, y, z, src, b));
            self.list.CopyTextureRegion(dst, x, y, z, src, b);
        }
    }

    fn CopyBufferRegion(&self, dst: &ID3D12Resource, at: u64, src: &ID3D12Resource, from: u64, len: u64) {
        self.cmds.borrow_mut().push(Cmd::CopyBuffer { dst: Res::of(dst), at, src: Res::of(src), from, len });
        // SAFETY: an open list; live resources of the test.
        unsafe { self.list.CopyBufferRegion(dst, at, src, from, len) };
    }

    fn ResolveSubresource(&self, dst: &ID3D12Resource, dst_sub: u32, src: &ID3D12Resource, src_sub: u32, format: i32) {
        self.cmds.borrow_mut().push(Cmd::Resolve {
            dst: Res::of(dst),
            dst_sub,
            src: Res::of(src),
            src_sub,
            format: format as u32,
            region: None,
        });
        // SAFETY: an open list; live resources of the test.
        unsafe { self.list.ResolveSubresource(dst, dst_sub, src, src_sub, DXGI_FORMAT(format)) };
    }

    #[allow(clippy::too_many_arguments)]
    fn ResolveSubresourceRegion(
        &self,
        dst: &ID3D12Resource,
        dst_sub: u32,
        x: u32,
        y: u32,
        src: &ID3D12Resource,
        src_sub: u32,
        rect: Option<[i32; 4]>,
        format: i32,
    ) {
        self.cmds.borrow_mut().push(Cmd::Resolve {
            dst: Res::of(dst),
            dst_sub,
            src: Res::of(src),
            src_sub,
            format: format as u32,
            region: Some(([x, y], rect)),
        });
        let rect = rect.map(|[left, top, right, bottom]| RECT { left, top, right, bottom });
        let list1: ID3D12GraphicsCommandList1 = self.list.cast().unwrap();
        // SAFETY: an open list; live resources of the test.
        unsafe {
            list1.ResolveSubresourceRegion(
                dst,
                dst_sub,
                x,
                y,
                src,
                src_sub,
                rect.as_ref().map(std::ptr::from_ref),
                DXGI_FORMAT(format),
                D3D12_RESOLVE_MODE_AVERAGE,
            );
        }
    }

    fn ResourceBarrier(&self, barriers: &[D3D12_RESOURCE_BARRIER]) {
        // SAFETY: an open list; live resources of the test.
        unsafe {
            self.cmds.borrow_mut().extend(barriers.iter().map(|b| describe_barrier(b)));
            self.list.ResourceBarrier(barriers);
        }
    }
}

/// Runs cases and collects the ones where the runtime and [`judge`] differ.
struct Rig<'a> {
    dev: &'a ID3D12Device,
    wrong: Vec<String>,
    cases: u32,
    refused: u32,
    /// Stand-in resources of the replays, and commands replayed.
    made: replay::Made,
    replayed: u32,
}

impl Rig<'_> {
    fn run(&mut self, name: &str, f: impl Fn(&Probe)) {
        let (_alloc, list) = fresh(self.dev);
        let probe = Probe { list: &list, cmds: RefCell::new(Vec::new()) };
        f(&probe);
        // SAFETY: our list.
        let closed = unsafe { list.Close() };
        let cmds = probe.cmds.into_inner();
        let verdict = cmds.iter().find_map(|c| judge(c).err());
        self.cases += 1;
        self.refused += u32::from(closed.is_err());
        if closed.is_ok() != verdict.is_none() {
            self.wrong.push(format!(
                "{name}: Close {}, judged {verdict:?}: {cmds:?}",
                closed.as_ref().map_or_else(|e| format!("failed ({:#010x})", e.code().0), |()| "passed".into())
            ));
        }
        // What names the command after a failed `Close` (`replay::alone`):
        // each command alone, on resources made from its description, gets
        // the answer the case got.
        let alone: Vec<Option<bool>> = cmds.iter().map(|c| replay::alone(self.dev, &mut self.made, c)).collect();
        if alone.iter().all(Option::is_some) {
            self.replayed += alone.len() as u32;
            if closed.is_ok() != alone.iter().all(|a| *a == Some(true)) {
                self.wrong.push(format!("{name}: Close {}, replayed alone {alone:?}: {cmds:?}", if closed.is_ok() { "passed" } else { "failed" }));
            }
        }
    }
}

#[test]
fn the_runtime_agrees_with_every_verdict() {
    // `VICTORY_GUARD_ORACLE_HARDWARE=1`: the first adapter instead of the software one.
    let Some(gpu) = WarpHarness::on(std::env::var_os("VICTORY_GUARD_ORACLE_HARDWARE").is_none()) else { return };
    let dev = &gpu.device;
    let bc7 = t2(dev, 256, 256, 9, 97, 0);
    let bc6 = t2(dev, 256, 256, 9, 94, 0);
    let bc3 = t2(dev, 256, 256, 9, 77, 0);
    let bc3b = t2(dev, 256, 256, 9, 77, 0);
    let bc1 = t2(dev, 256, 256, 9, 71, 0);
    let bc24 = t2(dev, 24, 24, 5, 77, 0);
    let bc24b = t2(dev, 24, 24, 5, 77, 0);
    let rgba32 = t2(dev, 64, 64, 7, 3, RT);
    let rgba16 = t2(dev, 64, 64, 1, 11, RT);
    let rgba8 = t2(dev, 256, 256, 1, 28, RT);
    let rgba8b = t2(dev, 128, 128, 1, 28, RT);
    let rgba8srgb = t2(dev, 256, 256, 1, 29, 0);
    let rgba8tl = t2(dev, 256, 256, 1, 27, RT);
    let rgba8ru = t2(dev, 256, 256, 1, 28, RT | UA);
    let layers = tex(dev, 64, 64, 3, 28, 0, 1, 4, 3);
    let bgra8 = t2(dev, 256, 256, 1, 87, 0);
    let r10 = t2(dev, 256, 256, 1, 24, 0);
    let r32f = t2(dev, 256, 256, 1, 41, RT);
    let r32u = t2(dev, 256, 256, 1, 42, RT);
    let r32tl = t2(dev, 256, 256, 1, 39, RT);
    let r8 = t2(dev, 256, 256, 1, 61, RT);
    let rgbe = t2(dev, 256, 256, 1, 67, 0);
    let d32 = t2(dev, 256, 256, 1, 40, DS);
    let d32b = t2(dev, 256, 256, 1, 40, DS);
    let d32tl = t2(dev, 256, 256, 1, 39, DS);
    let d32deny = t2(dev, 256, 256, 1, 40, DS | NO_SRV);
    let d24s8 = t2(dev, 256, 256, 1, 45, DS);
    let d24tl = t2(dev, 256, 256, 1, 44, DS);
    let d32s8tl = t2(dev, 256, 256, 1, 19, DS);
    let r16tl_ds = t2(dev, 256, 256, 1, 53, DS);
    let r16 = t2(dev, 256, 256, 1, 56, RT);
    let msaa = tex(dev, 256, 256, 1, 28, RT, 4, 1, 3);
    let msaab = tex(dev, 256, 256, 1, 28, RT, 4, 1, 3);
    let msaatl = tex(dev, 256, 256, 1, 27, RT, 4, 1, 3);
    let vol = tex(dev, 64, 64, 1, 28, 0, 1, 16, 4);
    let volb = tex(dev, 64, 64, 1, 28, 0, 1, 16, 4);
    let b1 = buf(dev, 1 << 20, 0);
    let b2 = buf(dev, 1 << 20, UA);
    let small = buf(dev, 65536, 0);
    let up = buf_in(dev, 65536, 0, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
    let back = buf_in(dev, 65536, 0, D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST);
    let shared = gpu.shared_buffer(65536).0;
    let (placed, placed2) = {
        let mut h: Option<ID3D12Heap> = None;
        let d = tex_desc(256, 256, 1, 28, RT, 1, 1, 3);
        let (mut a, mut b): (Option<ID3D12Resource>, Option<ID3D12Resource>) = (None, None);
        // SAFETY: a heap and two textures placed at its start.
        unsafe {
            dev.CreateHeap(
                &D3D12_HEAP_DESC { SizeInBytes: 4 << 20, Properties: heap(D3D12_HEAP_TYPE_DEFAULT), Alignment: 0, Flags: D3D12_HEAP_FLAG_NONE },
                &mut h,
            )
            .unwrap();
            dev.CreatePlacedResource(h.as_ref().unwrap(), 0, &d, D3D12_RESOURCE_STATE_COMMON, None, &mut a).unwrap();
            dev.CreatePlacedResource(h.as_ref().unwrap(), 0, &d, D3D12_RESOURCE_STATE_COMMON, None, &mut b).unwrap();
        }
        let (a, b) = (a.unwrap(), b.unwrap());
        mark_placed(&a);
        mark_placed(&b);
        (a, b)
    };

    let reserved = {
        let mut d = tex_desc(256, 256, 1, 28, RT, 1, 1, 3);
        d.Layout = D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE;
        let mut r: Option<ID3D12Resource> = None;
        // SAFETY: plain creation of a texture without memory.
        unsafe { dev.CreateReservedResource(&d, D3D12_RESOURCE_STATE_COMMON, None, &mut r) }.unwrap();
        let r = r.unwrap();
        mark_placed(&r);
        r
    };
    let mut rig = Rig { dev, wrong: Vec::new(), cases: 0, refused: 0, made: replay::Made::default(), replayed: 0 };
    let run = &mut rig;

    run.run("empty list", |_| {});
    run.run("valid copy bc7->bc7 mip0 whole", |l| l.CopyTextureRegion(&sub(&bc7, 0), 0, 0, 0, &sub(&bc7, 0), None));
    // --- cross-format
    run.run("bc7_typeless -> bc6h_typeless whole", |l| l.CopyTextureRegion(&sub(&bc6, 0), 0, 0, 0, &sub(&bc7, 0), None));
    run.run("bc3 -> bc7 whole", |l| l.CopyTextureRegion(&sub(&bc7, 0), 0, 0, 0, &sub(&bc3, 0), None));
    run.run("rgba32(64x64) -> bc3(256) no box", |l| l.CopyTextureRegion(&sub(&bc3, 0), 0, 0, 0, &sub(&rgba32, 0), None));
    run.run("rgba32(64x64) -> bc3(256) box 0..64 (src texels=blocks)", |l| l.CopyTextureRegion(&sub(&bc3, 0), 0, 0, 0, &sub(&rgba32, 0), Some(&bx(0, 0, 64, 64))));
    run.run("rgba32(64x64) -> bc3(256) box 0..256 (dst texel units)", |l| l.CopyTextureRegion(&sub(&bc3, 0), 0, 0, 0, &sub(&rgba32, 0), Some(&bx(0, 0, 256, 256))));
    run.run("rgba32(64x64) box 0..16 -> bc3 at dst 4,4 (aligned)", |l| l.CopyTextureRegion(&sub(&bc3, 0), 4, 4, 0, &sub(&rgba32, 0), Some(&bx(0, 0, 16, 16))));
    run.run("rgba32(64x64) box 0..16 -> bc3 at dst 1,1 (unaligned texel)", |l| l.CopyTextureRegion(&sub(&bc3, 0), 1, 1, 0, &sub(&rgba32, 0), Some(&bx(0, 0, 16, 16))));
    run.run("rgba32(64x64) box 0..64 -> bc3 at dst 128,128 (overflows dst)", |l| l.CopyTextureRegion(&sub(&bc3, 0), 128, 128, 0, &sub(&rgba32, 0), Some(&bx(0, 0, 64, 64))));
    run.run("rgba32 box 0..32 -> bc3 at dst 128,128 (fits exactly)", |l| l.CopyTextureRegion(&sub(&bc3, 0), 128, 128, 0, &sub(&rgba32, 0), Some(&bx(0, 0, 32, 32))));
    run.run("rgba32 mip6 (1x1) -> bc3 mip8 (1x1) no box", |l| l.CopyTextureRegion(&sub(&bc3, 8), 0, 0, 0, &sub(&rgba32, 6), None));
    run.run("rgba32 mip6 (1x1) -> bc3 mip7 (2x2) no box", |l| l.CopyTextureRegion(&sub(&bc3, 7), 0, 0, 0, &sub(&rgba32, 6), None));
    run.run("rgba32 mip5 (2x2) -> bc3 mip8 (1x1) no box (2 blocks into 1)", |l| l.CopyTextureRegion(&sub(&bc3, 8), 0, 0, 0, &sub(&rgba32, 5), None));
    run.run("rgba32 mip5 (2x2) -> bc3 mip6 (4x4) no box (2 blocks into 1)", |l| l.CopyTextureRegion(&sub(&bc3, 6), 0, 0, 0, &sub(&rgba32, 5), None));
    run.run("bc3 (256) -> rgba32 (64) no box", |l| l.CopyTextureRegion(&sub(&rgba32, 0), 0, 0, 0, &sub(&bc3, 0), None));
    run.run("bc3 box 0..64 texels -> rgba32", |l| l.CopyTextureRegion(&sub(&rgba32, 0), 0, 0, 0, &sub(&bc3, 0), Some(&bx(0, 0, 64, 64))));
    run.run("bc3 box 0..6 unaligned -> rgba32", |l| l.CopyTextureRegion(&sub(&rgba32, 0), 0, 0, 0, &sub(&bc3, 0), Some(&bx(0, 0, 6, 6))));
    run.run("bc3 box 0..256 -> rgba32 at dst 32,32 (overflows dst in blocks)", |l| l.CopyTextureRegion(&sub(&rgba32, 0), 32, 32, 0, &sub(&bc3, 0), Some(&bx(0, 0, 256, 256))));
    run.run("bc3 box 0..128 -> rgba32 at dst 32,32 (fits exactly)", |l| l.CopyTextureRegion(&sub(&rgba32, 0), 32, 32, 0, &sub(&bc3, 0), Some(&bx(0, 0, 128, 128))));
    run.run("bc3 box 0..64 -> rgba32 at dst 1,1 (raw corner needs no grid)", |l| l.CopyTextureRegion(&sub(&rgba32, 0), 1, 1, 0, &sub(&bc3, 0), Some(&bx(0, 0, 64, 64))));
    run.run("rgba16(64) -> bc1 no box", |l| l.CopyTextureRegion(&sub(&bc1, 0), 0, 0, 0, &sub(&rgba16, 0), None));
    run.run("rgba16(64) -> bc3 no box (64-bit into 128-bit block)", |l| l.CopyTextureRegion(&sub(&bc3, 0), 0, 0, 0, &sub(&rgba16, 0), None));
    run.run("rgba8 -> rgba8_srgb", |l| l.CopyTextureRegion(&sub(&rgba8srgb, 0), 0, 0, 0, &sub(&rgba8, 0), None));
    run.run("rgba8 -> bgra8", |l| l.CopyTextureRegion(&sub(&bgra8, 0), 0, 0, 0, &sub(&rgba8, 0), None));
    run.run("rgba8 -> r10g10b10a2", |l| l.CopyTextureRegion(&sub(&r10, 0), 0, 0, 0, &sub(&rgba8, 0), None));
    run.run("rgba8 -> r32f", |l| l.CopyTextureRegion(&sub(&r32f, 0), 0, 0, 0, &sub(&rgba8, 0), None));
    run.run("r32f -> d32 whole", |l| l.CopyTextureRegion(&sub(&d32, 0), 0, 0, 0, &sub(&r32f, 0), None));
    run.run("d32 -> r32f whole", |l| l.CopyTextureRegion(&sub(&r32f, 0), 0, 0, 0, &sub(&d32, 0), None));
    run.run("r32tl(DS) -> r32f whole", |l| l.CopyTextureRegion(&sub(&r32f, 0), 0, 0, 0, &sub(&d32tl, 0), None));
    run.run("r16tl(DS) -> r16 unorm whole", |l| l.CopyTextureRegion(&sub(&r16, 0), 0, 0, 0, &sub(&r16tl_ds, 0), None));
    run.run("d24s8 -> r24g8tl(DS) whole plane0", |l| l.CopyTextureRegion(&sub(&d24tl, 0), 0, 0, 0, &sub(&d24s8, 0), None));
    run.run("d24s8 plane0 -> rgba8 whole", |l| l.CopyTextureRegion(&sub(&rgba8, 0), 0, 0, 0, &sub(&d24s8, 0), None));
    run.run("d32s8tl plane0 -> r32f", |l| l.CopyTextureRegion(&sub(&r32f, 0), 0, 0, 0, &sub(&d32s8tl, 0), None));
    run.run("d24s8 plane0 -> r32f", |l| l.CopyTextureRegion(&sub(&r32f, 0), 0, 0, 0, &sub(&d24s8, 0), None));
    run.run("d24s8 plane1 -> r8", |l| l.CopyTextureRegion(&sub(&r8, 0), 0, 0, 0, &sub(&d24s8, 1), None));
    run.run("d24s8 plane1 -> r32f", |l| l.CopyTextureRegion(&sub(&r32f, 0), 0, 0, 0, &sub(&d24s8, 1), None));
    run.run("d24s8 plane0 -> d32s8tl plane0", |l| l.CopyTextureRegion(&sub(&d32s8tl, 0), 0, 0, 0, &sub(&d24s8, 0), None));
    run.run("r9g9b9e5 -> r32 uint", |l| l.CopyTextureRegion(&sub(&r32u, 0), 0, 0, 0, &sub(&rgbe, 0), None));
    run.run("r9g9b9e5 -> r32 float", |l| l.CopyTextureRegion(&sub(&r32f, 0), 0, 0, 0, &sub(&rgbe, 0), None));
    run.run("r9g9b9e5 -> r32 typeless", |l| l.CopyTextureRegion(&sub(&r32tl, 0), 0, 0, 0, &sub(&rgbe, 0), None));
    run.run("r32 uint -> r9g9b9e5", |l| l.CopyTextureRegion(&sub(&rgbe, 0), 0, 0, 0, &sub(&r32u, 0), None));
    run.run("r9g9b9e5 -> d32", |l| l.CopyTextureRegion(&sub(&d32, 0), 0, 0, 0, &sub(&rgbe, 0), None));
    run.run("r9g9b9e5 -> r32tl(DS)", |l| l.CopyTextureRegion(&sub(&d32tl, 0), 0, 0, 0, &sub(&rgbe, 0), None));
    run.run("r9g9b9e5 -> rgba8", |l| l.CopyTextureRegion(&sub(&rgba8, 0), 0, 0, 0, &sub(&rgbe, 0), None));
    // --- boxes, bounds, subresources (same format)
    run.run("box beyond source (0..300 on 256)", |l| l.CopyTextureRegion(&sub(&rgba8srgb, 0), 0, 0, 0, &sub(&rgba8, 0), Some(&bx(0, 0, 300, 300))));
    run.run("dst overflow (128 box at dst 200)", |l| l.CopyTextureRegion(&sub(&rgba8srgb, 0), 200, 200, 0, &sub(&rgba8, 0), Some(&bx(0, 0, 128, 128))));
    run.run("no box, src 256 into dst 128 (bigger than dst)", |l| l.CopyTextureRegion(&sub(&rgba8b, 0), 0, 0, 0, &sub(&rgba8, 0), None));
    run.run("empty box (left==right)", |l| l.CopyTextureRegion(&sub(&rgba8srgb, 0), 0, 0, 0, &sub(&rgba8, 0), Some(&bx(10, 10, 10, 20))));
    run.run("inverted box (right<left)", |l| l.CopyTextureRegion(&sub(&rgba8srgb, 0), 0, 0, 0, &sub(&rgba8, 0), Some(&bx(20, 10, 10, 20))));
    run.run("box back==front (depth 0)", |l| l.CopyTextureRegion(&sub(&rgba8srgb, 0), 0, 0, 0, &sub(&rgba8, 0), Some(&bxz(0, 0, 0, 16, 16, 0))));
    run.run("empty box beyond the source", |l| l.CopyTextureRegion(&sub(&rgba8srgb, 0), 0, 0, 0, &sub(&rgba8, 0), Some(&bx(900, 900, 900, 990))));
    run.run("empty box at a corner outside the destination", |l| l.CopyTextureRegion(&sub(&rgba8srgb, 0), 900, 900, 0, &sub(&rgba8, 0), Some(&bx(10, 10, 10, 20))));
    run.run("empty box, formats that do not copy", |l| l.CopyTextureRegion(&sub(&bc7, 0), 0, 0, 0, &sub(&bc3, 0), Some(&bx(8, 8, 8, 16))));
    run.run("empty box, subresource out of range", |l| l.CopyTextureRegion(&sub(&rgba8srgb, 0), 0, 0, 0, &sub(&rgba8, 3), Some(&bx(10, 10, 10, 20))));
    run.run("empty box, msaa into non-msaa", |l| l.CopyTextureRegion(&sub(&rgba8, 0), 0, 0, 0, &sub(&msaa, 0), Some(&bx(8, 8, 8, 16))));
    run.run("empty box, a footprint past its buffer", |l| l.CopyTextureRegion(&sub(&rgba8, 0), 0, 0, 0, &fp(&small, 0, 28, 256, 256, 1, 1024), Some(&bx(8, 8, 8, 16))));
    run.run("empty box off the block grid", |l| l.CopyTextureRegion(&sub(&bc3b, 0), 0, 0, 0, &sub(&bc3, 0), Some(&bx(6, 6, 6, 9))));
    run.run("box back=2 on a 2D texture", |l| l.CopyTextureRegion(&sub(&rgba8srgb, 0), 0, 0, 0, &sub(&rgba8, 0), Some(&bxz(0, 0, 0, 16, 16, 2))));
    run.run("dst z=1 on a 2D texture", |l| l.CopyTextureRegion(&sub(&rgba8srgb, 0), 0, 0, 1, &sub(&rgba8, 0), None));
    run.run("src subresource out of range", |l| l.CopyTextureRegion(&sub(&rgba8srgb, 0), 0, 0, 0, &sub(&rgba8, 3), None));
    run.run("dst subresource out of range", |l| l.CopyTextureRegion(&sub(&rgba8srgb, 5), 0, 0, 0, &sub(&rgba8, 0), None));
    run.run("same subresource onto itself, whole", |l| l.CopyTextureRegion(&sub(&rgba8, 0), 0, 0, 0, &sub(&rgba8, 0), None));
    run.run("same subresource, disjoint boxes", |l| l.CopyTextureRegion(&sub(&rgba8, 0), 128, 0, 0, &sub(&rgba8, 0), Some(&bx(0, 0, 64, 64))));
    run.run("same resource, different mips", |l| l.CopyTextureRegion(&sub(&bc7, 1), 0, 0, 0, &sub(&bc7, 0), Some(&bx(0, 0, 128, 128))));
    run.run("bc box unaligned 0..6 same format", |l| l.CopyTextureRegion(&sub(&bc3b, 0), 0, 0, 0, &sub(&bc3, 0), Some(&bx(0, 0, 6, 6))));
    run.run("bc box 2..10 (aligned size, unaligned edges)", |l| l.CopyTextureRegion(&sub(&bc3b, 0), 0, 0, 0, &sub(&bc3, 0), Some(&bx(2, 2, 10, 10))));
    run.run("bc dst x,y unaligned (2,2)", |l| l.CopyTextureRegion(&sub(&bc3b, 0), 2, 2, 0, &sub(&bc3, 0), Some(&bx(0, 0, 8, 8))));
    run.run("bc mip7 (2x2) box 0..2", |l| l.CopyTextureRegion(&sub(&bc3b, 7), 0, 0, 0, &sub(&bc3, 7), Some(&bx(0, 0, 2, 2))));
    run.run("bc mip7 (2x2) box 0..4 (block-rounded)", |l| l.CopyTextureRegion(&sub(&bc3b, 7), 0, 0, 0, &sub(&bc3, 7), Some(&bx(0, 0, 4, 4))));
    run.run("bc mip8 (1x1) box 0..4 (block-rounded)", |l| l.CopyTextureRegion(&sub(&bc3b, 8), 0, 0, 0, &sub(&bc3, 8), Some(&bx(0, 0, 4, 4))));
    run.run("bc mip8 (1x1) box 0..8 (beyond the block)", |l| l.CopyTextureRegion(&sub(&bc3b, 6), 0, 0, 0, &sub(&bc3, 8), Some(&bx(0, 0, 8, 8))));
    run.run("bc mip7 (2x2) -> mip8 (1x1) no box", |l| l.CopyTextureRegion(&sub(&bc3b, 8), 0, 0, 0, &sub(&bc3, 7), None));
    run.run("bc mip6 (4x4) -> mip7 (2x2) no box", |l| l.CopyTextureRegion(&sub(&bc3b, 7), 0, 0, 0, &sub(&bc3, 6), None));
    run.run("bc mip5 (8x8) -> mip6 (4x4) no box", |l| l.CopyTextureRegion(&sub(&bc3b, 6), 0, 0, 0, &sub(&bc3, 5), None));
    run.run("bc 24: mip2 (6x6) box 0..6", |l| l.CopyTextureRegion(&sub(&bc24b, 2), 0, 0, 0, &sub(&bc24, 2), Some(&bx(0, 0, 6, 6))));
    run.run("bc 24: mip2 (6x6) box 0..8", |l| l.CopyTextureRegion(&sub(&bc24b, 2), 0, 0, 0, &sub(&bc24, 2), Some(&bx(0, 0, 8, 8))));
    run.run("bc 24: mip2 (6x6) box 4..8", |l| l.CopyTextureRegion(&sub(&bc24b, 2), 4, 4, 0, &sub(&bc24, 2), Some(&bx(4, 4, 8, 8))));
    run.run("bc 24: mip2 (6x6) no box", |l| l.CopyTextureRegion(&sub(&bc24b, 2), 0, 0, 0, &sub(&bc24, 2), None));
    run.run("bc 24: mip2 (6x6) -> mip3 (3x3) no box", |l| l.CopyTextureRegion(&sub(&bc24b, 3), 0, 0, 0, &sub(&bc24, 2), None));
    run.run("bc 24: mip1 (12x12) -> mip2 (6x6, 8 padded) no box", |l| l.CopyTextureRegion(&sub(&bc24b, 2), 0, 0, 0, &sub(&bc24, 1), None));
    run.run("layers: last subresource", |l| l.CopyTextureRegion(&sub(&layers, 11), 0, 0, 0, &sub(&layers, 2), None));
    run.run("layers: one past the last", |l| l.CopyTextureRegion(&sub(&layers, 12), 0, 0, 0, &sub(&layers, 2), None));
    run.run("volume whole", |l| l.CopyTextureRegion(&sub(&volb, 0), 0, 0, 0, &sub(&vol, 0), None));
    run.run("volume box to the back", |l| l.CopyTextureRegion(&sub(&volb, 0), 0, 0, 8, &sub(&vol, 0), Some(&bxz(0, 0, 8, 64, 64, 16))));
    run.run("volume box past the back", |l| l.CopyTextureRegion(&sub(&volb, 0), 0, 0, 0, &sub(&vol, 0), Some(&bxz(0, 0, 8, 64, 64, 17))));
    run.run("volume z overflow", |l| l.CopyTextureRegion(&sub(&volb, 0), 0, 0, 9, &sub(&vol, 0), Some(&bxz(0, 0, 8, 64, 64, 16))));
    run.run("volume subresource 1", |l| l.CopyTextureRegion(&sub(&volb, 1), 0, 0, 0, &sub(&vol, 0), None));
    // --- depth / msaa
    run.run("d32 -> d32 whole", |l| l.CopyTextureRegion(&sub(&d32b, 0), 0, 0, 0, &sub(&d32, 0), None));
    run.run("d32 -> d32 with partial box", |l| l.CopyTextureRegion(&sub(&d32b, 0), 0, 0, 0, &sub(&d32, 0), Some(&bx(0, 0, 64, 64))));
    run.run("d32 -> d32 with full box", |l| l.CopyTextureRegion(&sub(&d32b, 0), 0, 0, 0, &sub(&d32, 0), Some(&bx(0, 0, 256, 256))));
    run.run("d32 -> d32 partial box at dst 64", |l| l.CopyTextureRegion(&sub(&d32b, 0), 64, 64, 0, &sub(&d32, 0), Some(&bx(64, 64, 128, 128))));
    run.run("r32f -> d32 partial box", |l| l.CopyTextureRegion(&sub(&d32, 0), 0, 0, 0, &sub(&r32f, 0), Some(&bx(0, 0, 64, 64))));
    run.run("d32 -> r32f partial box", |l| l.CopyTextureRegion(&sub(&r32f, 0), 0, 0, 0, &sub(&d32, 0), Some(&bx(0, 0, 64, 64))));
    run.run("r32tl(DS) -> r32tl(DS)... partial box", |l| l.CopyTextureRegion(&sub(&d32tl, 0), 0, 0, 0, &sub(&d32, 0), Some(&bx(0, 0, 64, 64))));
    run.run("d24s8 plane 1 (stencil) -> d24tl sub 1", |l| l.CopyTextureRegion(&sub(&d24tl, 1), 0, 0, 0, &sub(&d24s8, 1), None));
    run.run("d24s8 sub 2 (out of range w/ planes)", |l| l.CopyTextureRegion(&sub(&d24tl, 2), 0, 0, 0, &sub(&d24s8, 2), None));
    run.run("d24s8 plane 0 -> d24tl plane 1", |l| l.CopyTextureRegion(&sub(&d24tl, 1), 0, 0, 0, &sub(&d24s8, 0), None));
    run.run("msaa -> msaa whole", |l| l.CopyTextureRegion(&sub(&msaab, 0), 0, 0, 0, &sub(&msaa, 0), None));
    run.run("msaa -> msaa partial box", |l| l.CopyTextureRegion(&sub(&msaab, 0), 0, 0, 0, &sub(&msaa, 0), Some(&bx(0, 0, 64, 64))));
    run.run("msaa -> non-msaa copy", |l| l.CopyTextureRegion(&sub(&rgba8, 0), 0, 0, 0, &sub(&msaa, 0), None));
    run.run("non-msaa -> msaa copy", |l| l.CopyTextureRegion(&sub(&msaa, 0), 0, 0, 0, &sub(&rgba8, 0), None));
    // --- footprints
    run.run("buffer fp -> rgba8 valid", |l| l.CopyTextureRegion(&sub(&rgba8, 0), 0, 0, 0, &fp(&b1, 0, 28, 256, 256, 1, 1024), None));
    run.run("fp row pitch 1000 (< row bytes)", |l| l.CopyTextureRegion(&sub(&rgba8, 0), 0, 0, 0, &fp(&b1, 0, 28, 256, 256, 1, 1000), None));
    run.run("fp row pitch 1100 (>=row, not 256-aligned)", |l| l.CopyTextureRegion(&sub(&rgba8, 0), 0, 0, 0, &fp(&b1, 0, 28, 256, 256, 1, 1100), None));
    run.run("fp offset 100 (not 512-aligned)", |l| l.CopyTextureRegion(&sub(&rgba8, 0), 0, 0, 0, &fp(&b1, 100, 28, 256, 256, 1, 1024), None));
    run.run("fp runs past buffer end", |l| l.CopyTextureRegion(&sub(&rgba8, 0), 0, 0, 0, &fp(&small, 0, 28, 256, 256, 1, 1024), None));
    run.run("fp ends before the buffer's end (64 rows of 1024 less a pitch's rest)", |l| l.CopyTextureRegion(&sub(&rgba8, 0), 0, 0, 0, &fp(&small, 512, 28, 64, 64, 1, 1024), None));
    run.run("fp ends at the buffer's end", |l| l.CopyTextureRegion(&sub(&rgba8, 0), 0, 0, 0, &fp(&small, 768, 28, 64, 64, 1, 1024), None));
    run.run("fp ends one byte past the buffer's end", |l| l.CopyTextureRegion(&sub(&rgba8, 0), 0, 0, 0, &fp(&small, 769, 28, 64, 64, 1, 1024), None));
    run.run("fp format rgba8 into bc3 (mismatch)", |l| l.CopyTextureRegion(&sub(&bc3, 0), 0, 0, 0, &fp(&b1, 0, 28, 64, 64, 1, 256), None));
    run.run("fp format rgba32 into bc3 (castable)", |l| l.CopyTextureRegion(&sub(&bc3, 0), 0, 0, 0, &fp(&b1, 0, 2, 64, 64, 1, 1024), None));
    run.run("fp bc7 into bc3 (other BC family, same block)", |l| l.CopyTextureRegion(&sub(&bc3, 0), 0, 0, 0, &fp(&b1, 0, 98, 256, 256, 1, 1024), None));
    run.run("fp bc3 width 2 (not multiple of 4) into mip7", |l| l.CopyTextureRegion(&sub(&bc3, 7), 0, 0, 0, &fp(&b1, 0, 77, 2, 2, 1, 256), None));
    run.run("fp bc3 width 4 into mip7 (2x2)", |l| l.CopyTextureRegion(&sub(&bc3, 7), 0, 0, 0, &fp(&b1, 0, 77, 4, 4, 1, 256), None));
    run.run("fp bc3 width 6 into mip0", |l| l.CopyTextureRegion(&sub(&bc3, 0), 0, 0, 0, &fp(&b1, 0, 77, 6, 6, 1, 256), None));
    run.run("fp bc3 256 into mip1 (128): bigger than dst", |l| l.CopyTextureRegion(&sub(&bc3, 1), 0, 0, 0, &fp(&b1, 0, 77, 256, 256, 1, 1024), None));
    run.run("fp format 0 (UNKNOWN)", |l| l.CopyTextureRegion(&sub(&rgba8, 0), 0, 0, 0, &fp(&b1, 0, 0, 256, 256, 1, 1024), None));
    run.run("fp typeless rgba8 (27) into rgba8", |l| l.CopyTextureRegion(&sub(&rgba8, 0), 0, 0, 0, &fp(&b1, 0, 27, 256, 256, 1, 1024), None));
    run.run("fp srgb (29) into rgba8 unorm", |l| l.CopyTextureRegion(&sub(&rgba8, 0), 0, 0, 0, &fp(&b1, 0, 29, 256, 256, 1, 1024), None));
    run.run("fp d32 into d32 whole", |l| l.CopyTextureRegion(&sub(&d32, 0), 0, 0, 0, &fp(&b1, 0, 40, 256, 256, 1, 1024), None));
    run.run("fp r32f(41) into d32 whole", |l| l.CopyTextureRegion(&sub(&d32, 0), 0, 0, 0, &fp(&b1, 0, 41, 256, 256, 1, 1024), None));
    run.run("fp r32tl(39) into d32 whole", |l| l.CopyTextureRegion(&sub(&d32, 0), 0, 0, 0, &fp(&b1, 0, 39, 256, 256, 1, 1024), None));
    run.run("fp 64x64 r32f into d32 (partial)", |l| l.CopyTextureRegion(&sub(&d32, 0), 0, 0, 0, &fp(&b1, 0, 41, 64, 64, 1, 256), None));
    run.run("fp r24g8tl(44) into d24s8 plane0", |l| l.CopyTextureRegion(&sub(&d24s8, 0), 0, 0, 0, &fp(&b1, 0, 44, 256, 256, 1, 1024), None));
    run.run("fp r32tl(39) into d24s8 plane0", |l| l.CopyTextureRegion(&sub(&d24s8, 0), 0, 0, 0, &fp(&b1, 0, 39, 256, 256, 1, 1024), None));
    run.run("fp r8(61) into d24s8 plane1 (stencil)", |l| l.CopyTextureRegion(&sub(&d24s8, 1), 0, 0, 0, &fp(&b1, 0, 61, 256, 256, 1, 256), None));
    run.run("fp r8(61) into d24s8 plane0", |l| l.CopyTextureRegion(&sub(&d24s8, 0), 0, 0, 0, &fp(&b1, 0, 61, 256, 256, 1, 256), None));
    run.run("fp with a box inside it", |l| l.CopyTextureRegion(&sub(&rgba8, 0), 0, 0, 0, &fp(&b1, 0, 28, 64, 64, 1, 256), Some(&bx(0, 0, 32, 32))));
    run.run("fp with a box outside it", |l| l.CopyTextureRegion(&sub(&rgba8, 0), 0, 0, 0, &fp(&b1, 0, 28, 64, 64, 1, 256), Some(&bx(0, 0, 128, 128))));
    run.run("fp -> fp (buffer to buffer)", |l| l.CopyTextureRegion(&fp(&b2, 0, 28, 64, 64, 1, 256), 0, 0, 0, &fp(&b1, 0, 28, 64, 64, 1, 256), None));
    run.run("fp -> fp of another format", |l| l.CopyTextureRegion(&fp(&b2, 0, 41, 64, 64, 1, 256), 0, 0, 0, &fp(&b1, 0, 28, 64, 64, 1, 256), None));
    run.run("fp -> fp too small", |l| l.CopyTextureRegion(&fp(&b2, 0, 28, 32, 32, 1, 256), 0, 0, 0, &fp(&b1, 0, 28, 64, 64, 1, 256), None));
    run.run("fp -> fp in one buffer", |l| l.CopyTextureRegion(&fp(&b1, 65536, 28, 64, 64, 1, 256), 0, 0, 0, &fp(&b1, 0, 28, 64, 64, 1, 256), None));
    run.run("readback rgba8 -> fp valid", |l| l.CopyTextureRegion(&fp(&b1, 0, 28, 256, 256, 1, 1024), 0, 0, 0, &sub(&rgba8, 0), None));
    run.run("readback rgba8 box 16 -> fp 16x16", |l| l.CopyTextureRegion(&fp(&b1, 0, 28, 16, 16, 1, 256), 0, 0, 0, &sub(&rgba8, 0), Some(&bx(0, 0, 16, 16))));
    run.run("readback rgba8 box 16 -> fp 16x16 at 8,8 (overflow)", |l| l.CopyTextureRegion(&fp(&b1, 0, 28, 16, 16, 1, 256), 8, 8, 0, &sub(&rgba8, 0), Some(&bx(0, 0, 16, 16))));
    run.run("readback rgba8 whole -> fp 16x16 (too small)", |l| l.CopyTextureRegion(&fp(&b1, 0, 28, 16, 16, 1, 256), 0, 0, 0, &sub(&rgba8, 0), None));
    run.run("readback rgba8 -> fp of r32f format", |l| l.CopyTextureRegion(&fp(&b1, 0, 41, 256, 256, 1, 1024), 0, 0, 0, &sub(&rgba8, 0), None));
    run.run("readback d32 partial box -> fp", |l| l.CopyTextureRegion(&fp(&b1, 0, 41, 16, 16, 1, 256), 0, 0, 0, &sub(&d32, 0), Some(&bx(0, 0, 16, 16))));
    run.run("readback d32 whole -> fp d32", |l| l.CopyTextureRegion(&fp(&b1, 0, 40, 256, 256, 1, 1024), 0, 0, 0, &sub(&d32, 0), None));
    run.run("readback r16tl(DS) whole -> fp r16tl(53)", |l| l.CopyTextureRegion(&fp(&b1, 0, 53, 256, 256, 1, 512), 0, 0, 0, &sub(&r16tl_ds, 0), None));
    run.run("readback r16tl(DS) whole -> fp d16(55)", |l| l.CopyTextureRegion(&fp(&b1, 0, 55, 256, 256, 1, 512), 0, 0, 0, &sub(&r16tl_ds, 0), None));
    run.run("readback bc3 into bc7tl fp (bounce leg-1 shape)", |l| l.CopyTextureRegion(&fp(&b1, 0, 97, 256, 256, 1, 1024), 0, 0, 0, &sub(&bc3, 0), None));
    run.run("readback bc7tl into bc7tl fp (bounce leg 1, PR3043)", |l| l.CopyTextureRegion(&fp(&b1, 0, 97, 256, 256, 1, 1024), 0, 0, 0, &sub(&bc7, 0), None));
    run.run("fp bc6tl(94) into bc6tl tex (bounce leg 2, PR3043)", |l| l.CopyTextureRegion(&sub(&bc6, 0), 0, 0, 0, &fp(&b1, 0, 94, 256, 256, 1, 1024), None));
    run.run("fp dims 0x0", |l| l.CopyTextureRegion(&sub(&rgba8, 0), 0, 0, 0, &fp(&b1, 0, 28, 0, 0, 1, 256), None));
    run.run("fp depth 0", |l| l.CopyTextureRegion(&sub(&rgba8, 0), 0, 0, 0, &fp(&b1, 0, 28, 16, 16, 0, 256), None));
    run.run("fp rowpitch 0", |l| l.CopyTextureRegion(&sub(&rgba8, 0), 0, 0, 0, &fp(&b1, 0, 28, 16, 16, 1, 0), None));
    run.run("fp over a texture resource (not a buffer)", |l| l.CopyTextureRegion(&sub(&rgba8, 0), 0, 0, 0, &fp(&rgba8srgb, 0, 28, 16, 16, 1, 256), None));
    run.run("sub index location naming a buffer", |l| l.CopyTextureRegion(&sub(&rgba8, 0), 0, 0, 0, &sub(&b1, 0), None));
    run.run("x-copy d32s8tl -> fp format 20 (D32_S8X24) plane0", |l| l.CopyTextureRegion(&fp(&b1, 0, 20, 256, 256, 1, 2048), 0, 0, 0, &sub(&d32s8tl, 0), None));
    run.run("x-copy fp format 20 into d32s8tl plane0", |l| l.CopyTextureRegion(&sub(&d32s8tl, 0), 0, 0, 0, &fp(&b1, 0, 20, 256, 256, 1, 2048), None));
    run.run("x-copy fp format 19 into d32s8tl plane0", |l| l.CopyTextureRegion(&sub(&d32s8tl, 0), 0, 0, 0, &fp(&b1, 0, 19, 256, 256, 1, 2048), None));
    run.run("x-copy fp r32tl into d32s8tl plane0", |l| l.CopyTextureRegion(&sub(&d32s8tl, 0), 0, 0, 0, &fp(&b1, 0, 39, 256, 256, 1, 1024), None));
    run.run("x-copy fp console format 118", |l| l.CopyTextureRegion(&sub(&rgba8, 0), 0, 0, 0, &fp(&b1, 0, 118, 256, 256, 1, 1024), None));
    run.run("x-copy fp height 0", |l| l.CopyTextureRegion(&sub(&rgba8, 0), 0, 0, 0, &fp(&b1, 0, 28, 16, 0, 1, 256), None));
    run.run("x-copy fp at dst 250 (overflow)", |l| l.CopyTextureRegion(&sub(&rgba8, 0), 250, 250, 0, &fp(&b1, 0, 28, 16, 16, 1, 256), None));
    run.run("x-copy bc7 leg1 with box 0..6 into fp 8x8 (bounce w/ unaligned box)", |l| l.CopyTextureRegion(&fp(&b1, 0, 97, 8, 8, 1, 256), 0, 0, 0, &sub(&bc7, 0), Some(&bx(0, 0, 6, 6))));
    run.run("x-copy bounce leg2 fp 256 at dst x=8 (overflow)", |l| l.CopyTextureRegion(&sub(&bc6, 0), 8, 8, 0, &fp(&b1, 0, 94, 256, 256, 1, 1024), None));
    // --- buffers
    run.run("CopyBufferRegion valid", |l| l.CopyBufferRegion(&b1, 0, &b2, 0, 4096));
    run.run("CopyBufferRegion src out of bounds", |l| l.CopyBufferRegion(&b1, 0, &small, 65000, 4096));
    run.run("CopyBufferRegion dst out of bounds", |l| l.CopyBufferRegion(&small, 65000, &b1, 0, 4096));
    run.run("CopyBufferRegion to the last byte", |l| l.CopyBufferRegion(&small, 65536 - 4096, &b1, (1 << 20) - 4096, 4096));
    run.run("CopyBufferRegion zero bytes", |l| l.CopyBufferRegion(&b1, 0, &b2, 0, 0));
    run.run("CopyBufferRegion zero bytes at the end", |l| l.CopyBufferRegion(&small, 65536, &b2, 1 << 20, 0));
    run.run("CopyBufferRegion zero bytes past the end", |l| l.CopyBufferRegion(&small, 70000, &b2, 0, 0));
    run.run("CopyBufferRegion zero bytes on a texture", |l| l.CopyBufferRegion(&b1, 0, &rgba8, 0, 0));
    run.run("CopyBufferRegion huge offset", |l| l.CopyBufferRegion(&small, u64::MAX - 8, &b2, 0, 16));
    run.run("CopyBufferRegion same buffer overlapping", |l| l.CopyBufferRegion(&b1, 100, &b1, 0, 4096));
    run.run("CopyBufferRegion same buffer disjoint", |l| l.CopyBufferRegion(&b1, 8192, &b1, 0, 4096));
    run.run("CopyBufferRegion on a texture", |l| l.CopyBufferRegion(&b1, 0, &rgba8, 0, 16));
    run.run("CopyBufferRegion into a texture", |l| l.CopyBufferRegion(&rgba8, 0, &b1, 0, 16));
    // --- resolve
    run.run("Resolve valid msaa->rgba8", |l| l.ResolveSubresource(&rgba8, 0, &msaa, 0, 28));
    run.run("Resolve non-msaa source", |l| l.ResolveSubresource(&rgba8srgb, 0, &rgba8, 0, 28));
    run.run("Resolve msaa dest", |l| l.ResolveSubresource(&msaab, 0, &msaa, 0, 28));
    run.run("Resolve format mismatch (41)", |l| l.ResolveSubresource(&rgba8, 0, &msaa, 0, 41));
    run.run("Resolve format 0", |l| l.ResolveSubresource(&rgba8, 0, &msaa, 0, 0));
    run.run("Resolve format srgb(29) on unorm", |l| l.ResolveSubresource(&rgba8, 0, &msaa, 0, 29));
    run.run("Resolve format uint(30) on unorm", |l| l.ResolveSubresource(&rgba8, 0, &msaa, 0, 30));
    run.run("Resolve typeless textures in uint(30)", |l| l.ResolveSubresource(&rgba8tl, 0, &msaatl, 0, 30));
    run.run("Resolve typeless textures in srgb(29)", |l| l.ResolveSubresource(&rgba8tl, 0, &msaatl, 0, 29));
    run.run("Resolve srgb texture in unorm(28)", |l| l.ResolveSubresource(&rgba8srgb, 0, &msaa, 0, 28));
    run.run("Resolve typeless(27)", |l| l.ResolveSubresource(&rgba8, 0, &msaa, 0, 27));
    run.run("Resolve typeless textures in a typed format", |l| l.ResolveSubresource(&rgba8tl, 0, &msaatl, 0, 28));
    run.run("Resolve typeless textures in a typeless format", |l| l.ResolveSubresource(&rgba8tl, 0, &msaatl, 0, 27));
    run.run("Resolve typeless source into typed", |l| l.ResolveSubresource(&rgba8, 0, &msaatl, 0, 28));
    run.run("Resolve different sizes (256 -> 128)", |l| l.ResolveSubresource(&rgba8b, 0, &msaa, 0, 28));
    run.run("Resolve dst sub out of range", |l| l.ResolveSubresource(&rgba8, 4, &msaa, 0, 28));
    run.run("Resolve src sub out of range", |l| l.ResolveSubresource(&rgba8, 0, &msaa, 4, 28));
    run.run("Resolve into r10 (different family)", |l| l.ResolveSubresource(&r10, 0, &msaa, 0, 28));
    run.run("Resolve into a buffer", |l| l.ResolveSubresource(&b1, 0, &msaa, 0, 28));
    run.run("ResolveSubresourceRegion valid rect", |l| l.ResolveSubresourceRegion(&rgba8b, 0, 0, 0, &msaa, 0, Some([0, 0, 128, 128]), 28));
    run.run("ResolveSubresourceRegion rect beyond dst", |l| l.ResolveSubresourceRegion(&rgba8b, 0, 0, 0, &msaa, 0, Some([0, 0, 256, 256]), 28));
    run.run("ResolveSubresourceRegion empty rect", |l| l.ResolveSubresourceRegion(&rgba8b, 0, 0, 0, &msaa, 0, Some([0, 0, 0, 0]), 28));
    run.run("ResolveSubresourceRegion non-msaa src", |l| l.ResolveSubresourceRegion(&rgba8b, 0, 0, 0, &rgba8, 0, Some([0, 0, 128, 128]), 28));
    run.run("ResolveSubresourceRegion typeless format", |l| l.ResolveSubresourceRegion(&rgba8b, 0, 0, 0, &msaa, 0, Some([0, 0, 128, 128]), 27));
    run.run("ResolveSubresourceRegion rect from the source's far corner", |l| l.ResolveSubresourceRegion(&rgba8b, 0, 0, 0, &msaa, 0, Some([128, 128, 256, 256]), 28));
    run.run("ResolveSubresourceRegion rect beyond the source", |l| l.ResolveSubresourceRegion(&rgba8b, 0, 0, 0, &msaa, 0, Some([200, 200, 300, 300]), 28));
    run.run("ResolveSubresourceRegion at a corner that overflows", |l| l.ResolveSubresourceRegion(&rgba8b, 0, 64, 64, &msaa, 0, Some([0, 0, 128, 128]), 28));
    run.run("ResolveSubresourceRegion at a corner that fits", |l| l.ResolveSubresourceRegion(&rgba8b, 0, 64, 64, &msaa, 0, Some([0, 0, 64, 64]), 28));
    run.run("ResolveSubresourceRegion negative rect", |l| l.ResolveSubresourceRegion(&rgba8b, 0, 0, 0, &msaa, 0, Some([-8, -8, 64, 64]), 28));
    run.run("ResolveSubresourceRegion inverted rect", |l| l.ResolveSubresourceRegion(&rgba8b, 0, 0, 0, &msaa, 0, Some([64, 64, 32, 32]), 28));
    run.run("ResolveSubresourceRegion no rect, same size", |l| l.ResolveSubresourceRegion(&rgba8, 0, 0, 0, &msaa, 0, None, 28));
    run.run("ResolveSubresourceRegion no rect, smaller destination", |l| l.ResolveSubresourceRegion(&rgba8b, 0, 0, 0, &msaa, 0, None, 28));
    // --- barriers
    run.run("transition valid", |l| l.ResourceBarrier(&[tr(&rgba8, u32::MAX, 0, 0x400)]));
    run.run("transition before==after", |l| l.ResourceBarrier(&[tr(&rgba8, u32::MAX, 0x400, 0x400)]));
    run.run("transition common to common", |l| l.ResourceBarrier(&[tr(&rgba8, u32::MAX, 0, 0)]));
    run.run("transition subresource out of range", |l| l.ResourceBarrier(&[tr(&rgba8, 7, 0, 0x400)]));
    run.run("transition to RT on non-RT texture", |l| l.ResourceBarrier(&[tr(&bc3, u32::MAX, 0, 0x4)]));
    run.run("transition from RT on non-RT texture", |l| l.ResourceBarrier(&[tr(&bc3, u32::MAX, 0x4, 0x400)]));
    run.run("transition from a state mix", |l| l.ResourceBarrier(&[tr(&rgba8, u32::MAX, 0xC00, 0x80)]));
    run.run("transition from buffer-only bits on a texture", |l| l.ResourceBarrier(&[tr(&rgba8, u32::MAX, 0xAC3, 0x80)]));
    run.run("transition to DEPTH_WRITE on non-DS", |l| l.ResourceBarrier(&[tr(&rgba8, u32::MAX, 0, 0x10)]));
    run.run("transition to UAV on non-UAV", |l| l.ResourceBarrier(&[tr(&rgba8, u32::MAX, 0, 0x8)]));
    run.run("transition to COPY_DEST|COPY_SOURCE", |l| l.ResourceBarrier(&[tr(&rgba8, u32::MAX, 0, 0xC00)]));
    run.run("transition to DEPTH_WRITE|DEPTH_READ", |l| l.ResourceBarrier(&[tr(&d32, u32::MAX, 0, 0x30)]));
    run.run("transition DEPTH_WRITE|PIXEL_SHADER_RESOURCE", |l| l.ResourceBarrier(&[tr(&d32, u32::MAX, 0, 0x90)]));
    run.run("transition RT|UAV", |l| l.ResourceBarrier(&[tr(&rgba8, u32::MAX, 0, 0xC)]));
    run.run("transition RT|UAV with both flags", |l| l.ResourceBarrier(&[tr(&rgba8ru, u32::MAX, 0, 0xC)]));
    run.run("transition RT|PIXEL_SHADER_RESOURCE", |l| l.ResourceBarrier(&[tr(&rgba8, u32::MAX, 0, 0x84)]));
    run.run("transition wrong 'before' (untracked)", |l| {
        l.ResourceBarrier(&[tr(&rgba8, u32::MAX, 0, 0x400)]);
        l.ResourceBarrier(&[tr(&rgba8, u32::MAX, 0x800, 0x4)]);
    });
    run.run("same resource twice in one call", |l| l.ResourceBarrier(&[tr(&rgba8, u32::MAX, 0, 0x400), tr(&rgba8, u32::MAX, 0x400, 0x800)]));
    run.run("zero barriers", |l| l.ResourceBarrier(&[]));
    run.run("uav barrier null", |l| l.ResourceBarrier(&[uav(None)]));
    run.run("uav barrier on non-UAV resource", |l| l.ResourceBarrier(&[uav(Some(&rgba8))]));
    run.run("uav barrier on a UAV texture", |l| l.ResourceBarrier(&[uav(Some(&rgba8ru))]));
    run.run("uav barrier on a UAV buffer", |l| l.ResourceBarrier(&[uav(Some(&b2))]));
    run.run("uav barrier on a non-UAV buffer", |l| l.ResourceBarrier(&[uav(Some(&b1))]));
    run.run("uav barrier with BEGIN_ONLY", |l| l.ResourceBarrier(&[flagged(uav(None), 1)]));
    run.run("aliasing barrier with BEGIN_ONLY", |l| l.ResourceBarrier(&[flagged(al(None, None), 1)]));
    run.run("aliasing barrier null/null", |l| l.ResourceBarrier(&[al(None, None)]));
    run.run("barrier type 7 (garbage)", |l| {
        let mut b = tr(&rgba8, u32::MAX, 0, 0x400);
        b.Type = D3D12_RESOURCE_BARRIER_TYPE(7);
        l.ResourceBarrier(&[b])
    });
    run.run("barrier BEGIN_ONLY without END", |l| l.ResourceBarrier(&[flagged(tr(&rgba8, u32::MAX, 0, 0x400), 1)]));
    run.run("barrier END_ONLY without BEGIN", |l| l.ResourceBarrier(&[flagged(tr(&rgba8, u32::MAX, 0, 0x400), 2)]));
    run.run("barrier BEGIN_ONLY|END_ONLY", |l| l.ResourceBarrier(&[flagged(tr(&rgba8, u32::MAX, 0, 0x400), 3)]));
    run.run("barrier flags garbage 0x8", |l| l.ResourceBarrier(&[flagged(tr(&rgba8, u32::MAX, 0, 0x400), 8)]));
    run.run("barrier flags garbage 0x4", |l| l.ResourceBarrier(&[flagged(tr(&rgba8, u32::MAX, 0, 0x400), 4)]));
    run.run("transition buffer to RT", |l| l.ResourceBarrier(&[tr(&b1, u32::MAX, 0, 0x4)]));
    run.run("aliasing null -> placed", |l| l.ResourceBarrier(&[al(None, Some(&placed))]));
    run.run("aliasing placed -> placed2", |l| l.ResourceBarrier(&[al(Some(&placed), Some(&placed2))]));
    run.run("aliasing placed -> null", |l| l.ResourceBarrier(&[al(Some(&placed), None)]));
    run.run("aliasing null -> reserved", |l| l.ResourceBarrier(&[al(None, Some(&reserved))]));
    run.run("aliasing reserved -> placed", |l| l.ResourceBarrier(&[al(Some(&reserved), Some(&placed))]));
    run.run("aliasing null -> committed", |l| l.ResourceBarrier(&[al(None, Some(&rgba8))]));
    run.run("aliasing committed -> null", |l| l.ResourceBarrier(&[al(Some(&rgba8), None)]));
    run.run("aliasing committed -> committed", |l| l.ResourceBarrier(&[al(Some(&rgba8), Some(&rgba8b))]));
    run.run("aliasing placed -> committed", |l| l.ResourceBarrier(&[al(Some(&placed), Some(&rgba8))]));
    run.run("aliasing committed buffer -> null", |l| l.ResourceBarrier(&[al(Some(&b1), None)]));
    // Every single state bit, on a texture and a buffer that allow all they can.
    for bit in 0..32 {
        let state = 1i32 << bit;
        run.run(&format!("state bit {state:#x} on a render target with unordered access"), |l| l.ResourceBarrier(&[tr(&rgba8ru, u32::MAX, 0, state)]));
        run.run(&format!("state bit {state:#x} on a depth texture"), |l| l.ResourceBarrier(&[tr(&d32, u32::MAX, 0, state)]));
        run.run(&format!("state bit {state:#x} on a buffer with unordered access"), |l| l.ResourceBarrier(&[tr(&b2, u32::MAX, 0, state)]));
        run.run(&format!("state bit {state:#x} on a plain buffer"), |l| l.ResourceBarrier(&[tr(&b1, u32::MAX, 0, state)]));
        run.run(&format!("state bit {state:#x} on a plain texture"), |l| l.ResourceBarrier(&[tr(&bc3, u32::MAX, 0, state)]));
    }
    for (name, state) in [
        ("PSR|NPSR|COPY_SOURCE", 0x8C0),
        ("COPY_DEST|PSR", 0x480),
        ("UAV|PSR", 0x88),
        ("RESOLVE_SOURCE|PSR", 0x2080),
        ("RESOLVE_DEST|COPY_DEST", 0x1400),
        ("RESOLVE_DEST|PSR", 0x1080),
        ("every read state", 0x0100_28C0),
        ("generic read (buffer bits)", 0xAC3),
        ("generic read and RESOLVE_SOURCE", 0x2AC3),
        ("generic read less COPY_SOURCE", 0x2C3),
        ("generic read and COPY_DEST", 0xEC3),
        ("0x800000 and PSR", 0x80_0080),
        ("0x800000 and COPY_DEST", 0x80_0400),
        ("console bit 25", 0x0200_0000),
    ] {
        run.run(&format!("x-transition rgba8(RT|UA) to {name}"), |l| l.ResourceBarrier(&[tr(&rgba8ru, u32::MAX, 0, state)]));
    }
    for (name, state) in [
        ("generic read", 0xAC3),
        ("generic read with predication", 0x20_0AC3),
        ("UAV|NPSR", 0x48),
        ("COPY_DEST|COPY_SOURCE", 0xC00),
        ("STREAM_OUT|NPSR", 0x140),
        ("vertex|index", 0x3),
    ] {
        run.run(&format!("x-transition buffer(UA) to {name}"), |l| l.ResourceBarrier(&[tr(&b2, u32::MAX, 0, state)]));
    }
    run.run("x-transition rgba8(RT) to PSR|DEPTH_READ on non-DS 0xA0", |l| l.ResourceBarrier(&[tr(&rgba8, u32::MAX, 0, 0xA0)]));
    run.run("x-transition d32 to DEPTH_READ|PSR|NPSR 0xE0", |l| l.ResourceBarrier(&[tr(&d32, u32::MAX, 0, 0xE0)]));
    run.run("x-transition d32 to COPY_SOURCE|DEPTH_READ 0x820", |l| l.ResourceBarrier(&[tr(&d32, u32::MAX, 0, 0x820)]));
    run.run("x-transition d32 (no shader resource) to PSR", |l| l.ResourceBarrier(&[tr(&d32deny, u32::MAX, 0, 0x80)]));
    run.run("x-transition d32 (no shader resource) to NPSR|DEPTH_READ", |l| l.ResourceBarrier(&[tr(&d32deny, u32::MAX, 0, 0x60)]));
    run.run("x-transition d32 (no shader resource) to DEPTH_READ", |l| l.ResourceBarrier(&[tr(&d32deny, u32::MAX, 0, 0x20)]));
    run.run("x-transition d32 (no shader resource) to COPY_SOURCE", |l| l.ResourceBarrier(&[tr(&d32deny, u32::MAX, 0, 0x800)]));
    run.run("x-transition msaa to RESOLVE_SOURCE", |l| l.ResourceBarrier(&[tr(&msaa, u32::MAX, 0, 0x2000)]));
    run.run("x-transition buffer(no UAV) to UAV", |l| l.ResourceBarrier(&[tr(&b1, u32::MAX, 0, 0x8)]));
    run.run("x-transition buffer to COPY_DEST then same again (dup in two calls)", |l| {
        l.ResourceBarrier(&[tr(&b1, u32::MAX, 0, 0x400)]);
        l.ResourceBarrier(&[tr(&b1, u32::MAX, 0, 0x400)]);
    });
    run.run("x-transition buffer subresource 0", |l| l.ResourceBarrier(&[tr(&b1, 0, 0, 0x400)]));
    run.run("x-transition buffer subresource 1", |l| l.ResourceBarrier(&[tr(&b1, 1, 0, 0x400)]));
    run.run("x-transition d24s8 plane 1", |l| l.ResourceBarrier(&[tr(&d24s8, 1, 0, 0x20)]));
    run.run("x-transition d24s8 subresource 2", |l| l.ResourceBarrier(&[tr(&d24s8, 2, 0, 0x20)]));
    run.run("x-transition upload buffer to COPY_SOURCE", |l| l.ResourceBarrier(&[tr(&up, u32::MAX, 0xAC3, 0x800)]));
    run.run("x-transition upload buffer to PSR", |l| l.ResourceBarrier(&[tr(&up, u32::MAX, 0xAC3, 0x80)]));
    run.run("x-transition upload buffer to common", |l| l.ResourceBarrier(&[tr(&up, u32::MAX, 0xAC3, 0)]));
    run.run("x-transition upload buffer back to generic read", |l| l.ResourceBarrier(&[tr(&up, u32::MAX, 0x800, 0xAC3)]));
    run.run("x-transition upload buffer to RESOLVE_SOURCE", |l| l.ResourceBarrier(&[tr(&up, u32::MAX, 0xAC3, 0x2000)]));
    run.run("x-transition read-back buffer to common", |l| l.ResourceBarrier(&[tr(&back, u32::MAX, 0x400, 0)]));
    run.run("x-transition read-back buffer to COPY_DEST", |l| l.ResourceBarrier(&[tr(&back, u32::MAX, 0, 0x400)]));
    run.run("x-transition write-back buffer to COPY_DEST", |l| l.ResourceBarrier(&[tr(&shared, u32::MAX, 0, 0x400)]));
    run.run("x-transition write-back buffer to UAV", |l| l.ResourceBarrier(&[tr(&shared, u32::MAX, 0, 0x8)]));
    run.run("x-transition read-back buffer to PSR", |l| l.ResourceBarrier(&[tr(&back, u32::MAX, 0x400, 0x80)]));
    run.run("x-transition read-back buffer to generic read", |l| l.ResourceBarrier(&[tr(&back, u32::MAX, 0x400, 0xAC3)]));
    run.run("x-transition read-back buffer to RESOLVE_SOURCE", |l| l.ResourceBarrier(&[tr(&back, u32::MAX, 0x400, 0x2000)]));
    run.run("x-transition read-back buffer to vertex buffer", |l| l.ResourceBarrier(&[tr(&back, u32::MAX, 0x400, 0x1)]));
    run.run("x-transition read-back buffer to RESOLVE_DEST", |l| l.ResourceBarrier(&[tr(&back, u32::MAX, 0x400, 0x1000)]));
    run.run("x-transition upload buffer to RESOLVE_DEST", |l| l.ResourceBarrier(&[tr(&up, u32::MAX, 0xAC3, 0x1000)]));
    run.run("x-transition upload buffer to STREAM_OUT", |l| l.ResourceBarrier(&[tr(&up, u32::MAX, 0xAC3, 0x100)]));
    run.run("x-transition upload buffer to 0x800000", |l| l.ResourceBarrier(&[tr(&up, u32::MAX, 0xAC3, 0x80_0000)]));
    run.run("x-transition buffer(UA) to 0x800000 and PSR", |l| l.ResourceBarrier(&[tr(&b2, u32::MAX, 0, 0x80_0080)]));
    run.run("x-transition buffer(UA) to shading rate and PSR", |l| l.ResourceBarrier(&[tr(&b2, u32::MAX, 0, 0x100_0080)]));
    run.run("x-transition buffer(UA) to RESOLVE_DEST and PSR", |l| l.ResourceBarrier(&[tr(&b2, u32::MAX, 0, 0x1080)]));
    run.run("Resolve typeless textures in snorm(31)", |l| l.ResolveSubresource(&rgba8tl, 0, &msaatl, 0, 31));
    run.run("x-transition upload buffer to COPY_DEST", |l| l.ResourceBarrier(&[tr(&up, u32::MAX, 0xAC3, 0x400)]));
    run.run("x-transition read-back buffer to COPY_SOURCE", |l| l.ResourceBarrier(&[tr(&back, u32::MAX, 0x400, 0x800)]));

    assert!(rig.wrong.is_empty(), "{} of {} cases judged wrongly:\n{}", rig.wrong.len(), rig.cases, rig.wrong.join("\n"));
    println!("{} cases, {} refused by Close, {} commands replayed alone", rig.cases, rig.refused, rig.replayed);
    assert!(rig.replayed > rig.cases * 9 / 10, "{} of {} replayed", rig.replayed, rig.cases);
    // The measurement itself: enough cases, and both answers among them.
    assert!(rig.cases > 300 && rig.refused > 100 && rig.refused < rig.cases - 100, "{} cases, {} refused", rig.cases, rig.refused);
}

fn texture(format: u32, size: u64, mips: u16, flags: u16) -> Res {
    Res { width: size, height: size as u32, format, depth: 1, mips, flags, dim: 3, samples: 1, heap: 0, placed: false }
}

/// The copy of upstream #2914 that PR #3043 left failing, without a GPU: a
/// 64x64 `R32G32B32A32` texture copied into a 256x256 `BC3` one with the box
/// given in the destination's texels.
#[test]
fn a_box_in_destination_texels_is_refused() {
    let (bc3, raw) = (texture(76, 256, 9, 0), texture(1, 64, 7, 1));
    let copy = |src_box| Cmd::CopyTexture { dst: bc3, dst_at: Loc::Sub(0), at: [0; 3], src: raw, src_at: Loc::Sub(0), src_box };
    assert_eq!(judge(&copy(Some([0, 0, 0, 256, 256, 1]))), Err(Why::BoxOutside));
    assert_eq!(judge(&copy(Some([0, 0, 0, 64, 64, 1]))), Ok(()));
    assert_eq!(judge(&copy(None)), Ok(()));
}

#[test]
fn a_small_compressed_mip_copies_in_whole_blocks() {
    let bc3 = texture(77, 256, 9, 0);
    let copy = |sub, src_box| Cmd::CopyTexture { dst: bc3, dst_at: Loc::Sub(sub), at: [0; 3], src: bc3, src_at: Loc::Sub(sub), src_box };
    // Mip 7 is 2x2 texels: one block.
    assert_eq!(judge(&copy(7, Some([0, 0, 0, 2, 2, 1]))), Err(Why::BlockGrid));
    assert_eq!(judge(&copy(7, Some([0, 0, 0, 4, 4, 1]))), Ok(()));
    assert_eq!(judge(&copy(8, Some([0, 0, 0, 4, 4, 1]))), Ok(()));
    assert_eq!(judge(&copy(8, Some([0, 0, 0, 8, 8, 1]))), Err(Why::BoxOutside));
    assert_eq!(judge(&copy(9, None)), Err(Why::Subresource));
}

#[test]
fn states_d3d12_refuses_are_named() {
    let (target, plain) = (texture(28, 256, 1, 1), texture(77, 256, 9, 0));
    let to = |res, before, after| judge(&Cmd::Transition { res, sub: u32::MAX, before, after, flags: 0 });
    assert_eq!(to(target, 0, 0x400), Ok(()));
    assert_eq!(to(target, 0x400, 0x400), Err(Why::SameState));
    assert_eq!(to(plain, 0, 0x4), Err(Why::State));
    assert_eq!(to(target, 0, 0x480), Err(Why::StateMix));
    assert_eq!(to(target, 0, 0x8C0), Ok(()));
    assert_eq!(to(target, 0, 0x1), Err(Why::State));
    assert_eq!(to(target, 0, 0x4000), Err(Why::State));
    assert_eq!(judge(&Cmd::Transition { res: target, sub: 1, before: 0, after: 0x80, flags: 0 }), Err(Why::Subresource));
    assert_eq!(judge(&Cmd::Uav { res: Some(target), flags: 0 }), Err(Why::NotUnordered));
    assert_eq!(judge(&Cmd::Uav { res: None, flags: 0 }), Ok(()));
    assert_eq!(judge(&Cmd::Aliasing { before: None, after: Some(target), flags: 0 }), Err(Why::Committed));
    assert_eq!(judge(&Cmd::Aliasing { before: None, after: Some(Res { placed: true, ..target }), flags: 0 }), Ok(()));
}

#[test]
fn buffer_ranges_end_inside_their_buffers() {
    let buffer = |width| Res { width, height: 1, depth: 1, mips: 1, dim: 1, samples: 1, ..Res::default() };
    let copy = |at, from, len| judge(&Cmd::CopyBuffer { dst: buffer(4096), at, src: buffer(65536), from, len });
    assert_eq!(copy(0, 0, 4096), Ok(()));
    assert_eq!(copy(1, 0, 4096), Err(Why::BufferEnd));
    assert_eq!(copy(0, 65536 - 4095, 4096), Err(Why::BufferEnd));
    assert_eq!(copy(u64::MAX, 0, 2), Err(Why::BufferEnd));
    assert_eq!(judge(&Cmd::CopyBuffer { dst: texture(28, 64, 1, 0), at: 0, src: buffer(64), from: 0, len: 4 }), Err(Why::Kind));
}

/// The recorders leave refused commands out: the list still closes.
#[test]
fn a_refused_command_is_not_recorded() {
    let Some(gpu) = WarpHarness::new() else { return };
    let dev = &gpu.device;
    let (bc3, bc7) = (t2(dev, 256, 256, 9, 77, 0), t2(dev, 256, 256, 9, 97, 0));
    let (rgba8, msaa) = (t2(dev, 256, 256, 1, 28, RT), tex(dev, 128, 128, 1, 28, RT, 4, 1, 3));
    let (big, small) = (buf(dev, 1 << 20, 0), buf(dev, 4096, 0));
    let (_alloc, list) = fresh(dev);
    let before = refused();
    // SAFETY: an open list and live resources.
    unsafe {
        assert!(!copy_texture(&list, &sub(&bc7, 0), 0, 0, 0, &sub(&bc3, 0), None));
        assert!(copy_texture(&list, &sub(&bc3, 1), 0, 0, 0, &sub(&bc3, 0), Some(&bx(0, 0, 128, 128))));
        assert!(!copy_buffer(&list, &small, 4000, &big, 0, 4096));
        assert!(copy_buffer(&list, &small, 0, &big, 0, 4096));
        assert!(!resolve(&list, &rgba8, 0, &msaa, 0, DXGI_FORMAT(28)));
        let list1: ID3D12GraphicsCommandList1 = list.cast().unwrap();
        let rect = RECT { left: 0, top: 0, right: 128, bottom: 128 };
        assert!(resolve_region(&list1, &rgba8, 0, 0, 0, &msaa, 0, Some(&rect), DXGI_FORMAT(28)));
        assert!(!resolve_region(&list1, &rgba8, 0, 200, 0, &msaa, 0, Some(&rect), DXGI_FORMAT(28)));
        // One good barrier between two bad ones: only it is recorded.
        barriers(&list, &[tr(&rgba8, u32::MAX, 0x80, 0x80), tr(&rgba8, u32::MAX, 0, 0x400), al(None, Some(&rgba8))]);
        list.Close().expect("only what D3D12 takes was recorded");
    }
    assert_eq!(refused() - before, 6);
}

/// The copy path's repairs (`crate::resource::copy_box_repaired`), from the
/// measured cases: without a GPU, what each box becomes.
#[test]
fn boxes_d3d12_refuses_are_repaired_or_left() {
    use crate::resource::{BoxRepair, copy_box_repaired};
    let whole = |n: u64| (n, n, 1);
    let b = |r: u32| [0, 0, 0, r, r, 1];
    // A 2x2 and a 6x6 mip of a compressed texture: whole blocks.
    assert_eq!(copy_box_repaired(77, 77, whole(2), b(2), (0, 0, 0), whole(2)), Some((b(4), BoxRepair::Rounded)));
    assert_eq!(copy_box_repaired(77, 77, whole(6), b(6), (0, 0, 0), whole(6)), Some((b(8), BoxRepair::Rounded)));
    assert_eq!(copy_box_repaired(77, 77, whole(256), b(6), (0, 0, 0), whole(256)), Some((b(8), BoxRepair::Rounded)));
    assert_eq!(copy_box_repaired(97, 1, whole(256), b(6), (0, 0, 0), whole(64)), Some((b(8), BoxRepair::Rounded)));
    // A near edge off the grid is no block's start: left alone (and refused).
    assert_eq!(copy_box_repaired(77, 77, whole(256), [2, 2, 0, 10, 10, 1], (0, 0, 0), whole(256)), None);
    // Upstream #2914's second case: R32G32B32A32 into BC3, the box in the
    // destination's texels. Outside a 64x64 source...
    assert_eq!(copy_box_repaired(1, 76, whole(64), b(256), (0, 0, 0), whole(256)), Some((b(64), BoxRepair::Blocks)));
    // ...or inside a 256x256 one, and four times the 128x128 destination.
    assert_eq!(copy_box_repaired(1, 76, whole(256), b(128), (0, 0, 0), whole(128)), Some((b(32), BoxRepair::Blocks)));
    assert_eq!(
        copy_box_repaired(1, 76, whole(256), [64, 64, 0, 128, 128, 1], (64, 64, 0), whole(128)),
        Some(([16, 16, 0, 32, 32, 1], BoxRepair::Blocks))
    );
    // A quarter that still does not fit, and a box that was legal: as asked.
    assert_eq!(copy_box_repaired(1, 76, whole(256), b(1024), (0, 0, 0), whole(128)), None);
    assert_eq!(copy_box_repaired(1, 76, whole(64), b(64), (0, 0, 0), whole(256)), None);
    assert_eq!(copy_box_repaired(28, 28, whole(256), b(300), (0, 0, 0), whole(256)), None);
}

/// And with one: each box the title could have asked fails `Close`, the
/// repaired one passes. (Recorded unjudged, on the software adapter.)
#[test]
fn repaired_boxes_pass_close() {
    use crate::resource::{PlacedFootprint, copy_box_repaired, read_back_repaired};
    let Some(gpu) = WarpHarness::new() else { return };
    let dev = &gpu.device;
    let (bc3, bc3b, bc24, bc24b) = (t2(dev, 256, 256, 9, 77, 0), t2(dev, 256, 256, 9, 77, 0), t2(dev, 24, 24, 5, 77, 0), t2(dev, 24, 24, 5, 77, 0));
    let (raw64, raw256, bc128) = (t2(dev, 64, 64, 1, 2, RT), t2(dev, 256, 256, 1, 2, RT), t2(dev, 128, 128, 1, 77, 0));
    let (rgba8, d24s8, d32) = (t2(dev, 256, 256, 1, 28, RT), t2(dev, 256, 256, 1, 45, DS), t2(dev, 256, 256, 1, 40, DS));
    let buffer = buf(dev, 1 << 20, 0);
    let closes = |f: &dyn Fn(&ID3D12GraphicsCommandList)| {
        let (_alloc, list) = fresh(dev);
        f(&list);
        // SAFETY: our list.
        unsafe { list.Close() }.is_ok()
    };
    let d3d_box = |[left, top, front, right, bottom, back]: [u32; 6]| D3D12_BOX { left, top, front, right, bottom, back };
    let size = |r: &ID3D12Resource, sub: u32| {
        let s = Res::of(r).size(sub);
        (s[0], s[1], s[2])
    };
    for (name, dst, dst_sub, at, src, src_sub, asked) in [
        ("2x2 mip", &bc3b, 7u32, 0u32, &bc3, 7u32, [0u32, 0, 0, 2, 2, 1]),
        ("6x6 mip", &bc24b, 2, 0, &bc24, 2, [0, 0, 0, 6, 6, 1]),
        ("off the grid", &bc3b, 0, 0, &bc3, 0, [0, 0, 0, 6, 6, 1]),
        ("destination texels, outside the source", &bc3, 0, 0, &raw64, 0, [0, 0, 0, 256, 256, 1]),
        ("destination texels, inside the source", &bc128, 0, 0, &raw256, 0, [0, 0, 0, 128, 128, 1]),
        ("destination texels, at a corner", &bc128, 0, 64, &raw256, 0, [64, 64, 0, 128, 128, 1]),
    ] {
        let (to, from) = (Res::of(dst), Res::of(src));
        let (made, _) = copy_box_repaired(from.format, to.format, size(src, src_sub), asked, (at, at, 0), size(dst, dst_sub))
            .unwrap_or_else(|| panic!("{name}: no repair"));
        // SAFETY: an open list and live textures.
        let record = |b: [u32; 6]| closes(&|l| unsafe { l.CopyTextureRegion(&sub(dst, dst_sub), at, at, 0, &sub(src, src_sub), Some(&d3d_box(b))) });
        assert!(!record(asked), "{name}: the box as asked passes Close");
        assert!(record(made), "{name}: the repaired box {made:?} fails Close");
    }
    // Read backs: the footprint as the title gave it fails, the repaired one passes.
    for (name, texture, sub_index, format, width, pitch, asked) in [
        ("a footprint smaller than the source", &rgba8, 0u32, 28u32, 16u32, 256u32, None),
        ("a depth-stencil format for the depth plane", &d24s8, 0, 44, 256, 1024, None),
        ("the console's 24-bit depth typeless", &d24s8, 0, 46, 256, 1024, None),
        ("a format of another family, same texel size", &rgba8, 0, 41, 256, 1024, None),
        ("a compressed mip with a box of its size", &bc3, 7, 77, 4, 256, Some([0u32, 0, 0, 2, 2, 1])),
        ("depth as R24G8 with a box", &d32, 0, 44, 64, 256, Some([0, 0, 0, 64, 64, 1])),
    ] {
        let footprint = PlacedFootprint::sized(format, width, width, 1, pitch);
        let res = Res::of(texture);
        let (made_format, made_box) = read_back_repaired(res.format, res.plane(sub_index), size(texture, sub_index), &footprint, asked)
            .unwrap_or_else(|why| panic!("{name}: {why}"));
        let record = |format: u32, b: Option<[u32; 6]>| {
            let b = b.map(d3d_box);
            // SAFETY: an open list, a live texture and buffer.
            closes(&|l| unsafe {
                l.CopyTextureRegion(&fp(&buffer, 0, format as i32, width, width, 1, pitch), 0, 0, 0, &sub(texture, sub_index), b.as_ref().map(std::ptr::from_ref))
            })
        };
        assert!(!record(format, asked), "{name}: the read back as asked passes Close");
        assert!(record(made_format, made_box), "{name}: the repaired read back ({made_format}, {made_box:?}) fails Close");
    }
    // What a read back cannot be brought to is said, not recorded.
    let rgba8_size = size(&rgba8, 0);
    for (format, why) in [(118u32, "another size"), (0, "unknown"), (61, "does not copy"), (2, "does not copy")] {
        let refused = read_back_repaired(28, 0, rgba8_size, &PlacedFootprint::sized(format, 256, 256, 1, 4096), None);
        assert!(refused.is_err_and(|e| e.contains(why)), "{format}: {refused:?}");
    }
    // And a legal one is left as it is.
    let whole = PlacedFootprint::sized(28, 256, 256, 1, 1024);
    assert_eq!(read_back_repaired(28, 0, rgba8_size, &whole, None), Ok((28, None)));
    assert_eq!(read_back_repaired(28, 0, rgba8_size, &whole, Some([8, 8, 0, 24, 24, 1])), Ok((28, Some([8, 8, 0, 24, 24, 1]))));
}

/// What decides whether a title's aliasing barrier is forwarded
/// (`crate::list::host_barrier`) is what `Close` decides: a committed
/// resource on either side fails it, resources in a heap pass.
#[test]
fn aliasing_is_allowed_where_close_takes_it() {
    let Some(gpu) = WarpHarness::new() else { return };
    let dev = &gpu.device;
    let committed = t2(dev, 256, 256, 1, 28, RT);
    let d = tex_desc(256, 256, 1, 28, RT, 1, 1, 3);
    let mut h: Option<ID3D12Heap> = None;
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: a heap and a texture placed in it.
    unsafe {
        dev.CreateHeap(
            &D3D12_HEAP_DESC { SizeInBytes: 4 << 20, Properties: heap(D3D12_HEAP_TYPE_DEFAULT), Alignment: 0, Flags: D3D12_HEAP_FLAG_NONE },
            &mut h,
        )
        .unwrap();
        dev.CreatePlacedResource(h.as_ref().unwrap(), 0, &d, D3D12_RESOURCE_STATE_COMMON, None, &mut made).unwrap();
    }
    let placed = made.unwrap();
    // Not known to lie in a heap until it is marked.
    assert!(!is_placed(&placed) && !is_placed(&committed));
    mark_placed(&placed);
    assert!(is_placed(&placed));
    for (before, after) in [
        (None, None),
        (None, Some(&placed)),
        (Some(&placed), None),
        (Some(&placed), Some(&placed)),
        (None, Some(&committed)),
        (Some(&committed), None),
        (Some(&placed), Some(&committed)),
        (Some(&committed), Some(&committed)),
    ] {
        let (_alloc, list) = fresh(dev);
        // SAFETY: an open list and live resources; recorded unjudged.
        let closed = unsafe {
            list.ResourceBarrier(&[al(before, after)]);
            list.Close()
        };
        assert_eq!(aliasing_allowed(before, after), closed.is_ok(), "{} -> {}", before.is_some(), after.is_some());
    }
}

/// A list's commands are found again in the ring, in order, and not those
/// of another list or of an earlier recording.
#[test]
fn the_ring_gives_a_list_its_commands_back() {
    let Some(gpu) = WarpHarness::new() else { return };
    let dev = &gpu.device;
    let (big, small) = (buf(dev, 1 << 20, 0), buf(dev, 4096, 0));
    let rgba8 = t2(dev, 256, 256, 1, 28, RT);
    let ((_a, list), (_b, other)) = (fresh(dev), fresh(dev));
    let address = |l: &ID3D12GraphicsCommandList| l.as_raw() as usize;
    // SAFETY: open lists and live resources.
    unsafe {
        copy_buffer(&list, &small, 0, &big, 0, 64);
        let since = ring::now();
        copy_buffer(&list, &small, 0, &big, 0, 128);
        copy_buffer(&other, &small, 0, &big, 0, 256);
        barriers(&list, &[tr(&rgba8, u32::MAX, 0, 0x400), tr(&rgba8, u32::MAX, 0x400, 0x400)]);
        assert!(!copy_buffer(&list, &small, 4000, &big, 0, 512));
        let (found, lost) = ring::of(address(&list), since);
        let seen: Vec<(bool, Option<Why>)> = found.iter().map(|e| (e.recorded, e.refused)).collect();
        assert_eq!(seen, [(true, None), (true, None), (false, Some(Why::SameState)), (false, Some(Why::BufferEnd))]);
        assert!(matches!(found[0].cmd, Cmd::CopyBuffer { len: 128, .. }) && matches!(found[1].cmd, Cmd::Transition { after: 0x400, .. }));
        assert!(found.windows(2).all(|w| w[0].seq < w[1].seq) && lost == [false; 3]);
        assert_eq!(ring::of(address(&other), since).0.len(), 1);
        // More than a ring holds: the last ones stay, and it is said.
        for i in 0..ring::SLOTS[2] as u64 + 8 {
            copy_buffer(&list, &small, 0, &big, i, 16);
        }
        let (found, lost) = ring::of(address(&list), since);
        assert_eq!(found.iter().filter(|e| matches!(e.cmd, Cmd::CopyBuffer { .. })).count(), ring::SLOTS[2]);
        assert_eq!(lost, [false, false, true]);
        list.Close().unwrap();
    }
}

/// A list that does not close: the command that did it is named. Here one
/// the guard takes for good (as a rule it does not know would be) among
/// commands that are good.
#[test]
fn the_command_that_fails_close_is_named() {
    let Some(gpu) = WarpHarness::new() else { return };
    let dev = &gpu.device;
    let (bc3, bc7, rgba8) = (t2(dev, 256, 256, 9, 77, 0), t2(dev, 256, 256, 9, 97, 0), t2(dev, 256, 256, 1, 28, RT));
    let (big, small) = (buf(dev, 1 << 20, 0), buf(dev, 4096, 0));
    let (_alloc, list) = fresh(dev);
    let since = ring::now();
    // SAFETY: an open list and live resources.
    let bad = unsafe {
        barriers(&list, &[tr(&rgba8, u32::MAX, 0, 0x400)]);
        copy_buffer(&list, &small, 0, &big, 0, 4096);
        copy_texture(&list, &sub(&bc3, 1), 0, 0, 0, &sub(&bc3, 0), Some(&bx(0, 0, 128, 128)));
        // Recorded past the guard, noted as if it had let it through.
        let bad = describe_copy_texture(&sub(&bc7, 0), 0, 0, 0, &sub(&bc3, 0), None);
        list.CopyTextureRegion(&sub(&bc7, 0), 0, 0, 0, &sub(&bc3, 0), None);
        ring::note(&list, &bad, None, true);
        barriers(&list, &[tr(&rgba8, u32::MAX, 0x400, 0x80)]);
        assert!(list.Close().is_err());
        bad
    };
    let named = replay::name(dev, list.as_raw() as usize, since);
    assert_eq!((named.held, named.recorded, named.unasked), (5, 5, 0));
    assert_eq!(named.culprits.iter().map(|e| e.cmd).collect::<Vec<_>>(), [bad]);
    // And nothing is named in a list of good commands.
    let (_alloc, good) = fresh(dev);
    let since = ring::now();
    // SAFETY: as above.
    unsafe { copy_buffer(&good, &small, 0, &big, 0, 4096) };
    let named = replay::name(dev, good.as_raw() as usize, since);
    assert!(named.culprits.is_empty() && named.recorded == 1);
}

/// What the guard adds to a recorded command (describe and judge, no
/// recording). `cargo test --release -p victory-gpu the_guard_costs_little -- --ignored --nocapture`
#[test]
#[ignore = "benchmark"]
fn the_guard_costs_little() {
    let Some(gpu) = WarpHarness::on(std::env::var_os("VICTORY_BENCH_WARP").is_some()) else { return };
    let dev = &gpu.device;
    let (a, b) = (t2(dev, 256, 256, 9, 77, 0), t2(dev, 256, 256, 9, 77, 0));
    let (big, small) = (buf(dev, 1 << 20, 0), buf(dev, 4096, 0));
    const N: u32 = 2_000_000;
    let time = |name: &str, f: &dyn Fn(u32) -> bool| {
        let start = std::time::Instant::now();
        let mut taken = 0u32;
        for i in 0..N {
            taken += u32::from(std::hint::black_box(f(i)));
        }
        assert_eq!(taken, N);
        println!("{name}: {:.1} ns", start.elapsed().as_nanos() as f64 / f64::from(N));
    };
    let barrier = tr(&a, u32::MAX, 0x80, 0x400);
    // SAFETY: live resources; nothing is recorded.
    unsafe {
        time("GetDesc", &|_| Res::of(&a).dim == 3);
        time("transition", &|_| judge(&describe_barrier(&barrier)).is_ok());
        time("texture copy", &|i| {
            judge(&describe_copy_texture(&sub(&b, i % 9), 0, 0, 0, &sub(&a, i % 9), None)).is_ok()
        });
        let (_alloc, list) = fresh(dev);
        let noted = describe_barrier(&barrier);
        time("ring note", &|_| {
            ring::note(&list, &noted, None, true);
            true
        });
        time("buffer copy", &|i| {
            judge(&Cmd::CopyBuffer { dst: Res::of(&small), at: u64::from(i % 64), src: Res::of(&big), from: 0, len: 4000 }).is_ok()
        });
    }
}
