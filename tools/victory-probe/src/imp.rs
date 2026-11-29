//! The Windows side of victory-probe: the process, its memory, the commands.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::fs;
use std::io::{self, BufRead, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW, PROCESSENTRY32W, Process32FirstW,
    Process32NextW, TH32CS_SNAPMODULE, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_IMAGE, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY, PAGE_GUARD,
    PAGE_NOCACHE, PAGE_READWRITE, PAGE_WRITECOMBINE, PAGE_WRITECOPY, VirtualQueryEx,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_OPERATION, PROCESS_VM_READ, PROCESS_VM_WRITE,
};

type R<T> = Result<T, String>;

// ---------------------------------------------------------------------------
// The process

struct Proc {
    h: HANDLE,
    pid: u32,
    name: String,
    /// The title's image: base and size.
    img: (u64, u64),
}

// SAFETY: a process handle may be used from any thread.
unsafe impl Send for Proc {}
// SAFETY: as above; the handle is only read.
unsafe impl Sync for Proc {}

impl Drop for Proc {
    fn drop(&mut self) {
        // SAFETY: our own handle, closed once.
        unsafe { CloseHandle(self.h) };
    }
}

#[derive(Clone, Copy, Debug)]
struct Region {
    base: u64,
    size: u64,
    protect: u32,
    kind: u32,
}

impl Region {
    fn end(&self) -> u64 {
        self.base + self.size
    }
    fn writable(&self) -> bool {
        let w = PAGE_READWRITE | PAGE_WRITECOPY | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY;
        self.protect & w != 0 && self.protect & (PAGE_GUARD | PAGE_NOCACHE | PAGE_WRITECOMBINE) == 0
    }
}

fn utf16(s: &[u16]) -> String {
    let len = s.iter().position(|&c| c == 0).unwrap_or(s.len());
    String::from_utf16_lossy(&s[..len])
}

/// Running processes whose executable's name starts with `victory`.
fn victory_processes() -> Vec<(u32, String)> {
    let mut out = Vec::new();
    // SAFETY: a process snapshot walked with a sized entry, then closed.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut e) != 0;
        while ok {
            let name = utf16(&e.szExeFile);
            let lower = name.to_lowercase();
            if lower.starts_with("victory") && lower.ends_with(".exe") && !lower.starts_with("victory-probe") {
                out.push((e.th32ProcessID, name));
            }
            ok = Process32NextW(snap, &mut e) != 0;
        }
        CloseHandle(snap);
    }
    out
}

impl Proc {
    /// The running game: the `victory*.exe` that holds the title's image.
    fn attach() -> R<Proc> {
        let list = victory_processes();
        if list.is_empty() {
            return Err("the game is not running (no victory*.exe)".into());
        }
        let mut why = String::new();
        for (pid, name) in list {
            let access = PROCESS_VM_READ | PROCESS_VM_WRITE | PROCESS_VM_OPERATION | PROCESS_QUERY_INFORMATION;
            // SAFETY: a plain call; the handle is checked below.
            let h = unsafe { OpenProcess(access, 0, pid) };
            if h.is_null() {
                why = format!("cannot open {name} ({pid}): {}", io::Error::last_os_error());
                continue;
            }
            let mut p = Proc { h, pid, name, img: (0, 0) };
            match p.find_image() {
                Some(img) => {
                    p.img = img;
                    return Ok(p);
                }
                None => why = format!("{} ({}) holds no title image yet", p.name, p.pid),
            }
        }
        Err(why)
    }

    fn read(&self, addr: u64, buf: &mut [u8]) -> bool {
        let mut got = 0usize;
        // SAFETY: the buffer is ours and as long as asked for; the call checks the source.
        let ok = unsafe { ReadProcessMemory(self.h, addr as *const c_void, buf.as_mut_ptr().cast(), buf.len(), &mut got) };
        ok != 0 && got == buf.len()
    }

    fn write(&self, addr: u64, data: &[u8]) -> bool {
        let mut put = 0usize;
        // SAFETY: the data is ours; the call checks the target.
        let ok = unsafe { WriteProcessMemory(self.h, addr as *const c_void, data.as_ptr().cast(), data.len(), &mut put) };
        ok != 0 && put == data.len()
    }

    fn read_u64(&self, addr: u64) -> Option<u64> {
        let mut b = [0u8; 8];
        self.read(addr, &mut b).then(|| u64::from_le_bytes(b))
    }

    fn read_i32(&self, addr: u64) -> Option<i32> {
        let mut b = [0u8; 4];
        self.read(addr, &mut b).then(|| i32::from_le_bytes(b))
    }

    fn read_vec3(&self, addr: u64) -> Option<[f32; 3]> {
        let mut b = [0u8; 12];
        self.read(addr, &mut b).then(|| vec3(&b))
    }

    /// Committed regions, in address order.
    fn regions(&self) -> Vec<Region> {
        let mut out = Vec::new();
        let mut addr: u64 = 0x10000;
        loop {
            // SAFETY: plain data the call fills in.
            let mut m: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
            // SAFETY: a sized structure of ours.
            let n = unsafe { VirtualQueryEx(self.h, addr as *const c_void, &mut m, size_of::<MEMORY_BASIC_INFORMATION>()) };
            if n == 0 {
                break;
            }
            let base = m.BaseAddress as u64;
            let size = m.RegionSize as u64;
            if m.State == MEM_COMMIT {
                out.push(Region { base, size, protect: m.Protect, kind: m.Type });
            }
            match base.checked_add(size) {
                Some(next) if next > addr => addr = next,
                _ => break,
            }
        }
        out
    }

