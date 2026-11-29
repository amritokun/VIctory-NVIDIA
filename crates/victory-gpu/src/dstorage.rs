//! Optional PC DirectStorage file I/O for the console DirectStorage HLE.
//!
//! Windows DirectStorage can move file bytes into ordinary memory without a
//! GPU device. The console's zlib and BCPack streams are not PC DirectStorage
//! compression formats, so this module queues only the source read; the HLE's
//! existing decoders still produce the destination. A request uses a reusable
//! worker staging buffer, except an uncompressed contiguous destination which
//! DirectStorage can fill directly. Every failure returns to the HLE's Win32
//! path, including API, format, alignment and end-of-file failures.

use std::ffi::{c_char, c_void};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

/// DirectStorage's own staging allocation. The HLE separately bounds the
/// reusable source buffers held by its workers.
pub const STAGING_BYTES: u32 = 32 << 20;
/// Keep individual native requests comfortably below the runtime staging size.
pub const MAX_REQUEST_BYTES: usize = 16 << 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Capabilities {
    pub available: bool,
    pub staging_bytes: u32,
    pub max_request_bytes: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Fallback,
    Staging,
    Direct,
}

/// The part of a console request needed to choose a representable PC request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RequestShape {
    pub source_size: usize,
    pub destination_size: usize,
    pub memory_source: bool,
    pub page_destination: bool,
    pub compressed: bool,
    pub supported_options: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Policy {
    pub enabled: bool,
    pub max_request_bytes: usize,
}

impl Policy {
    pub const DEFAULT: Self = Self {
        enabled: true,
        max_request_bytes: MAX_REQUEST_BYTES,
    };

    pub fn route(self, request: RequestShape) -> Route {
        if !self.enabled
            || !request.supported_options
            || request.memory_source
            || request.source_size == 0
            || request.source_size > self.max_request_bytes
        {
            return Route::Fallback;
        }
        if !request.compressed && !request.page_destination && request.source_size == request.destination_size {
            Route::Direct
        } else {
            Route::Staging
        }
    }
}

/// The process policy, off only when `VICTORY_DSTORAGE_NATIVE=0`.
pub fn policy() -> &'static Policy {
    static POLICY: OnceLock<Policy> = OnceLock::new();
    POLICY.get_or_init(|| {
        let enabled = std::env::var_os("VICTORY_DSTORAGE_NATIVE").is_none_or(|v| v != "0");
        tracing::info!(enabled, "dstorage: PC DirectStorage file I/O (VICTORY_DSTORAGE_NATIVE)");
        Policy { enabled, ..Policy::DEFAULT }
    })
}

