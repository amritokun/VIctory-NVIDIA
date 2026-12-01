//! A copy on a fast disk of what the title reads from a slow one
//! (`VICTORY_SSD_MIRROR=<folder on the fast disk>`, off unless set;
//! `VICTORY_SSD_MIRROR_GB=<n>` bounds what it may hold, 16 by default).
//!
//! Why: the title streams as the console does, in tens of thousands of small
//! reads all over files of tens of gigabytes. On a PC whose dump lies on a
//! hard disk (measured 2026-11-28 with `VICTORY_DSTORAGE_LOG`: Ryzen 5 3600,
//! 16 GB, 7200 rpm disk) one session asked for 105,759 reads, 2.9 GB in all,
//! 39,603 of them in a file of 71 GB; the disk did about 170 a second, a read
//! waited 3 to 10 s on average and up to 42 s, and at scene changes the title
//! stood 220 ms of a 283 ms frame without submitting anything while 9,991
//! textures waited. The whole dump does not fit on that PC's SSD; what one
//! session reads of it does, many times over.
//!
//! How: each source file of [`SMALLEST`] or more that is not on the fast
//! disk already gets a sparse file of its own length there. A read whose
//! [`BLOCK`]s were all read before is served from that file. Any other read
//! takes the whole blocks around it from the source (one read, a little
//! longer: next to nothing on a disk that has already moved its head there),
//! gives the title its bytes and keeps the blocks. So the first visit of a
//! place is as slow as before, every later one is read from the fast disk,
//! and the space taken is that of the blocks read.
//!
//! What keeps it right:
//! - A block counts as held only in the map, and the map is written only
//!   after the blocks it names were flushed to the disk ([`Mirror::flush`]).
//!   A crash or a power cut loses at most the last seconds of blocks, which
//!   are read from the source again; it cannot make the map name a block
//!   whose bytes never reached the disk.
//! - The map names the source's length and time of last change; a source
//!   that differs starts an empty mirror.
//! - Whatever fails on the fast disk's side (no room, a failed read or
//!   write) leaves the read to the source, as without this module.
//! - Two threads that miss the same block both read it from the source and
//!   write the same bytes; the block is marked once its write returned.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::os::windows::fs::FileExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// What is kept or not as a whole.
const BLOCK: u64 = 64 << 10;
/// Files below this are left alone: the host's file cache holds them.
const SMALLEST: u64 = 64 << 20;
/// Reads above this go to the source and are not kept (the buffer a thread
/// keeps for the blocks around a read is at most this, and a block more).
const MOST: usize = 16 << 20;
const MAGIC: &[u8; 8] = b"VSSDMIR1";
const HEADER: usize = 32;

/// How much all mirrors together may hold, and hold.
pub(crate) struct Budget {
    limit: u64,
    held: AtomicU64,
}

impl Budget {
    pub(crate) fn new(limit: u64) -> Arc<Budget> {
        Arc::new(Budget { limit, held: AtomicU64::new(0) })
    }
}

/// One source file's copy.
pub(crate) struct Mirror {
    copy: File,
    map_path: PathBuf,
    len: u64,
    modified: u64,
    /// A bit a block: held, its bytes written to `copy`.
    bits: Box<[AtomicU64]>,
    /// Blocks were marked since the map was last written.
    dirty: AtomicBool,
    /// Nothing more is kept (a write failed): reads of held blocks go on.
    stopped: AtomicBool,
    budget: Arc<Budget>,
    hits: AtomicU64,
    hit_bytes: AtomicU64,
    misses: AtomicU64,
    miss_bytes: AtomicU64,
}