    /// The title's image: the largest module named `victory-image-*` (the
    /// loader's patched copy of the title, loaded as a DLL), else the largest
    /// module of more than 64 MiB.
    fn find_image(&self) -> Option<(u64, u64)> {
        let mut named: Option<(u64, u64)> = None;
        let mut any: Option<(u64, u64)> = None;
        // SAFETY: a module snapshot of the process walked with a sized entry, then closed.
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, self.pid);
            if snap == INVALID_HANDLE_VALUE {
                return None;
            }
            let mut e: MODULEENTRY32W = std::mem::zeroed();
            e.dwSize = size_of::<MODULEENTRY32W>() as u32;
            let mut ok = Module32FirstW(snap, &mut e) != 0;
            while ok {
                let name = utf16(&e.szModule).to_lowercase();
                let m = (e.modBaseAddr as u64, u64::from(e.modBaseSize));
                if name.starts_with("victory-image-") && named.is_none_or(|(_, s)| m.1 > s) {
                    named = Some(m);
                }
                if any.is_none_or(|(_, s)| m.1 > s) {
                    any = Some(m);
                }
                ok = Module32NextW(snap, &mut e) != 0;
            }
            CloseHandle(snap);
        }
        named.or(any).filter(|&(_, size)| size > 64 << 20)
    }

    fn in_image(&self, a: u64) -> bool {
        a >= self.img.0 && a < self.img.0 + self.img.1
    }

    /// `a` as `img+0x…` inside the image, else as an address.
    fn show(&self, a: u64) -> String {
        if self.in_image(a) { format!("img+0x{:x}", a - self.img.0) } else { format!("0x{a:x}") }
    }

    /// Writable regions: of the title's image only, or everything but other modules.
    fn writable(&self, image_only: bool) -> Vec<Region> {
        self.regions()
            .into_iter()
            .filter(|r| r.writable())
            .filter(|r| if image_only { self.in_image(r.base) } else { r.kind != MEM_IMAGE || self.in_image(r.base) })
            .collect()
    }
}

fn vec3(b: &[u8]) -> [f32; 3] {
    let f = |i: usize| f32::from_le_bytes(b[i..i + 4].try_into().expect("four bytes"));
    [f(0), f(4), f(8)]
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Reads many sorted addresses, a chunk of a region at a time.
struct Reader<'a> {
    p: &'a Proc,
    regions: Vec<Region>,
    buf: Vec<u8>,
    start: u64,
    len: usize,
}

impl<'a> Reader<'a> {
    fn new(p: &'a Proc) -> Self {
        Reader { p, regions: p.regions(), buf: vec![0; 1 << 20], start: 0, len: 0 }
    }
    fn get(&mut self, addr: u64, width: usize) -> Option<&[u8]> {
        if !(addr >= self.start && addr + width as u64 <= self.start + self.len as u64) {
            let i = self.regions.partition_point(|r| r.end() <= addr);
            let r = *self.regions.get(i)?;
            if addr < r.base || addr + width as u64 > r.end() {
                return None;
            }
            let n = ((r.end() - addr) as usize).min(self.buf.len());
            if !self.p.read(addr, &mut self.buf[..n]) {
                self.len = 0;
                return None;
            }
            self.start = addr;
            self.len = n;
        }
        let o = (addr - self.start) as usize;
        Some(&self.buf[o..o + width])
    }
}

/// Calls `f(address, bytes)` for every chunk of `regions`, 16 MiB at a time.
fn each_chunk(p: &Proc, regions: &[Region], mut f: impl FnMut(u64, &[u8])) {
    let mut buf = vec![0u8; 16 << 20];
    for r in regions {
        let mut a = r.base;
        while a < r.end() {
            let n = ((r.end() - a) as usize).min(buf.len());
            if p.read(a, &mut buf[..n]) {
                f(a, &buf[..n]);
            }
            a += n as u64;
        }
    }
}

// ---------------------------------------------------------------------------
// Addresses: `img+0x1234`, `0x1d2345678`, `[img+0x10]+0x90` (brackets read a pointer)

fn eval(p: &Proc, text: &str) -> R<u64> {
    let mut e = Expr { s: text.as_bytes(), i: 0 };
    let v = e.expr(p)?;
    e.ws();
    if e.i != e.s.len() {
        return Err(format!("cannot read the address '{text}'"));
    }
    Ok(v)
}

struct Expr<'a> {
    s: &'a [u8],
    i: usize,
}

impl Expr<'_> {
    fn ws(&mut self) {
        while self.s.get(self.i) == Some(&b' ') {
            self.i += 1;
        }
    }
    fn expr(&mut self, p: &Proc) -> R<u64> {
        let mut v = self.term(p)?;
        loop {
            self.ws();
            match self.s.get(self.i) {
                Some(b'+') => {
                    self.i += 1;
                    v = v.wrapping_add(self.term(p)?);
                }
                Some(b'-') => {
                    self.i += 1;
                    v = v.wrapping_sub(self.term(p)?);
                }
                _ => return Ok(v),
            }
        }
    }
    fn term(&mut self, p: &Proc) -> R<u64> {
        self.ws();
        let rest = &self.s[self.i..];
        if rest.starts_with(b"img") {
            self.i += 3;
            return Ok(p.img.0);
        }
        if rest.first() == Some(&b'[') {
            self.i += 1;
            let a = self.expr(p)?;
            self.ws();
            if self.s.get(self.i) != Some(&b']') {
                return Err("a '[' without its ']'".into());
            }
            self.i += 1;
            return p.read_u64(a).ok_or_else(|| format!("cannot read the pointer at 0x{a:x}"));
        }
        let (radix, skip) = if rest.starts_with(b"0x") { (16, 2) } else { (10, 0) };
        let start = self.i + skip;
        let mut end = start;
        while end < self.s.len() && (self.s[end] as char).is_digit(radix) {
            end += 1;
        }
        let digits = std::str::from_utf8(&self.s[start..end]).map_err(|e| e.to_string())?;
        let v = u64::from_str_radix(digits, radix).map_err(|_| "a number was expected".to_string())?;
        self.i = end;
        Ok(v)
    }
}

