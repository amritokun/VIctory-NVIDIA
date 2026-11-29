//! X3D OPTION (F1, `VICTORY_X3D`): on an AMD processor with 3D V-Cache on one of its two CCDs, the
//! threads a frame waits for run on the CCD with the V-Cache.
//!
//! Which CCD has it is read from Windows, never guessed from the model's name: the logical
//! processors under the largest level-3 cache (`GetLogicalProcessorInformationEx`, `RelationCache`,
//! `cores::last_level_caches`) are the V-Cache half, if others sit under a smaller one. A 7950X3D
//! reports 96 MB over one CCD's sixteen logical processors and 32 MB over the other's; a 5800X3D,
//! 7800X3D or 9800X3D reports one level-3 cache over all of them, so there is nothing to move and
//! nothing is moved.
//!
//! What moves, with the option on and such a half found ([`Plan`]):
//!
//! - The title's threads that pin themselves (`SetThreadGroupAffinity`, victory-hle `kernel.rs`):
//!   the title asks by the console's processor numbers (its busiest workers to 0-7, one thread at
//!   "time critical" to 13). Its number `i` becomes the `i`-th of [`Plan::order`], the V-Cache
//!   half's logical processors first, then the others; so 0-7 land on the V-Cache CCD however
//!   Windows numbers it. Threads that never pin themselves stay with the scheduler.
//! - Our own threads a frame waits for (`cores::select_fast_cores`: the submitting thread and,
//!   with `VICTORY_FAST_CORES` at its default 2, its helpers; at 3 the list translators too), which
//!   on a processor of one core class otherwise ask for nothing: they are given the V-Cache half's
//!   CPU sets ([`vcache_sets`]).
//!
//! Not the whole process: `VICTORY_CACHE_CORES=1` (`cores::place_process`) does that, and was
//! slower in a measured run on a 9950X3D (median 27.9 fps placed against 38.8 not placed): the
//! title's other threads were short of processors. This option leaves them where they are.
//! Whether pinning only the hot threads helps is not measured; it is off unless asked for.
//!
//! The values: unset (the default) is off and changes nothing; `auto` uses whatever half Windows
//! reports; a model's id (`9950x3d`, [`MODELS`]) does the same but moves nothing unless the half
//! found has that model's cores under it (a check, so a wrong pick does nothing rather than
//! something odd), and nothing at all for a model with one CCD or V-Cache on both; `manual` takes
//! the logical processors in `VICTORY_X3D_CPUS` (`0-15`, `0-7,16-23`) as the half, checked
//! strictly ([`parse_cpus`]). Read once, at the first use: a change applies at the next start.

#[cfg(windows)]
use std::sync::OnceLock;

/// An AMD processor with 3D V-Cache: `ccds` dies of cores, `vcache_cores` of its cores under the
/// V-Cache (all of them on one CCD; on two CCDs, those of the one with it), `l3_mb` its level-3
/// cache in all, `both`: V-Cache on both CCDs.
#[derive(Debug, PartialEq, Eq)]
pub struct Model {
    pub id: &'static str,
    pub name: &'static str,
    pub cores: u8,
    pub ccds: u8,
    pub vcache_cores: u8,
    pub l3_mb: u16,
    pub both: bool,
    pub mobile: bool,
}

impl Model {
    /// Whether the option can move anything on it: two CCDs, V-Cache on one.
    pub fn pins(&self) -> bool {
        self.ccds == 2 && !self.both
    }
}