thread_local! {
    /// The blocks around a read that is being kept.
    static AROUND: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn read_all(file: &File, out: &mut [u8], offset: u64) -> io::Result<()> {
    let mut done = 0;
    while done < out.len() {
        match file.seek_read(&mut out[done..], offset + done as u64)? {
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            n => done += n,
        }
    }
    Ok(())
}

fn write_all(file: &File, bytes: &[u8], offset: u64) -> io::Result<()> {
    let mut done = 0;
    while done < bytes.len() {
        match file.seek_write(&bytes[done..], offset + done as u64)? {
            0 => return Err(io::ErrorKind::WriteZero.into()),
            n => done += n,
        }
    }
    Ok(())
}

/// Makes `file` sparse: its length then takes no room but where it was
/// written. Without it a file of the source's length would take all of it.
fn set_sparse(file: &File) -> io::Result<()> {
    use windows_sys::Win32::System::IO::DeviceIoControl;
    const FSCTL_SET_SPARSE: u32 = 0x0009_00C4;
    let mut returned = 0u32;
    // SAFETY: a control code without buffers, on a file we hold open.
    let ok = unsafe {
        DeviceIoControl(
            file.as_raw_handle(),
            FSCTL_SET_SPARSE,
            std::ptr::null(),
            0,
            std::ptr::null_mut(),
            0,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

impl Mirror {
    /// The mirror of a source of `len` bytes last changed at `modified`,
    /// kept in `copy_path` with its map in `map_path`: what an earlier run
    /// left there if it is of the same source, else an empty one.
    pub(crate) fn open(len: u64, modified: u64, copy_path: &Path, map_path: &Path, budget: Arc<Budget>) -> io::Result<Mirror> {
        let copy = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(copy_path)?;
        let words = len.div_ceil(BLOCK).div_ceil(64) as usize;
        let mut kept: Option<Vec<u64>> = None;
        if copy.metadata()?.len() == len
            && let Ok(map) = std::fs::read(map_path)
            && map.len() == HEADER + words * 8
            && &map[..8] == MAGIC
            && map[8..16] == BLOCK.to_le_bytes()
            && map[16..24] == len.to_le_bytes()
            && map[24..32] == modified.to_le_bytes()
        {
            kept = Some(map[HEADER..].chunks_exact(8).map(|w| u64::from_le_bytes(w.try_into().unwrap_or([0; 8]))).collect());
        }
        let bits: Box<[AtomicU64]> = match kept {
            Some(words) => words.into_iter().map(AtomicU64::new).collect(),
            None => {
                // Another source, or none yet: nothing of the old copy stays.
                let _ = std::fs::remove_file(map_path);
                copy.set_len(0)?;
                set_sparse(&copy)?;
                copy.set_len(len)?;
                (0..words).map(|_| AtomicU64::new(0)).collect()
            }
        };
        let held: u64 = bits.iter().map(|w| u64::from(w.load(Ordering::Relaxed).count_ones())).sum::<u64>() * BLOCK;
        budget.held.fetch_add(held, Ordering::Relaxed);
        Ok(Mirror {
            copy,
            map_path: map_path.to_owned(),
            len,
            modified,
            bits,
            dirty: AtomicBool::new(false),
            stopped: AtomicBool::new(false),
            budget,
            hits: AtomicU64::new(0),
            hit_bytes: AtomicU64::new(0),
            misses: AtomicU64::new(0),
            miss_bytes: AtomicU64::new(0),
        })
    }

    fn has(&self, block: u64) -> bool {
        self.bits[(block / 64) as usize].load(Ordering::Acquire) & 1 << (block % 64) != 0
    }

    /// Marks `block`; whether it was not marked before.
    fn mark(&self, block: u64) -> bool {
        let bit = 1 << (block % 64);
        self.bits[(block / 64) as usize].fetch_or(bit, Ordering::AcqRel) & bit == 0
    }

    /// Bytes held of this source.
    pub(crate) fn held(&self) -> u64 {
        self.bits.iter().map(|w| u64::from(w.load(Ordering::Relaxed).count_ones())).sum::<u64>() * BLOCK
    }

    /// Reads at `offset` as `source` does (which reads the source file the
    /// same way), from the copy where it holds all of the read.
    pub(crate) fn read(&self, out: &mut [u8], offset: u64, source: impl Fn(&mut [u8], u64) -> io::Result<usize>) -> io::Result<usize> {
        if out.is_empty() || offset >= self.len {
            return source(out, offset);
        }
        let end = (offset + out.len() as u64).min(self.len);
        let n = (end - offset) as usize;
        let (first, last) = (offset / BLOCK, (end - 1) / BLOCK);
        if (first..=last).all(|block| self.has(block)) {
            if read_all(&self.copy, &mut out[..n], offset).is_ok() {
                self.hits.fetch_add(1, Ordering::Relaxed);
                self.hit_bytes.fetch_add(n as u64, Ordering::Relaxed);
                return Ok(n);
            }
            return source(out, offset);
        }
        self.misses.fetch_add(1, Ordering::Relaxed);
        self.miss_bytes.fetch_add(n as u64, Ordering::Relaxed);
        let (from, to) = (first * BLOCK, ((last + 1) * BLOCK).min(self.len));
        if n > MOST || self.stopped.load(Ordering::Relaxed) || self.budget.held.load(Ordering::Relaxed) >= self.budget.limit {
            return source(out, offset);
        }
        let kept = AROUND.with(|around| {
            let Ok(mut around) = around.try_borrow_mut() else { return false };
            around.resize((to - from) as usize, 0);
            let mut done = 0;
            while done < around.len() {
                match source(&mut around[done..], from + done as u64) {
                    Ok(0) | Err(_) => return false,
                    Ok(read) => done += read,
                }
            }
            out[..n].copy_from_slice(&around[(offset - from) as usize..][..n]);
            if write_all(&self.copy, &around, from).is_ok() {
                let new = (first..=last).filter(|&block| self.mark(block)).count() as u64;
                self.budget.held.fetch_add(new * BLOCK, Ordering::Relaxed);
                self.dirty.store(true, Ordering::Release);
            } else if !self.stopped.swap(true, Ordering::Relaxed) {
                tracing::warn!(map = %self.map_path.display(), "ssd mirror: a write to the fast disk failed: nothing more is kept of this file");
            }
            // A buffer of the largest read is not kept for the small ones.
            if around.capacity() > 4 << 20 {
                *around = Vec::new();
            }
            true
        });
        if kept { Ok(n) } else { source(out, offset) }
    }

    /// Writes the map, after the blocks it names: their bytes are flushed to
    /// the disk first, so the map never names a block that is not there.
    pub(crate) fn flush(&self) -> io::Result<()> {
        if !self.dirty.swap(false, Ordering::AcqRel) {
            return Ok(());
        }
        let words: Vec<u64> = self.bits.iter().map(|w| w.load(Ordering::Acquire)).collect();
        let written = (|| {
            self.copy.sync_data()?;
            let mut map = Vec::with_capacity(HEADER + words.len() * 8);
            map.extend_from_slice(MAGIC);
            map.extend_from_slice(&BLOCK.to_le_bytes());
            map.extend_from_slice(&self.len.to_le_bytes());
            map.extend_from_slice(&self.modified.to_le_bytes());
            for word in &words {
                map.extend_from_slice(&word.to_le_bytes());
            }
            let fresh = self.map_path.with_extension("map.new");
            {
                let file = File::create(&fresh)?;
                write_all(&file, &map, 0)?;
                file.sync_data()?;
            }
            std::fs::rename(&fresh, &self.map_path)
        })();
        if written.is_err() {
            self.dirty.store(true, Ordering::Release);
        }
        written
    }
}

/// The folder and the bound the switches give, once.
struct Config {
    dir: PathBuf,
    budget: Arc<Budget>,
    mirrors: Mutex<HashMap<String, Option<Arc<Mirror>>>>,
}

fn config() -> Option<&'static Config> {
    static CONFIG: OnceLock<Option<Config>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            let dir = PathBuf::from(std::env::var_os("VICTORY_SSD_MIRROR").filter(|v| !v.is_empty())?);
            let gb = std::env::var("VICTORY_SSD_MIRROR_GB").ok().and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(16);
            if let Err(error) = std::fs::create_dir_all(&dir) {
                tracing::warn!(dir = %dir.display(), %error, "ssd mirror: the folder cannot be made: off");
                return None;
            }
            tracing::info!(dir = %dir.display(), gb, "ssd mirror: reads from other disks are kept here (VICTORY_SSD_MIRROR, VICTORY_SSD_MIRROR_GB)");
            Some(Config { dir, budget: Budget::new(gb << 30), mirrors: Mutex::new(HashMap::new()) })
        })
        .as_ref()
}

/// Where `file` really is (links followed), without the `\\?\` in front.
fn real_path(file: &File) -> Option<String> {
    use windows_sys::Win32::Storage::FileSystem::GetFinalPathNameByHandleW;
    let mut wide = vec![0u16; 1024];
    // SAFETY: a buffer of the length given, a file we hold open.
    let n = unsafe { GetFinalPathNameByHandleW(file.as_raw_handle(), wide.as_mut_ptr(), wide.len() as u32, 0) } as usize;
    if n == 0 || n >= wide.len() {
        return None;
    }
    let path = String::from_utf16_lossy(&wide[..n]);
    Some(path.strip_prefix(r"\\?\").unwrap_or(&path).to_owned())
}

fn drive(path: &str) -> Option<char> {
    let mut chars = path.chars();
    match (chars.next(), chars.next()) {
        (Some(letter), Some(':')) if letter.is_ascii_alphabetic() => Some(letter.to_ascii_uppercase()),
        _ => None,
    }
}

/// FNV-1a: a name for the copy that two files of the same name do not share.
fn name_hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3))
}