// ---------------------------------------------------------------------------
// Value types

#[derive(Clone, Copy, PartialEq, Debug)]
enum Ty {
    U8,
    I16,
    I32,
    U32,
    I64,
    F32,
    F64,
}

const TYPES: [Ty; 7] = [Ty::U8, Ty::I16, Ty::I32, Ty::U32, Ty::I64, Ty::F32, Ty::F64];

impl Ty {
    fn parse(s: &str) -> R<Ty> {
        Ok(match s {
            "u8" => Ty::U8,
            "i16" => Ty::I16,
            "i32" => Ty::I32,
            "u32" => Ty::U32,
            "i64" => Ty::I64,
            "f32" => Ty::F32,
            "f64" => Ty::F64,
            _ => return Err(format!("unknown type '{s}' (u8 i16 i32 u32 i64 f32 f64)")),
        })
    }
    fn code(self) -> u8 {
        TYPES.iter().position(|t| *t == self).unwrap_or(0) as u8
    }
    fn from_code(c: u8) -> R<Ty> {
        TYPES.get(c as usize).copied().ok_or_else(|| "a damaged scan file".to_string())
    }
    fn width(self) -> usize {
        match self {
            Ty::U8 => 1,
            Ty::I16 => 2,
            Ty::I32 | Ty::U32 | Ty::F32 => 4,
            Ty::I64 | Ty::F64 => 8,
        }
    }
    fn float(self) -> bool {
        matches!(self, Ty::F32 | Ty::F64)
    }
    fn decode(self, b: &[u8]) -> f64 {
        let n = |k: usize| -> [u8; 8] {
            let mut a = [0u8; 8];
            a[..k].copy_from_slice(&b[..k]);
            a
        };
        match self {
            Ty::U8 => f64::from(b[0]),
            Ty::I16 => f64::from(i16::from_le_bytes([b[0], b[1]])),
            Ty::I32 => f64::from(i32::from_le_bytes([b[0], b[1], b[2], b[3]])),
            Ty::U32 => f64::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
            Ty::I64 => i64::from_le_bytes(n(8)) as f64,
            Ty::F32 => f64::from(f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
            Ty::F64 => f64::from_le_bytes(n(8)),
        }
    }
    fn encode(self, v: f64) -> Vec<u8> {
        match self {
            Ty::U8 => vec![v as u8],
            Ty::I16 => (v as i16).to_le_bytes().to_vec(),
            Ty::I32 => (v as i32).to_le_bytes().to_vec(),
            Ty::U32 => (v as u32).to_le_bytes().to_vec(),
            Ty::I64 => (v as i64).to_le_bytes().to_vec(),
            Ty::F32 => (v as f32).to_le_bytes().to_vec(),
            Ty::F64 => v.to_le_bytes().to_vec(),
        }
    }
}

fn num(s: &str) -> R<f64> {
    if let Some(h) = s.strip_prefix("0x") {
        return u64::from_str_radix(h, 16).map(|v| v as f64).map_err(|_| format!("not a number: {s}"));
    }
    s.parse::<f64>().map_err(|_| format!("not a number: {s}"))
}

fn same(ty: Ty, a: f64, b: f64) -> bool {
    if ty.float() { (a - b).abs() <= 1e-4 * a.abs().max(b.abs()).max(1.0) } else { a == b }
}

/// `HH[:MM]` as an hour and a minute.
fn clock_time(t: &str) -> R<(i32, i32)> {
    let (h, m) = t.split_once(':').unwrap_or((t, "0"));
    let (h, m) = (num(h)? as i32, num(m)? as i32);
    if !(0..24).contains(&h) || !(0..60).contains(&m) {
        return Err("a time is HH[:MM], 00:00 to 23:59".into());
    }
    Ok((h, m))
}

// ---------------------------------------------------------------------------
// Settings: `%LOCALAPPDATA%\victory\probe\probe.cfg`, lines `key = value`

fn home() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map_or_else(|| PathBuf::from("."), PathBuf::from);
    let dir = base.join("victory").join("probe");
    let _ = fs::create_dir_all(&dir);
    dir
}

#[derive(Default, Clone)]
struct Cfg {
    map: BTreeMap<String, String>,
}

impl Cfg {
    fn path() -> PathBuf {
        home().join("probe.cfg")
    }
    fn load() -> Cfg {
        let mut map = BTreeMap::new();
        if let Ok(text) = fs::read_to_string(Self::path()) {
            for line in text.lines().map(str::trim).filter(|l| !l.starts_with('#')) {
                if let Some((k, v)) = line.split_once('=') {
                    map.insert(k.trim().to_owned(), v.trim().to_owned());
                }
            }
        }
        Cfg { map }
    }
    fn save(&self) -> R<()> {
        let mut text = String::from("# victory-probe: where the words live in this copy of the title (found with `victory-probe find`).\n");
        for (k, v) in &self.map {
            text.push_str(&format!("{k} = {v}\n"));
        }
        fs::write(Self::path(), text).map_err(|e| e.to_string())
    }
    fn get(&self, k: &str) -> R<&str> {
        self.map.get(k).map(String::as_str).ok_or_else(|| format!("'{k}' is not known yet: find it first (victory-probe help)"))
    }
}

