//! Everything specific to the title: its container formats, build
//! identities, and the hooks we place in its code (located by per-build
//! offsets or byte-pattern signatures). What may and may not be stored here
//! is defined in docs/asset-policy.md.

pub mod prompts;
pub mod sgd5;

/// A specific build of the title executable we know how to run.
#[derive(Debug, Clone, Copy)]
pub struct KnownBuild {
    /// Our own label, e.g. "1.0.0 retail".
    pub label: &'static str,
    /// BLAKE3 of the original executable, hex.
    pub blake3: &'static str,
    /// Changes to its code made before it is mapped.
    pub patches: &'static [CodePatch],
    /// The RPF9 archive the title opens first during its start, beside the executable.
    pub startup_archive: &'static str,
    /// The archives beside the executable, by name.
    pub archives: &'static [&'static str],
    /// Files of the package the title cannot start without, checked before
    /// it runs.
    pub required_files: &'static [RequiredFile],
    /// Checked offsets for the keyboard prompt hook.
    pub key_prompts: prompts::HookOffsets,
}

/// A file of the package that the build needs, relative to its folder
/// (`/`-separated), with its size in a copy that runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RequiredFile {
    pub path: &'static str,
    pub size: u64,
    /// What the title does without it, as told to the player.
    pub without: &'static str,
}

/// A change to title code: at `rva`, the bytes `expect` (a short signature
/// checked before anything is written) become `write`, our own code.
#[derive(Debug, Clone, Copy)]
pub struct CodePatch {
    /// Our name for it, as logged.
    pub name: &'static str,
    pub rva: u32,
    pub expect: &'static [u8],
    pub write: &'static [u8],
}

/// `mov eax, 6; ret`: the upscaler a Series X uses.
const UPSCALER_6: &[u8] = &[0xb8, 0x06, 0x00, 0x00, 0x00, 0xc3];

/// Builds we support.
pub const KNOWN_BUILDS: &[KnownBuild] = &[KnownBuild {
    label: "Xbox Series master",
    blake3: "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93",
    // The title picks its upscaler by console: on a Series S with the
    // FidelityFX upscaler's capability, FSR 4 (type 7), else its own
    // (type 6, as on a Series X). Both functions that make the choice
    // return 6, so a Series S runs its own render profile with its own
    // upscaler. (From fxceless/victory-fork#798, where FSR 4's frames were
    // black with `--console series-s`.) On this tree FSR 4 runs, through
    // the translator, and costs: in the prologue's cell (RTX 3090 Ti,
    // 4,300 to 4,700 draws a frame) a median of 28.5 frames a second with
    // it against 30.9 without, 88 against 38 MB a frame of title memory
    // copied for the card and 21.6 against 0.8 MB a frame copied back.
    // Not applied when the title's FidelityFX path is asked for (DLSS,
    // frame generation, `VICTORY_FSR_PATH`: `victory run` says so).
    patches: &[
        CodePatch {
            name: "upscaler choice",
            rva: 0x7e_93f0,
            expect: &[0x48, 0x83, 0xec, 0x28, 0x80, 0x3d],
            write: UPSCALER_6,
        },
        CodePatch {
            name: "upscaler choice (the per-frame copy)",
            rva: 0x540_0190,
            expect: &[0x48, 0x83, 0xec, 0x28, 0x48, 0x8b],
            write: UPSCALER_6,
        },
    ],
    startup_archive: "appdata0.rpf",
    archives: &[
        "anim.rpf",
        "appdata0.rpf",
        "audio.rpf",
        "common.rpf",
        "data.rpf",
        "levels.rpf",
        "movies.rpf",
        "navmeshes.rpf",
        "packs.rpf",
        "script.rpf",
        "shaders.rpf",
        "textures.rpf",
    ],
    // A key the title looks up while loading is registered only from this
    // texture database. A package without it (a `data/ttdb` of another
    // packaging: `ttdb_peds.ttpf`, `ttdb_props.ttpf`, `textures_loose.ttpf`
    // and no `graphics` folder) never opens it, and the title stops at its
    // own breakpoint, +0x3e42541, with nothing saying why (#421, #595,
    // #1622).
    required_files: &[RequiredFile {
        path: "data/ttdb/graphics/ttdb_graphics.ttpf",
        size: 34_411_776,
        without: "the title stops while loading, at its own breakpoint +0x3e42541 (#421)",
    }],
    key_prompts: prompts::HookOffsets {
        movie_address_builder: prompts::PointerOffset(0x62f_3388),
        string_assign: prompts::CodeOffset(0xeb_ba60),
    },
}];

/// What is wrong with a package's required files: those not there, those of
/// another size than in a copy that runs (`(path, size)`), and those of the
/// right size whose contents are damaged (`(path, why)`).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct PackageCheck {
    pub missing: Vec<&'static RequiredFile>,
    pub other_size: Vec<(&'static RequiredFile, u64)>,
    pub other_content: Vec<(&'static RequiredFile, &'static str)>,
}

