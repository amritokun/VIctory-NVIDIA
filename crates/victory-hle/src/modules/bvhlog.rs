//! `XboxBvhBuilder.dll` (the title's own ray-tracing structure builder):
//! with `VICTORY_BVH_LOG=1` the title's imports of its batched build and
//! rehydration are bound to the functions here, which note what the title
//! asks to build and call the title's own functions unchanged. Every five
//! seconds a line sums it up: structures built and refit by level, their
//! geometries, triangles and boxes, build flags, vertex and index formats;
//! the first few bottom-level builds are written out in full.
//!
//! What for: whether the layer could build the host's own ray-tracing
//! structures from the same inputs (the batched description starts with the
//! standard D3D12 build description: geometry by vertex and index buffer
//! addresses, instances by address). Off, nothing is bound differently.
//!
//! The layouts are those of the public D3D12 ray-tracing API; the batched
//! description adds a postbuild-info count and list and a stream of
//! options (32 bytes) after the standard description.
#![allow(non_snake_case)]
// Title code calls these through its import table.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use victory_loader::{ImportResolver, Provenance, Resolution};
use victory_pe::ImportSymbol;

/// The DLL the title ships its builder in.
pub const BUILDER_DLL: &str = "XboxBvhBuilder.dll";

const BUILD: &str = "?BuildRaytracingAccelerationStructureBatched2X@XboxBvhBuilder@@QEAAXPEAUID3D12GraphicsCommandList6@@IPEBUD3D12XBOX_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_BATCHED_DESC2@@@Z";
const REHYDRATE: &str = "?RehydrateRaytracingAccelerationStructureBatched2X@XboxBvhBuilder@@QEAAJPEAUID3D12GraphicsCommandList8@@IPEBUD3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC@@PEB_K@Z";

/// `D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Inputs {
    kind: u32,
    flags: u32,
    count: u32,
    layout: u32,
    /// Instances' GPU address (top level), or the geometries (an array, or
    /// an array of pointers to them, as `layout` says).
    descs: u64,
}

/// `D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Build {
    dest: u64,
    inputs: Inputs,
    source: u64,
    scratch: u64,
}

/// The batched description: the standard one, then what the console adds.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Batched {
    build: Build,
    postbuild_count: u32,
    postbuild: usize,
    options_size: usize,
    options: usize,
}

/// `D3D12_RAYTRACING_GEOMETRY_DESC` (triangles; boxes share the start:
/// count, address, stride).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Geometry {
    kind: u32,
    flags: u32,
    transform: u64,
    index_format: u32,
    vertex_format: u32,
    index_count: u32,
    vertex_count: u32,
    index_buffer: u64,
    vertex_buffer: u64,
    vertex_stride: u64,
}

const _: () = assert!(size_of::<Inputs>() == 24);
const _: () = assert!(size_of::<Build>() == 48);
const _: () = assert!(size_of::<Batched>() == 80);
const _: () = assert!(size_of::<Geometry>() == 56);

const TOP: u32 = 0;
const ARRAY_OF_POINTERS: u32 = 1;
const PERFORM_UPDATE: u32 = 0x20;
const AABBS: u32 = 1;

type BuildFn = unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *const Batched);
type RehydrateFn = unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *const Build, *const u64) -> i32;

static ORIGINALS: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];

/// Whether `VICTORY_BVH_LOG=1`.
pub fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTORY_BVH_LOG").is_ok_and(|v| v.trim() == "1"))
}

/// Binds the title's imports of [`BUILDER_DLL`]'s batched build and
/// rehydration to the functions here when [`on`]; otherwise as `inner` does.
pub struct Interpose<'a> {
    pub inner: &'a dyn ImportResolver,
}

impl ImportResolver for Interpose<'_> {
    fn resolve(&self, dll: &str, symbol: &ImportSymbol) -> Resolution {
        let found = self.inner.resolve(dll, symbol);
        if !dll.eq_ignore_ascii_case(BUILDER_DLL) || !on() {
            return found;
        }
        let (&Resolution::Found { address, .. }, ImportSymbol::Name { name, .. }) = (&found, symbol) else {
            return found;
        };
        let (i, ours) = match name.as_str() {
            BUILD => (0, build as *const () as usize),
            REHYDRATE => (1, rehydrate as *const () as usize),
            _ => return found,
        };
        ORIGINALS[i].store(address, Relaxed);
        tracing::info!(name = name.as_str(), "VICTORY_BVH_LOG: the title's builder call goes through ours");
        Resolution::Found { address: ours, provenance: Provenance::Hle }
    }
}

