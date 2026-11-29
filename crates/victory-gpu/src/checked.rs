//! `VICTORY_CLOSE_GUARD`: commands D3D12 would refuse are not recorded.
//!
//! One invalid command makes `ID3D12GraphicsCommandList::Close` return
//! `E_INVALIDARG` (`0x80070057`) for the whole list, minutes after the
//! command was recorded and without naming it ("a host command list did not
//! close", upstream #452, #2237, #2276, #2355). The debug layer that would
//! name it does not start on every machine, so the rules were measured
//! instead: a standalone program recorded one command into a fresh list,
//! 278 cases, and noted what `Close` returned (2026-11-29, RTX 5070 Ti
//! driver 621.40 and WARP: the same answer for every case, so the checks
//! are the D3D12 runtime's, not a driver's). [`judge`] is those rules, and
//! `the_runtime_agrees_with_every_verdict` below asks the software adapter
//! again for every case, so a rule that is too strict or too loose fails a
//! test instead of a run.
//!
//! The recorders here ([`copy_texture`], [`copy_buffer`], [`resolve`],
//! [`resolve_region`], [`barriers`]) describe the command as plain numbers
//! ([`Cmd`]), judge it, and record it only if the runtime would take it. A
//! refused command is logged ("close guard: ...", the first sixteen of each
//! reason and then every 1024th, with formats, box, subresources and
//! states) and left out: one copy or barrier is missing for a frame instead
//! of the run ending.
//!
//! `VICTORY_CLOSE_GUARD=0` records everything as before; `=log` judges and
//! logs but still records (to see what a run would lose).
//!
//! Whatever the guard is set to, what goes through the recorders is kept in
//! a small ring ([`ring`], `VICTORY_CLOSE_RING`), and when a list does not
//! close after all, [`replay`] asks the runtime about each of its commands
//! there and names the ones it refuses.
//!
//! Cost: one `GetDesc` per named resource (15 ns: a 56-byte copy out of the
//! runtime's object) and a few dozen integer compares, no allocation and no
//! lock. `the_guard_costs_little` measures describing and judging without
//! recording: 22 ns a transition, 34 ns a buffer copy, 56 ns a texture copy
//! (release build, Ryzen 7 9800X3D, RTX 5070 Ti), and 16 ns more to keep
//! the command in the ring, so 5,000 barriers and 5,000 buffer copies in a
//! frame are about 0.45 ms spread over the recording threads. `CopyResource` is not judged: no mismatch of size, format or
//! kind made `Close` fail.
//!
//! Not judged either: enhanced barriers (`Barrier`), clears, draws and
//! state calls. Of those only a few enhanced-barrier shapes, two heaps of
//! one type in `SetDescriptorHeaps` and a bad `SetPredication` offset failed
//! `Close` in the measurement, and the layer builds all three itself.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;

/// What the guard does with a command the runtime would refuse.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mode {
    /// `VICTORY_CLOSE_GUARD=0`: nothing is judged.
    Off,
    /// `VICTORY_CLOSE_GUARD=log`: judged and logged, recorded all the same.
    Log,
    /// The default: logged and not recorded.
    Drop,
}

/// `VICTORY_CLOSE_GUARD`, read once.
#[inline]
pub(crate) fn mode() -> Mode {
    static MODE: std::sync::OnceLock<Mode> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| match std::env::var("VICTORY_CLOSE_GUARD").as_deref() {
        Ok("0") => Mode::Off,
        Ok("log") => Mode::Log,
        _ => Mode::Drop,
    })
}

/// What `Close` looks at of a resource (its description), as plain numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) struct Res {
    pub(crate) width: u64,
    pub(crate) height: u32,
    pub(crate) format: u32,
    /// Depth of a 3D texture, layers of the others.
    pub(crate) depth: u16,
    pub(crate) mips: u16,
    pub(crate) flags: u16,
    /// `D3D12_RESOURCE_DIMENSION`: 1 a buffer, 2 to 4 textures.
    pub(crate) dim: u8,
    pub(crate) samples: u8,
    /// `D3D12_HEAP_TYPE` of a buffer named by a transition (2 upload, 3
    /// read back: buffers that keep their state); 0 where it was not asked.
    pub(crate) heap: u8,
    /// Known to lie in a heap of ours (placed or reserved): only asked for
    /// the resources of aliasing barriers.
    pub(crate) placed: bool,
}

