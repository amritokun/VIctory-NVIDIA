//! Read-only inspection of a pipeline cache, and the one cache action that creates
//! anything (an empty folder inside a run). Nothing here writes into an existing cache.
//!
//! Layouts are the ones `crates/victory-gpu/src/pipeline/known.rs` and
//! `library.rs` write: `known-shaders.bin` (stage u8, BLAKE3 32, size u32 LE,
//! container), `known-pipelines.bin` (u32 LE length, then the entry),
//! `early-pipelines.txt` (one key per line) and `slow-pipelines.txt`.

use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct CacheIdentity {
    pub dir: String,
    /// `COLD`, `WARM` or `UNKNOWN`. `STALE` needs concrete evidence of incompatibility,
    /// which this phase does not have; it is never inferred from a missing identity.
    pub state: String,
    pub known_shaders_bytes: u64,
    pub known_shaders_records: u64,
    pub known_pipelines_bytes: u64,
    pub known_pipelines_records: u64,
    pub early_lines: u64,
    pub slow_lines: u64,
    /// Set when a record runs past the end of its file (a torn write).
    pub truncated: bool,
    pub known_pipelines_modified_unix: Option<u64>,
}

/// Counts the shader records. Returns (records, truncated).
pub fn count_shader_records(bytes: &[u8]) -> (u64, bool) {
    let (mut at, mut n) = (0usize, 0u64);
    while at < bytes.len() {
        if at + 37 > bytes.len() {
            return (n, true);
        }
        let size = u32::from_le_bytes([
            bytes[at + 33],
            bytes[at + 34],
            bytes[at + 35],
            bytes[at + 36],
        ]) as usize;
        if at + 37 + size > bytes.len() {
            return (n, true);
        }
        at += 37 + size;
        n += 1;
    }
    (n, false)
}

/// Counts the pipeline records (each a u32 LE length and its entry). Returns (records, truncated).
pub fn count_pipeline_records(bytes: &[u8]) -> (u64, bool) {
    let (mut at, mut n) = (0usize, 0u64);
    while at < bytes.len() {
        if at + 4 > bytes.len() {
            return (n, true);
        }
        let len =
            u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]) as usize;
        if at + 4 + len > bytes.len() {
            return (n, true);
        }
        at += 4 + len;
        n += 1;
    }
    (n, false)
}

fn read_all(path: &Path) -> Option<Vec<u8>> {
    let mut f = File::open(path).ok()?;
    let mut v = Vec::new();
    f.read_to_end(&mut v).ok()?;
    Some(v)
}

fn line_count(path: &Path) -> u64 {
    fs::read_to_string(path)
        .map(|s| s.lines().filter(|l| !l.trim().is_empty()).count() as u64)
        .unwrap_or(0)
}

/// Inspects `dir` without writing anything. The pipeline folder is `dir/pipelines`
/// when present, else `dir` itself (both layouts are accepted, and reported).
pub fn inspect(dir: &Path) -> CacheIdentity {
    let base = if dir.join("pipelines").is_dir() {
        dir.join("pipelines")
    } else {
        dir.to_path_buf()
    };
    let shaders = read_all(&base.join("known-shaders.bin"));
    let pipelines = read_all(&base.join("known-pipelines.bin"));
    let (sb, sn, st) = shaders.as_deref().map_or((0, 0, false), |b| {
        let (n, t) = count_shader_records(b);
        (b.len() as u64, n, t)
    });
    let (pb, pn, pt) = pipelines.as_deref().map_or((0, 0, false), |b| {
        let (n, t) = count_pipeline_records(b);
        (b.len() as u64, n, t)
    });
    let truncated = st || pt;
    let has_known = shaders.is_some() || pipelines.is_some();
    let state = if truncated {
        "UNKNOWN"
    } else if !has_known {
        "COLD"
    } else if sn > 0 && pn > 0 {
        "WARM"
    } else {
        "UNKNOWN"
    };
    let modified = fs::metadata(base.join("known-pipelines.bin"))
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs());
    CacheIdentity {
        dir: dir.display().to_string(),
        state: state.to_string(),
        known_shaders_bytes: sb,
        known_shaders_records: sn,
        known_pipelines_bytes: pb,
        known_pipelines_records: pn,
        early_lines: line_count(&base.join("early-pipelines.txt")),
        slow_lines: line_count(&base.join("slow-pipelines.txt")),
        truncated,
        known_pipelines_modified_unix: modified,
    }
}

