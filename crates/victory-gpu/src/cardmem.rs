//! What holds the card's memory and the PC's memory shared with it, said in
//! the log every five seconds, in every build (`card memory by owner:`).
//!
//! `procmem` splits the process's private memory by what it is; this does
//! the same for the two memory groups the system counts for the card
//! (`QueryVideoMemoryInfo`): the card's own and the PC's memory shared with
//! it. Each heap and committed resource of ours of real size is counted
//! when it is made, by who made it ([`Owner`]) and by the group its heap
//! lies in ([`Group`]), and taken off when the last reference to it goes
//! (a notice of ours in its private data, as `book` has it). Beside the
//! system's figure for each group the line says what of it we counted and
//! what we did not ("not ours or not counted": the swap chain, the driver's
//! own, objects made where nothing counts them yet).
//!
//! What the counts cannot see: a resource the driver moved off the card
//! when it was over budget is still counted on the card. Then the card's
//! counted bytes can pass its use, and the shared group's uncounted part
//! grows by as much.
//!
//! Placed resources are not counted, their heap is; reserved resources are
//! not either (their memory is the heaps their tiles are mapped to). Memory
//! the title's own pages give the card (`inplace`) is the process's, which
//! `procmem` counts. `VICTORY_CARD_MEMORY=0` neither counts nor says
//! anything.

use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering, Ordering::Relaxed};
use windows::Win32::Graphics::Direct3D12::*;
use windows::core::{GUID, HRESULT, IUnknown, Interface};

/// Who made a heap or committed resource.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Owner {
    /// Host copies of textures the title fills, made whole.
    Textures,
    /// Blocks textures the title fills are cut from (`pool::texture`).
    TextureBlocks,
    /// Host textures the host draws to or writes (render targets, depth,
    /// unordered access).
    Targets,
    /// Heaps the title's aliased render targets share (`alias_rt`).
    AliasedTargets,
    /// Colour twins of depth textures.
    Twins,
    /// Card copies of title buffers and memory (`mapped_card_buffer`,
    /// `uav_buffer_now`, the defragmentation buffer).
    CardBuffers,
    /// Buffers in the PC's memory the card reads (`shared_buffer_own`) for
    /// anyone not named below.
    SharedBuffers,
    /// Copies of title buffers, either side (`shadow`'s buffer sides: the
    /// copy the CPU maps and, with `VICTORY_CARD_BUFFERS`, the card's).
    TitleCopies,
    /// Copies of windows of title memory outside buffers, either side.
    Windows,
    /// Buffers made ahead of the title's need (`ahead`). Most of them become
    /// host copies of title buffers when taken, and stay counted here.
    BuffersAhead,
    /// Buffers shaders' writes are copied back through (`relay_card_back`,
    /// `card_back`).
    CardBack,
    /// Lists' upload chunks in shared memory (`take_chunk_kind`, the recycled
    /// uploads).
    ListUploads,
    /// Blocks of `pool::cpu_buffer`.
    PoolBuffers,
    /// Upload buffers (lists', texture staging, indirect records).
    Uploads,
    /// Buffers the card writes for the CPU to read.
    ReadBack,
    /// The indirect argument path's buffers.
    Indirect,
    /// Anything else counted.
    Other,
}

const OWNERS: usize = 17;

impl Owner {
    const ALL: [Owner; OWNERS] = [
        Owner::Textures,
        Owner::TextureBlocks,
        Owner::Targets,
        Owner::AliasedTargets,
        Owner::Twins,
        Owner::CardBuffers,
        Owner::SharedBuffers,
        Owner::TitleCopies,
        Owner::Windows,
        Owner::BuffersAhead,
        Owner::CardBack,
        Owner::ListUploads,
        Owner::PoolBuffers,
        Owner::Uploads,
        Owner::ReadBack,
        Owner::Indirect,
        Owner::Other,
    ];

    fn index(self) -> usize {
        Owner::ALL.iter().position(|o| *o == self).unwrap_or(OWNERS - 1)
    }

    fn label(self) -> &'static str {
        match self {
            Owner::Textures => "textures the title fills",
            Owner::TextureBlocks => "texture blocks",
            Owner::Targets => "render targets and written textures",
            Owner::AliasedTargets => "aliased render target heaps",
            Owner::Twins => "depth twins",
            Owner::CardBuffers => "card copies of title memory",
            Owner::SharedBuffers => "other shared buffers",
            Owner::TitleCopies => "copies of title buffers",
            Owner::Windows => "windows of title memory",
            Owner::BuffersAhead => "buffers made ahead",
            Owner::CardBack => "copying back",
            Owner::ListUploads => "lists' shared uploads",
            Owner::PoolBuffers => "pooled CPU-visible buffers",
            Owner::Uploads => "uploads",
            Owner::ReadBack => "read-back",
            Owner::Indirect => "indirect records",
            Owner::Other => "other",
        }
    }
}