const BUFFER: u8 = 1;
const TEXTURE_3D: u8 = 4;
const ALLOW_RENDER_TARGET: u16 = 0x1;
const ALLOW_DEPTH_STENCIL: u16 = 0x2;
const ALLOW_UNORDERED_ACCESS: u16 = 0x4;
const DENY_SHADER_RESOURCE: u16 = 0x8;

impl Res {
    /// The description of a live resource.
    #[inline]
    pub(crate) fn of(resource: &ID3D12Resource) -> Res {
        // SAFETY: a plain query of a live resource.
        let d = unsafe { resource.GetDesc() };
        Res {
            width: d.Width,
            height: d.Height,
            format: d.Format.0 as u32,
            depth: d.DepthOrArraySize,
            mips: d.MipLevels,
            flags: d.Flags.0 as u16,
            dim: d.Dimension.0 as u8,
            samples: d.SampleDesc.Count.min(255) as u8,
            heap: 0,
            placed: false,
        }
    }

    /// [`Res::of`] with the heap type of a buffer, for a transition.
    #[inline]
    fn of_transition(resource: &ID3D12Resource) -> Res {
        let mut res = Res::of(resource);
        if res.is_buffer() {
            let mut heap = D3D12_HEAP_PROPERTIES::default();
            // SAFETY: a plain query of a live resource (a reserved one has no heap and says so).
            if unsafe { resource.GetHeapProperties(Some(&mut heap), None) }.is_ok() {
                res.heap = heap.Type.0 as u8;
            }
        }
        res
    }

    fn is_buffer(&self) -> bool {
        self.dim == BUFFER
    }

    fn is_texture(&self) -> bool {
        (2..=4).contains(&self.dim)
    }

    fn mip_levels(&self) -> u32 {
        u32::from(self.mips).max(1)
    }

    /// Subresources in one plane.
    fn plane_subs(&self) -> u32 {
        let layers = if self.dim == TEXTURE_3D { 1 } else { u32::from(self.depth).max(1) };
        self.mip_levels() * layers
    }

    /// Subresources: mips x layers x planes; one for a buffer.
    fn subs(&self) -> u32 {
        if self.is_buffer() {
            return 1;
        }
        self.plane_subs() * planes(self.format)
    }

    /// Width, height and depth in texels of the subresource `sub`.
    fn size(&self, sub: u32) -> [u64; 3] {
        let mip = sub % self.mip_levels();
        let depth = if self.dim == TEXTURE_3D { (u64::from(self.depth) >> mip).max(1) } else { 1 };
        [(self.width >> mip).max(1), (u64::from(self.height) >> mip).max(1), depth]
    }

    /// The plane the subresource `sub` lies in.
    pub(crate) fn plane(&self, sub: u32) -> u32 {
        sub / self.plane_subs()
    }

    /// The format copies see of the subresource `sub`: a depth-stencil
    /// texture's planes copy as `R32` and `R8` data.
    pub(crate) fn copy_format(&self, sub: u32) -> u32 {
        plane_format(self.format, self.plane(sub))
    }
}

/// Planes of a format: two for depth with stencil.
fn planes(format: u32) -> u32 {
    if matches!(crate::resource::family(format), 19 | 44) { 2 } else { 1 }
}

/// The format a plane of a depth-stencil format copies as (`R32_TYPELESS`
/// for depth, `R8_TYPELESS` for stencil); other formats themselves.
fn plane_format(format: u32, plane: u32) -> u32 {
    match (planes(format), plane) {
        (2, 0) => 39,
        (2, _) => 60,
        _ => format,
    }
}

/// Texels a block of `format` is wide and high (4 for block compression).
fn block(format: u32) -> u64 {
    crate::resource::element(format).map_or(1, |(_, block)| block)
}

/// Formats without a type: no resolve names one.
fn typeless(format: u32) -> bool {
    matches!(
        format,
        0 | 1 | 5 | 9 | 15 | 19 | 21 | 22 | 23 | 27 | 33 | 39 | 44 | 46 | 47 | 48 | 53 | 60 | 70 | 73 | 76 | 79 | 82
            | 90 | 92 | 94 | 97
    )
}

