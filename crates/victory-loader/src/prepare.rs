//! Turns a title's image into something the Windows loader maps but does
//! not run. Pure byte manipulation, so it is testable on any host.

use victory_pe::layout::{self, dir, dll_flags, file_flags};
use victory_pe::{ImageInfo, PeError};

#[derive(Debug, thiserror::Error)]
pub enum PrepareError {
    #[error(transparent)]
    Pe(#[from] PeError),
    #[error("cannot patch image: {0}")]
    Patch(&'static str),
}

/// A patched copy of an image plus everything we need from the original.
#[derive(Debug, Clone)]
pub struct PreparedImage {
    /// Parsed from the *original* bytes: imports, TLS callbacks and entry
    /// point as the title expects them.
    pub info: ImageInfo,
    /// The patched bytes to hand to the Windows loader.
    pub bytes: Vec<u8>,
    /// BLAKE3 of the original bytes: identifies the exact build.
    pub original_hash: blake3::Hash,
    /// BLAKE3 of the title-code patches applied ([`PreparedImage::patch`]),
    /// if any: part of the copy's file name, so a patched copy and the
    /// plain one never stand in for each other.
    pub patched: Option<blake3::Hash>,
}

impl PreparedImage {
    /// File name for the patched copy, unique per original build (and per
    /// set of title-code patches).
    pub fn file_name(&self) -> String {
        match &self.patched {
            None => format!("victory-image-{}.dll", &self.original_hash.to_hex()[..16]),
            Some(p) => format!(
                "victory-image-{}-p{}.dll",
                &self.original_hash.to_hex()[..16],
                &p.to_hex()[..8]
            ),
        }
    }

    /// Changes title code: each patch is (RVA, the bytes expected there,
    /// the bytes to write). Every expected run is checked before anything
    /// is written, so a patch made for another build of the title changes
    /// nothing and is an error.
    pub fn patch(&mut self, patches: &[(u32, Vec<u8>, Vec<u8>)]) -> Result<(), PrepareError> {
        let mut at = Vec::with_capacity(patches.len());
        for (rva, old, new) in patches {
            if old.len() != new.len() || new.is_empty() {
                return Err(PrepareError::Patch(
                    "a title patch's old and new bytes differ in length",
                ));
            }
            let offset = self
                .info
                .rva_to_file_offset(*rva)
                .ok_or(PrepareError::Patch(
                    "a title patch's RVA is not file-backed",
                ))? as usize;
            if self.bytes.get(offset..offset + old.len()) != Some(old.as_slice()) {
                return Err(PrepareError::Patch(
                    "a title patch's expected bytes are not there (another build?)",
                ));
            }
            at.push(offset);
        }
        let mut id = blake3::Hasher::new();
        for ((rva, old, new), offset) in patches.iter().zip(at) {
            self.bytes[offset..offset + new.len()].copy_from_slice(new);
            id.update(&rva.to_le_bytes());
            id.update(old);
            id.update(new);
        }
        self.patched = Some(id.finalize());
        Ok(())
    }
}

/// Produces the patched copy. The changes are:
///
/// * `IMAGE_FILE_DLL` set, entry point cleared: the OS maps it like a DLL
///   and calls nothing;
/// * import directory points to its empty terminator and the bound-import
///   directory is cleared: we bind the original slots using `info.imports`;
/// * TLS callback pointer cleared: the OS still allocates static TLS for
///   the image, but callbacks only run when we call them (after binding);
///   its base relocation is made a no-op so the 0 survives a rebase;
/// * `FORCE_INTEGRITY` cleared, checksum zeroed: the copy is unsigned.
pub fn prepare(original: &[u8]) -> Result<PreparedImage, PrepareError> {
    let info = ImageInfo::parse(original)?;
    let mut bytes = original.to_vec();

    let fh = layout::file_header_offset(&bytes).ok_or(PrepareError::Patch("no file header"))?;
    let opt =
        layout::optional_header_offset(&bytes).ok_or(PrepareError::Patch("no optional header"))?;

    let characteristics = info.characteristics | file_flags::DLL;
    write_u16(
        &mut bytes,
        fh + layout::FILE_HEADER_CHARACTERISTICS,
        characteristics,
    )?;
    write_u32(&mut bytes, opt + layout::OPT_ADDRESS_OF_ENTRY_POINT, 0)?;
    write_u32(&mut bytes, opt + layout::OPT_CHECKSUM, 0)?;
    let dll_characteristics = info.dll_characteristics & !dll_flags::FORCE_INTEGRITY;
    write_u16(
        &mut bytes,
        opt + layout::OPT_DLL_CHARACTERISTICS,
        dll_characteristics,
    )?;

    // Windows 10 assigns static TLS to the prepared DLL when its empty
    // import table is present. The parser has already walked one descriptor
    // per module up to the null terminator, regardless of the recorded Size.
    if let Some(at) = layout::data_directory_offset(&bytes, dir::IMPORT) {
        let rva = layout::read_u32(&bytes, at).ok_or(PrepareError::Patch("no import RVA"))?;
        if rva != 0 {
            let terminator = u32::try_from(info.imports.len())
                .ok()
                .and_then(|count| count.checked_mul(IMPORT_DESCRIPTOR_SIZE))
                .and_then(|offset| rva.checked_add(offset))
                .ok_or(PrepareError::Patch("import terminator RVA overflow"))?;
            write_u32(&mut bytes, at, terminator)?;
            write_u32(&mut bytes, at + 4, IMPORT_DESCRIPTOR_SIZE)?;
        }
    }
    if let Some(at) = layout::data_directory_offset(&bytes, dir::BOUND_IMPORT) {
        write(&mut bytes, at, &[0; layout::DATA_DIRECTORY_SIZE])?;
    }

    if let Some(tls) = &info.tls
        && tls.callbacks_va != 0
    {
        let at = info
            .rva_to_file_offset(tls.directory_rva)
            .ok_or(PrepareError::Patch("TLS directory is not file-backed"))?;
        write_u64(
            &mut bytes,
            at as usize + layout::TLS64_ADDRESS_OF_CALLBACKS,
            0,
        )?;
        // The field's base relocation would turn the 0 into `delta` whenever
        // the loader maps the copy away from its preferred base (Wine always
        // does for DYNAMIC_BASE images), and the loader then reads callbacks
        // from there. Make that entry a no-op.
        // A field past the top of the RVA space has no relocation to clear.
        if let Some(field_rva) = tls
            .directory_rva
            .checked_add(layout::TLS64_ADDRESS_OF_CALLBACKS as u32)
        {
            for (entry, target) in dir64_relocations(&bytes, &info) {
                if target == field_rva {
                    write_u16(&mut bytes, entry, 0)?; // IMAGE_REL_BASED_ABSOLUTE
                }
            }
        }
    }

    title_pages(&mut bytes)?;

    Ok(PreparedImage {
        info,
        bytes,
        original_hash: blake3::hash(original),
        patched: None,
    })
}

/// The view heap the title declares in its image: `(A + B + C) + (R * P) / 32`
/// descriptors, `A`, `B` and `C` the pools its allocator keeps (131,072,
/// 196,608 and 32,768) and `R * P` the bytes of the page-backed part, a page
/// `R` of 131,072 bytes and a descriptor 32 of them, by `P` pages (216 in the
/// retail image, so 1,245,184 views; Marvisak/VIctory#1760).
///
/// Those five numbers are a record the title fills in once, at
/// `title+0x43a3c46` in the 2026-11-24 image: `mov rdx, 0x0003_0000_0002_0000`
/// writes A and B to `+0x184` and `+0x188`, `mov rcx, 0x0000_00d8_0002_0000`
/// 0x18 bytes on writes R to `+0x158` and P to `+0x15c` (the high half of the
/// immediate), and `mov dword [rbx + 0x18c], 32768` 0x22 bytes after that
/// writes C. The first of them names the block, and the two others are found
/// from it.
pub struct TitleViews {
    pages_at: usize,
    pages: u32,
    fixed: u32,
    per_page: u32,
}

impl TitleViews {
    /// Pages of the page-backed part of the heap.
    pub fn pages(&self) -> u32 {
        self.pages
    }

    /// Descriptors the title's heap asks the host for.
    pub fn count(&self) -> u32 {
        self.fixed + self.per_page * self.pages
    }
}

/// `mov rdx, 0x0003_0000_0002_0000` (A in its low half, B in its high one).
const POOLS_LOAD: [u8; 10] = [0x48, 0xBA, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x03, 0x00];
/// From it, `mov rcx, 0x0000_00d8_0002_0000` (R in its low half, P high).
const PAGES_LOAD: usize = 0x18;
/// From it, `mov dword [rbx + 0x18c], 32768` (C).
const POOL_C_LOAD: usize = 0x3A;

/// Reads the record the title keeps its view heap's size in. It is not ours to
/// know: an image that does not hold the block is an error, not a guess.
pub fn title_views(bytes: &[u8]) -> Result<TitleViews, PrepareError> {
    let mut found = None;
    for (at, window) in bytes.windows(POOLS_LOAD.len()).enumerate() {
        if window != POOLS_LOAD.as_slice() {
            continue;
        }
        if found.is_some() {
            return Err(PrepareError::Patch(
                "the title's heap settings appear twice",
            ));
        }
        found = Some(at);
    }
    let at = found.ok_or(PrepareError::Patch("no title heap settings in this image"))?;
    let read = |at: usize| {
        layout::read_u32(bytes, at).ok_or(PrepareError::Patch(
            "the title's heap settings are cut short",
        ))
    };

    let pages_load = at + PAGES_LOAD;
    let (a, b) = (read(at + 2)?, read(at + 6)?);
    let (r, pages) = match bytes.get(pages_load..pages_load + 2) {
        Some([0x48, 0xB9]) => (read(pages_load + 2)?, read(pages_load + 6)?),
        _ => return Err(PrepareError::Patch("the title's page count moved")),
    };
    let pool_c_load = at + POOL_C_LOAD;
    let c = match bytes.get(pool_c_load..pool_c_load + 6) {
        Some([0xC7, 0x83, 0x8C, 0x01, 0x00, 0x00]) => read(pool_c_load + 6)?,
        _ => return Err(PrepareError::Patch("the title's third pool moved")),
    };
    Ok(TitleViews {
        pages_at: pages_load + 6,
        pages,
        fixed: a.saturating_add(b).saturating_add(c),
        per_page: r / 32,
    })
}

/// `VICTORY_TITLE_PAGES=<n>`: the page count of the title's view heap, for a
/// host whose shader-visible heap holds fewer views than the title asks for
/// (#1760). At 140 the heap comes to 933,888, which a heap capped at 1,000,000
/// views holds with its dynamic slots (934,464 left to the title). Off without
/// the switch, and left alone when the heap the image declares already fits.
fn title_pages(bytes: &mut [u8]) -> Result<(), PrepareError> {
    let Some(pages) = std::env::var("VICTORY_TITLE_PAGES")
        .ok()
        .and_then(|v| v.trim().parse::<u32>().ok())
    else {
        return Ok(());
    };
    let views = title_views(bytes)?;
    if views.count() <= TITLE_VIEWS {
        tracing::info!(
            pages = views.pages,
            count = views.count(),
            "the title's view heap fits a {PORTABLE_VIEWS}-view host heap; VICTORY_TITLE_PAGES left alone"
        );
        return Ok(());
    }
    let from = views.pages;
    let was = views.count();
    let count = set_pages(bytes, &views, pages)?;
    if count <= TITLE_VIEWS {
        tracing::info!(
            from,
            to = pages,
            was,
            count,
            "title view heap pages lowered to fit the host's heap (VICTORY_TITLE_PAGES)"
        );
    } else {
        tracing::warn!(
            from,
            to = pages,
            was,
            count,
            "title view heap pages lowered, and the heap still does not fit the host's \
             {TITLE_VIEWS} views (VICTORY_TITLE_PAGES)"
        );
    }
    Ok(())
}

/// Writes a page count into the record, and answers the heap it then declares.
fn set_pages(bytes: &mut [u8], views: &TitleViews, pages: u32) -> Result<u32, PrepareError> {
    write_u32(bytes, views.pages_at, pages)?;
    Ok(views.fixed + views.per_page * pages)
}

/// The most views a host that caps shader-visible heaps keeps for the title:
/// `victory-gpu`'s `PORTABLE_VIEWS` less the `DYNAMIC` slots every list may
/// need for tables of its own, below which its heap cannot grow.
const PORTABLE_VIEWS: u32 = 1_000_000;
const DYNAMIC: u32 = 1 << 18;
const TITLE_VIEWS: u32 = PORTABLE_VIEWS - DYNAMIC;

/// Size of an IMAGE_IMPORT_DESCRIPTOR in the PE file.
const IMPORT_DESCRIPTOR_SIZE: u32 = 20;

/// Every `IMAGE_REL_BASED_DIR64` base relocation: (file offset of its entry,
/// RVA it patches). Empty if the image has no readable relocation table.
fn dir64_relocations(bytes: &[u8], info: &ImageInfo) -> Vec<(usize, u32)> {
    const DIR64: u16 = 10;
    let mut out = Vec::new();
    let Some(d) = layout::data_directory_offset(bytes, dir::BASERELOC) else {
        return out;
    };
    let (Some(rva), Some(size)) = (layout::read_u32(bytes, d), layout::read_u32(bytes, d + 4))
    else {
        return out;
    };
    let Some(start) = info.rva_to_file_offset(rva).filter(|_| size != 0) else {
        return out;
    };
    let (mut at, end) = (start as usize, start as usize + size as usize);
    while at + 8 <= end {
        let (Some(page), Some(block)) =
            (layout::read_u32(bytes, at), layout::read_u32(bytes, at + 4))
        else {
            break;
        };
        let block = block as usize;
        if block < 8 || at + block > end {
            break;
        }
        for entry in (at + 8..at + block).step_by(2) {
            let Some(e) = bytes.get(entry..entry + 2) else {
                break;
            };
            let e = u16::from_le_bytes([e[0], e[1]]);
            // A target past the top of the 32-bit RVA space can only come from
            // a malformed page RVA: skip it rather than wrap around.
            if e >> 12 == DIR64
                && let Some(target) = page.checked_add(u32::from(e & 0xFFF))
            {
                out.push((entry, target));
            }
        }
        at += block;
    }
    out
}

fn write_u16(bytes: &mut [u8], at: usize, v: u16) -> Result<(), PrepareError> {
    write(bytes, at, &v.to_le_bytes())
}
fn write_u32(bytes: &mut [u8], at: usize, v: u32) -> Result<(), PrepareError> {
    write(bytes, at, &v.to_le_bytes())
}
fn write_u64(bytes: &mut [u8], at: usize, v: u64) -> Result<(), PrepareError> {
    write(bytes, at, &v.to_le_bytes())
}
fn write(bytes: &mut [u8], at: usize, v: &[u8]) -> Result<(), PrepareError> {
    bytes
        .get_mut(at..at + v.len())
        .ok_or(PrepareError::Patch("header field outside of file"))?
        .copy_from_slice(v);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patches_own_test_binary() {
        let original = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let prepared = prepare(&original).unwrap();
        assert!(!prepared.info.is_dll(), "info describes the original");
        assert!(prepared.info.import_count() > 0);

        let patched = ImageInfo::parse(&prepared.bytes).unwrap();
        assert!(patched.is_dll());
        assert_eq!(patched.entry_rva, 0);
        assert!(patched.imports.is_empty());
        assert_eq!(patched.dll_characteristics & dll_flags::FORCE_INTEGRITY, 0);
        if let Some(tls) = &patched.tls {
            assert_eq!(tls.callbacks_va, 0);
            let field = tls.directory_rva + layout::TLS64_ADDRESS_OF_CALLBACKS as u32;
            assert!(
                dir64_relocations(&prepared.bytes, &patched)
                    .iter()
                    .all(|&(_, target)| target != field),
                "the cleared callback pointer must not be relocated"
            );
        }
        // Nothing else moved: same sections, same size.
        assert_eq!(patched.sections.len(), prepared.info.sections.len());
        assert_eq!(prepared.bytes.len(), original.len());
    }

    #[test]
    fn keeps_iat_slots_when_import_size_excludes_the_terminator() {
        let mut original = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let info = ImageInfo::parse(&original).unwrap();
        let directory = layout::data_directory_offset(&original, dir::IMPORT).unwrap();
        // This linker layout counts the descriptors for real modules only.
        let descriptor_bytes = u32::try_from(info.imports.len()).unwrap() * IMPORT_DESCRIPTOR_SIZE;
        write_u32(&mut original, directory + 4, descriptor_bytes).unwrap();
        let prepared = prepare(&original).unwrap();
        let empty = layout::read_u32(&prepared.bytes, directory).unwrap();
        assert_eq!(
            empty,
            layout::read_u32(&original, directory).unwrap() + descriptor_bytes
        );
        assert_eq!(
            layout::read_u32(&prepared.bytes, directory + 4),
            Some(IMPORT_DESCRIPTOR_SIZE)
        );
        let at = info.rva_to_file_offset(empty).unwrap() as usize;
        assert_eq!(
            &prepared.bytes[at..at + IMPORT_DESCRIPTOR_SIZE as usize],
            &[0; 20]
        );
        let iat = layout::data_directory_offset(&original, dir::IAT).unwrap();
        assert_eq!(
            &prepared.bytes[iat..iat + layout::DATA_DIRECTORY_SIZE],
            &original[iat..iat + layout::DATA_DIRECTORY_SIZE]
        );
        assert_eq!(prepared.info.import_count(), info.import_count());
        for module in &prepared.info.imports {
            for entry in &module.entries {
                let at = info.rva_to_file_offset(entry.iat_slot_rva).unwrap() as usize;
                assert_eq!(&prepared.bytes[at..at + 8], &original[at..at + 8]);
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_assigns_static_tls_to_a_prepared_dll() {
        // Model a title DLL using our own linked image. Loading a DLL leaves
        // its assigned index intact; the executable-specific redirect resets it.
        let mut original = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let flags =
            layout::file_header_offset(&original).unwrap() + layout::FILE_HEADER_CHARACTERISTICS;
        let characteristics =
            ImageInfo::parse(&original).unwrap().characteristics | file_flags::DLL;
        write_u16(&mut original, flags, characteristics).unwrap();
        let prepared = prepare(&original).unwrap();
        let info = &prepared.info;
        let tls = info.tls.as_ref().expect("the test binary uses static TLS");
        let directory = info.rva_to_file_offset(tls.directory_rva).unwrap() as usize;
        let index_va = layout::read_u64(&original, directory + 16).unwrap();
        let index_rva = index_va.checked_sub(info.image_base).unwrap();
        assert!(index_rva + 4 <= u64::from(info.size_of_image));

        let folder = tempfile::tempdir().unwrap();
        let image = crate::load(&prepared, folder.path()).unwrap();
        // SAFETY: the mapped test image contains the checked DWORD above.
        let assigned =
            unsafe { ((image.base() + index_rva as usize) as *const u32).read_unaligned() };
        // SAFETY: the prepared DLL has never been attached or given to a caller.
        unsafe { image.unload() };
        assert_ne!(
            assigned, 0,
            "the process executable already owns TLS slot zero"
        );
    }

    /// A relocation block whose page RVA is not page-aligned and lies near the
    /// top of the 32-bit RVA space: the target of its first entry is past
    /// 4 GiB and must be skipped, not overflow.
    #[test]
    fn relocation_targets_past_the_top_of_the_rva_space_are_skipped() {
        use victory_pe::SectionInfo;
        const BLOCK_AT: usize = 0x200;
        let mut bytes = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let mut info = ImageInfo::parse(&bytes).unwrap();
        // RVA 0x1000 is 12 bytes of file data at BLOCK_AT; nothing runs them.
        info.sections = vec![SectionInfo {
            name: ".reloc".into(),
            rva: 0x1000,
            virtual_size: 12,
            file_offset: BLOCK_AT as u32,
            file_size: 12,
            characteristics: 0,
        }];
        let dir = layout::data_directory_offset(&bytes, dir::BASERELOC).unwrap();
        write_u32(&mut bytes, dir, 0x1000).unwrap();
        write_u32(&mut bytes, dir + 4, 12).unwrap();
        // One block: a page RVA of 0xFFFFF001 with two DIR64 entries, at
        // offsets 0xFFF (target 0x1_0000_0000, past the top) and 0x010.
        write_u32(&mut bytes, BLOCK_AT, 0xFFFF_F001).unwrap();
        write_u32(&mut bytes, BLOCK_AT + 4, 12).unwrap();
        write_u16(&mut bytes, BLOCK_AT + 8, 0xAFFF).unwrap();
        write_u16(&mut bytes, BLOCK_AT + 10, 0xA010).unwrap();
        assert_eq!(
            dir64_relocations(&bytes, &info),
            [(BLOCK_AT + 10, 0xFFFF_F011)]
        );
    }

    /// A TLS directory at the top of the 32-bit RVA space (in a section that
    /// ends there) with one callback pointer: the RVA of the callback field
    /// lies past 4 GiB. The image must still be prepared.
    #[test]
    fn tls_directory_at_the_top_of_the_rva_space_is_prepared() {
        const IMAGE_BASE: u64 = 0x1_4000_0000;
        const TLS_RVA: u32 = 0xFFFF_FFE8;
        const CALLBACKS_RVA: u32 = 0xFFFF_FF80;
        // The TLS directory is at file offset 0x2E8, its callback pointer 24
        // bytes in.
        const TLS_AT: usize = 0x2E8;
        let mut image = vec![0u8; 0x400];
        image[..2].copy_from_slice(b"MZ");
        write_u32(&mut image, layout::DOS_E_LFANEW, 0x40).unwrap();
        image[0x40..0x44].copy_from_slice(b"PE\0\0");
        write_u16(&mut image, 0x44, victory_pe::MACHINE_AMD64).unwrap();
        write_u16(&mut image, 0x46, 1).unwrap(); // one section
        write_u16(&mut image, 0x54, 240).unwrap(); // optional header size
        write_u16(&mut image, 0x56, 0x0022).unwrap(); // executable, large address aware
        let opt = 0x58;
        write_u16(&mut image, opt, 0x20B).unwrap(); // PE32+
        write_u64(&mut image, opt + 24, IMAGE_BASE).unwrap();
        write_u32(&mut image, opt + 32, 0x1000).unwrap(); // section alignment
        write_u32(&mut image, opt + 36, 0x200).unwrap(); // file alignment
        write_u32(&mut image, opt + 56, 0x1000).unwrap(); // size of image
        write_u32(&mut image, opt + 60, 0x200).unwrap(); // size of headers
        write_u32(&mut image, opt + layout::OPT_NUMBER_OF_RVA_AND_SIZES, 16).unwrap();
        let tls_dir = opt + layout::OPT_DATA_DIRECTORY + 9 * layout::DATA_DIRECTORY_SIZE;
        write_u32(&mut image, tls_dir, TLS_RVA).unwrap();
        write_u32(&mut image, tls_dir + 4, 0x28).unwrap();
        // The one section: raw data at 0x200, mapped at the top of the RVA space.
        let sec = opt + 240;
        image[sec..sec + 4].copy_from_slice(b".tls");
        write_u32(&mut image, sec + 8, 0x200).unwrap(); // virtual size
        write_u32(&mut image, sec + 12, 0xFFFF_FF00).unwrap(); // virtual address
        write_u32(&mut image, sec + 16, 0x200).unwrap(); // raw size
        write_u32(&mut image, sec + 20, 0x200).unwrap(); // raw pointer
        write_u64(
            &mut image,
            TLS_AT + 24,
            IMAGE_BASE + u64::from(CALLBACKS_RVA),
        )
        .unwrap();
        // The callback array (at CALLBACKS_RVA) is empty: a zero slot.

        let prepared = prepare(&image).unwrap();
        assert_eq!(
            layout::read_u64(&prepared.bytes, TLS_AT + 24),
            Some(0),
            "the callback pointer is cleared"
        );
    }

    /// The retail image's heap record, as the title fills it in: A and B in one
    /// immediate, R and the page count in the next, C in a store of its own.
    fn title_heap_record(at: usize) -> Vec<u8> {
        let mut bytes = vec![0u8; 0x1000];
        bytes[at..at + 10].copy_from_slice(&POOLS_LOAD); // A = 131,072, B = 196,608
        bytes[at + PAGES_LOAD..at + PAGES_LOAD + 10]
            .copy_from_slice(&[0x48, 0xB9, 0x00, 0x00, 0x02, 0x00, 0xD8, 0x00, 0x00, 0x00]);
        bytes[at + POOL_C_LOAD..at + POOL_C_LOAD + 10]
            .copy_from_slice(&[0xC7, 0x83, 0x8C, 0x01, 0x00, 0x00, 0x00, 0x80, 0x00, 0x00]);
        bytes
    }

    #[test]
    fn finds_the_view_heap_the_title_declares() {
        let bytes = title_heap_record(0x100);
        let views = title_views(&bytes).unwrap();
        assert_eq!(views.pages(), 216);
        assert_eq!(views.count(), 1_245_184);
        assert_eq!((views.fixed, views.per_page), (360_448, 4096));
    }

    #[test]
    fn lowers_the_page_count_to_what_a_capped_heap_holds() {
        let mut bytes = title_heap_record(0x100);
        let views = title_views(&bytes).unwrap();
        let count = set_pages(&mut bytes, &views, 140).unwrap();
        assert_eq!(count, 933_888);
        assert!(count <= TITLE_VIEWS);
        assert_eq!(title_views(&bytes).unwrap().pages(), 140);
    }

    #[test]
    fn a_page_count_it_cannot_find_is_an_error_not_a_guess() {
        let mut bytes = title_heap_record(0x100);
        bytes[0x100 + POOL_C_LOAD + 2] = 0x8D;
        assert!(title_views(&bytes).is_err());
        // And a second block makes the one it means unknown.
        let mut twice = title_heap_record(0x100);
        twice[0x800..0x80A].copy_from_slice(&POOLS_LOAD);
        assert!(title_views(&twice).is_err());
    }

    #[test]
    fn file_name_is_stable_per_build() {
        let original = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let a = prepare(&original).unwrap();
        let b = prepare(&original).unwrap();
        assert_eq!(a.file_name(), b.file_name());
    }

    #[test]
    fn title_patches_check_before_they_write() {
        let original = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let mut prepared = prepare(&original).unwrap();
        let plain = prepared.file_name();
        let section = prepared.info.sections[0].clone();
        let rva = section.rva + 16;
        let at = prepared.info.rva_to_file_offset(rva).unwrap() as usize;
        let old = prepared.bytes[at..at + 4].to_vec();
        let new: Vec<u8> = old.iter().map(|b| !b).collect();

        // Wrong expected bytes (another build): an error, nothing written.
        let before = prepared.bytes.clone();
        let wrong = (rva, new.clone(), old.clone());
        assert!(
            prepared
                .patch(&[(rva, old.clone(), new.clone()), wrong])
                .is_err()
        );
        assert_eq!(prepared.bytes, before);
        assert_eq!(prepared.file_name(), plain);
        assert!(prepared.patch(&[(rva, old.clone(), vec![0])]).is_err());

        prepared.patch(&[(rva, old.clone(), new.clone())]).unwrap();
        assert_eq!(&prepared.bytes[at..at + 4], new.as_slice());
        let patched = prepared.file_name();
        assert_ne!(patched, plain, "a patched copy has a file name of its own");
        assert!(patched.starts_with(plain.trim_end_matches(".dll")));
    }
}