/// The mirror of `file`, if the switch is on and the file is a big one on
/// another disk than the mirror's folder. One mirror a source file, however
/// often the title opens it.
pub(crate) fn for_file(file: &File) -> Option<Arc<Mirror>> {
    let config = config()?;
    let path = real_path(file)?;
    let key = path.to_lowercase();
    let mut mirrors = config.mirrors.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(known) = mirrors.get(&key) {
        return known.clone();
    }
    let made = (|| {
        let meta = file.metadata().ok()?;
        if meta.len() < SMALLEST || drive(&path)? == drive(&config.dir.to_string_lossy())? {
            return None;
        }
        let modified = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as u64);
        let stem = format!("{}.{:016x}", Path::new(&path).file_name()?.to_string_lossy(), name_hash(&key));
        let (copy, map) = (config.dir.join(format!("{stem}.copy")), config.dir.join(format!("{stem}.map")));
        match Mirror::open(meta.len(), modified, &copy, &map, config.budget.clone()) {
            Ok(mirror) => {
                tracing::info!(path, held_mb = mirror.held() >> 20, "ssd mirror: this file's reads are kept on the fast disk");
                Some(Arc::new(mirror))
            }
            Err(error) => {
                tracing::warn!(path, %error, "ssd mirror: no copy of this file can be kept");
                None
            }
        }
    })();
    mirrors.insert(key, made.clone());
    drop(mirrors);
    static WRITER: std::sync::Once = std::sync::Once::new();
    WRITER.call_once(|| {
        let _ = std::thread::Builder::new().name("victory-ssd-mirror".into()).spawn(|| writer(config));
    });
    made
}