/// The memory group a heap lies in, as `QueryVideoMemoryInfo` counts it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Group {
    /// The card's own memory (`DXGI_MEMORY_SEGMENT_GROUP_LOCAL`).
    Card,
    /// The PC's memory shared with the card (`..._NON_LOCAL`).
    Shared,
}

/// The group memory of these heap properties lies in, on a card with memory
/// of its own: default and GPU upload heaps on the card; upload, read-back
/// and custom heaps of the L0 pool in the PC's memory.
pub(crate) fn group(props: &D3D12_HEAP_PROPERTIES) -> Group {
    match props.Type {
        D3D12_HEAP_TYPE_UPLOAD | D3D12_HEAP_TYPE_READBACK => Group::Shared,
        D3D12_HEAP_TYPE_CUSTOM if props.MemoryPoolPreference != D3D12_MEMORY_POOL_L1 => Group::Shared,
        _ => Group::Card,
    }
}

/// Bytes alive and objects alive, per group and owner.
static BYTES: [[AtomicU64; OWNERS]; 2] = [const { [const { AtomicU64::new(0) }; OWNERS] }; 2];
static OBJECTS: [[AtomicU64; OWNERS]; 2] = [const { [const { AtomicU64::new(0) }; OWNERS] }; 2];
/// Of the bytes alive, what the title asked for where the maker was told
/// ([`within_asked`]): the rest of those objects' bytes is rounding.
static ASKED: [[AtomicU64; OWNERS]; 2] = [const { [const { AtomicU64::new(0) }; OWNERS] }; 2];
/// Bytes alive of the objects that were told what was asked (the part of
/// [`BYTES`] that [`ASKED`] is against).
static TOLD: [[AtomicU64; OWNERS]; 2] = [const { [const { AtomicU64::new(0) }; OWNERS] }; 2];
/// Objects counted and objects gone since the start.
static MADE: AtomicU64 = AtomicU64::new(0);
static GONE: AtomicU64 = AtomicU64::new(0);

/// Whether anything is counted (`VICTORY_CARD_MEMORY=0`: not).
fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_CARD_MEMORY").is_none_or(|v| v != "0"))
}

fn slot(group: Group) -> usize {
    match group {
        Group::Card => 0,
        Group::Shared => 1,
    }
}

fn add(group: Group, owner: Owner, bytes: u64, asked: Option<u64>) {
    let (s, o) = (slot(group), owner.index());
    BYTES[s][o].fetch_add(bytes, Relaxed);
    OBJECTS[s][o].fetch_add(1, Relaxed);
    if let Some(asked) = asked {
        ASKED[s][o].fetch_add(asked.min(bytes), Relaxed);
        TOLD[s][o].fetch_add(bytes, Relaxed);
    }
    MADE.fetch_add(1, Relaxed);
}

fn take(group: Group, owner: Owner, bytes: u64, asked: Option<u64>) {
    let (s, o) = (slot(group), owner.index());
    // Saturating: never below zero, whatever the order of a count and its
    // notice.
    let less = |counter: &AtomicU64, by: u64| {
        let _ = counter.fetch_update(Relaxed, Relaxed, |b| Some(b.saturating_sub(by)));
    };
    less(&BYTES[s][o], bytes);
    less(&OBJECTS[s][o], 1);
    if let Some(asked) = asked {
        less(&ASKED[s][o], asked.min(bytes));
        less(&TOLD[s][o], bytes);
    }
    GONE.fetch_add(1, Relaxed);
}

thread_local! {
    /// Who asks for what is made on this thread now ([`within`]), and the
    /// bytes the title asked for if the caller said ([`within_asked`]).
    static ASKER: std::cell::Cell<Option<(Owner, Option<u64>)>> = const { std::cell::Cell::new(None) };
}

/// Runs `f` with what it makes counted for `owner` where a maker that many
/// callers share asks [`scoped_or`] (`Host::shared_buffer_own`,
/// `mapped_card_buffer`, `uav_buffer_now`), so the callers need not pass it
/// through. The innermost scope wins.
pub(crate) fn within<T>(owner: Owner, f: impl FnOnce() -> T) -> T {
    scoped(Some((owner, None)), f)
}