/// Integer formats: no resolve averages one.
fn integer(format: u32) -> bool {
    matches!(format, 3 | 4 | 7 | 8 | 12 | 14 | 17 | 18 | 25 | 30 | 32 | 36 | 38 | 42 | 43 | 50 | 52 | 57 | 59 | 62 | 64)
}

/// A format without its sRGB conversion.
fn linear(format: u32) -> u32 {
    crate::resource::SRGB.iter().find(|&&(srgb, _)| srgb == format).map_or(format, |&(_, linear)| linear)
}

/// Whether texels of `a` copy into `b`: one family, a compressed format and
/// the raw one of its block's size, or `R9G9B9E5` and any 32-bit `R32`
/// (`crate::resource::copy_compatible` leaves `D32_FLOAT` out of the last,
/// to bounce it; `Close` takes it).
fn copies(a: u32, b: u32) -> bool {
    let shared = |x: u32, y: u32| x == 67 && crate::resource::family(y) == 39;
    crate::resource::copy_compatible(a, b) || shared(a, b) || shared(b, a)
}

/// One side of a `CopyTextureRegion`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Loc {
    /// A texture's subresource.
    Sub(u32),
    /// A footprint in a buffer.
    Footprint { offset: u64, format: u32, width: u32, height: u32, depth: u32, pitch: u32 },
    /// A location type D3D12 does not have.
    Unknown(u32),
}

/// A command as `Close` judges it: descriptions and numbers, no pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cmd {
    CopyTexture { dst: Res, dst_at: Loc, at: [u32; 3], src: Res, src_at: Loc, src_box: Option<[u32; 6]> },
    CopyBuffer { dst: Res, at: u64, src: Res, from: u64, len: u64 },
    /// `ResolveSubresource`, or `ResolveSubresourceRegion` with `region`:
    /// the destination corner and the source rectangle, if one was given.
    Resolve { dst: Res, dst_sub: u32, src: Res, src_sub: u32, format: u32, region: Option<([u32; 2], Option<[i32; 4]>)> },
    Transition { res: Res, sub: u32, before: u32, after: u32, flags: u32 },
    /// An unordered access barrier, on every resource for `None`.
    Uav { res: Option<Res>, flags: u32 },
    Aliasing { before: Option<Res>, after: Option<Res>, flags: u32 },
    /// A barrier of a type D3D12 does not have, or one naming no resource
    /// where it must.
    BadBarrier { kind: u32 },
}

impl Cmd {
    /// The D3D12 method, for the log.
    pub(crate) fn method(&self) -> &'static str {
        match self {
            Cmd::CopyTexture { .. } => "CopyTextureRegion",
            Cmd::CopyBuffer { .. } => "CopyBufferRegion",
            Cmd::Resolve { region: None, .. } => "ResolveSubresource",
            Cmd::Resolve { .. } => "ResolveSubresourceRegion",
            _ => "ResourceBarrier",
        }
    }
}

/// Why `Close` would refuse a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Why {
    /// A buffer where a texture belongs, or the other way round; an unknown
    /// location type.
    Kind,
    /// A subresource index the resource does not have.
    Subresource,
    /// Formats that do not copy into each other.
    Format,
    /// Different sample counts on the two sides of a copy.
    Samples,
    /// A source box outside the source.
    BoxOutside,
    /// A box or a corner of a block-compressed texture off the 4-texel grid.
    BlockGrid,
    /// The copied region does not fit the destination.
    Overflow,
    /// A footprint with a zero size, or a row pitch below a row's bytes.
    Footprint,
    /// A footprint or a range past the end of its buffer.
    BufferEnd,
    /// A resolve whose source is not multisampled or whose destination is.
    ResolveSamples,
    /// A resolve in a typeless format or one of another family.
    ResolveFormat,
    /// A resolve between different sizes, or an empty or outlying rectangle.
    ResolveSize,
    /// A transition that changes nothing.
    SameState,
    /// State bits the resource cannot be in (its flags or its kind).
    State,
    /// A write state combined with another state.
    StateMix,
    /// An unordered access barrier on a resource without that flag.
    NotUnordered,
    /// An aliasing barrier naming a committed resource.
    Committed,
    /// A barrier type or flags D3D12 does not have.
    BarrierKind,
}

const WHYS: usize = Why::BarrierKind as usize + 1;

