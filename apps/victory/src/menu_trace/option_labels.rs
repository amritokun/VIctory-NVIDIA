//! Option labels for VIctory's native list rows. The title uses a type ID
//! to find a map from option values to text IDs. We serve our own maps at
//! that lookup, leaving the title in charge of its registry and its storage.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use anyhow::Result;
use victory_loader::{LoadedImage, Redirect, read_memory};

use crate::title_pattern::find_once;

const LOOKUP: &str = "E9 0B 00 00 00 CC CC CC CC CC CC CC CC CC CC CC \
                      56 48 8B 05 ?? ?? ?? ?? 48 85 C0 74 ?? 0F B7 50 10 \
                      48 85 D2 74 ?? 4C 8B 40 08 49 89 D1 4C 89 C0";
const LOOKUP_ENTRY: usize = 16;
const MENU_LOOKUP: &str = "48 89 C8 48 85 C9 75 06 85 D2 75 03 31 C0 C3 89 D1 \
                           E9 ?? ?? ?? ?? CC CC CC CC CC CC CC CC CC CC \
                           48 8B 49 F8 48 85 C9";
const MENU_JUMP: usize = 17;

type Lookup = extern "win64" fn(u32) -> usize;
static ORIGINAL: OnceLock<Lookup> = OnceLock::new();
static READY: AtomicBool = AtomicBool::new(false);
static MAPS: Mutex<Vec<OptionMap>> = Mutex::new(Vec::new());

/// A map's original metadata followed by our aligned control blocks.
struct OptionMap {
    setting: usize,
    type_id: u32,
    storage: Box<[u128]>,
}

const FREE: u8 = 0x80;
const GROUP_SLOTS: usize = 16;
const SLOT_BYTES: usize = 8;
const GROUP_BYTES: usize = GROUP_SLOTS + GROUP_SLOTS * SLOT_BYTES;
const MAP_BYTES: usize = 0x30;
const GROUPS: usize = 0x18;
const COUNT: usize = 0x1c;
const CONTROL: usize = 0x20;

pub(super) fn redirect(image: &LoadedImage) -> Result<bool> {
    let Some(thunk) = find_once(image, "option map lookup", LOOKUP) else {
        return Ok(false);
    };
    let Some(menu) = find_once(image, "menu option map lookup", MENU_LOOKUP) else {
        return Ok(false);
    };
    let entry = thunk + LOOKUP_ENTRY;
    let sites = [thunk, menu + MENU_JUMP];
    let base = image.base();
    if sites.iter().any(|&site| {
        let Some(code) = read_memory(base + site, 5) else {
            return true;
        };
        let displacement = i32::from_le_bytes(code[1..5].try_into().unwrap());
        code[0] != 0xe9 || (site + 5).checked_add_signed(displacement as isize) != Some(entry)
    }) {
        eprintln!("VIctory: native option names: lookup branches target different code");
        return Ok(false);
    }
    // SAFETY: the matched lookup takes its type ID in ecx and returns its
    // borrowed map in rax. The loaded title lives for the whole run.
    let stock = unsafe { std::mem::transmute::<usize, Lookup>(base + entry) };
    if ORIGINAL.set(stock).is_err() {
        return Ok(false);
    }
    for site in sites {
        // SAFETY: both sites are verified tail jumps to the same lookup,
        // our handler has its ABI, and no title thread has started.
        let redirected = unsafe { image.redirect_tail_jump(site, lookup as *const () as usize) }?;
        if let Redirect::Refused(why) = redirected {
            eprintln!("VIctory: native option names: {why}");
            return Ok(false);
        }
    }
    // If either redirect was refused, no custom type is ever published and
    // any redirect already installed still calls the stock lookup.
    READY.store(true, Ordering::Release);
    Ok(true)
}

extern "win64" fn lookup(type_id: u32) -> usize {
    let Some(stock) = ORIGINAL.get() else {
        return 0;
    };
    let original = stock(type_id);
    if original != 0 || !READY.load(Ordering::Acquire) {
        return original;
    }
    let maps = MAPS.lock().unwrap_or_else(|e| e.into_inner());
    maps.iter()
        .find(|map| map.type_id == type_id)
        .map_or(0, |map| map.storage.as_ptr() as usize)
}

/// Registers one immutable map for this setting from the stock map layout.
pub(super) fn register(setting: usize, seed: u32, texts: &[u32], borrowed: u32) -> Option<u32> {
    if !READY.load(Ordering::Acquire) {
        return None;
    }
    let stock = ORIGINAL.get()?;
    let mut maps = MAPS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(map) = maps.iter().find(|map| map.setting == setting) {
        return Some(map.type_id);
    }
    let original = stock(borrowed);
    let header = read_memory(original, MAP_BYTES)?;
    let groups = u32::from_le_bytes(header[GROUPS..COUNT].try_into().unwrap());
    let count = u32::from_le_bytes(header[COUNT..CONTROL].try_into().unwrap());
    let control = usize::from_le_bytes(header[CONTROL..CONTROL + 8].try_into().unwrap());
    if !groups.is_power_of_two()
        || groups > 4096
        || count == 0
        || count > groups * GROUP_SLOTS as u32
        || control == 0
        || !control.is_multiple_of(16)
    {
        return None;
    }
    let type_id = (0..4096)
        .map(|n| seed.wrapping_add(n))
        .find(|&id| id != 0 && maps.iter().all(|map| map.type_id != id) && stock(id) == 0)?;
    maps.push(OptionMap {
        setting,
        type_id,
        storage: build_map(&header, texts),
    });
    tracing::info!(target: "menu_trace", type_id = %format_args!("{type_id:08x}"),
                   options = texts.len(), "native option map installed");
    Some(type_id)
}

