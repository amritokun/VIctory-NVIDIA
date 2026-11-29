//! PlayStation button prompts for the device in the player's hands.
//!
//! The title has one Scaleform movie of Xbox button sprites in `data.rpf`.
//! When DirectStorage asks for that movie, a PlayStation replacement built by
//! `tools/ps_prompt_glyphs.py` can be served instead without changing the archive.
//! (From ProjectLeonida/mandy 51d343b8.)
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use super::gameinput::PromptFamily;

/// The archive and zlib stream that hold the title's input-icon movie.
pub const ARCHIVE: &str = "data.rpf";
pub const MOVIE_OFFSET: u64 = 0x117d_7000;
pub const MOVIE_SIZE: u32 = 28_148;

const FILE: &str = "ps_prompt_glyphs.gfx";
const VARIABLE: &str = "VICTORY_PS_GLYPHS";

/// Whether a read identifies the title's input-icon movie.
pub fn is_movie(file: &str, offset: u64, size: u32) -> bool {
    offset == MOVIE_OFFSET && size == MOVIE_SIZE && {
        let name = file.rsplit(['\\', '/']).next().unwrap_or(file);
        name.eq_ignore_ascii_case(ARCHIVE)
    }
}

/// A movie that can stand in for the title's: an uncompressed Scaleform or
/// Flash movie whose header and file size match the original.
fn valid(movie: &[u8]) -> Result<(), String> {
    if movie.len() != MOVIE_SIZE as usize {
        return Err(format!("{} bytes, not {MOVIE_SIZE}", movie.len()));
    }
    if !(movie.starts_with(b"GFX") || movie.starts_with(b"FWS")) {
        return Err("not an uncompressed GFX movie".into());
    }
    let length = u32::from_le_bytes([movie[4], movie[5], movie[6], movie[7]]);
    if length != MOVIE_SIZE {
        return Err(format!("its header says {length} bytes"));
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
enum Source {
    Off,
    File(PathBuf),
    Search,
}

fn source(value: Option<OsString>) -> Source {
    match value {
        Some(value)
            if matches!(
                value.to_string_lossy().trim().to_ascii_lowercase().as_str(),
                "off" | "0"
            ) =>
        {
            Source::Off
        }
        Some(value) if !value.is_empty() => Source::File(PathBuf::from(value)),
        _ => Source::Search,
    }
}

/// Search the runtime directory and its parents, plus Victory's data folder.
fn candidates() -> Vec<PathBuf> {
    let mut found = Vec::new();
    if let Some(home) = std::env::var_os("VICTORY_HOME") {
        found.push(PathBuf::from(home).join(FILE));
    } else if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        found.push(PathBuf::from(local).join("victory").join(FILE));
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut at = exe.parent().map(Path::to_path_buf);
        for _ in 0..7 {
            let Some(dir) = at else { break };
            found.push(dir.join(FILE));
            at = dir.parent().map(Path::to_path_buf);
        }
    }
    found.push(PathBuf::from(FILE));
    found
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    let movie = std::fs::read(path).map_err(|error| format!("cannot be read: {error}"))?;
    valid(&movie).map(|()| movie)
}

fn load() -> Option<Vec<u8>> {
    let path = match source(std::env::var_os(VARIABLE)) {
        Source::Off => return None,
        Source::File(path) => path,
        Source::Search => candidates().into_iter().find(|path| path.is_file())?,
    };
    match read(&path) {
        Ok(movie) => {
            tracing::info!(path = %path.display(), "prompt glyphs: PlayStation movie loaded");
            Some(movie)
        }
        Err(why) => {
            tracing::warn!(
                path = %path.display(),
                "prompt glyphs: the PlayStation movie is not usable: {why} (build it with tools/ps_prompt_glyphs.py)"
            );
            None
        }
    }
}

fn movie() -> Option<&'static [u8]> {
    static MOVIE: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    MOVIE.get_or_init(load).as_deref()
}

/// The replacement for this read, or `None` to leave the title's Xbox movie.
pub(crate) fn replacement(
    file: &str,
    offset: u64,
    size: u32,
    family: impl FnOnce() -> PromptFamily,
) -> Option<&'static [u8]> {
    if !is_movie(file, offset, size) {
        if offset == MOVIE_OFFSET {
            static ONCE: std::sync::Once = std::sync::Once::new();
            ONCE.call_once(|| {
                tracing::warn!(
                    file,
                    size,
                    "prompt glyphs: a read at the glyph movie's offset is not the movie"
                )
            });
        }
        return None;
    }
    let family = family();
    let served = (family == PromptFamily::PlayStation).then(movie).flatten();
    tracing::info!(
        family = family.name(),
        glyphs = if served.is_some() {
            "PlayStation"
        } else {
            "the title's own"
        },
        "prompt glyphs: the title reads its glyph movie"
    );
    served
}

#[cfg(test)]
mod tests {
    use super::*;

    fn movie(len: usize, header: &[u8; 4], length: u32) -> Vec<u8> {
        let mut movie = vec![0; len];
        movie[..4].copy_from_slice(header);
        movie[4..8].copy_from_slice(&length.to_le_bytes());
        movie
    }

    #[test]
    fn the_title_s_read_is_recognised_by_file_offset_and_size() {
        assert!(is_movie(r"G:\data.rpf", MOVIE_OFFSET, MOVIE_SIZE));
        assert!(is_movie("C:/Games/GTA6/DATA.RPF", MOVIE_OFFSET, MOVIE_SIZE));
        assert!(!is_movie(r"G:\data.rpf", MOVIE_OFFSET + 1, MOVIE_SIZE));
        assert!(!is_movie(r"G:\script.rpf", MOVIE_OFFSET, MOVIE_SIZE));
    }

    #[test]
    fn a_replacement_must_match_the_movie_it_replaces() {
        assert!(valid(&movie(MOVIE_SIZE as usize, b"GFX*", MOVIE_SIZE)).is_ok());
        assert!(valid(&movie(MOVIE_SIZE as usize, b"FWS\x09", MOVIE_SIZE)).is_ok());
        assert!(valid(&movie(100, b"GFX*", 100)).is_err());
        assert!(valid(&movie(MOVIE_SIZE as usize, b"CWS\x09", MOVIE_SIZE)).is_err());
    }

    #[test]
    fn a_variable_names_a_file_or_turns_the_feature_off() {
        assert_eq!(source(None), Source::Search);
        assert_eq!(source(Some("off".into())), Source::Off);
        assert_eq!(source(Some("0".into())), Source::Off);
        assert_eq!(
            source(Some(r"D:\glyphs\mine.gfx".into())),
            Source::File(PathBuf::from(r"D:\glyphs\mine.gfx"))
        );
    }
}