/// The texture states `Close` accepts on a texture with every flag.
pub(crate) const TEXTURE_STATES: u32 = 0x0180_3CFC;
/// The states `Close` accepts on a buffer with unordered access.
pub(crate) const BUFFER_STATES: u32 = 0x0180_3FCB;
/// "Generic read": every read state of a buffer. `Close` takes it on a
/// texture too, whole and alone, though it refuses each of its buffer bits
/// there.
pub(crate) const GENERIC_READ: u32 = 0xAC3;
const UPLOAD: u8 = 2;
const READ_BACK: u8 = 3;
/// States that allow no other bit beside them: render target, unordered
/// access, depth write, copy destination, resolve destination (and stream
/// out, of buffers, and the unnamed bit 0x800000).
pub(crate) const WRITE_STATES: u32 = 0x4 | 0x8 | 0x10 | 0x100 | 0x400 | 0x1000 | 0x80_0000;

/// Whether the runtime takes the command: `Err` says why `Close` would fail.
pub(crate) fn judge(cmd: &Cmd) -> Result<(), Why> {
    match cmd {
        Cmd::CopyTexture { dst, dst_at, at, src, src_at, src_box } => {
            judge_copy_texture(dst, dst_at, *at, src, src_at, src_box.as_ref())
        }
        Cmd::CopyBuffer { dst, at, src, from, len } => {
            // No bytes: nothing is looked at.
            if *len == 0 {
                return Ok(());
            }
            if !dst.is_buffer() || !src.is_buffer() {
                return Err(Why::Kind);
            }
            let inside = |start: u64, width: u64| start.checked_add(*len).is_some_and(|end| end <= width);
            if !inside(*from, src.width) || !inside(*at, dst.width) {
                return Err(Why::BufferEnd);
            }
            Ok(())
        }
        Cmd::Resolve { dst, dst_sub, src, src_sub, format, region } => {
            if !dst.is_texture() || !src.is_texture() {
                return Err(Why::Kind);
            }
            if src.samples <= 1 || dst.samples > 1 {
                return Err(Why::ResolveSamples);
            }
            if *dst_sub >= dst.subs() || *src_sub >= src.subs() {
                return Err(Why::Subresource);
            }
            // A typed format of both textures' family; a typed texture's
            // own format, or its sRGB twin.
            let family = crate::resource::family(*format);
            let fits = |own: u32| {
                family == crate::resource::family(own) && (typeless(own) || linear(own) == linear(*format))
            };
            if typeless(*format) || integer(*format) || !fits(dst.format) || !fits(src.format) {
                return Err(Why::ResolveFormat);
            }
            let ([dw, dh, _], [sw, sh, _]) = (dst.size(*dst_sub), src.size(*src_sub));
            match region {
                None => {
                    if (dw, dh) != (sw, sh) {
                        return Err(Why::ResolveSize);
                    }
                }
                Some(([x, y], rect)) => {
                    // The rectangle is held against the destination only:
                    // one outside the source passes.
                    let [left, top, right, bottom] =
                        rect.map_or([0, 0, sw as i64, sh as i64], |r| r.map(i64::from));
                    if right <= left || bottom <= top {
                        return Err(Why::ResolveSize);
                    }
                    if i64::from(*x) + (right - left) > dw as i64 || i64::from(*y) + (bottom - top) > dh as i64 {
                        return Err(Why::ResolveSize);
                    }
                }
            }
            Ok(())
        }
        Cmd::Transition { res, sub, before, after, flags } => {
            if *flags > 2 {
                return Err(Why::BarrierKind);
            }
            if !res.is_buffer() && !res.is_texture() {
                return Err(Why::Kind);
            }
            if *sub != u32::MAX && *sub >= res.subs() {
                return Err(Why::Subresource);
            }
            if before == after {
                return Err(Why::SameState);
            }
            judge_state(res, *before)?;
            judge_state(res, *after)?;
            // A buffer in an upload heap is never written by the card, one
            // in a read-back heap never read by it.
            match res.heap {
                UPLOAD if *after & WRITE_STATES != 0 => Err(Why::State),
                READ_BACK if *after & !WRITE_STATES != 0 => Err(Why::State),
                _ => Ok(()),
            }
        }
        Cmd::Uav { res, flags } => {
            if *flags != 0 {
                return Err(Why::BarrierKind);
            }
            match res {
                Some(res) if res.flags & ALLOW_UNORDERED_ACCESS == 0 => Err(Why::NotUnordered),
                _ => Ok(()),
            }
        }
        Cmd::Aliasing { before, after, flags } => {
            if *flags != 0 {
                return Err(Why::BarrierKind);
            }
            if [before, after].into_iter().flatten().any(|res| !res.placed) {
                return Err(Why::Committed);
            }
            Ok(())
        }
        Cmd::BadBarrier { .. } => Err(Why::BarrierKind),
    }
}