/// Checks the build's required files in the package folder `dir`. A file of
/// the expected size whose format we know is also read: a right-sized copy
/// with zeroed or damaged blocks is what a resumed download leaves, and the
/// title then stops on it later with nothing saying why.
pub fn check_package(build: &'static KnownBuild, dir: &std::path::Path) -> PackageCheck {
    let mut check = PackageCheck::default();
    for file in build.required_files {
        let path = file
            .path
            .split('/')
            .fold(dir.to_path_buf(), |p, part| p.join(part));
        match std::fs::metadata(&path) {
            Ok(m) if m.is_file() && m.len() == file.size => {
                if file.path.ends_with(".ttpf")
                    && let Err(why) = ttpf_problem(&path, m.len())
                {
                    check.other_content.push((file, why));
                }
            }
            Ok(m) if m.is_file() => check.other_size.push((file, m.len())),
            _ => check.missing.push(file),
        }
    }
    check
}

/// Reads a little-endian `u32` at `at`.
fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

/// Reads a little-endian `u64` at `at`.
fn u64_at(bytes: &[u8], at: usize) -> u64 {
    let mut b = [0u8; 8];
    b.copy_from_slice(&bytes[at..at + 8]);
    u64::from_le_bytes(b)
}

/// Reads exactly `buf.len()` bytes at `at`.
fn read_at(file: &mut std::fs::File, at: u64, buf: &mut [u8]) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    file.seek(SeekFrom::Start(at)).is_ok() && file.read_exact(buf).is_ok()
}

/// What is wrong with a `ETPF` layer header at `at` (`extent`: the bytes the
/// package gives it). The loader (`sub_143BDD340`) reads 0x10 bytes, requires
/// the magic, flags with mask 2 set, and a layer count of at most 0xFFFF; each
/// layer entry is 24 bytes, and the table it makes must fit its extent. In
/// the dump this check was written from the header at file 0x3100 reads
/// `ETPF`, flags 0x27a, 912 layers.
fn etpf_problem(
    header: &[u8; 16],
    file_size: u64,
    at: u64,
    extent: u64,
) -> Result<(), &'static str> {
    if &header[0..4] != b"ETPF" {
        return Err("its layer does not start as ETPF");
    }
    let flags = u32_at(header, 4);
    let count = u32_at(header, 8);
    if flags & 2 == 0 {
        return Err("its ETPF flags are damaged");
    }
    if count > 0xffff {
        return Err("its ETPF layer count is over 0xFFFF");
    }
    let span = 0x10 + 24 * u64::from(count);
    if span > extent {
        return Err("its ETPF layer table is longer than the space its extent gives it");
    }
    if at.checked_add(span).is_none_or(|end| end > file_size) {
        return Err("its ETPF layer table runs past the end of the file");
    }
    Ok(())
}

/// What is wrong with the contents of a `ttpf` file of `file_size` bytes, if
/// anything. Two packagings are accepted: a `RDS5` container, whose entry 0
/// points at the first extent (`(entry as u32) << 8`) and whose entry 1 gives
/// the extent's end in 4 KB pages (`(page1 - page0) << 12`), and a bare
/// `ETPF` layer at offset 0.
fn ttpf_problem(path: &std::path::Path, file_size: u64) -> Result<(), &'static str> {
    let mut file = std::fs::File::open(path).map_err(|_| "it cannot be read")?;
    if file_size < 4 {
        return Err("it is not RDS5 or ETPF");
    }
    let mut head = [0u8; 0x20];
    let n = (file_size as usize).min(head.len());
    use std::io::Read;
    file.read_exact(&mut head[..n]).map_err(|_| "it cannot be read")?;
    if &head[0..4] == b"ETPF" {
        if file_size < 0x10 {
            return Err("its ETPF header is truncated");
        }
        return etpf_problem((&head[..0x10]).try_into().unwrap(), file_size, 0, file_size);
    }
    if &head[0..4] != b"RDS5" {
        return Err("it is not RDS5 or ETPF");
    }
    if file_size < 0x20 {
        return Err("its RDS5 entry table is truncated");
    }
    let count = u64::from(u32_at(&head, 4));
    if 0x10 + 8 * count > file_size {
        return Err("its RDS5 entry table does not fit in the file");
    }
    if count < 2 {
        return Err("its RDS5 entry table has fewer than two extents");
    }
    let entry0 = u64_at(&head, 0x10);
    let entry1 = u64_at(&head, 0x18);
    let offset = u64::from((entry0 as u32) << 8);
    // Bits 30..51 of an entry are its 4 KB page.
    const PAGE: u64 = (1 << 22) - 1;
    let page0 = (entry0 >> 30) & PAGE;
    let page1 = (entry1 >> 30) & PAGE;
    let Some(pages) = page1.checked_sub(page0) else {
        return Err("its first extent ends before it starts");
    };
    let extent = pages << 12;
    if offset.checked_add(0x10).is_none_or(|end| end > file_size) {
        return Err("its first layer is outside the file");
    }
    let mut header = [0u8; 16];
    if !read_at(&mut file, offset, &mut header) {
        return Err("it cannot be read");
    }
    etpf_problem(&header, file_size, offset, extent)
}