/// [`within`], and each object made inside is for `asked` bytes of the
/// title's (a title buffer of 1 KiB whose copy is rounded up to 64 KiB:
/// `asked` 1 KiB), so the line can say how much of an owner is rounding.
pub(crate) fn within_asked<T>(owner: Owner, asked: u64, f: impl FnOnce() -> T) -> T {
    scoped(Some((owner, Some(asked))), f)
}

fn scoped<T>(now: Option<(Owner, Option<u64>)>, f: impl FnOnce() -> T) -> T {
    let before = ASKER.with(|a| a.replace(now));
    let out = f();
    ASKER.with(|a| a.set(before));
    out
}

/// The bytes the title asked for, if the scope named them and is for `owner`.
fn asked_for(owner: Owner) -> Option<u64> {
    ASKER.with(std::cell::Cell::get).and_then(|(o, asked)| if o == owner { asked } else { None })
}

/// The owner [`within`] named on this thread, else `default`.
pub(crate) fn scoped_or(default: Owner) -> Owner {
    ASKER.with(std::cell::Cell::get).map_or(default, |(owner, _)| owner)
}

/// A committed resource of ours was made. Counted in the group of its heap,
/// for the bytes the device gives it, until it goes.
pub(crate) fn resource(resource: &ID3D12Resource, owner: Owner) {
    if !on() {
        return;
    }
    let mut props = D3D12_HEAP_PROPERTIES::default();
    // SAFETY: a live resource and our structure. A reserved or placed
    // resource has no heap properties of its own here: not counted.
    if unsafe { resource.GetHeapProperties(Some(&mut props), None) }.is_err() {
        return;
    }
    // SAFETY: as above.
    let desc = unsafe { resource.GetDesc() };
    let bytes = if desc.Dimension == D3D12_RESOURCE_DIMENSION_BUFFER {
        desc.Width.next_multiple_of(64 << 10)
    } else {
        let mut device: Option<ID3D12Device> = None;
        // SAFETY: as above; the device is the resource's own.
        if unsafe { resource.GetDevice(&mut device) }.is_err() {
            return;
        }
        let Some(device) = device else { return };
        // SAFETY: a description the device made this resource from.
        unsafe { device.GetResourceAllocationInfo(0, &[desc]) }.SizeInBytes
    };
    if bytes == 0 || bytes == u64::MAX {
        return;
    }
    if let Ok(object) = resource.cast::<ID3D12Object>() {
        count(&object, group(&props), owner, bytes);
    }
}

/// A heap of ours was made.
pub(crate) fn heap(heap: &ID3D12Heap, owner: Owner) {
    if !on() {
        return;
    }
    // SAFETY: a live heap.
    let desc = unsafe { heap.GetDesc() };
    if let Ok(object) = heap.cast::<ID3D12Object>() {
        count(&object, group(&desc.Properties), owner, desc.SizeInBytes);
    }
}

/// Counts `bytes` of `object` and has them taken off when it goes.
fn count(object: &ID3D12Object, group: Group, owner: Owner, bytes: u64) {
    let asked = asked_for(owner);
    let notice = Box::into_raw(Box::new(Notice {
        methods: &NOTICE.0,
        references: AtomicU32::new(1),
        group,
        owner,
        bytes,
        asked,
    }));
    // SAFETY: a COM object of ours with one reference, which this drops; the
    // object takes its own and releases it when it is destroyed.
    unsafe {
        let notice = IUnknown::from_raw(notice.cast());
        // Counted before the object holds the notice, so its release can
        // never come before the count. If the object takes no notice, our
        // reference is the last, and dropping it below takes the count off
        // again at once.
        add(group, owner, bytes, asked);
        let _ = object.SetPrivateDataInterface(&KEY, &notice);
    }
}

/// The key of our notice in an object's private data.
const KEY: GUID = GUID::from_u128(0x6f3b0c1e_2a47_4d8e_9b55_c1d0a8e4f720);

#[repr(C)]
struct Notice {
    methods: &'static [*const (); 3],
    references: AtomicU32,
    group: Group,
    owner: Owner,
    bytes: u64,
    asked: Option<u64>,
}

struct Methods([*const (); 3]);
// SAFETY: function addresses only.
unsafe impl Sync for Methods {}
static NOTICE: Methods = Methods([query as *const (), add_ref as *const (), release as *const ()]);