/// Every AMD processor with 3D V-Cache for desktops and laptops, as AMD lists them (to mid-2026;
/// the 9850X3D and 9950X3D2 are the newest). Server parts (EPYC "X") are left out.
#[rustfmt::skip]
pub const MODELS: &[Model] = &[
    // AM4, Zen 3: one CCD, 96 MB.
    Model { id: "5500x3d", name: "RYZEN 5 5500X3D", cores: 6, ccds: 1, vcache_cores: 6, l3_mb: 96, both: false, mobile: false },
    Model { id: "5600x3d", name: "RYZEN 5 5600X3D", cores: 6, ccds: 1, vcache_cores: 6, l3_mb: 96, both: false, mobile: false },
    Model { id: "5700x3d", name: "RYZEN 7 5700X3D", cores: 8, ccds: 1, vcache_cores: 8, l3_mb: 96, both: false, mobile: false },
    Model { id: "5800x3d", name: "RYZEN 7 5800X3D", cores: 8, ccds: 1, vcache_cores: 8, l3_mb: 96, both: false, mobile: false },
    // AM5, Zen 4.
    Model { id: "7500x3d", name: "RYZEN 5 7500X3D", cores: 6, ccds: 1, vcache_cores: 6, l3_mb: 96, both: false, mobile: false },
    Model { id: "7600x3d", name: "RYZEN 5 7600X3D", cores: 6, ccds: 1, vcache_cores: 6, l3_mb: 96, both: false, mobile: false },
    Model { id: "7800x3d", name: "RYZEN 7 7800X3D", cores: 8, ccds: 1, vcache_cores: 8, l3_mb: 96, both: false, mobile: false },
    Model { id: "7900x3d", name: "RYZEN 9 7900X3D", cores: 12, ccds: 2, vcache_cores: 6, l3_mb: 128, both: false, mobile: false },
    Model { id: "7950x3d", name: "RYZEN 9 7950X3D", cores: 16, ccds: 2, vcache_cores: 8, l3_mb: 128, both: false, mobile: false },
    // AM5, Zen 5: the V-Cache under the cores.
    Model { id: "9800x3d", name: "RYZEN 7 9800X3D", cores: 8, ccds: 1, vcache_cores: 8, l3_mb: 96, both: false, mobile: false },
    Model { id: "9850x3d", name: "RYZEN 7 9850X3D", cores: 8, ccds: 1, vcache_cores: 8, l3_mb: 96, both: false, mobile: false },
    Model { id: "9900x3d", name: "RYZEN 9 9900X3D", cores: 12, ccds: 2, vcache_cores: 6, l3_mb: 128, both: false, mobile: false },
    Model { id: "9950x3d", name: "RYZEN 9 9950X3D", cores: 16, ccds: 2, vcache_cores: 8, l3_mb: 128, both: false, mobile: false },
    Model { id: "9950x3d2", name: "RYZEN 9 9950X3D2", cores: 16, ccds: 2, vcache_cores: 16, l3_mb: 192, both: true, mobile: false },
    // Laptops.
    Model { id: "7945hx3d", name: "RYZEN 9 7945HX3D", cores: 16, ccds: 2, vcache_cores: 8, l3_mb: 128, both: false, mobile: true },
    Model { id: "9955hx3d", name: "RYZEN 9 9955HX3D", cores: 16, ccds: 2, vcache_cores: 8, l3_mb: 128, both: false, mobile: true },
];

/// A model by its id (`VICTORY_X3D`'s value), any case.
pub fn model(id: &str) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.id.eq_ignore_ascii_case(id.trim()))
}

/// The model whose name a processor's brand string holds (`AMD Ryzen 9 7950X3D 16-Core
/// Processor`), the longest name first so `9950X3D2` is not read as `9950X3D`.
pub fn model_of_brand(brand: &str) -> Option<&'static Model> {
    let brand = brand.to_ascii_uppercase();
    let mut all: Vec<&'static Model> = MODELS.iter().collect();
    all.sort_by_key(|m| std::cmp::Reverse(m.name.len()));
    all.into_iter().find(|m| {
        let number = m.name.rsplit(' ').next().unwrap_or(m.name);
        brand.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == number)
    })
}

/// What `VICTORY_X3D` asks for.
#[derive(Debug, PartialEq, Eq)]
pub enum Mode {
    Off,
    Auto,
    Model(&'static Model),
    Manual(Vec<u8>),
}

/// `VICTORY_X3D` and `VICTORY_X3D_CPUS` read: unset or empty is off; a value it does not know, or
/// `manual` with no list or a list refused, is an error (and the option stays off).
pub fn mode_of(x3d: &str, cpus: &str) -> Result<Mode, String> {
    match x3d.trim().to_ascii_lowercase().as_str() {
        "" | "0" | "off" => Ok(Mode::Off),
        "auto" => Ok(Mode::Auto),
        "manual" => parse_cpus(cpus, 64).map(Mode::Manual).map_err(|r| format!("VICTORY_X3D_CPUS: {}", r.say(64))),
        other => model(other).map(Mode::Model).ok_or_else(|| format!("VICTORY_X3D: no such value {other:?}")),
    }
}

/// Why a list of logical processors typed was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CpuReject {
    Empty,
    BadChar,
    EmptyPart,
    Backwards,
    TooBig,
    Twice,
}