/// A state of a transition, on either side.
fn judge_state(res: &Res, state: u32) -> Result<(), Why> {
    if res.is_texture() && state == GENERIC_READ {
        return Ok(());
    }
    let allowed = if res.is_buffer() { BUFFER_STATES } else { TEXTURE_STATES };
    if state & !allowed != 0 {
        return Err(Why::State);
    }
    let needs = |bits: u32, flag: u16| state & bits != 0 && res.flags & flag == 0;
    if needs(0x8, ALLOW_UNORDERED_ACCESS)
        || (res.is_texture() && (needs(0x4, ALLOW_RENDER_TARGET) || needs(0x10 | 0x20, ALLOW_DEPTH_STENCIL)))
    {
        return Err(Why::State);
    }
    if state & (0x40 | 0x80) != 0 && res.flags & DENY_SHADER_RESOURCE != 0 {
        return Err(Why::State);
    }
    if state & WRITE_STATES != 0 && !state.is_power_of_two() {
        return Err(Why::StateMix);
    }
    Ok(())
}

/// What a copy location spans, for [`judge_copy_texture`]: the format it
/// copies as, and its size in texels with a compressed one's rounded up to
/// whole blocks.
struct Side {
    format: u32,
    size: [u64; 3],
}

fn side(res: &Res, at: &Loc) -> Result<Side, Why> {
    match *at {
        Loc::Sub(sub) => {
            if !res.is_texture() {
                return Err(Why::Kind);
            }
            if sub >= res.subs() {
                return Err(Why::Subresource);
            }
            let format = res.copy_format(sub);
            let block = block(format);
            let [w, h, d] = res.size(sub);
            Ok(Side { format, size: [w.next_multiple_of(block), h.next_multiple_of(block), d] })
        }
        Loc::Footprint { offset, format, width, height, depth, pitch } => {
            if !res.is_buffer() {
                return Err(Why::Kind);
            }
            // Formats the PC has, and no depth with stencil: its planes are
            // named by their own formats.
            let Some((element, block)) = crate::resource::element(format).filter(|_| format < 116) else {
                return Err(Why::Format);
            };
            if planes(format) != 1 {
                return Err(Why::Format);
            }
            if width == 0 || height == 0 || depth == 0 || pitch == 0 {
                return Err(Why::Footprint);
            }
            let (w, h) = (u64::from(width).next_multiple_of(block), u64::from(height).next_multiple_of(block));
            let row = w / block * element;
            if u64::from(pitch) < row {
                return Err(Why::Footprint);
            }
            let rows = h / block * u64::from(depth);
            let bytes = u64::from(pitch) * (rows - 1) + row;
            if offset.checked_add(bytes).is_none_or(|end| end > res.width) {
                return Err(Why::BufferEnd);
            }
            Ok(Side { format, size: [w, h, u64::from(depth)] })
        }
        Loc::Unknown(_) => Err(Why::Kind),
    }
}

fn judge_copy_texture(
    dst: &Res,
    dst_at: &Loc,
    at: [u32; 3],
    src: &Res,
    src_at: &Loc,
    src_box: Option<&[u32; 6]>,
) -> Result<(), Why> {
    let (to, from) = (side(dst, dst_at)?, side(src, src_at)?);
    if dst.is_texture() && src.is_texture() && dst.samples.max(1) != src.samples.max(1) {
        return Err(Why::Samples);
    }
    // An empty box copies nothing: formats and places are not looked at.
    if let Some(&[left, top, front, right, bottom, back]) = src_box
        && (right <= left || bottom <= top || back <= front)
    {
        return Ok(());
    }
    if !copies(from.format, to.format) {
        return Err(Why::Format);
    }
    // The one statement of the geometry rules, shared with the copy path.
    use crate::resource::CopyGeometry;
    let size = |s: &Side| (s.size[0], s.size[1], s.size[2]);
    match crate::resource::copy_geometry(from.format, to.format, size(&from), src_box.copied(), (at[0], at[1], at[2]), size(&to))
    {
        Ok(()) | Err(CopyGeometry::Empty) => Ok(()),
        Err(CopyGeometry::BoxOutside) => Err(Why::BoxOutside),
        Err(CopyGeometry::BlockGrid) => Err(Why::BlockGrid),
        Err(CopyGeometry::Blocks) => Err(Why::Format),
        Err(CopyGeometry::Overflow) => Err(Why::Overflow),
    }
}