/// `NEW_CLEAN_CACHE`: creates an empty `cache` folder inside the run and returns it.
/// Copies nothing; any existing cache is left alone.
pub fn new_clean_cache(run_dir: &Path) -> std::io::Result<PathBuf> {
    let dir = run_dir.join("cache");
    fs::create_dir(&dir)?;
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shader_record(container: &[u8]) -> Vec<u8> {
        let mut v = vec![5u8];
        v.extend([0u8; 32]);
        v.extend((container.len() as u32).to_le_bytes());
        v.extend(container);
        v
    }

    fn pipeline_record(entry: &[u8]) -> Vec<u8> {
        let mut v = (entry.len() as u32).to_le_bytes().to_vec();
        v.extend(entry);
        v
    }

    #[test]
    fn counts_whole_records_and_flags_a_torn_end() {
        let mut s = shader_record(b"abc");
        s.extend(shader_record(b"defgh"));
        assert_eq!(count_shader_records(&s), (2, false));
        let torn = &s[..s.len() - 2];
        assert_eq!(count_shader_records(torn), (1, true));
        let mut p = pipeline_record(b"0123");
        p.extend(pipeline_record(b"xy"));
        assert_eq!(count_pipeline_records(&p), (2, false));
        assert_eq!(count_pipeline_records(&p[..p.len() - 1]), (1, true));
    }

    #[test]
    fn empty_dir_is_cold_and_inspect_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let before: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .count()
            .to_string()
            .into_bytes();
        let id = inspect(dir.path());
        assert_eq!(id.state, "COLD");
        assert_eq!(
            fs::read_dir(dir.path())
                .unwrap()
                .count()
                .to_string()
                .into_bytes(),
            before
        );
    }

    #[test]
    fn warm_when_known_files_are_whole_and_inspect_leaves_them_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("pipelines");
        fs::create_dir_all(&p).unwrap();
        let mut s = shader_record(b"abc");
        s.extend(shader_record(b"defgh"));
        fs::write(p.join("known-shaders.bin"), &s).unwrap();
        fs::write(p.join("known-pipelines.bin"), pipeline_record(b"0123")).unwrap();
        fs::write(p.join("early-pipelines.txt"), "aa\nbb\n").unwrap();
        let before = fs::read(p.join("known-pipelines.bin")).unwrap();
        let id = inspect(dir.path());
        assert_eq!(id.state, "WARM");
        assert_eq!(id.known_shaders_records, 2);
        assert_eq!(id.known_pipelines_records, 1);
        assert_eq!(id.early_lines, 2);
        assert!(!id.truncated);
        assert_eq!(fs::read(p.join("known-pipelines.bin")).unwrap(), before);
    }

    #[test]
    fn torn_cache_is_unknown_not_warm() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = shader_record(b"abc");
        s.truncate(s.len() - 1);
        fs::write(dir.path().join("known-shaders.bin"), &s).unwrap();
        fs::write(
            dir.path().join("known-pipelines.bin"),
            pipeline_record(b"0123"),
        )
        .unwrap();
        let id = inspect(dir.path());
        assert_eq!(id.state, "UNKNOWN");
        assert!(id.truncated);
    }

    #[test]
    fn new_clean_cache_is_empty_and_inside_the_run() {
        let dir = tempfile::tempdir().unwrap();
        let run = dir.path().join("r-x");
        fs::create_dir(&run).unwrap();
        let c = new_clean_cache(&run).unwrap();
        assert!(c.starts_with(&run));
        assert_eq!(fs::read_dir(&c).unwrap().count(), 0);
        assert!(new_clean_cache(&run).is_err(), "never reuses or overwrites");
    }
}