/// Option text IDs use the case-sensitive hash of the label's text.
pub(super) fn text_id(text: &str) -> u32 {
    let mut hash = 0u32;
    for byte in text.bytes() {
        hash = hash.wrapping_add(u32::from(byte));
        hash = hash.wrapping_add(hash << 10);
        hash ^= hash >> 6;
    }
    hash = hash.wrapping_add(hash << 3);
    hash ^= hash >> 11;
    hash.wrapping_add(hash << 15)
}

fn mix(mut hash: u32) -> u32 {
    hash ^= hash >> 16;
    hash = hash.wrapping_mul(0x85eb_ca6b);
    hash ^= hash >> 13;
    hash = hash.wrapping_mul(0xc2b2_ae35);
    hash ^ (hash >> 16)
}

fn build_map(header: &[u8], texts: &[u32]) -> Box<[u128]> {
    // Keep a free slot so probing for a missing value terminates.
    let groups = texts.len().div_ceil(GROUP_SLOTS - 1).next_power_of_two();
    let len = MAP_BYTES + groups * GROUP_BYTES;
    let mut storage = vec![0u128; len / 16].into_boxed_slice();
    let control = storage.as_ptr() as usize + MAP_BYTES;
    // SAFETY: the entire allocation is initialized and exclusively owned.
    let bytes = unsafe { std::slice::from_raw_parts_mut(storage.as_mut_ptr().cast::<u8>(), len) };
    bytes[..MAP_BYTES].copy_from_slice(header);
    bytes[GROUPS..COUNT].copy_from_slice(&(groups as u32).to_le_bytes());
    bytes[COUNT..CONTROL].copy_from_slice(&(texts.len() as u32).to_le_bytes());
    bytes[CONTROL..CONTROL + 8].copy_from_slice(&control.to_le_bytes());

    let data = &mut bytes[MAP_BYTES..];
    for group in data.as_chunks_mut::<GROUP_BYTES>().0 {
        group[..GROUP_SLOTS].fill(FREE);
    }
    for (value, text) in (0u32..).zip(texts) {
        let hash = mix(value);
        let mut group = (hash >> 7) as usize & (groups - 1);
        loop {
            let tags = group * GROUP_BYTES;
            if let Some(slot) = data[tags..tags + GROUP_SLOTS]
                .iter()
                .position(|&t| t == FREE)
            {
                data[tags + slot] = (hash & 0x7f) as u8;
                let at = tags + GROUP_SLOTS + slot * SLOT_BYTES;
                data[at..at + 4].copy_from_slice(&value.to_le_bytes());
                data[at + 4..at + 8].copy_from_slice(&text.to_le_bytes());
                break;
            }
            group = (group + 1) & (groups - 1);
        }
    }
    // MAPS owns the allocation for the life of the process. The title only
    // borrows the pointer returned by its lookup.
    storage
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn option_text_ids_keep_the_case_of_the_label() {
        assert_ne!(text_id("AMD FSR"), text_id("amd fsr"));
        assert_eq!(text_id(""), 0);
    }

    #[test]
    fn private_map_keeps_every_label_in_aligned_control_blocks() {
        let labels: Vec<u32> = (100..157).collect();
        let map = build_map(&[0; MAP_BYTES], &labels);
        let ptr = map.as_ptr() as usize;
        // SAFETY: reading the bytes of this initialized array.
        let bytes =
            unsafe { std::slice::from_raw_parts(map.as_ptr().cast::<u8>(), map.len() * 16) };
        let control = usize::from_le_bytes(bytes[CONTROL..CONTROL + 8].try_into().unwrap());
        assert_eq!(control, ptr + MAP_BYTES);
        assert_eq!(control % 16, 0);
        let groups = u32::from_le_bytes(bytes[GROUPS..COUNT].try_into().unwrap()) as usize;
        for (value, expected) in (0u32..).zip(labels) {
            let hash = mix(value);
            let mut group = (hash >> 7) as usize & (groups - 1);
            let found = loop {
                let start = MAP_BYTES + group * GROUP_BYTES;
                let tags = &bytes[start..start + GROUP_SLOTS];
                let hit = tags
                    .iter()
                    .enumerate()
                    .filter(|&(_, &tag)| tag == (hash & 0x7f) as u8)
                    .find_map(|(slot, _)| {
                        let at = start + GROUP_SLOTS + slot * SLOT_BYTES;
                        let key = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
                        (key == value)
                            .then(|| u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()))
                    });
                if hit.is_some() || tags.contains(&FREE) {
                    break hit;
                }
                group = (group + 1) & (groups - 1);
            };
            assert_eq!(found, Some(expected));
        }
    }
}