/// Commands judged and commands refused, since the start.
static JUDGED: AtomicU64 = AtomicU64::new(0);
static REFUSED: [AtomicU64; WHYS] = [const { AtomicU64::new(0) }; WHYS];

/// Commands the guard refused since the start (all reasons).
pub(crate) fn refused() -> u64 {
    REFUSED.iter().map(|n| n.load(Relaxed)).sum()
}

/// Whether the recorders have anything to do with a command before it is
/// recorded: the guard is on, or the ring keeps what is recorded.
#[inline]
fn watching() -> bool {
    mode() != Mode::Off || ring::on()
}

/// Judges `cmd` as the guard is set, and notes it in the ring: whether to
/// record it into `list`. A refused one is counted and logged.
#[inline]
fn admit(list: &ID3D12GraphicsCommandList, cmd: &Cmd) -> bool {
    let mode = mode();
    let verdict = if mode == Mode::Off {
        Ok(())
    } else {
        JUDGED.fetch_add(1, Relaxed);
        judge(cmd)
    };
    let record = match verdict {
        Ok(()) => true,
        Err(why) => {
            refuse(mode, cmd, why);
            mode != Mode::Drop
        }
    };
    ring::note(list, cmd, verdict.err(), record);
    record
}

#[cold]
fn refuse(mode: Mode, cmd: &Cmd, why: Why) {
    let count = REFUSED[why as usize].fetch_add(1, Relaxed) + 1;
    if count <= 16 || count.is_multiple_of(1024) {
        tracing::warn!(
            method = cmd.method(),
            why = ?why,
            count,
            dropped = mode == Mode::Drop,
            judged = JUDGED.load(Relaxed),
            command = ?cmd,
            "close guard: a command D3D12 would refuse (Close would fail with 0x80070057)"
        );
    }
}

/// A copy location as numbers, and the resource it names.
///
/// # Safety
/// `at` points to a copy location whose resource, if any, is alive.
unsafe fn location(at: *const D3D12_TEXTURE_COPY_LOCATION) -> (Option<Res>, Loc) {
    // SAFETY: the caller's; the type says which member is set.
    unsafe {
        let at = &*at;
        let res = at.pResource.as_ref().map(Res::of);
        let loc = match at.Type {
            D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX => Loc::Sub(at.Anonymous.SubresourceIndex),
            D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT => {
                let f = &at.Anonymous.PlacedFootprint;
                Loc::Footprint {
                    offset: f.Offset,
                    format: f.Footprint.Format.0 as u32,
                    width: f.Footprint.Width,
                    height: f.Footprint.Height,
                    depth: f.Footprint.Depth,
                    pitch: f.Footprint.RowPitch,
                }
            }
            other => Loc::Unknown(other.0 as u32),
        };
        (res, loc)
    }
}

/// A `CopyTextureRegion` as numbers.
///
/// # Safety
/// As `ID3D12GraphicsCommandList::CopyTextureRegion`.
pub(crate) unsafe fn describe_copy_texture(
    dst: *const D3D12_TEXTURE_COPY_LOCATION,
    x: u32,
    y: u32,
    z: u32,
    src: *const D3D12_TEXTURE_COPY_LOCATION,
    src_box: Option<*const D3D12_BOX>,
) -> Cmd {
    // SAFETY: the caller's.
    unsafe {
        let ((to, dst_at), (from, src_at)) = (location(dst), location(src));
        Cmd::CopyTexture {
            // A location naming no resource: an unknown kind of one.
            dst: to.unwrap_or_default(),
            dst_at,
            at: [x, y, z],
            src: from.unwrap_or_default(),
            src_at,
            src_box: src_box.filter(|b| !b.is_null()).map(|b| {
                let b = &*b;
                [b.left, b.top, b.front, b.right, b.bottom, b.back]
            }),
        }
    }
}