/// What was asked since the last line.
#[derive(Default, Debug, PartialEq)]
struct Sums {
    calls: u64,
    /// Built, refit (PERFORM_UPDATE): top level, bottom level.
    top: [u64; 2],
    bottom: [u64; 2],
    instances: u64,
    triangle_geometries: u64,
    box_geometries: u64,
    triangles: u64,
    boxes: u64,
    indexed: u64,
    transformed: u64,
    /// Flags of the bottom levels' inputs, by bit (0-7).
    flags: [u64; 8],
    /// Vertex formats and index formats seen (DXGI numbers), and how often.
    vertex_formats: Vec<(u32, u64)>,
    index_formats: Vec<(u32, u64)>,
    rehydrations: u64,
    rehydrated: u64,
}

fn tally(list: &mut Vec<(u32, u64)>, key: u32) {
    match list.iter_mut().find(|e| e.0 == key) {
        Some(e) => e.1 += 1,
        None => list.push((key, 1)),
    }
}

impl Sums {
    /// Adds one build of `inputs`, whose geometries are `geometries`.
    fn add(&mut self, inputs: &Inputs, geometries: &[Geometry]) {
        let update = usize::from(inputs.flags & PERFORM_UPDATE != 0);
        if inputs.kind == TOP {
            self.top[update] += 1;
            self.instances += u64::from(inputs.count);
            return;
        }
        self.bottom[update] += 1;
        for bit in 0..8 {
            if inputs.flags & 1 << bit != 0 {
                self.flags[bit] += 1;
            }
        }
        for g in geometries {
            if g.kind == AABBS {
                self.box_geometries += 1;
                // The box count is the first eight bytes after the flags.
                self.boxes += g.transform;
                continue;
            }
            self.triangle_geometries += 1;
            let indexed = g.index_buffer != 0 && g.index_count != 0;
            self.triangles += u64::from(if indexed { g.index_count } else { g.vertex_count } / 3);
            self.indexed += u64::from(indexed);
            self.transformed += u64::from(g.transform != 0);
            tally(&mut self.vertex_formats, g.vertex_format);
            if indexed {
                tally(&mut self.index_formats, g.index_format);
            }
        }
    }
}