impl CpuReject {
    /// What the menu says (`max`: the logical processors this PC has).
    pub fn say(self, max: usize) -> String {
        match self {
            CpuReject::Empty => "EMPTY: TYPE CPU NUMBERS".to_owned(),
            CpuReject::BadChar => "ONLY DIGITS, COMMA AND MINUS".to_owned(),
            CpuReject::EmptyPart => "A COMMA OR MINUS WITHOUT A NUMBER".to_owned(),
            CpuReject::Backwards => "A RANGE GOES UP: 0-7, NOT 7-0".to_owned(),
            CpuReject::TooBig => format!("ONLY CPUS 0 TO {}", max.saturating_sub(1)),
            CpuReject::Twice => "A CPU TWICE".to_owned(),
        }
    }
}

/// The characters a list may have while it is typed (`0-7,16-23`).
pub fn cpu_char(c: char) -> bool {
    c.is_ascii_digit() || c == ',' || c == '-'
}

/// A list of logical processors: numbers and ranges (`a-b`, `a` not above `b`) separated by
/// commas, each below `max` (and below 64, group 0's), none twice, sorted.
pub fn parse_cpus(text: &str, max: usize) -> Result<Vec<u8>, CpuReject> {
    let text = text.trim();
    if text.is_empty() {
        return Err(CpuReject::Empty);
    }
    if !text.chars().all(cpu_char) {
        return Err(CpuReject::BadChar);
    }
    let max = max.min(64);
    let number = |s: &str| -> Result<usize, CpuReject> {
        if s.is_empty() {
            return Err(CpuReject::EmptyPart);
        }
        // At most three digits: anything longer is past 64 anyway.
        if s.len() > 3 {
            return Err(CpuReject::TooBig);
        }
        let n: usize = s.parse().map_err(|_| CpuReject::BadChar)?;
        if n >= max { Err(CpuReject::TooBig) } else { Ok(n) }
    };
    let mut out: Vec<u8> = Vec::new();
    for part in text.split(',') {
        let (from, to) = match part.split_once('-') {
            Some((a, b)) => {
                if b.contains('-') {
                    return Err(CpuReject::EmptyPart);
                }
                (number(a)?, number(b)?)
            }
            None => {
                let n = number(part)?;
                (n, n)
            }
        };
        if from > to {
            return Err(CpuReject::Backwards);
        }
        for n in from..=to {
            if out.contains(&(n as u8)) {
                return Err(CpuReject::Twice);
            }
            out.push(n as u8);
        }
    }
    out.sort_unstable();
    Ok(out)
}

/// Logical processors as the shortest list of numbers and ranges (`0-7,16-23`).
pub fn ranges(lps: &[u8]) -> String {
    let mut sorted = lps.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let mut parts: Vec<String> = Vec::new();
    let mut i = 0;
    while i < sorted.len() {
        let mut j = i;
        while j + 1 < sorted.len() && sorted[j + 1] == sorted[j] + 1 {
            j += 1;
        }
        parts.push(if i == j { sorted[i].to_string() } else { format!("{}-{}", sorted[i], sorted[j]) });
        i = j + 1;
    }
    parts.join(",")
}

/// The level-3 caches as groups of logical processors (sorted, by their first) and their bytes.
pub fn groups(caches: &[(usize, u32)]) -> Vec<(Vec<u8>, u32)> {
    let mut out: Vec<(Vec<u8>, u32)> = caches
        .iter()
        .map(|&(mask, bytes)| ((0..usize::BITS as u8).filter(|i| mask >> i & 1 != 0).collect(), bytes))
        .filter(|(lps, _): &(Vec<u8>, u32)| !lps.is_empty())
        .collect();
    out.sort_by_key(|(lps, _)| lps[0]);
    out
}

/// What the option moves to: the V-Cache half's logical processors, their CPU set ids, and the
/// order the title's processor numbers are taken in (that half first, then the rest).
#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    pub lps: Vec<u8>,
    pub ids: Vec<u32>,
    pub order: Vec<u8>,
}