unsafe extern "system" fn query(this: *mut c_void, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    // SAFETY: COM's arguments.
    unsafe {
        if out.is_null() {
            return HRESULT(0x8000_4003_u32 as i32);
        }
        if iid.as_ref().is_some_and(|iid| *iid == IUnknown::IID) {
            add_ref(this);
            *out = this;
            return HRESULT(0);
        }
        *out = std::ptr::null_mut();
    }
    HRESULT(0x8000_4002_u32 as i32)
}

unsafe extern "system" fn add_ref(this: *mut c_void) -> u32 {
    // SAFETY: one of ours, alive while a reference to it is.
    unsafe { (*this.cast::<Notice>()).references.fetch_add(1, Relaxed) + 1 }
}

unsafe extern "system" fn release(this: *mut c_void) -> u32 {
    // SAFETY: as above; the last reference frees the box it was made as and
    // takes its bytes off.
    unsafe {
        let left = (*this.cast::<Notice>()).references.fetch_sub(1, Ordering::AcqRel) - 1;
        if left == 0 {
            let gone = Box::from_raw(this.cast::<Notice>());
            take(gone.group, gone.owner, gone.bytes, gone.asked);
        }
        left
    }
}

/// What is counted now: per group, the bytes by owner.
#[cfg(test)]
fn counted() -> [[u64; OWNERS]; 2] {
    [0, 1].map(|g| std::array::from_fn(|o| BYTES[g][o].load(Relaxed)))
}

/// One group's counts by owner: bytes alive, objects alive, and of the
/// objects told what the title asked for, their bytes and the bytes asked.
#[derive(Default)]
struct Counts {
    bytes: [u64; OWNERS],
    objects: [u64; OWNERS],
    told: [u64; OWNERS],
    asked: [u64; OWNERS],
}

fn counts(g: usize) -> Counts {
    let load = |a: &[AtomicU64; OWNERS]| std::array::from_fn(|o| a[o].load(Relaxed));
    Counts { bytes: load(&BYTES[g]), objects: load(&OBJECTS[g]), told: load(&TOLD[g]), asked: load(&ASKED[g]) }
}

/// One group's part of the line: the system's use, what we counted of it by
/// owner (largest first, none left out that holds 1 MB or more) and what we
/// did not. An owner whose objects were told what the title asked for says
/// how many objects it has and how much of it the title's bytes are: the
/// rest is rounding.
fn group_text(used: u64, c: &Counts) -> String {
    let mb = |b: u64| b >> 20;
    let sum: u64 = c.bytes.iter().sum();
    let mut parts: Vec<(u64, String)> = (0..OWNERS)
        .filter(|&o| c.bytes[o] >= 1 << 20)
        .map(|o| {
            let label = Owner::ALL[o].label();
            let text = if c.told[o] >= 1 << 20 {
                format!(
                    "{label} {} ({} objects; the title's bytes {} MB of {} MB told)",
                    mb(c.bytes[o]),
                    c.objects[o],
                    mb(c.asked[o]),
                    mb(c.told[o])
                )
            } else {
                format!("{label} {}", mb(c.bytes[o]))
            };
            (c.bytes[o], text)
        })
        .collect();
    parts.sort_by_key(|p| std::cmp::Reverse(p.0));
    let parts = if parts.is_empty() {
        "nothing".to_owned()
    } else {
        parts.into_iter().map(|(_, t)| t).collect::<Vec<_>>().join(", ")
    };
    let rest = if used >= sum {
        format!("not ours or not counted {} MB", mb(used - sum))
    } else {
        format!("counted {} MB over the use (moved off by the driver, or freed meanwhile)", mb(sum - used))
    };
    format!("{} MB in use, we counted {} MB ({parts}); {rest}", mb(used), mb(sum))
}

/// The line, from the system's figures (`Host::video_memory`: the card's
/// budget and use, the shared group's budget and use).
pub(crate) fn text(system: [u64; 4]) -> String {
    let [card, shared] = [counts(0), counts(1)];
    format!(
        "card memory by owner (VICTORY_CARD_MEMORY=0: not said): the card's own, budget {} MB: {} | the PC's memory \
         shared with the card: {} | {} objects counted since the start, {} gone",
        system[0] >> 20,
        group_text(system[1], &card),
        group_text(system[3], &shared),
        MADE.load(Relaxed),
        GONE.load(Relaxed),
    )
}