/// Looks up a build by the BLAKE3 hash of its executable.
pub fn identify(blake3_hex: &str) -> Option<&'static KnownBuild> {
    KNOWN_BUILDS
        .iter()
        .find(|b| b.blake3.eq_ignore_ascii_case(blake3_hex))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_builds_are_well_formed() {
        for build in KNOWN_BUILDS {
            assert_eq!(build.blake3.len(), 64);
            assert!(build.blake3.bytes().all(|b| b.is_ascii_hexdigit()));
            assert_eq!(
                identify(&build.blake3.to_uppercase()).map(|b| b.label),
                Some(build.label)
            );
            for patch in build.patches {
                assert!(!patch.write.is_empty(), "{}", patch.name);
                assert_eq!(patch.expect.len(), patch.write.len(), "{}", patch.name);
            }
        }
        assert!(identify("00").is_none());
    }

    #[test]
    fn required_files_are_relative_and_sized() {
        for build in KNOWN_BUILDS {
            for file in build.required_files {
                assert!(
                    !file.path.starts_with('/')
                        && !file.path.contains('\\')
                        && !file.path.contains(".."),
                    "{}",
                    file.path
                );
                assert!(file.size > 0 && !file.without.is_empty(), "{}", file.path);
            }
        }
    }

    /// The build's first required file in the folder `dir`.
    fn required_path(dir: &std::path::Path) -> std::path::PathBuf {
        KNOWN_BUILDS[0].required_files[0]
            .path
            .split('/')
            .fold(dir.to_path_buf(), |p, part| p.join(part))
    }

    /// A folder of our own making holding one file: `bytes`, at the build's
    /// first required path.
    fn folder_with(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("victory-game-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = required_path(&dir);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
        dir
    }

    /// The smallest `RDS5` container the content check accepts: two entries,
    /// the first extent at file 0x3100 and 0xC000 bytes long, holding one
    /// `ETPF` layer. The rest of the file stays zeroed.
    fn rds5_bytes(file_len: usize, count: u32, entry0: u64, entry1: u64) -> Vec<u8> {
        let mut bytes = vec![0u8; file_len];
        bytes[0..4].copy_from_slice(b"RDS5");
        bytes[4..8].copy_from_slice(&count.to_le_bytes());
        bytes[0x10..0x18].copy_from_slice(&entry0.to_le_bytes());
        bytes[0x18..0x20].copy_from_slice(&entry1.to_le_bytes());
        bytes
    }

    /// A `ETPF` header as the loader reads it.
    fn etpf_header(flags: u32, count: u32) -> [u8; 16] {
        let mut header = [0u8; 16];
        header[0..4].copy_from_slice(b"ETPF");
        header[4..8].copy_from_slice(&flags.to_le_bytes());
        header[8..12].copy_from_slice(&count.to_le_bytes());
        header
    }

    /// Writes a passing `RDS5` header and layer into a file of `size` bytes.
    fn fill_ttpf(path: &std::path::Path, size: u64) {
        use std::io::{Seek, SeekFrom, Write};
        if size < 0x3100 + 0x10 {
            return;
        }
        let mut file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
        let mut bytes = [0u8; 0x20];
        bytes[0..4].copy_from_slice(b"RDS5");
        bytes[4..8].copy_from_slice(&2u32.to_le_bytes());
        bytes[0x10..0x18].copy_from_slice(&0x31u64.to_le_bytes());
        bytes[0x18..0x20].copy_from_slice(&(0xcu64 << 30).to_le_bytes());
        file.write_all(&bytes).unwrap();
        file.seek(SeekFrom::Start(0x3100)).unwrap();
        file.write_all(&etpf_header(2, 1)).unwrap();
    }

    /// A package folder of our own making, with the build's required files
    /// at the given sizes (`None`: left out). A `.ttpf` gets the smallest
    /// contents that pass the content check, so only the size varies.
    fn package(name: &str, sizes: &[Option<u64>]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("victory-game-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (file, size) in KNOWN_BUILDS[0].required_files.iter().zip(sizes) {
            if let Some(size) = size {
                let path = file
                    .path
                    .split('/')
                    .fold(dir.clone(), |p, part| p.join(part));
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::File::create(&path)
                    .unwrap()
                    .set_len(*size)
                    .unwrap();
                if file.path.ends_with(".ttpf") {
                    fill_ttpf(&path, *size);
                }
            }
        }
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_complete_package_passes() {
        let build = &KNOWN_BUILDS[0];
        let sizes: Vec<_> = build.required_files.iter().map(|f| Some(f.size)).collect();
        let dir = package("complete", &sizes);
        assert_eq!(check_package(build, &dir), PackageCheck::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_zeroed_right_sized_ttpf_is_named_by_content() {
        let build = &KNOWN_BUILDS[0];
        // A resumed download leaves the right size behind, with the blocks
        // it never wrote zeroed; the title stops on that with no reason.
        let dir = std::env::temp_dir().join(format!("victory-game-zeroed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for file in build.required_files {
            let path = file
                .path
                .split('/')
                .fold(dir.clone(), |p, part| p.join(part));
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::File::create(&path)
                .unwrap()
                .set_len(file.size)
                .unwrap();
        }
        let check = check_package(build, &dir);
        assert!(check.missing.is_empty() && check.other_size.is_empty());
        assert_eq!(
            check.other_content,
            vec![(
                &build.required_files[0],
                "it is not RDS5 or ETPF"
            )]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_valid_rds5_ttpf_passes_the_content_check() {
        let mut bytes = rds5_bytes(0x10000, 2, 0x31, 0xc << 30);
        bytes[0x3100..0x3110].copy_from_slice(&etpf_header(2, 1));
        let dir = folder_with("ttpf-valid", &bytes);
        let path = required_path(&dir);
        assert_eq!(ttpf_problem(&path, 0x10000), Ok(()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_layer_that_does_not_start_as_etpf_is_named() {
        let mut bytes = rds5_bytes(0x10000, 2, 0x31, 0xc << 30);
        bytes[0x3100..0x3110].copy_from_slice(&etpf_header(2, 1));
        bytes[0x3100..0x3104].copy_from_slice(b"XTPF");
        let dir = folder_with("ttpf-magic", &bytes);
        let path = required_path(&dir);
        assert_eq!(
            ttpf_problem_reason(&path, 0x10000),
            "its layer does not start as ETPF"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_layer_count_over_the_format_limit_is_named() {
        let mut bytes = rds5_bytes(0x10000, 2, 0x31, 0xc << 30);
        bytes[0x3100..0x3110].copy_from_slice(&etpf_header(2, 0x1_0000));
        let dir = folder_with("ttpf-count", &bytes);
        let path = required_path(&dir);
        assert_eq!(
            ttpf_problem_reason(&path, 0x10000),
            "its ETPF layer count is over 0xFFFF"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_truncated_entry_table_is_named() {
        // 0x2000 entries need 0x10010 bytes of table, more than the file.
        let bytes = rds5_bytes(0x10000, 0x2000, 0x31, 0xc << 30);
        let dir = folder_with("ttpf-table", &bytes);
        let path = required_path(&dir);
        assert_eq!(
            ttpf_problem_reason(&path, 0x10000),
            "its RDS5 entry table does not fit in the file"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_plain_etpf_at_offset_zero_passes() {
        let mut bytes = vec![0u8; 0x100];
        bytes[0..0x10].copy_from_slice(&etpf_header(2, 1));
        let dir = folder_with("ttpf-plain", &bytes);
        let path = required_path(&dir);
        assert_eq!(ttpf_problem(&path, 0x100), Ok(()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The reason `ttpf_problem` gives, for a test that expects one.
    fn ttpf_problem_reason(path: &std::path::Path, size: u64) -> &'static str {
        match ttpf_problem(path, size) {
            Ok(()) => panic!("{} passed the content check", path.display()),
            Err(why) => why,
        }
    }

    #[test]
    fn a_missing_or_resized_file_is_named() {
        let build = &KNOWN_BUILDS[0];
        let none: Vec<_> = build.required_files.iter().map(|_| None).collect();
        let dir = package("missing", &none);
        let check = check_package(build, &dir);
        assert_eq!(check.missing.len(), build.required_files.len());
        assert!(check.other_size.is_empty() && check.other_content.is_empty());
        let _ = std::fs::remove_dir_all(&dir);

        let short: Vec<_> = build
            .required_files
            .iter()
            .map(|f| Some(f.size / 2))
            .collect();
        let dir = package("short", &short);
        let check = check_package(build, &dir);
        assert!(check.missing.is_empty());
        // A file of another size is not content-checked: another packaging
        // may be valid at its own size.
        assert!(check.other_content.is_empty());
        assert_eq!(
            check
                .other_size
                .iter()
                .map(|(f, n)| (f.path, *n))
                .collect::<Vec<_>>(),
            build
                .required_files
                .iter()
                .map(|f| (f.path, f.size / 2))
                .collect::<Vec<_>>()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