/// `CopyTextureRegion`, if D3D12 would take it: whether it was recorded.
///
/// # Safety
/// As `ID3D12GraphicsCommandList::CopyTextureRegion`.
#[inline]
pub(crate) unsafe fn copy_texture(
    list: &ID3D12GraphicsCommandList,
    dst: *const D3D12_TEXTURE_COPY_LOCATION,
    x: u32,
    y: u32,
    z: u32,
    src: *const D3D12_TEXTURE_COPY_LOCATION,
    src_box: Option<*const D3D12_BOX>,
) -> bool {
    // SAFETY: the caller's.
    unsafe {
        if watching() && !admit(list, &describe_copy_texture(dst, x, y, z, src, src_box)) {
            return false;
        }
        list.CopyTextureRegion(dst, x, y, z, src, src_box);
    }
    true
}

/// `CopyBufferRegion`, if D3D12 would take it: whether it was recorded.
///
/// # Safety
/// As `ID3D12GraphicsCommandList::CopyBufferRegion`.
#[inline]
pub(crate) unsafe fn copy_buffer(
    list: &ID3D12GraphicsCommandList,
    dst: &ID3D12Resource,
    at: u64,
    src: &ID3D12Resource,
    from: u64,
    len: u64,
) -> bool {
    if watching() && !admit(list, &Cmd::CopyBuffer { dst: Res::of(dst), at, src: Res::of(src), from, len }) {
        return false;
    }
    // SAFETY: the caller's.
    unsafe { list.CopyBufferRegion(dst, at, src, from, len) };
    true
}

/// `ResolveSubresource`, if D3D12 would take it: whether it was recorded.
///
/// # Safety
/// As `ID3D12GraphicsCommandList::ResolveSubresource`.
pub(crate) unsafe fn resolve(
    list: &ID3D12GraphicsCommandList,
    dst: &ID3D12Resource,
    dst_sub: u32,
    src: &ID3D12Resource,
    src_sub: u32,
    format: DXGI_FORMAT,
) -> bool {
    let cmd = || Cmd::Resolve {
        dst: Res::of(dst),
        dst_sub,
        src: Res::of(src),
        src_sub,
        format: format.0 as u32,
        region: None,
    };
    if watching() && !admit(list, &cmd()) {
        return false;
    }
    // SAFETY: the caller's.
    unsafe { list.ResolveSubresource(dst, dst_sub, src, src_sub, format) };
    true
}

/// `ResolveSubresourceRegion` (averaging), if D3D12 would take it: whether
/// it was recorded.
///
/// # Safety
/// As `ID3D12GraphicsCommandList1::ResolveSubresourceRegion`.
#[allow(clippy::too_many_arguments)] // the method's own
pub(crate) unsafe fn resolve_region(
    list: &ID3D12GraphicsCommandList1,
    dst: &ID3D12Resource,
    dst_sub: u32,
    x: u32,
    y: u32,
    src: &ID3D12Resource,
    src_sub: u32,
    rect: Option<&RECT>,
    format: DXGI_FORMAT,
) -> bool {
    let cmd = || Cmd::Resolve {
        dst: Res::of(dst),
        dst_sub,
        src: Res::of(src),
        src_sub,
        format: format.0 as u32,
        region: Some(([x, y], rect.map(|r| [r.left, r.top, r.right, r.bottom]))),
    };
    if watching() && !admit(list, &cmd()) {
        return false;
    }
    // SAFETY: the caller's.
    unsafe {
        list.ResolveSubresourceRegion(
            dst,
            dst_sub,
            x,
            y,
            src,
            src_sub,
            rect.map(std::ptr::from_ref),
            format,
            D3D12_RESOLVE_MODE_AVERAGE,
        );
    }
    true
}

/// The private data that says a resource of ours lies in a heap (placed or
/// reserved, [`mark_placed`]): aliasing barriers may name it.
const PLACED: windows::core::GUID = windows::core::GUID::from_u128(0x3b1a52c7_0e4f_4b6a_8c1d_5e0f6a7d9c21);