/// What the windows of title memory alive hold of what was asked for
/// (`shadow::window_reach`), for the line: windows only asked for with a
/// length, then windows asked for without one (to their end, and between
/// the asks), then windows never asked for.
fn windows_text(w: crate::shadow::WindowSpan, taken_over: (u64, u64)) -> String {
    let mb = |b: u64| b >> 20;
    let share = |part: u64, of: u64| (part * 100).checked_div(of).unwrap_or(0);
    let [n, bytes, span] = w.sized;
    let [un, ubytes, to_end, between] = w.unsized_asked;
    format!(
        "windows of title memory alive: {n} asked for with lengths only, holding {} MB, of which {} MB ({} %) lie \
         between the lowest and highest ask in each; {un} asked for without a length, holding {} MB, of which {} MB \
         ({} %) from the lowest ask to the window's end and {} MB ({} %) between the lowest and highest address \
         asked; {} never asked for, holding {} MB; {} taken over by a longer window (VICTORY_WINDOW_GROW) and still \
         held, {} MB",
        mb(bytes),
        mb(span),
        share(span, bytes),
        mb(ubytes),
        mb(to_end),
        share(to_end, ubytes),
        mb(between),
        share(between, ubytes),
        w.never[0],
        mb(w.never[1]),
        taken_over.0,
        mb(taken_over.1),
    )
}

/// The blocks shared buffers are cut from (`pool::shared_census`), for the
/// line: what live pieces hold of them, what is free in them, what rests.
fn pool_text(c: [u64; 9]) -> String {
    let mb = |b: u64| b >> 20;
    let [blocks, bytes, free, resting, empty, q1, q2, q3, q4] = c;
    let held = bytes.saturating_sub(free).saturating_sub(resting);
    format!(
        "shared buffer blocks: {blocks} holding {} MB, of which {} MB in live pieces, {} MB free ({empty} blocks \
         empty), {} MB resting; blocks by how full: {q1} under a quarter, {q2} under a half, {q3} under three \
         quarters, {q4} above",
        mb(bytes),
        mb(held),
        mb(free),
        mb(resting),
    )
}