pub fn capabilities() -> Capabilities {
    factory().map_or_else(Capabilities::default, |_| Capabilities {
        available: true,
        staging_bytes: STAGING_BYTES,
        max_request_bytes: MAX_REQUEST_BYTES,
    })
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

impl Guid {
    const fn new(data1: u32, data2: u16, data3: u16, data4: [u8; 8]) -> Self {
        Self { data1, data2, data3, data4 }
    }
}

const FACTORY_IID: Guid = Guid::new(0x6924_ea0c, 0xc3cd, 0x4826, [0xb1, 0x0a, 0xf6, 0x4f, 0x4e, 0xd9, 0x27, 0xc1]);
const FILE_IID: Guid = Guid::new(0x5de9_5e7b, 0x955a, 0x4868, [0xa7, 0x3c, 0x24, 0x3b, 0x29, 0xf4, 0xb8, 0xda]);
const QUEUE_IID: Guid = Guid::new(0xcfdb_d83f, 0x9e06, 0x4fda, [0x8e, 0xa5, 0x69, 0x04, 0x21, 0x37, 0xf4, 0x9b]);
const STATUS_IID: Guid = Guid::new(0x8239_7587, 0x7cd5, 0x453b, [0xa0, 0x2e, 0x31, 0x37, 0x9b, 0xd6, 0x46, 0x56]);

type HResult = i32;
type CreateFactory = unsafe extern "system" fn(*const Guid, *mut *mut c_void) -> HResult;
type CreateQueue = unsafe extern "system" fn(*mut c_void, *const QueueDesc, *const Guid, *mut *mut c_void) -> HResult;
type OpenFile = unsafe extern "system" fn(*mut c_void, *const u16, *const Guid, *mut *mut c_void) -> HResult;
type CreateStatus = unsafe extern "system" fn(*mut c_void, u32, *const c_char, *const Guid, *mut *mut c_void) -> HResult;
type SetStaging = unsafe extern "system" fn(*mut c_void, u32) -> HResult;
type EnqueueRequest = unsafe extern "system" fn(*mut c_void, *const NativeRequest);
type EnqueueStatus = unsafe extern "system" fn(*mut c_void, *mut c_void, u32);
type Submit = unsafe extern "system" fn(*mut c_void);
type IsComplete = unsafe extern "system" fn(*mut c_void, u32) -> bool;
type GetResult = unsafe extern "system" fn(*mut c_void, u32) -> HResult;
type Close = unsafe extern "system" fn(*mut c_void);
type Release = unsafe extern "system" fn(*mut c_void) -> u32;

const FACTORY_CREATE_FILE: usize = 3;
const FACTORY_CREATE_QUEUE: usize = 4;
const FACTORY_CREATE_STATUS: usize = 5;
const FACTORY_SET_STAGING: usize = 7;
const QUEUE_ENQUEUE_REQUEST: usize = 3;
const QUEUE_ENQUEUE_STATUS: usize = 4;
const QUEUE_SUBMIT: usize = 5;
const QUEUE_CLOSE: usize = 7;
const FILE_CLOSE: usize = 3;
const STATUS_IS_COMPLETE: usize = 3;
const STATUS_GET_RESULT: usize = 4;
const COM_RELEASE: usize = 2;

struct Api {
    create_factory: CreateFactory,
}

struct Factory {
    object: *mut c_void,
}

// SAFETY: DirectStorage's factory is thread-safe; it is retained for the
// process lifetime and every object keeps the factory alive.
unsafe impl Send for Factory {}
unsafe impl Sync for Factory {}

#[repr(C)]
struct QueueDesc {
    source_type: u64,
    capacity: u16,
    priority: i8,
    name: *const c_char,
    device: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SourceFile {
    source: *mut c_void,
    offset: u64,
    size: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SourceMemory {
    source: *const c_void,
    size: u32,
}

#[repr(C)]
union Source {
    file: SourceFile,
    memory: SourceMemory,
    storage: [u64; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct DestinationMemory {
    buffer: *mut c_void,
    size: u32,
}

#[repr(C)]
union Destination {
    memory: DestinationMemory,
    storage: [u64; 7],
}

/// PC `DSTORAGE_REQUEST`; the destination union is large enough for tiled
/// destinations even though this module only submits memory destinations.
#[repr(C)]
struct NativeRequest {
    options: u64,
    source: Source,
    destination: Destination,
    uncompressed_size: u32,
    cancellation_tag: u64,
    name: *const c_char,
}

/// A DirectStorage file object. The HLE owns the corresponding console file
/// reference for at least as long as this object.
pub struct NativeFile {
    factory: &'static Factory,
    object: *mut c_void,
}

// SAFETY: DirectStorage file objects may be used by concurrent queues.
unsafe impl Send for NativeFile {}
unsafe impl Sync for NativeFile {}

impl NativeFile {
    pub fn open(path: &[u16]) -> Option<Self> {
        static ANNOUNCED: AtomicBool = AtomicBool::new(false);
        let Some(factory) = factory() else {
            if !ANNOUNCED.swap(true, Ordering::Relaxed) {
                tracing::info!("dstorage: PC DirectStorage unavailable; using the HLE read path");
            }
            return None;
        };
        let wide: Vec<u16> = path.iter().copied().chain([0]).collect();
        let mut object = std::ptr::null_mut();
        // SAFETY: the factory is alive, `wide` is NUL terminated, and `object`
        // receives a new reference on success.
        let hr = unsafe {
            let open: OpenFile = std::mem::transmute(*factory.object.cast::<*const *const ()>().add(FACTORY_CREATE_FILE));
            open(factory.object, wide.as_ptr(), &FILE_IID, &mut object)
        };
        if hr < 0 || object.is_null() {
            if !object.is_null() {
                // SAFETY: a non-null output owns a reference even on failure.
                unsafe { release(object) };
            }
            return None;
        }
        if !ANNOUNCED.swap(true, Ordering::Relaxed) {
            tracing::info!(staging_bytes = STAGING_BYTES, max_request_bytes = MAX_REQUEST_BYTES, "dstorage: PC DirectStorage file I/O enabled");
        }
        Some(Self { factory, object })
    }
}

impl Drop for NativeFile {
    fn drop(&mut self) {
        // SAFETY: this object owns one reference and no submitted request can
        // still use it after the HLE releases its file reference.
        unsafe {
            let close: Close = std::mem::transmute(*self.object.cast::<*const *const ()>().add(FILE_CLOSE));
            let release: Release = std::mem::transmute(*self.object.cast::<*const *const ()>().add(COM_RELEASE));
            close(self.object);
            release(self.object);
        }
    }
}

fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(|| {
        // SAFETY: a system DLL name with a restricted search path; the module
        // is deliberately retained for the process lifetime.
        let name: Vec<u16> = "dstorage.dll".encode_utf16().chain([0]).collect();
        let module = unsafe { LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
        if module.is_null() {
            return None;
        }
        // SAFETY: the module is retained above.
        let create = unsafe { GetProcAddress(module, c"DStorageCreateFactory".as_ptr().cast::<u8>()) };
        let create = create?;
        Some(Api {
            // SAFETY: this is the exported DStorageCreateFactory signature.
            create_factory: unsafe { std::mem::transmute::<*const (), CreateFactory>(create as *const ()) },
        })
    })
    .as_ref()
}

fn factory() -> Option<&'static Factory> {
    static FACTORY: OnceLock<Option<Factory>> = OnceLock::new();
    FACTORY
        .get_or_init(|| {
            let api = api()?;
            let mut object = std::ptr::null_mut();
            // SAFETY: the export has the factory signature and `object`
            // receives a new reference on success.
            let hr = unsafe { (api.create_factory)(&FACTORY_IID, &mut object) };
            if hr < 0 || object.is_null() {
                return None;
            }
            let factory = Factory { object };
            // Staging must be configured before files and queues are created.
            // SAFETY: the factory is newly created and has no children.
            let set_staging: SetStaging = unsafe { std::mem::transmute(*object.cast::<*const *const ()>().add(FACTORY_SET_STAGING)) };
            if unsafe { set_staging(object, STAGING_BYTES) } < 0 {
                // SAFETY: the failed factory owns one reference.
                unsafe {
                    let release: Release = std::mem::transmute(*object.cast::<*const *const ()>().add(COM_RELEASE));
                    release(object);
                }
                return None;
            }
            Some(factory)
        })
        .as_ref()
}

/// One native queue and status entry per HLE worker. A worker waits for the
/// status before returning, so the entry and queue can be reused immediately.
struct Worker {
    queue: *mut c_void,
    status: *mut c_void,
}

// SAFETY: a Worker is confined to one HLE worker thread.
unsafe impl Send for Worker {}

impl Worker {
    fn new(factory: &Factory) -> Option<Self> {
        let desc = QueueDesc {
            source_type: 0,
            capacity: 128,
            priority: 0,
            name: c"victory".as_ptr(),
            device: std::ptr::null_mut(),
        };
        let mut queue = std::ptr::null_mut();
        let mut status = std::ptr::null_mut();
        // SAFETY: the factory is alive and both outputs receive references.
        let created = unsafe {
            let create_queue: CreateQueue = std::mem::transmute(*factory.object.cast::<*const *const ()>().add(FACTORY_CREATE_QUEUE));
            let create_status: CreateStatus = std::mem::transmute(*factory.object.cast::<*const *const ()>().add(FACTORY_CREATE_STATUS));
            create_queue(factory.object, &desc, &QUEUE_IID, &mut queue) >= 0
                && !queue.is_null()
                && create_status(factory.object, 1, c"victory".as_ptr(), &STATUS_IID, &mut status) >= 0
                && !status.is_null()
        };
        if created {
            Some(Self { queue, status })
        } else {
            if !queue.is_null() {
                // SAFETY: a partially created queue owns one reference.
                unsafe { release(queue) };
            }
            if !status.is_null() {
                // SAFETY: a partially created status array owns one reference.
                unsafe { release(status) };
            }
            None
        }
    }

    fn read(&self, file: &NativeFile, out: &mut [u8], offset: u64) -> Result<(), HResult> {
        // SAFETY: zeroed request data is valid; the unions are then initialised
        // with the memory/file arms selected by the zeroed options.
        let mut request: NativeRequest = unsafe { std::mem::zeroed() };
        request.source.file = SourceFile {
            source: file.object,
            offset,
            size: out.len() as u32,
        };
        request.destination.memory = DestinationMemory {
            buffer: out.as_mut_ptr().cast(),
            size: out.len() as u32,
        };
        // SAFETY: the queue, file and status are alive, and `out` stays valid
        // until the status below reports completion.
        unsafe {
            let enqueue: EnqueueRequest = std::mem::transmute(*self.queue.cast::<*const *const ()>().add(QUEUE_ENQUEUE_REQUEST));
            let enqueue_status: EnqueueStatus = std::mem::transmute(*self.queue.cast::<*const *const ()>().add(QUEUE_ENQUEUE_STATUS));
            let submit: Submit = std::mem::transmute(*self.queue.cast::<*const *const ()>().add(QUEUE_SUBMIT));
            enqueue(self.queue, &request);
            enqueue_status(self.queue, self.status, 0);
            submit(self.queue);
        }
        let mut spins = 0;
        loop {
            // SAFETY: this worker owns the status array and entry zero.
            let complete = unsafe {
                let is_complete: IsComplete = std::mem::transmute(*self.status.cast::<*const *const ()>().add(STATUS_IS_COMPLETE));
                is_complete(self.status, 0)
            };
            if complete {
                break;
            }
            if spins < 128 {
                spins += 1;
                std::thread::yield_now();
            } else {
                std::thread::sleep(Duration::from_micros(50));
            }
        }
        // SAFETY: entry zero is complete and remains owned by this worker.
        unsafe {
            let result: GetResult = std::mem::transmute(*self.status.cast::<*const *const ()>().add(STATUS_GET_RESULT));
            let hr = result(self.status, 0);
            if hr < 0 { Err(hr) } else { Ok(()) }
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // SAFETY: this worker owns both references and has no request in flight.
        unsafe {
            let close: Close = std::mem::transmute(*self.queue.cast::<*const *const ()>().add(QUEUE_CLOSE));
            close(self.queue);
            release(self.queue);
            release(self.status);
        }
    }
}

thread_local! {
    static WORKER: std::cell::OnceCell<Option<Worker>> = const { std::cell::OnceCell::new() };
}

static ATTEMPTS: AtomicU64 = AtomicU64::new(0);
static SUCCESSES: AtomicU64 = AtomicU64::new(0);
static FALLBACKS: AtomicU64 = AtomicU64::new(0);
static WARNED: AtomicBool = AtomicBool::new(false);
static ANNOUNCED_SUCCESS: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub attempts: u64,
    pub successes: u64,
    pub fallbacks: u64,
}

pub fn stats() -> Stats {
    Stats {
        attempts: ATTEMPTS.load(Ordering::Relaxed),
        successes: SUCCESSES.load(Ordering::Relaxed),
        fallbacks: FALLBACKS.load(Ordering::Relaxed),
    }
}

/// Queues one native read. `None` means the HLE must perform its normal read;
/// a native error never changes the request's completion semantics.
pub fn read(file: &NativeFile, out: &mut [u8], offset: u64) -> Option<()> {
    if out.is_empty() || out.len() > MAX_REQUEST_BYTES {
        return None;
    }
    ATTEMPTS.fetch_add(1, Ordering::Relaxed);
    WORKER.with(|slot| {
        let worker = slot.get_or_init(|| Worker::new(file.factory)).as_ref()?;
        match worker.read(file, out, offset) {
            Ok(()) => {
                SUCCESSES.fetch_add(1, Ordering::Relaxed);
                if !ANNOUNCED_SUCCESS.swap(true, Ordering::Relaxed) {
                    tracing::info!("dstorage: first native read completed");
                }
                Some(())
            }
            Err(hr) => {
                FALLBACKS.fetch_add(1, Ordering::Relaxed);
                if !WARNED.swap(true, Ordering::Relaxed) {
                    tracing::warn!(hr = format_args!("{hr:#010x}"), "dstorage: native read failed; using the HLE read path");
                }
                None
            }
        }
    })
}

// SAFETY: COM objects keep their vtable first and these are their IUnknown
// release slots.
unsafe fn release(object: *mut c_void) {
    let release: Release = unsafe { std::mem::transmute(*object.cast::<*const *const ()>().add(COM_RELEASE)) };
    unsafe { release(object) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::ffi::OsStrExt;

    fn shape(source_size: usize, destination_size: usize) -> RequestShape {
        RequestShape {
            source_size,
            destination_size,
            memory_source: false,
            page_destination: false,
            compressed: false,
            supported_options: true,
        }
    }

    #[test]
    fn policy_prefers_direct_uncompressed_and_staged_compressed_reads() {
        let policy = Policy::DEFAULT;
        assert_eq!(policy.route(shape(4096, 4096)), Route::Direct);
        assert_eq!(policy.route(shape(4096, 8192)), Route::Staging);
        let mut compressed = shape(4096, 8192);
        compressed.compressed = true;
        assert_eq!(policy.route(compressed), Route::Staging);
        let mut pages = shape(4096, 4096);
        pages.page_destination = true;
        assert_eq!(policy.route(pages), Route::Staging);
    }

    #[test]
    fn policy_falls_back_when_a_request_cannot_be_represented() {
        let policy = Policy::DEFAULT;
        for request in [
            RequestShape { memory_source: true, ..shape(16, 16) },
            RequestShape { supported_options: false, ..shape(16, 16) },
            shape(0, 0),
            shape(MAX_REQUEST_BYTES + 1, MAX_REQUEST_BYTES + 1),
        ] {
            assert_eq!(policy.route(request), Route::Fallback);
        }
        assert_eq!(Policy { enabled: false, ..Policy::DEFAULT }.route(shape(16, 16)), Route::Fallback);
    }

    #[test]
    fn com_slots_match_directstorage() {
        assert_eq!((FACTORY_CREATE_FILE, FACTORY_CREATE_QUEUE, FACTORY_CREATE_STATUS, FACTORY_SET_STAGING), (3, 4, 5, 7));
        assert_eq!((QUEUE_ENQUEUE_REQUEST, QUEUE_ENQUEUE_STATUS, QUEUE_SUBMIT, QUEUE_CLOSE), (3, 4, 5, 7));
        assert_eq!((STATUS_IS_COMPLETE, STATUS_GET_RESULT, FILE_CLOSE, COM_RELEASE), (3, 4, 3, 2));
    }

    #[test]
    fn native_request_layout_matches_pc_directstorage() {
        assert_eq!(size_of::<NativeRequest>(), 0x70);
        assert_eq!(std::mem::offset_of!(NativeRequest, source), 8);
        assert_eq!(std::mem::offset_of!(NativeRequest, destination), 32);
        assert_eq!(std::mem::offset_of!(NativeRequest, uncompressed_size), 88);
        assert_eq!(std::mem::offset_of!(NativeRequest, cancellation_tag), 96);
        assert_eq!(std::mem::offset_of!(NativeRequest, name), 104);
        assert_eq!(size_of::<QueueDesc>(), 32);
    }

    /// Synthetic parity check on a machine with the Windows DirectStorage
    /// runtime. No title data or GPU device is involved.
    #[test]
    #[ignore = "requires the Windows DirectStorage runtime and a storage device"]
    fn native_worker_reads_synthetic_bytes_and_reports_eof() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("synthetic.bin");
        let bytes: Vec<u8> = (0..65_537usize).map(|i| (i * 17 + i / 251) as u8).collect();
        std::fs::write(&path, &bytes).unwrap();
        let wide: Vec<u16> = path.as_os_str().encode_wide().collect();
        assert!(factory().is_some(), "DirectStorage factory unavailable");
        let file = NativeFile::open(&wide).expect("DirectStorage file");
        let factory = file.factory;
        let worker = Worker::new(factory).expect("DirectStorage queue");
        let mut out = vec![0; 8193];
        assert!(worker.read(&file, &mut out, 239).is_ok());
        assert_eq!(&out[..], &bytes[239..239 + out.len()]);
        assert!(worker.read(&file, &mut [0; 16], bytes.len() as u64 + 1).is_err());
    }
}