/// Why nothing is moved.
#[derive(Debug, PartialEq, Eq)]
pub enum NoPlan {
    Off,
    /// Cores of two classes (Intel's): the fast cores are asked for already.
    Hybrid,
    /// One size of level-3 cache over every logical processor: one CCD, or V-Cache on both.
    OneCache,
    /// The model picked has one CCD: all its cores have the V-Cache.
    ModelOneCcd,
    /// The model picked has V-Cache on both CCDs.
    ModelBothCached,
    /// The half found does not have the model's cores under it.
    CountMismatch { want: u8, found: usize },
    /// A logical processor typed that this PC does not have.
    ManualUnknown(u8),
    /// Every logical processor typed: nothing would move.
    ManualAll,
    /// Windows gave no processor sets.
    NoSets,
}

/// The plan for `mode` on a PC of `sets` (id, efficiency class, logical processor, core) and
/// level-3 `caches` (mask, bytes).
pub fn plan(mode: &Mode, sets: &[(u32, u8, u8, u8)], caches: &[(usize, u32)]) -> Result<Plan, NoPlan> {
    if *mode == Mode::Off {
        return Err(NoPlan::Off);
    }
    if sets.is_empty() {
        return Err(NoPlan::NoSets);
    }
    if sets.iter().any(|s| s.1 != sets[0].1) {
        return Err(NoPlan::Hybrid);
    }
    let lps: Vec<u8> = match mode {
        Mode::Off => return Err(NoPlan::Off),
        Mode::Manual(typed) => {
            if let Some(&missing) = typed.iter().find(|lp| !sets.iter().any(|s| s.2 == **lp)) {
                return Err(NoPlan::ManualUnknown(missing));
            }
            if typed.len() >= sets.len() {
                return Err(NoPlan::ManualAll);
            }
            typed.clone()
        }
        Mode::Auto | Mode::Model(_) => {
            if let Mode::Model(m) = mode {
                if m.ccds < 2 {
                    return Err(NoPlan::ModelOneCcd);
                }
                if m.both {
                    return Err(NoPlan::ModelBothCached);
                }
            }
            let most = caches.iter().map(|c| c.1).max().unwrap_or(0);
            let under = caches.iter().filter(|c| c.1 == most).fold(0usize, |all, c| all | c.0);
            let big: Vec<u8> = sets.iter().map(|s| s.2).filter(|lp| u32::from(*lp) < usize::BITS && under >> lp & 1 != 0).collect();
            if big.is_empty() || big.len() >= sets.len() {
                return Err(NoPlan::OneCache);
            }
            if let Mode::Model(m) = mode {
                let cores = {
                    let mut c: Vec<u8> = sets.iter().filter(|s| big.contains(&s.2)).map(|s| s.3).collect();
                    c.sort_unstable();
                    c.dedup();
                    c.len()
                };
                if cores != usize::from(m.vcache_cores) {
                    return Err(NoPlan::CountMismatch { want: m.vcache_cores, found: cores });
                }
            }
            big
        }
    };
    let mut lps = lps;
    lps.sort_unstable();
    let ids: Vec<u32> = sets.iter().filter(|s| lps.contains(&s.2)).map(|s| s.0).collect();
    let mut rest: Vec<u8> = sets.iter().map(|s| s.2).filter(|lp| !lps.contains(lp)).collect();
    rest.sort_unstable();
    let order: Vec<u8> = lps.iter().copied().chain(rest).collect();
    Ok(Plan { lps, ids, order })
}

/// This run's plan, worked out (and said in the log) at the first use.
#[cfg(windows)]
fn active() -> Option<&'static Plan> {
    static PLAN: OnceLock<Option<Plan>> = OnceLock::new();
    PLAN.get_or_init(|| {
        let x3d = std::env::var("VICTORY_X3D").unwrap_or_default();
        let cpus = std::env::var("VICTORY_X3D_CPUS").unwrap_or_default();
        let mode = match mode_of(&x3d, &cpus) {
            Ok(Mode::Off) => return None,
            Ok(mode) => mode,
            Err(why) => {
                tracing::warn!(why, "X3D option: value refused, nothing is moved");
                return None;
            }
        };
        match plan(&mode, &crate::cores::cpu_sets(), &crate::cores::last_level_caches()) {
            Ok(plan) => {
                tracing::info!(
                    x3d,
                    vcache = ranges(&plan.lps),
                    "X3D option: the title's self-pinned threads and the threads a frame waits for run on the CCD with 3D V-Cache"
                );
                Some(plan)
            }
            Err(why) => {
                tracing::info!(x3d, ?why, "X3D option: nothing is moved on this PC");
                None
            }
        }
    })
    .as_ref()
}