fn write_i32(p: &Proc, cfg: &Cfg, key: &str, v: i32) -> R<()> {
    let a = eval(p, cfg.get(key)?)?;
    p.write(a, &v.to_le_bytes()).then_some(()).ok_or_else(|| format!("cannot write {key} at {}", p.show(a)))
}

fn read_i32(p: &Proc, cfg: &Cfg, key: &str) -> R<i32> {
    let a = eval(p, cfg.get(key)?)?;
    p.read_i32(a).ok_or_else(|| format!("cannot read {key} at {}", p.show(a)))
}

// ---------------------------------------------------------------------------
// Commands shared by the command line, `serve` and `menu`

/// What is held while `serve`, `menu` or `hold` runs: the clock's hour and minute.
type Held = Mutex<Option<(i32, i32)>>;

fn run(p: &Proc, cfg: &mut Cfg, held: Option<&Held>, w: &[&str]) -> R<()> {
    match w {
        ["pos"] => {
            let a = eval(p, cfg.get("pos")?)?;
            let v = p.read_vec3(a).ok_or("cannot read the position")?;
            println!("{:.2} {:.2} {:.2}", v[0], v[1], v[2]);
        }
        ["spot", name] => {
            let a = eval(p, cfg.get("pos")?)?;
            let v = p.read_vec3(a).ok_or("cannot read the position")?;
            cfg.map.insert(format!("spot.{name}"), format!("{:.2} {:.2} {:.2}", v[0], v[1], v[2]));
            cfg.save()?;
            println!("spot {name} = {:.2} {:.2} {:.2}", v[0], v[1], v[2]);
        }
        ["spots"] => {
            for (k, v) in cfg.map.iter().filter(|(k, _)| k.starts_with("spot.")) {
                println!("{:<20} {v}", &k[5..]);
            }
        }
        ["time"] => println!("{:02}:{:02}", read_i32(p, cfg, "hour")?, read_i32(p, cfg, "minute")?),
        ["time", t] => {
            let (h, m) = clock_time(t)?;
            write_i32(p, cfg, "hour", h)?;
            write_i32(p, cfg, "minute", m)?;
            if let Some(held) = held {
                let mut g = held.lock().map_err(|e| e.to_string())?;
                if g.is_some() {
                    *g = Some((h, m));
                }
            }
            println!("time {h:02}:{m:02}");
        }
        ["freeze", on] => {
            let Some(held) = held else {
                return Err("holding needs `victory-probe hold`, `serve` or `menu`".into());
            };
            let now = if *on == "on" { Some((read_i32(p, cfg, "hour")?, read_i32(p, cfg, "minute")?)) } else { None };
            *held.lock().map_err(|e| e.to_string())? = now;
            match now {
                Some((h, m)) => println!("clock held at {h:02}:{m:02}"),
                None => println!("clock free"),
            }
        }
        ["read", e, ty] => {
            let ty = Ty::parse(ty)?;
            let a = eval(p, e)?;
            let mut b = vec![0u8; ty.width()];
            p.read(a, &mut b).then_some(()).ok_or_else(|| format!("cannot read {}", p.show(a)))?;
            println!("{} = {}", p.show(a), ty.decode(&b));
        }
        ["write", e, ty, v] => {
            let ty = Ty::parse(ty)?;
            let a = eval(p, e)?;
            p.write(a, &ty.encode(num(v)?)).then_some(()).ok_or_else(|| format!("cannot write {}", p.show(a)))?;
        }
        ["set", key, rest @ ..] if !rest.is_empty() => {
            cfg.map.insert((*key).to_owned(), rest.join(" "));
            cfg.save()?;
            println!("{key} = {}", rest.join(" "));
        }
        ["unset", key] => {
            cfg.map.remove(*key);
            cfg.save()?;
        }
        ["config"] => {
            println!("{}", Cfg::path().display());
            for (k, v) in &cfg.map {
                println!("  {k} = {v}");
            }
        }
        ["wait", s] => sleep(Duration::from_secs_f64(num(s)?)),
        [] => {}
        _ => return Err(format!("unknown command: {} (victory-probe help)", w.join(" "))),
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Finding the words

/// The world clock's minute: a 32-bit word of the image's writable memory in
/// 0..59 that only ever steps up by one (59 wraps to 0) while the game runs.
/// Once the copy the title reads is told apart, it is kept in probe.cfg
/// (`minute`, `hour`), as the help says; `hold-args` and `time` read it there.
fn find_clock(p: &Proc, cfg: &mut Cfg, secs: f64) -> R<()> {
    let regions = p.writable(true);
    let mut bufs: Vec<Vec<u8>> = regions.iter().map(|r| vec![0u8; r.size as usize]).collect();
    let read_all = |bufs: &mut Vec<Vec<u8>>| {
        for (r, b) in regions.iter().zip(bufs.iter_mut()) {
            if !p.read(r.base, b) {
                b.fill(0xff);
            }
        }
    };
    read_all(&mut bufs);
    // (region, offset, last value, steps up, first and last step's time)
    let mut c: Vec<(u32, u32, i32, u32, f64, f64)> = Vec::new();
    for (ri, b) in bufs.iter().enumerate() {
        for o in (0..b.len().saturating_sub(3)).step_by(4) {
            let v = i32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
            if (0..60).contains(&v) {
                c.push((ri as u32, o as u32, v, 0, 0.0, 0.0));
            }
        }
    }
    let mb: u64 = regions.iter().map(|r| r.size).sum::<u64>() >> 20;
    println!("{} words in 0..59 in {mb} MB of the image's writable memory; watching for {secs:.0} s", c.len());
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs {
        sleep(Duration::from_millis(200));
        read_all(&mut bufs);
        let t = t0.elapsed().as_secs_f64();
        c.retain_mut(|(ri, o, last, steps, first, at)| {
            let b = &bufs[*ri as usize][*o as usize..*o as usize + 4];
            let v = i32::from_le_bytes([b[0], b[1], b[2], b[3]]);
            if v == *last {
                return true;
            }
            if v == (*last + 1) % 60 {
                if *steps == 0 {
                    *first = t;
                }
                *steps += 1;
                *last = v;
                *at = t;
                return true;
            }
            false
        });
    }
    let hits: Vec<_> = c.into_iter().filter(|x| x.3 >= 3).collect();
    // The world's minute first: an hour (0..23) just before it, slower than one step a second (a word
    // stepping every second beside a date is Windows' clock, copied by the title), a date beside it.
    let likely = |&(ri, o, _, steps, first, at): &(u32, u32, i32, u32, f64, f64)| {
        let a = regions[ri as usize].base + u64::from(o);
        let hour_before = p.read_i32(a.wrapping_sub(4)).is_some_and(|h| (0..24).contains(&h));
        let per_step = if steps > 1 { (at - first) / f64::from(steps - 1) } else { 0.0 };
        // A calendar beside it (a year among the words before) ranks it higher still.
        let dated = (8..=24).step_by(4).any(|d| p.read_i32(a.wrapping_sub(d)).is_some_and(|y| (1900..2200).contains(&y)));
        u8::from(hour_before && per_step > 1.5) * (1 + u8::from(dated))
    };
    let mut hits: Vec<_> = hits.into_iter().map(|x| (likely(&x), x)).collect();
    hits.sort_by_key(|(l, x)| (std::cmp::Reverse(*l), std::cmp::Reverse(x.3)));
    let hits: Vec<_> = hits.into_iter().map(|(_, x)| x).collect();
    if hits.is_empty() {
        println!("no minute found: is the game in the world and not paused? Try longer: victory-probe find clock 60");
        return Ok(());
    }
    println!("minute candidates (steps, seconds a game minute, the words around it: offset=value):");
    for (ri, o, last, steps, first, at) in hits.iter().take(16) {
        let a = regions[*ri as usize].base + u64::from(*o);
        let rate = if *steps > 1 { (at - first) / f64::from(*steps - 1) } else { 0.0 };
        let mut around = String::new();
        for d in (-24i64..=24).step_by(4).filter(|d| *d != 0) {
            if let Some(v) = p.read_i32(a.wrapping_add_signed(d)) {
                around.push_str(&format!(" {d:+}={v}"));
            }
        }
        println!("  {}  now {last}  {steps} steps  {rate:.2} s/min |{around}", p.show(a));
    }
    // Several copies of the clock may step together; the title reads one and writes the others from
    // it every frame. Each likely one is moved 30 minutes: the one that keeps the value, and that the
    // others follow, is the source.
    let candidates: Vec<u64> = hits
        .iter()
        .filter(|&x| likely(x) > 0)
        .take(6)
        .map(|&(ri, o, ..)| regions[ri as usize].base + u64::from(o))
        .collect();
    let mut source: Option<(u64, usize)> = None;
    if candidates.len() > 1 {
        println!("which copy the title reads (each moved 30 minutes):");
        for &a in &candidates {
            let Some(v) = p.read_i32(a) else { continue };
            let moved = (v + 30) % 60;
            if !p.write(a, &moved.to_le_bytes()) {
                continue;
            }
            sleep(Duration::from_millis(800));
            let kept = p.read_i32(a) == Some(moved);
            let followed = candidates.iter().filter(|&&b| b != a && p.read_i32(b) == Some(moved)).count();
            println!("  {}  {}, {followed} of the others followed", p.show(a), if kept { "kept" } else { "put back" });
            if kept && source.is_none_or(|(_, f)| followed > f) {
                source = Some((a, followed));
            }
        }
    }
    match source.map(|(a, _)| a).or(candidates.first().copied().filter(|_| candidates.len() == 1)) {
        Some(a) => {
            let (m, h) = (p.show(a), p.show(a - 4));
            cfg.map.insert("minute".into(), m.clone());
            cfg.map.insert("hour".into(), h.clone());
            cfg.save()?;
            println!(
                "the world's clock: minute {m} and hour {h}, saved in {}\n\
                 check: victory-probe time 12:00 (the light should change)",
                Cfg::path().display()
            );
        }
        None => println!(
            "A word stepping once a second next to a date and the real time is Windows' clock, not the world's.\n\
             Then: victory-probe set minute <address>; victory-probe set hour <the word in 0..23 just before it>;\n\
             and check it: victory-probe time 12:00 (the light should change)."
        ),
    }
    Ok(())
}

struct Cand {
    a: u64,
    v: [f32; 3],
}

fn reread(p: &Proc, c: &mut Vec<Cand>, keep: impl Fn([f32; 3], [f32; 3]) -> bool) {
    let mut r = Reader::new(p);
    c.retain_mut(|x| match r.get(x.a, 12) {
        Some(b) => {
            let v = vec3(b);
            let ok = keep(x.v, v);
            x.v = v;
            ok
        }
        None => false,
    });
}

fn press(keys: &Path, line: &str) -> R<()> {
    let mut f = fs::OpenOptions::new().append(true).create(true).open(keys).map_err(|e| e.to_string())?;
    writeln!(f, "{line}").map_err(|e| e.to_string())
}

/// The player's position, read only: three floats, 16-byte aligned, that move
/// some metres while the player walks (keys pressed through the keys file the
/// game was started with, `VICTORY_KEYS_FILE`) and stay put while they stand.
/// The place most survivors agree on is the player's; its first copy is saved.
fn find_pos(p: &Proc, keys: &Path, rounds: u32) -> R<()> {
    let regions = p.writable(false);
    let mut c: Vec<Cand> = Vec::new();
    each_chunk(p, &regions, |base, b| {
        for o in (0..b.len().saturating_sub(15)).step_by(16) {
            let v = vec3(&b[o..o + 12]);
            let plausible = v.iter().all(|x| x.is_finite() && x.abs() < 20000.0) && v[0].abs() > 0.5 && v[1].abs() > 0.5 && v[0] != v[1];
            if plausible {
                c.push(Cand { a: base + o as u64, v });
            }
        }
    });
    let gb = regions.iter().map(|r| r.size).sum::<u64>() as f64 / f64::from(1u32 << 30);
    println!("{} triples in {gb:.1} GB", c.len());
    for round in 0..rounds {
        // Walking first: most of memory does not move, so the first pass drops the most.
        let key = if round % 2 == 0 { "W" } else { "S" };
        press(keys, &format!("{key} 2.5"))?;
        sleep(Duration::from_millis(3500));
        reread(p, &mut c, |a, b| (1.0..60.0).contains(&dist(a, b)));
        println!("round {}: walking ({key}), {} moved", round + 1, c.len());
        sleep(Duration::from_millis(2500));
        reread(p, &mut c, |a, b| dist(a, b) < 0.05);
        println!("round {}: standing, {} stayed", round + 1, c.len());
    }
    // World coordinates only (small values near the origin are offsets), bucketed by metre.
    let mut buckets: BTreeMap<(i64, i64, i64), Vec<u64>> = BTreeMap::new();
    for x in c.iter().filter(|x| x.v[0].abs() + x.v[1].abs() > 50.0) {
        buckets.entry((x.v[0].round() as i64, x.v[1].round() as i64, x.v[2].round() as i64)).or_default().push(x.a);
    }
    let Some((key, copies)) = buckets.into_iter().max_by_key(|(_, v)| v.len()) else {
        println!("nothing left: was the player on foot and in control, with no gamepad connected?");
        return Ok(());
    };
    println!("the player is at about {} {} {} ({} copies); saved as pos = {}", key.0, key.1, key.2, copies.len(), p.show(copies[0]));
    let mut cfg = Cfg::load();
    cfg.map.insert("pos".into(), p.show(copies[0]));
    cfg.save()
}

// ---------------------------------------------------------------------------
// Generic scans (state in %LOCALAPPDATA%\victory\probe\scan.bin)

fn scan_path() -> PathBuf {
    home().join("scan.bin")
}

fn scan_save(ty: Ty, c: &[(u64, f64)]) -> R<()> {
    let mut out = Vec::with_capacity(9 + c.len() * 16);
    out.push(ty.code());
    out.extend_from_slice(&(c.len() as u64).to_le_bytes());
    for (a, v) in c {
        out.extend_from_slice(&a.to_le_bytes());
        out.extend_from_slice(&v.to_le_bytes());
    }
    fs::write(scan_path(), out).map_err(|e| e.to_string())
}

fn scan_load() -> R<(Ty, Vec<(u64, f64)>)> {
    let b = fs::read(scan_path()).map_err(|_| "no scan yet: victory-probe scan start ...".to_string())?;
    let damaged = || "a damaged scan file".to_string();
    let ty = Ty::from_code(*b.first().ok_or_else(damaged)?)?;
    let n = u64::from_le_bytes(b.get(1..9).ok_or_else(damaged)?.try_into().map_err(|_| damaged())?) as usize;
    let body = b.get(9..9 + n * 16).ok_or_else(damaged)?;
    let c = body
        .chunks_exact(16)
        .map(|e| {
            let (a, v) = e.split_at(8);
            (u64::from_le_bytes(a.try_into().unwrap_or_default()), f64::from_le_bytes(v.try_into().unwrap_or_default()))
        })
        .collect();
    Ok((ty, c))
}

fn scan(p: &Proc, w: &[&str]) -> R<()> {
    match w {
        ["start", ty, rest @ ..] => {
            let ty = Ty::parse(ty)?;
            let image_only = rest.contains(&"--image");
            let rest: Vec<&str> = rest.iter().copied().filter(|x| *x != "--image").collect();
            let test: Box<dyn Fn(f64) -> bool> = match rest[..] {
                ["any"] if image_only => Box::new(|v: f64| v.is_finite()),
                ["any"] => return Err("'any' only with --image (all memory is too much): give a value or a range".into()),
                ["range", a, b] => {
                    let (a, b) = (num(a)?, num(b)?);
                    Box::new(move |v: f64| v >= a && v <= b)
                }
                [v] => {
                    let v = num(v)?;
                    Box::new(move |x: f64| same(ty, x, v))
                }
                _ => return Err("scan start <type> <value> | range A B | any --image  [--image]".into()),
            };
            let mut c = Vec::new();
            let step = ty.width().min(4);
            each_chunk(p, &p.writable(image_only), |base, b| {
                for o in (0..b.len().saturating_sub(ty.width() - 1)).step_by(step) {
                    let v = ty.decode(&b[o..o + ty.width()]);
                    if test(v) {
                        c.push((base + o as u64, v));
                    }
                }
            });
            if c.len() > 150_000_000 {
                return Err(format!("{} found: too many, narrow it", c.len()));
            }
            println!("{} found", c.len());
            scan_save(ty, &c)
        }
        ["next", op, rest @ ..] => {
            let (ty, mut c) = scan_load()?;
            let args: Vec<f64> = rest.iter().map(|x| num(x)).collect::<R<_>>()?;
            let arg = |i: usize| args.get(i).copied().ok_or_else(|| format!("'{op}' needs a value"));
            let keep: Box<dyn Fn(f64, f64) -> bool> = match *op {
                "eq" => {
                    let v = arg(0)?;
                    Box::new(move |_: f64, n: f64| same(ty, n, v))
                }
                "ne" => {
                    let v = arg(0)?;
                    Box::new(move |_: f64, n: f64| !same(ty, n, v))
                }
                "range" => {
                    let (a, b) = (arg(0)?, arg(1)?);
                    Box::new(move |_: f64, n: f64| n >= a && n <= b)
                }
                "inc" => Box::new(|o: f64, n: f64| n > o),
                "dec" => Box::new(|o: f64, n: f64| n < o),
                "incby" => {
                    let d = arg(0)?;
                    Box::new(move |o: f64, n: f64| same(ty, n - o, d))
                }
                "changed" => Box::new(move |o: f64, n: f64| !same(ty, o, n)),
                "same" => Box::new(move |o: f64, n: f64| same(ty, o, n)),
                _ => return Err("scan next eq V | ne V | range A B | inc | dec | incby D | changed | same".into()),
            };
            let mut r = Reader::new(p);
            c.retain_mut(|(a, v)| match r.get(*a, ty.width()) {
                Some(b) => {
                    let n = ty.decode(b);
                    let k = keep(*v, n);
                    *v = n;
                    k
                }
                None => false,
            });
            println!("{} left", c.len());
            scan_save(ty, &c)
        }
        ["show", rest @ ..] => {
            let (ty, c) = scan_load()?;
            let n = rest.first().map(|x| num(x)).transpose()?.unwrap_or(20.0) as usize;
            let mut b = vec![0u8; ty.width()];
            for (a, v) in c.iter().take(n) {
                let now = if p.read(*a, &mut b) { ty.decode(&b).to_string() } else { "?".into() };
                println!("  {}  was {v}  now {now}", p.show(*a));
            }
            println!("{} in all", c.len());
            Ok(())
        }
        _ => Err("scan start|next|show (victory-probe help)".into()),
    }
}

// ---------------------------------------------------------------------------
// Held sessions

fn session(p: Arc<Proc>, mut lines: impl FnMut() -> Option<String>, echo: bool) -> R<()> {
    let held: Arc<Held> = Arc::new(Mutex::new(None));
    let mut cfg = Cfg::load();
    let shared = Arc::new(Mutex::new(cfg.clone()));
    {
        let (p, held, shared) = (p.clone(), held.clone(), shared.clone());
        std::thread::spawn(move || {
            loop {
                let now = held.lock().ok().and_then(|g| *g);
                if let (Some((h, m)), Ok(cfg)) = (now, shared.lock()) {
                    let _ = write_i32(&p, &cfg, "hour", h);
                    let _ = write_i32(&p, &cfg, "minute", m);
                }
                sleep(Duration::from_millis(100));
            }
        });
    }
    while let Some(line) = lines() {
        let line = line.trim().to_owned();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "quit" || line == "exit" {
            break;
        }
        if echo {
            println!("> {line}");
        }
        let w: Vec<&str> = line.split_whitespace().collect();
        if let Err(e) = run(&p, &mut cfg, Some(&held), &w) {
            println!("  {e}");
        }
        if let Ok(mut s) = shared.lock() {
            *s = cfg.clone();
        }
    }
    Ok(())
}

fn game_alive(pid: u32) -> bool {
    victory_processes().iter().any(|(id, _)| *id == pid)
}

/// Runs the lines appended to `file` (made empty first) until a `quit` line
/// or the game ends, keeping the clock held where they ask.
fn serve(file: &Path) -> R<()> {
    let p = Arc::new(Proc::attach()?);
    fs::write(file, "").map_err(|e| e.to_string())?;
    println!("serving {} for {} ({}): append commands, `quit` ends", file.display(), p.name, p.pid);
    let pid = p.pid;
    let mut done = 0usize;
    let mut pending: Vec<String> = Vec::new();
    session(
        p,
        || loop {
            if let Some(l) = pending.pop() {
                return Some(l);
            }
            if !game_alive(pid) {
                return None;
            }
            if let Ok(text) = fs::read_to_string(file) {
                let lines: Vec<&str> = text.lines().collect();
                // Only whole lines: the last one counts once a newline ends it.
                let whole = if text.ends_with('\n') { lines.len() } else { lines.len().saturating_sub(1) };
                if whole > done {
                    pending = lines[done..whole].iter().rev().map(|s| (*s).to_owned()).collect();
                    done = whole;
                    continue;
                }
            }
            sleep(Duration::from_millis(200));
        },
        true,
    )
}

const MENU: &str = "\
  time | time HH[:MM]     the world clock | set it
  freeze on|off           hold the clock where it is
  pos                     where the player is (after `find pos`)
  spot <name> | spots     note this place | list the noted ones
  quit";

fn menu() -> R<()> {
    let p = Arc::new(Proc::attach()?);
    println!("victory-probe for {} ({}), title image at 0x{:x}\n{MENU}", p.name, p.pid, p.img.0);
    let stdin = io::stdin();
    let mut it = stdin.lock().lines();
    session(
        p,
        || {
            print!("probe> ");
            let _ = io::stdout().flush();
            it.next().and_then(Result::ok)
        },
        false,
    )
}

const HELP: &str = "\
victory-probe: finds and holds words of the running title's memory, so that runs compared against
each other see the same scene (above all the same time of day). Nothing of the title is stored with
it: what it finds is kept in %LOCALAPPDATA%\\victory\\probe\\probe.cfg.

Holding the clock:
  victory-probe hold HH:MM          sets the world clock and holds it until the game ends
                                    (start it once the world is loaded)
  victory-probe hold-args HH:MM     the --set lines for the layer's own VICTORY_IMAGE_HOLD instead
  victory-probe menu                a console menu (the commands below, typed)
  victory-probe serve <file>        runs lines appended to <file>, for scripts; `quit` ends

Commands (also one at a time: victory-probe <command>):
  time | time HH[:MM] | freeze on|off | pos | spot <name> | spots
  read <addr> <type> | write <addr> <type> <value> | set <key> <value> | unset <key> | config | wait <s>
  Addresses: img+0x1234 | 0x1d2345678 | [img+0x10]+0x90 (brackets read a pointer).
  Types: u8 i16 i32 u32 i64 f32 f64.

Finding the words (once per build of the title, in the world, not paused):
  victory-probe find clock [secs]               the minute and hour (then `set minute`, `set hour`)
  victory-probe find pos <keys file> [rounds]   the player's position, read only (the game started
                                                with --set VICTORY_KEYS_FILE=<keys file>, no gamepad)
  victory-probe scan start <type> <value>|range A B|any --image  [--image]
  victory-probe scan next eq V|ne V|range A B|inc|dec|incby D|changed|same
  victory-probe scan show [n]
  victory-probe info                            the game's process and the title's image";

pub(crate) fn main(args: &[String]) -> R<()> {
    let w: Vec<&str> = args.iter().map(String::as_str).collect();
    match w[..] {
        [] | ["help" | "-h" | "--help"] => {
            println!("{HELP}");
            Ok(())
        }
        ["menu"] => menu(),
        ["serve", file] => serve(Path::new(file)),
        ["hold", t] => {
            clock_time(t)?;
            let p = Arc::new(Proc::attach()?);
            let pid = p.pid;
            let mut first = vec![format!("time {t}"), "freeze on".to_owned()].into_iter();
            session(
                p,
                move || {
                    if let Some(line) = first.next() {
                        return Some(line);
                    }
                    while game_alive(pid) {
                        sleep(Duration::from_secs(1));
                    }
                    None
                },
                true,
            )
        }
        ["hold-args", t] => {
            let (h, m) = clock_time(t)?;
            let cfg = Cfg::load();
            let off = |k: &str| -> R<String> {
                let e = cfg.get(k)?;
                e.strip_prefix("img+0x")
                    .map(str::to_owned)
                    .ok_or_else(|| format!("{k} is not in the image ({e}): VICTORY_IMAGE_HOLD cannot hold it"))
            };
            println!(
                "--set VICTORY_IMAGE_HOLD=hour={}:4={h},minute={}:4={m} --set VICTORY_IMAGE_HOLD_AFTER_S=120",
                off("hour")?,
                off("minute")?
            );
            Ok(())
        }
        ["info"] => {
            let p = Proc::attach()?;
            let gb = p.writable(false).iter().map(|r| r.size).sum::<u64>() as f64 / f64::from(1u32 << 30);
            let img_rw: u64 = p.writable(true).iter().map(|r| r.size).sum();
            println!(
                "{} ({}): title image at 0x{:x}, {} MB ({} MB writable); {gb:.1} GB writable in all",
                p.name,
                p.pid,
                p.img.0,
                p.img.1 >> 20,
                img_rw >> 20
            );
            Ok(())
        }
        ["find", "clock", ref rest @ ..] => {
            let p = Proc::attach()?;
            find_clock(&p, &mut Cfg::load(), rest.first().map(|s| num(s)).transpose()?.unwrap_or(30.0))
        }
        ["find", "pos", keys, ref rest @ ..] => {
            let p = Proc::attach()?;
            find_pos(&p, Path::new(keys), rest.first().map(|s| num(s)).transpose()?.unwrap_or(3.0) as u32)
        }
        ["scan", ref rest @ ..] => scan(&Proc::attach()?, rest),
        _ => {
            let p = Proc::attach()?;
            run(&p, &mut Cfg::load(), None, &w)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_read_as_hour_and_minute() {
        assert_eq!(clock_time("12:30"), Ok((12, 30)));
        assert_eq!(clock_time("7"), Ok((7, 0)));
        assert!(clock_time("24:00").is_err());
        assert!(clock_time("12:60").is_err());
        assert!(clock_time("noon").is_err());
    }

    #[test]
    fn values_round_trip_through_their_types() {
        for ty in TYPES {
            assert_eq!(Ty::from_code(ty.code()), Ok(ty));
            assert_eq!(ty.decode(&ty.encode(42.0)), 42.0);
            assert_eq!(ty.encode(1.0).len(), ty.width());
        }
        assert!(same(Ty::F32, 1.0, 1.000_01));
        assert!(!same(Ty::I32, 1.0, 2.0));
        assert_eq!(num("0x10"), Ok(16.0));
    }
}