/// Every ten seconds: the maps written, and a line of what the mirrors did.
fn writer(config: &'static Config) {
    let mut last = (0, 0);
    loop {
        std::thread::sleep(std::time::Duration::from_secs(10));
        let mirrors: Vec<Arc<Mirror>> = config.mirrors.lock().unwrap_or_else(|e| e.into_inner()).values().flatten().cloned().collect();
        let (mut hits, mut hit_bytes, mut misses, mut miss_bytes) = (0, 0, 0, 0);
        for mirror in &mirrors {
            if let Err(error) = mirror.flush() {
                tracing::warn!(%error, map = %mirror.map_path.display(), "ssd mirror: the map could not be written");
            }
            hits += mirror.hits.load(Ordering::Relaxed);
            hit_bytes += mirror.hit_bytes.load(Ordering::Relaxed);
            misses += mirror.misses.load(Ordering::Relaxed);
            miss_bytes += mirror.miss_bytes.load(Ordering::Relaxed);
        }
        if (hits, misses) != last {
            last = (hits, misses);
            tracing::info!(
                from_fast_disk = hits,
                from_fast_disk_mb = hit_bytes >> 20,
                from_source = misses,
                from_source_mb = miss_bytes >> 20,
                held_mb = config.budget.held.load(Ordering::Relaxed) >> 20,
                limit_mb = config.budget.limit >> 20,
                "ssd mirror: reads so far"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    /// A source of `len` bytes that tell their place, and a count of the
    /// reads made of it.
    struct Source {
        file: File,
        bytes: Vec<u8>,
        reads: AtomicUsize,
    }

    impl Source {
        fn new(dir: &Path, len: usize) -> Source {
            let bytes: Vec<u8> = (0..len).map(|i| (i as u32).wrapping_mul(2_654_435_761).to_le_bytes()[(i % 3) + 1]).collect();
            let path = dir.join("source.bin");
            std::fs::write(&path, &bytes).unwrap();
            Source { file: File::open(path).unwrap(), bytes, reads: AtomicUsize::new(0) }
        }

        fn read(&self, out: &mut [u8], offset: u64) -> io::Result<usize> {
            self.reads.fetch_add(1, Ordering::Relaxed);
            self.file.seek_read(out, offset)
        }
    }

    fn open(dir: &Path, source: &Source, modified: u64, limit: u64) -> Mirror {
        Mirror::open(source.bytes.len() as u64, modified, &dir.join("m.copy"), &dir.join("m.map"), Budget::new(limit)).unwrap()
    }

    /// The ranges a title's reads take: inside a block, over block ends,
    /// whole blocks, the file's end and past it.
    fn ranges(len: usize) -> Vec<(usize, usize)> {
        let block = BLOCK as usize;
        vec![(0, 10), (5, 100), (block - 3, 7), (block, block), (block * 2 + 17, block * 2), (len - 9, 9), (len - 9, 500), (len - 1, 1), (len, 16), (len + 5, 16)]
    }

    fn check(mirror: &Mirror, source: &Source) {
        for (at, want) in ranges(source.bytes.len()) {
            let mut out = vec![0xAAu8; want];
            let n = mirror.read(&mut out, at as u64, |o, a| source.read(o, a)).unwrap();
            let expected = &source.bytes[at.min(source.bytes.len())..(at + want).min(source.bytes.len())];
            assert_eq!(&out[..n], expected, "at {at} for {want}");
        }
    }

    #[test]
    fn reads_are_the_sources_and_held_blocks_do_not_read_it_again() {
        let dir = tempfile::tempdir().unwrap();
        let source = Source::new(dir.path(), 5 * BLOCK as usize + 1234);
        let mirror = open(dir.path(), &source, 7, u64::MAX);
        check(&mirror, &source);
        let after_first = source.reads.load(Ordering::Relaxed);
        assert!(after_first > 0);
        check(&mirror, &source);
        // Only the reads at and past the file's end go to the source again.
        assert_eq!(source.reads.load(Ordering::Relaxed), after_first + 2);
        assert!(mirror.hits.load(Ordering::Relaxed) >= 8);
    }

    #[test]
    fn what_was_flushed_is_held_by_the_next_run_and_the_rest_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let source = Source::new(dir.path(), 5 * BLOCK as usize + 1234);
        {
            let mirror = open(dir.path(), &source, 7, u64::MAX);
            let mut out = vec![0u8; 100];
            mirror.read(&mut out, 10, |o, a| source.read(o, a)).unwrap();
            mirror.flush().unwrap();
            // Read, but the map is not written after it: lost with the run.
            mirror.read(&mut out, 3 * BLOCK + 10, |o, a| source.read(o, a)).unwrap();
        }
        let mirror = open(dir.path(), &source, 7, u64::MAX);
        assert_eq!(mirror.held(), BLOCK);
        let before = source.reads.load(Ordering::Relaxed);
        let mut out = vec![0u8; 100];
        mirror.read(&mut out, 10, |o, a| source.read(o, a)).unwrap();
        assert_eq!(&out[..], &source.bytes[10..110]);
        assert_eq!(source.reads.load(Ordering::Relaxed), before);
        mirror.read(&mut out, 3 * BLOCK + 10, |o, a| source.read(o, a)).unwrap();
        assert_eq!(&out[..], &source.bytes[3 * BLOCK as usize + 10..][..100]);
        assert!(source.reads.load(Ordering::Relaxed) > before);
    }

    #[test]
    fn another_source_starts_an_empty_mirror() {
        let dir = tempfile::tempdir().unwrap();
        let source = Source::new(dir.path(), 3 * BLOCK as usize);
        {
            let mirror = open(dir.path(), &source, 7, u64::MAX);
            let mut out = vec![0u8; 100];
            mirror.read(&mut out, 0, |o, a| source.read(o, a)).unwrap();
            mirror.flush().unwrap();
        }
        // The same length, changed at another time.
        let mirror = open(dir.path(), &source, 8, u64::MAX);
        assert_eq!(mirror.held(), 0);
        check(&mirror, &source);
    }

    #[test]
    fn nothing_is_kept_past_the_bound_and_reads_stay_right() {
        let dir = tempfile::tempdir().unwrap();
        let source = Source::new(dir.path(), 4 * BLOCK as usize + 77);
        let mirror = open(dir.path(), &source, 7, BLOCK);
        let mut out = vec![0u8; 50];
        mirror.read(&mut out, 0, |o, a| source.read(o, a)).unwrap();
        assert_eq!(mirror.held(), BLOCK);
        mirror.read(&mut out, 2 * BLOCK, |o, a| source.read(o, a)).unwrap();
        assert_eq!(mirror.held(), BLOCK, "the bound is reached: the second block is not kept");
        check(&mirror, &source);
    }

    #[test]
    fn the_copy_takes_the_room_of_what_was_read_not_of_the_source() {
        let dir = tempfile::tempdir().unwrap();
        let source = Source::new(dir.path(), 4 * BLOCK as usize);
        // A source of 4 GiB as far as the mirror knows: only its length is used until a read.
        let mirror = Mirror::open(4 << 30, 7, &dir.path().join("big.copy"), &dir.path().join("big.map"), Budget::new(u64::MAX)).unwrap();
        let mut out = vec![0u8; 10];
        mirror.read(&mut out, 0, |o, a| source.read(o, a)).unwrap();
        assert_eq!(mirror.copy.metadata().unwrap().len(), 4 << 30);
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_SPARSE_FILE: u32 = 0x200;
        assert_ne!(mirror.copy.metadata().unwrap().file_attributes() & FILE_ATTRIBUTE_SPARSE_FILE, 0);
    }

    /// A measured session's reads of one file (`VICTORY_DSTORAGE_LOG`'s lines)
    /// through a mirror in a folder on the fast disk: every byte as the
    /// source's, and nothing read from the source the second time.
    /// `VICTORY_BENCH_FILE=<source> VICTORY_MIRROR_REPLAY=<log> VICTORY_MIRROR_DIR=<folder>
    /// cargo test --release -p victory-hle --lib replays_a_measured_session -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a title file and a measured session"]
    fn replays_a_measured_session() {
        let path = std::env::var("VICTORY_BENCH_FILE").expect("VICTORY_BENCH_FILE");
        let log = std::fs::read_to_string(std::env::var("VICTORY_MIRROR_REPLAY").expect("VICTORY_MIRROR_REPLAY")).unwrap();
        let dir = PathBuf::from(std::env::var("VICTORY_MIRROR_DIR").expect("VICTORY_MIRROR_DIR"));
        std::fs::create_dir_all(&dir).unwrap();
        let name = Path::new(&path).file_name().unwrap().to_string_lossy().to_lowercase();
        let ids: Vec<&str> = log.lines().filter_map(|l| {
            let mut f = l.split('\t');
            (f.next() == Some("F")).then(|| (f.next(), f.next())).and_then(|(id, p)| p.filter(|p| p.to_lowercase().ends_with(&name)).and(id))
        }).collect();
        let most: usize = std::env::var("VICTORY_MIRROR_READS").ok().and_then(|v| v.parse().ok()).unwrap_or(4000);
        let reads: Vec<(u64, usize)> = log.lines().filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() > 5 && f[0] == "R" && ids.contains(&f[3])).then(|| (f[4].parse().unwrap(), f[5].parse().unwrap()))
        }).take(most).collect();
        assert!(!reads.is_empty(), "no reads of {name} in the log");
        let file = File::open(&path).unwrap();
        let meta = file.metadata().unwrap();
        let count = AtomicUsize::new(0);
        let source = |out: &mut [u8], at: u64| {
            count.fetch_add(1, Ordering::Relaxed);
            file.seek_read(out, at)
        };
        let (copy, map) = (dir.join("replay.copy"), dir.join("replay.map"));
        let _ = std::fs::remove_file(&copy);
        let _ = std::fs::remove_file(&map);
        let open = || Mirror::open(meta.len(), 1, &copy, &map, Budget::new(u64::MAX)).unwrap();
        let pass = |mirror: &Mirror, compare: bool| {
            let began = std::time::Instant::now();
            let (mut out, mut direct) = (Vec::new(), Vec::new());
            for &(at, len) in &reads {
                out.resize(len, 0);
                let n = mirror.read(&mut out, at, source).unwrap();
                if compare {
                    direct.resize(len, 0);
                    let mut done = 0;
                    while done < n {
                        done += file.seek_read(&mut direct[done..n], at + done as u64).unwrap();
                    }
                    assert_eq!(&out[..n], &direct[..n], "at {at} for {len}");
                }
            }
            began.elapsed()
        };
        let first = open();
        let took = pass(&first, true);
        let from_source = count.load(Ordering::Relaxed);
        first.flush().unwrap();
        println!("{} reads, {} MB asked; first pass {:.1} s, {} reads of the source; held {} MB", reads.len(),
            reads.iter().map(|r| r.1).sum::<usize>() >> 20, took.as_secs_f64(), from_source, first.held() >> 20);
        drop(first);
        let second = open();
        count.store(0, Ordering::Relaxed);
        let took = pass(&second, false);
        println!("second pass (a new run): {:.2} s, {} reads of the source, {} from the fast disk", took.as_secs_f64(),
            count.load(Ordering::Relaxed), second.hits.load(Ordering::Relaxed));
        assert_eq!(count.load(Ordering::Relaxed), 0);
        pass(&second, true);
    }

    #[test]
    fn drives_and_names() {
        assert_eq!(drive(r"d:\Games\x.rpf"), Some('D'));
        assert_eq!(drive(r"\\server\share\x"), None);
        assert_ne!(name_hash(r"d:\a\levels.rpf"), name_hash(r"d:\b\levels.rpf"));
    }
}