/// Notes that `resource` was not made as a committed resource.
pub(crate) fn mark_placed(resource: &ID3D12Resource) {
    let mark = 1u8;
    // SAFETY: one byte of ours, copied by the runtime.
    let _ = unsafe { resource.SetPrivateData(&PLACED, 1, Some((&raw const mark).cast())) };
}

/// Whether `resource` is known to lie in a heap: cut from a block of
/// `crate::pool`, or marked ([`mark_placed`]). Aliasing barriers are legal
/// on those only: one naming a committed resource makes `Close` fail.
pub(crate) fn is_placed(resource: &ID3D12Resource) -> bool {
    let mut size = 0u32;
    // SAFETY: asks only the size of the private data, if there is any.
    crate::pool::is_pooled(resource) || unsafe { resource.GetPrivateData(&PLACED, &mut size, None) }.is_ok()
}

/// Whether D3D12 takes an aliasing barrier between these resources: each
/// one named lies in a heap ([`is_placed`]).
pub(crate) fn aliasing_allowed(before: Option<&ID3D12Resource>, after: Option<&ID3D12Resource>) -> bool {
    [before, after].into_iter().flatten().all(is_placed)
}

/// A barrier as numbers.
///
/// # Safety
/// A barrier in D3D12's layout whose resources, if any, are alive.
pub(crate) unsafe fn describe_barrier(b: &D3D12_RESOURCE_BARRIER) -> Cmd {
    let flags = b.Flags.0 as u32;
    // SAFETY: the type says which member is set; the resources are the caller's.
    unsafe {
        match b.Type {
            D3D12_RESOURCE_BARRIER_TYPE_TRANSITION => {
                let t = &b.Anonymous.Transition;
                match t.pResource.as_ref() {
                    Some(resource) => Cmd::Transition {
                        res: Res::of_transition(resource),
                        sub: t.Subresource,
                        before: t.StateBefore.0 as u32,
                        after: t.StateAfter.0 as u32,
                        flags,
                    },
                    None => Cmd::BadBarrier { kind: 0 },
                }
            }
            D3D12_RESOURCE_BARRIER_TYPE_UAV => {
                Cmd::Uav { res: b.Anonymous.UAV.pResource.as_ref().map(Res::of), flags }
            }
            D3D12_RESOURCE_BARRIER_TYPE_ALIASING => {
                let a = &b.Anonymous.Aliasing;
                let placed = |r: &ID3D12Resource| Res { placed: is_placed(r), ..Res::of(r) };
                Cmd::Aliasing {
                    before: a.pResourceBefore.as_ref().map(placed),
                    after: a.pResourceAfter.as_ref().map(placed),
                    flags,
                }
            }
            other => Cmd::BadBarrier { kind: other.0 as u32 },
        }
    }
}

/// `ResourceBarrier` with the barriers D3D12 would take: all of them in one
/// call when none is refused (the usual case), otherwise each good one.
///
/// # Safety
/// As `ID3D12GraphicsCommandList::ResourceBarrier`.
#[inline]
pub(crate) unsafe fn barriers(list: &ID3D12GraphicsCommandList, barriers: &[D3D12_RESOURCE_BARRIER]) {
    // SAFETY: the caller's.
    unsafe {
        if !watching() {
            list.ResourceBarrier(barriers);
            return;
        }
        // All of them in one call, as asked, unless one is refused: the
        // rest then go one by one. (In a call that keeps all, a refused one
        // was judged with the guard set to log only.)
        let mut kept = [true; 16];
        let mut all = true;
        for (i, b) in barriers.iter().enumerate() {
            let keep = admit(list, &describe_barrier(b));
            all &= keep;
            if let Some(slot) = kept.get_mut(i) {
                *slot = keep;
            }
        }
        if all {
            list.ResourceBarrier(barriers);
            return;
        }
        for (i, b) in barriers.iter().enumerate() {
            // (Past the sixteenth of a call with a refused one: judged again.)
            if kept.get(i).copied().unwrap_or_else(|| mode() != Mode::Drop || judge(&describe_barrier(b)).is_ok()) {
                list.ResourceBarrier(std::slice::from_ref(b));
            }
        }
    }
}

pub(crate) mod replay;
pub(crate) mod ring;

#[cfg(test)]
mod tests;