/// The order the title's processor numbers are taken in (`SetThreadGroupAffinity`, victory-hle),
/// the V-Cache half first; `None` with the option off or nothing to move.
#[cfg(windows)]
pub fn title_order() -> Option<&'static [u8]> {
    active().map(|p| p.order.as_slice())
}

/// The CPU sets of the V-Cache half, for our threads a frame waits for (`cores::select_fast_cores`).
#[cfg(windows)]
pub(crate) fn vcache_sets() -> Option<&'static [u32]> {
    active().map(|p| p.ids.as_slice())
}

/// The processor's name as Windows keeps it (`ProcessorNameString`), trimmed; empty if unknown.
#[cfg(windows)]
pub fn brand() -> String {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (key, value) = (wide(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0"), wide("ProcessorNameString"));
    let mut buffer = [0u16; 128];
    let mut bytes = (buffer.len() * 2) as u32;
    // SAFETY: terminated names, a buffer of `bytes` bytes and its size.
    let status = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buffer.as_mut_ptr().cast(), &mut bytes)
    };
    if status != 0 {
        return String::new();
    }
    let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..len]).trim().to_owned()
}

/// This PC's level-3 caches ([`groups`]) and its logical processors, for the menu.
#[cfg(windows)]
pub fn this_pc() -> (Vec<(Vec<u8>, u32)>, usize) {
    (groups(&crate::cores::last_level_caches()), crate::cores::cpu_sets().len())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `n` logical processors of one class, two to a core.
    fn like(n: u8) -> Vec<(u32, u8, u8, u8)> {
        (0..n).map(|i| (256 + u32::from(i), 0, i, i / 2)).collect()
    }

    fn low(n: u8) -> usize {
        (1usize << n) - 1
    }

    #[test]
    fn the_v_cache_half_is_the_one_under_the_larger_cache() {
        // A 7950X3D: 96 MB over 0-15, 32 MB over 16-31.
        let caches = [(low(16), 96 << 20), (low(32) & !low(16), 32 << 20)];
        let p = plan(&Mode::Auto, &like(32), &caches).unwrap();
        assert_eq!(p.lps, (0..16).collect::<Vec<u8>>());
        assert_eq!(p.ids.len(), 16);
        assert_eq!(p.order[..16], (0..16).collect::<Vec<u8>>()[..]);
        // The same processor with Windows numbering the V-Cache CCD second: its logical
        // processors come first in the title's order.
        let swapped = [(low(16), 32 << 20), (low(32) & !low(16), 96 << 20)];
        let p = plan(&Mode::Auto, &like(32), &swapped).unwrap();
        assert_eq!(p.lps, (16..32).collect::<Vec<u8>>());
        assert_eq!(p.order[..2], [16, 17]);
        assert_eq!(p.order[16..18], [0, 1]);
        // The model picked agrees (eight cores under the V-Cache)...
        assert!(plan(&Mode::Model(model("7950X3D").unwrap()), &like(32), &caches).is_ok());
        // ...or does not: a 7900X3D has six there, so nothing moves.
        assert_eq!(plan(&Mode::Model(model("7900x3d").unwrap()), &like(32), &caches), Err(NoPlan::CountMismatch { want: 6, found: 8 }));
    }

    #[test]
    fn one_cache_or_one_ccd_moves_nothing() {
        // A 5800X3D: one 96 MB cache over all sixteen.
        let one = [(low(16), 96 << 20)];
        assert_eq!(plan(&Mode::Auto, &like(16), &one), Err(NoPlan::OneCache));
        assert_eq!(plan(&Mode::Model(model("5800x3d").unwrap()), &like(16), &one), Err(NoPlan::ModelOneCcd));
        assert!(!model("5800x3d").unwrap().pins());
        // V-Cache on both CCDs: two caches of one size.
        let both = [(low(16), 96 << 20), (low(32) & !low(16), 96 << 20)];
        assert_eq!(plan(&Mode::Auto, &like(32), &both), Err(NoPlan::OneCache));
        assert_eq!(plan(&Mode::Model(model("9950x3d2").unwrap()), &like(32), &both), Err(NoPlan::ModelBothCached));
        // Off, and two classes of cores.
        assert_eq!(plan(&Mode::Off, &like(32), &both), Err(NoPlan::Off));
        let mut hybrid = like(32);
        hybrid[0].1 = 1;
        assert_eq!(plan(&Mode::Auto, &hybrid, &[(low(16), 96 << 20), (low(32) & !low(16), 32 << 20)]), Err(NoPlan::Hybrid));
    }

    #[test]
    fn a_manual_list_is_checked_strictly() {
        assert_eq!(parse_cpus("0-7,16-23", 32).unwrap(), (0..8).chain(16..24).collect::<Vec<u8>>());
        assert_eq!(parse_cpus(" 3 ", 32).unwrap(), [3]);
        assert_eq!(parse_cpus("", 32), Err(CpuReject::Empty));
        assert_eq!(parse_cpus("0.5", 32), Err(CpuReject::BadChar));
        assert_eq!(parse_cpus("0;1", 32), Err(CpuReject::BadChar));
        assert_eq!(parse_cpus("0,,1", 32), Err(CpuReject::EmptyPart));
        assert_eq!(parse_cpus("-3", 32), Err(CpuReject::EmptyPart));
        assert_eq!(parse_cpus("1-2-3", 32), Err(CpuReject::EmptyPart));
        assert_eq!(parse_cpus("7-0", 32), Err(CpuReject::Backwards));
        assert_eq!(parse_cpus("32", 32), Err(CpuReject::TooBig));
        assert_eq!(parse_cpus("0-99999", 32), Err(CpuReject::TooBig));
        assert_eq!(parse_cpus("0-3,2", 32), Err(CpuReject::Twice));
        assert_eq!(CpuReject::TooBig.say(32), "ONLY CPUS 0 TO 31");
        // In the plan: a processor the PC lacks, and every one of them, move nothing.
        assert_eq!(plan(&Mode::Manual(vec![0, 40]), &like(32), &[]), Err(NoPlan::ManualUnknown(40)));
        assert_eq!(plan(&Mode::Manual((0..32).collect()), &like(32), &[]), Err(NoPlan::ManualAll));
        let p = plan(&Mode::Manual(vec![16, 17]), &like(32), &[]).unwrap();
        assert_eq!((p.lps.as_slice(), &p.order[..3]), (&[16u8, 17][..], &[16u8, 17, 0][..]));
        assert_eq!(ranges(&[0, 1, 2, 3, 16, 17, 5]), "0-3,5,16-17");
        assert_eq!(mode_of("manual", "0-7").unwrap(), Mode::Manual((0..8).collect()));
        assert!(mode_of("manual", "").is_err() && mode_of("7950x3d!", "").is_err());
        assert_eq!(mode_of("", "0-7").unwrap(), Mode::Off);
        assert_eq!(mode_of("AUTO", "").unwrap(), Mode::Auto);
    }

    #[test]
    fn every_model_is_listed_once_and_found_by_its_brand_string() {
        let mut seen = std::collections::HashSet::new();
        for m in MODELS {
            assert!(seen.insert(m.id), "{}", m.id);
            assert_eq!(m.id, m.name.rsplit(' ').next().unwrap().to_ascii_lowercase());
            assert!(m.vcache_cores <= m.cores && (m.ccds == 1) == (m.vcache_cores == m.cores) || m.both);
            assert_eq!(model_of_brand(&format!("AMD Ryzen 9 {} 16-Core Processor", m.name.rsplit(' ').next().unwrap())), Some(m));
        }
        for id in ["5800x3d", "5700x3d", "5600x3d", "5500x3d", "7500x3d", "7600x3d", "7800x3d", "7900x3d", "7950x3d", "9800x3d", "9900x3d", "9950x3d", "7945hx3d", "9955hx3d"] {
            assert!(model(id).is_some(), "{id}");
        }
        assert_eq!(model_of_brand("AMD Ryzen 9 9950X3D2 16-Core Processor").map(|m| m.id), Some("9950x3d2"));
        assert_eq!(model_of_brand("AMD Ryzen 7 5800X 8-Core Processor"), None);
    }

    /// This PC, whatever it has: the groups cover its logical processors, and the brand reads.
    #[cfg(windows)]
    #[test]
    fn this_pc_is_read() {
        let (groups, logical) = this_pc();
        assert!(logical > 0);
        assert!(groups.iter().all(|(lps, _)| lps.iter().all(|lp| usize::from(*lp) < 64)));
        println!("{} logical processors, level-3 groups {:?}, brand {:?}", logical, groups.iter().map(|(l, b)| (ranges(l), b >> 20)).collect::<Vec<_>>(), brand());
    }
}