/// Says the line, with the five-second lines (`Host` calls it).
pub(crate) fn line() {
    if !on() {
        return;
    }
    let Some(system) = crate::host::host().and_then(|h| h.video_memory()) else { return };
    let reach = crate::viewreach::text().map(|t| format!(" | {t}")).unwrap_or_default();
    tracing::info!(
        "{} | {} | {}{reach}",
        text(system),
        windows_text(crate::shadow::window_reach(), crate::shadow::taken_over_held()),
        crate::pool::shared_census().map_or_else(|| "shared buffer blocks: busy".to_owned(), pool_text)
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heap_types_lie_in_their_groups() {
        let of = |t, pool| D3D12_HEAP_PROPERTIES { Type: t, MemoryPoolPreference: pool, ..Default::default() };
        assert_eq!(group(&of(D3D12_HEAP_TYPE_DEFAULT, D3D12_MEMORY_POOL_UNKNOWN)), Group::Card);
        assert_eq!(group(&of(D3D12_HEAP_TYPE_UPLOAD, D3D12_MEMORY_POOL_UNKNOWN)), Group::Shared);
        assert_eq!(group(&of(D3D12_HEAP_TYPE_READBACK, D3D12_MEMORY_POOL_UNKNOWN)), Group::Shared);
        assert_eq!(group(&of(D3D12_HEAP_TYPE_CUSTOM, D3D12_MEMORY_POOL_L0)), Group::Shared);
        assert_eq!(group(&of(D3D12_HEAP_TYPE_CUSTOM, D3D12_MEMORY_POOL_L1)), Group::Card);
        assert_eq!(group(&of(D3D12_HEAP_TYPE_GPU_UPLOAD, D3D12_MEMORY_POOL_UNKNOWN)), Group::Card);
    }

    #[test]
    fn a_group_says_what_was_counted_and_what_was_not() {
        let mut c = Counts::default();
        c.bytes[Owner::Textures.index()] = 300 << 20;
        c.bytes[Owner::Uploads.index()] = 500 << 20;
        c.bytes[Owner::Other.index()] = 1 << 19; // under 1 MB: left out
        let text = group_text(1000 << 20, &c);
        assert!(text.starts_with("1000 MB in use, we counted 800 MB (uploads 500, textures the title fills 300)"), "{text}");
        assert!(text.ends_with("not ours or not counted 199 MB"), "{text}");
        let over = group_text(700 << 20, &c);
        assert!(over.contains("counted 100 MB over the use"), "{over}");
    }

    /// An owner told what the title asked for says its objects and how much
    /// of it the title's bytes are.
    #[test]
    fn an_owner_told_the_titles_bytes_says_them() {
        let mut c = Counts::default();
        let o = Owner::TitleCopies.index();
        c.bytes[o] = 640 << 20;
        c.objects[o] = 10_240;
        c.told[o] = 640 << 20;
        c.asked[o] = 40 << 20;
        let text = group_text(1000 << 20, &c);
        assert!(
            text.contains("copies of title buffers 640 (10240 objects; the title's bytes 40 MB of 640 MB told)"),
            "{text}"
        );
    }

    /// A scope with the asked bytes gives them to its own owner's objects
    /// only, and a buffer counted in it carries them until it goes.
    #[test]
    fn asked_bytes_are_counted_with_their_object_and_go_with_it() {
        let Some(device) = crate::inplace::tests::warp() else { return };
        within_asked(Owner::Other, 1000, || {
            assert_eq!(asked_for(Owner::Other), Some(1000));
            assert_eq!(asked_for(Owner::Textures), None);
        });
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: 1 << 16,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let props = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_UPLOAD, ..Default::default() };
        let mut buffer: Option<ID3D12Resource> = None;
        // SAFETY: our descriptions and out pointer.
        unsafe {
            device
                .CreateCommittedResource(&props, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_GENERIC_READ, None, &mut buffer)
                .expect("buffer");
        }
        let buffer = buffer.expect("buffer");
        let o = Owner::Other.index();
        let before = (ASKED[1][o].load(Relaxed), TOLD[1][o].load(Relaxed));
        within_asked(Owner::Other, 1000, || resource(&buffer, Owner::Other));
        assert_eq!(ASKED[1][o].load(Relaxed), before.0 + 1000);
        assert_eq!(TOLD[1][o].load(Relaxed), before.1 + (1 << 16));
        drop(buffer);
        assert_eq!((ASKED[1][o].load(Relaxed), TOLD[1][o].load(Relaxed)), before);
    }

    /// The asker named around a call is the one a shared maker counts for,
    /// and the one before it is back after the call (nesting included).
    #[test]
    fn the_asker_holds_inside_its_scope_only() {
        assert_eq!(scoped_or(Owner::SharedBuffers), Owner::SharedBuffers);
        within(Owner::TitleCopies, || {
            assert_eq!(scoped_or(Owner::SharedBuffers), Owner::TitleCopies);
            within(Owner::Windows, || assert_eq!(scoped_or(Owner::SharedBuffers), Owner::Windows));
            assert_eq!(scoped_or(Owner::SharedBuffers), Owner::TitleCopies);
        });
        assert_eq!(scoped_or(Owner::SharedBuffers), Owner::SharedBuffers);
    }

    /// A buffer and a heap are counted when made, in their groups, and taken
    /// off when they go, on the software device (no card needed). They are
    /// counted as `Other`, which no other test counts, so the figures are
    /// exact.
    #[test]
    fn a_buffer_and_a_heap_are_counted_until_they_go() {
        let Some(device) = crate::inplace::tests::warp() else { return };
        let other = |g: usize| counted()[g][Owner::Other.index()];
        let before = [other(0), other(1)];
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: 100_000,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let props = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() };
        let mut buffer: Option<ID3D12Resource> = None;
        // SAFETY: our descriptions and out pointer.
        unsafe {
            device
                .CreateCommittedResource(&props, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut buffer)
                .expect("buffer");
        }
        let buffer = buffer.expect("buffer");
        resource(&buffer, Owner::Other);
        // 100,000 bytes take two 64 KiB pages, in the PC's memory.
        assert_eq!(other(1), before[1] + (128 << 10));
        let heap_desc = D3D12_HEAP_DESC {
            SizeInBytes: 4 << 20,
            Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
            Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
            ..Default::default()
        };
        let mut made: Option<ID3D12Heap> = None;
        // SAFETY: our description and out pointer.
        unsafe { device.CreateHeap(&heap_desc, &mut made) }.expect("heap");
        let made = made.expect("heap");
        heap(&made, Owner::Other);
        assert_eq!(other(0), before[0] + (4 << 20));
        drop(buffer);
        assert_eq!(other(1), before[1]);
        drop(made);
        assert_eq!(other(0), before[0]);
    }
}