struct State {
    sums: Sums,
    since: std::time::Instant,
    /// Bottom levels written out in full so far.
    shown: u32,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// The geometries of a bottom level's inputs, read from title memory.
///
/// # Safety
/// `inputs` comes from the title's call: `descs` and `count` describe its
/// geometries as `layout` says.
unsafe fn geometries(inputs: &Inputs) -> Vec<Geometry> {
    if inputs.kind == TOP || inputs.descs == 0 {
        return Vec::new();
    }
    let n = inputs.count as usize;
    // SAFETY: as the function's contract says.
    unsafe {
        if inputs.layout == ARRAY_OF_POINTERS {
            let pointers = std::slice::from_raw_parts(inputs.descs as *const *const Geometry, n);
            pointers.iter().filter(|p| !p.is_null()).map(|&p| *p).collect()
        } else {
            std::slice::from_raw_parts(inputs.descs as *const Geometry, n).to_vec()
        }
    }
}

fn note(f: impl FnOnce(&mut Sums, &mut u32)) {
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let state = state.get_or_insert_with(|| State { sums: Sums::default(), since: std::time::Instant::now(), shown: 0 });
    f(&mut state.sums, &mut state.shown);
    if state.since.elapsed() < std::time::Duration::from_secs(5) {
        return;
    }
    let s = std::mem::take(&mut state.sums);
    let seconds = state.since.elapsed().as_secs_f64();
    state.since = std::time::Instant::now();
    tracing::info!(
        "VICTORY_BVH_LOG, {seconds:.1} s: {} batched calls; top levels {} built, {} refit ({} instances); bottom levels {} built, \
         {} refit: {} triangle geometries ({} triangles, {} indexed, {} with a transform), {} box geometries ({} boxes); \
         bottom-level flags by bit {:?}; vertex formats {:?}; index formats {:?}; {} rehydrations of {} structures",
        s.calls,
        s.top[0],
        s.top[1],
        s.instances,
        s.bottom[0],
        s.bottom[1],
        s.triangle_geometries,
        s.triangles,
        s.indexed,
        s.transformed,
        s.box_geometries,
        s.boxes,
        s.flags,
        s.vertex_formats,
        s.index_formats,
        s.rehydrations,
        s.rehydrated
    );
}

extern "C" fn build(this: *mut c_void, list: *mut c_void, count: u32, descs: *const Batched) {
    if !descs.is_null() && count != 0 {
        // SAFETY: the title's own descriptions, `count` of them.
        let batch = unsafe { std::slice::from_raw_parts(descs, count as usize) };
        note(|sums, shown| {
            sums.calls += 1;
            for d in batch {
                // SAFETY: the title's own inputs.
                let geometries = unsafe { geometries(&d.build.inputs) };
                if d.build.inputs.kind != TOP && *shown < 4 {
                    *shown += 1;
                    tracing::info!(inputs = ?d.build.inputs, dest = format_args!("{:#x}", d.build.dest), source = format_args!("{:#x}", d.build.source), options = d.options_size, geometries = ?geometries.iter().take(4).collect::<Vec<_>>(), "VICTORY_BVH_LOG: a bottom level");
                }
                sums.add(&d.build.inputs, &geometries);
            }
        });
    }
    let original = ORIGINALS[0].load(Relaxed);
    if original != 0 {
        // SAFETY: the title's own function, with its own arguments.
        unsafe { std::mem::transmute::<usize, BuildFn>(original)(this, list, count, descs) }
    }
}

extern "C" fn rehydrate(this: *mut c_void, list: *mut c_void, count: u32, descs: *const Build, sizes: *const u64) -> i32 {
    note(|sums, _| {
        sums.rehydrations += 1;
        sums.rehydrated += u64::from(count);
    });
    let original = ORIGINALS[1].load(Relaxed);
    if original == 0 {
        return 0x8000_4005u32 as i32;
    }
    // SAFETY: the title's own function, with its own arguments.
    unsafe { std::mem::transmute::<usize, RehydrateFn>(original)(this, list, count, descs, sizes) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn triangles(index_count: u32, vertex_count: u32, indexed: bool) -> Geometry {
        Geometry {
            kind: 0,
            flags: 1,
            transform: 0,
            index_format: 42,
            vertex_format: 6,
            index_count,
            vertex_count,
            index_buffer: if indexed { 0x1000 } else { 0 },
            vertex_buffer: 0x2000,
            vertex_stride: 12,
        }
    }

    #[test]
    fn builds_are_summed_by_level_and_update() {
        let mut s = Sums::default();
        s.add(&Inputs { kind: TOP, flags: 0, count: 300, layout: 0, descs: 0x10 }, &[]);
        s.add(&Inputs { kind: TOP, flags: PERFORM_UPDATE, count: 200, layout: 0, descs: 0x10 }, &[]);
        let bottom = Inputs { kind: 1, flags: 0x1 | 0x4, count: 2, layout: 0, descs: 0x10 };
        s.add(&bottom, &[triangles(30, 12, true), triangles(0, 9, false)]);
        let refit = Inputs { flags: PERFORM_UPDATE | 0x1, ..bottom };
        let aabbs = Geometry { kind: AABBS, transform: 5, ..triangles(0, 0, false) };
        s.add(&refit, &[aabbs]);
        assert_eq!((s.top, s.bottom, s.instances), ([1, 1], [1, 1], 500));
        assert_eq!((s.triangle_geometries, s.triangles, s.indexed), (2, 13, 1));
        assert_eq!((s.box_geometries, s.boxes), (1, 5));
        assert_eq!(s.flags[0], 2);
        assert_eq!(s.flags[2], 1);
        assert_eq!(s.flags[5], 1);
        assert_eq!(s.vertex_formats, [(6, 2)]);
        assert_eq!(s.index_formats, [(42, 1)]);
    }

    #[test]
    fn geometries_are_read_as_an_array_or_through_pointers() {
        let g = [triangles(3, 3, true), triangles(6, 6, true)];
        let array = Inputs { kind: 1, flags: 0, count: 2, layout: 0, descs: g.as_ptr() as u64 };
        // SAFETY: two geometries at that address.
        assert_eq!(unsafe { geometries(&array) }.len(), 2);
        let pointers = [&g[1] as *const Geometry, &g[0] as *const Geometry];
        let through = Inputs { layout: ARRAY_OF_POINTERS, descs: pointers.as_ptr() as u64, ..array };
        // SAFETY: two pointers to geometries.
        let read = unsafe { geometries(&through) };
        assert_eq!((read[0].index_count, read[1].index_count), (6, 3));
        let top = Inputs { kind: TOP, ..array };
        // SAFETY: a top level's descriptions are not read.
        assert!(unsafe { geometries(&top) }.is_empty());
    }

    #[test]
    fn other_dlls_and_names_bind_as_before() {
        struct Fixed;
        impl ImportResolver for Fixed {
            fn resolve(&self, _: &str, _: &ImportSymbol) -> Resolution {
                Resolution::Found { address: 0x1234, provenance: Provenance::Title }
            }
        }
        let interposed = Interpose { inner: &Fixed };
        let other = ImportSymbol::Name { hint: 0, name: "?Set64BitMortonCodes@XboxBvhBuilder@@QEAAX_N@Z".into() };
        let Resolution::Found { address, .. } = interposed.resolve(BUILDER_DLL, &other) else {
            panic!("found");
        };
        assert_eq!(address, 0x1234);
    }
}
