//! Run identity, the immutable `run_manifest.json`, and the write guard that keeps
//! every generated file inside `runs/<RUN_ID>/`.

use crate::cache::CacheIdentity;
use crate::profile::EffectiveVar;
use serde::{Deserialize, Serialize};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

pub const MANIFEST_SCHEMA: &str = "victory.launcher.run_manifest.v1";
/// Version of the visual variable list. Must equal the Diagnostics value (see `visual_config_hash`).
pub const VISUAL_VARS_VERSION: u32 = 1;

/// Exact visual variable names; the same list as `crates/victory-gpu/src/diag.rs`.
pub const VISUAL_VARS: &[&str] = &[
    "VICTORY_AMBIENT",
    "VICTORY_AMBIENT_AIR",
    "VICTORY_AMBIENT_SPECULAR",
    "VICTORY_ACTIVATE_RAYS",
    "VICTORY_BVH_BUILDER",
    "VICTORY_DLSS",
    "VICTORY_DLSS_MODE",
    "VICTORY_EARLY_DEPTH",
    "VICTORY_FRAMEGEN",
    "VICTORY_FRAMEGEN_X",
    "VICTORY_FRAME_INTERVAL_MS",
    "VICTORY_HOST_WAVE",
    "VICTORY_LEAVE_OUT",
    "VICTORY_NATIVE_1440P",
    "VICTORY_SKIP_PIPELINES",
    "VICTORY_WATER_LIGHT",
];
pub const VISUAL_PREFIXES: &[&str] = &["VICTORY_WAVE_", "VICTORY_TEXTURE_"];

pub fn is_visual(name: &str) -> bool {
    VISUAL_VARS.contains(&name) || VISUAL_PREFIXES.iter().any(|p| name.starts_with(p))
}

/// BLAKE3 over every `VICTORY_*` pair, sorted (the whole configuration).
pub fn config_hash(pairs: &[(String, String)]) -> String {
    hash_pairs(pairs.iter().filter(|(k, _)| k.starts_with("VICTORY_")))
}

/// BLAKE3 over the visual subset only.
pub fn visual_config_hash(pairs: &[(String, String)]) -> String {
    hash_pairs(pairs.iter().filter(|(k, _)| is_visual(k)))
}

fn hash_pairs<'a>(pairs: impl Iterator<Item = &'a (String, String)>) -> String {
    let mut sorted: Vec<&(String, String)> = pairs.collect();
    sorted.sort();
    let mut text = format!("v{VISUAL_VARS_VERSION}\n");
    for (k, v) in sorted {
        text.push_str(&format!("{k}={v}\n"));
    }
    blake3::hash(text.as_bytes()).to_hex().to_string()
}

/// `r-<timestamp>-<pid>-<n>`. The caller supplies the timestamp (UTC, compact),
/// so the id is reproducible in tests.
pub fn run_id(timestamp_compact: &str, pid: u32, n: u32) -> String {
    format!("r-{timestamp_compact}-{pid}-{n}")
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct BuildIdentity {
    pub victory_sha256: String,
    pub label: String,
    /// `COMMIT`, `ARCHIVE_HASH` or `UNKNOWN`. The SHA-256 is always present.
    pub source_ref: String,
    pub source_ref_value: String,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct GameIdentity {
    pub exe_sha256: String,
    pub game_dir: String,
    pub console: String,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct EnvEntry {
    pub name: String,
    pub value: String,
    pub origin: String,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct Limits {
    pub telemetry_max_mb: u64,
    /// `max(2 × frame target, 100 ms)` unless overridden; recorded whatever it is.
    pub long_frame_ms: f64,
    /// Unavailable until a trustworthy memory budget exists.
    pub memory_pressure_mb: Option<u64>,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct RunManifest {
    pub schema: String,
    pub run_id: String,
    pub started_utc: String,
    pub build: BuildIdentity,
    pub game: GameIdentity,
    pub command_preview: String,
    pub env: Vec<EnvEntry>,
    pub config_hash: String,
    pub visual_config_hash: String,
    pub cache: CacheIdentity,
    pub diagnostics_level: String,
    pub telemetry_dir: String,
    pub limits: Limits,
    pub environment: String,
}

impl RunManifest {
    pub fn env_from(vars: &[EffectiveVar]) -> Vec<EnvEntry> {
        vars.iter()
            .map(|v| EnvEntry {
                name: v.name.clone(),
                value: v.value.clone(),
                origin: v.origin.label().to_string(),
            })
            .collect()
    }

    pub fn pairs(&self) -> Vec<(String, String)> {
        self.env
            .iter()
            .map(|e| (e.name.clone(), e.value.clone()))
            .collect()
    }
}

/// The only place generated files are written. Refuses absolute paths, `..`, and
/// anything outside the run folder. Creating a run folder is exclusive.
pub struct RunArea {
    root: PathBuf,
}

#[derive(Debug, PartialEq, Eq)]
pub enum AreaError {
    Exists(String),
    Escape(String),
    Io(String),
}

impl std::fmt::Display for AreaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AreaError::Exists(p) => write!(f, "run folder already exists: {p}"),
            AreaError::Escape(p) => write!(f, "write refused outside the run area: {p}"),
            AreaError::Io(e) => write!(f, "io: {e}"),
        }
    }
}

impl RunArea {
    pub fn new(runs_root: &Path) -> RunArea {
        RunArea {
            root: runs_root.to_path_buf(),
        }
    }

    /// Creates `runs/<run_id>/` exclusively. Fails if it already exists.
    pub fn create_run(&self, run_id: &str) -> Result<PathBuf, AreaError> {
        if run_id.contains(['/', '\\']) || run_id.contains("..") || run_id.is_empty() {
            return Err(AreaError::Escape(run_id.to_string()));
        }
        std::fs::create_dir_all(&self.root).map_err(|e| AreaError::Io(e.to_string()))?;
        let dir = self.root.join(run_id);
        std::fs::create_dir(&dir).map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                AreaError::Exists(dir.display().to_string())
            } else {
                AreaError::Io(e.to_string())
            }
        })?;
        Ok(dir)
    }

    /// Resolves `rel` under `run_dir`, refusing anything that would leave it.
    pub fn resolve(&self, run_dir: &Path, rel: &str) -> Result<PathBuf, AreaError> {
        let p = Path::new(rel);
        let safe = !p.is_absolute()
            && p.components().all(|c| matches!(c, Component::Normal(_)))
            && run_dir.starts_with(&self.root);
        if !safe {
            return Err(AreaError::Escape(rel.to_string()));
        }
        Ok(run_dir.join(p))
    }

    /// Writes a file that must not exist yet (immutable once written).
    pub fn write_new(&self, run_dir: &Path, rel: &str, text: &str) -> Result<PathBuf, AreaError> {
        let path = self.resolve(run_dir, rel)?;
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::AlreadyExists {
                    AreaError::Exists(path.display().to_string())
                } else {
                    AreaError::Io(e.to_string())
                }
            })?;
        f.write_all(text.as_bytes())
            .map_err(|e| AreaError::Io(e.to_string()))?;
        drop(f);
        let mut perms = std::fs::metadata(&path)
            .map_err(|e| AreaError::Io(e.to_string()))?
            .permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&path, perms).map_err(|e| AreaError::Io(e.to_string()))?;
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn hashes_are_order_independent_and_deterministic() {
        let a = pairs(&[("VICTORY_DLSS", "1"), ("VICTORY_WAVE_LOCAL", "0")]);
        let b = pairs(&[("VICTORY_WAVE_LOCAL", "0"), ("VICTORY_DLSS", "1")]);
        assert_eq!(config_hash(&a), config_hash(&b));
        assert_eq!(visual_config_hash(&a), visual_config_hash(&b));
        assert_eq!(config_hash(&a), config_hash(&a));
    }

    #[test]
    fn visual_hash_moves_only_with_visual_variables() {
        let base = pairs(&[("VICTORY_DLSS", "1"), ("VICTORY_PIPELINE_WORKERS", "8")]);
        let perf = pairs(&[("VICTORY_DLSS", "1"), ("VICTORY_PIPELINE_WORKERS", "12")]);
        let vis = pairs(&[("VICTORY_DLSS", "0"), ("VICTORY_PIPELINE_WORKERS", "8")]);
        assert_eq!(visual_config_hash(&base), visual_config_hash(&perf));
        assert_ne!(config_hash(&base), config_hash(&perf));
        assert_ne!(visual_config_hash(&base), visual_config_hash(&vis));
    }

    /// Golden pair set shared with the Diagnostics crate (its test asserts the same hashes).
    pub const GOLDEN_PAIRS: &[(&str, &str)] = &[
        ("VICTORY_DLSS", "1"),
        ("VICTORY_WAVE_LOCAL", "0"),
        ("VICTORY_PIPELINE_WORKERS", "12"),
    ];
    pub const GOLDEN_CONFIG_HASH: &str =
        "59c77d52022a4909dff4bb847013df8941ca6330242ec27bb12631af9126a76c";
    pub const GOLDEN_VISUAL_HASH: &str =
        "7e8324185915d9f867e1294f28f59483cb4fedb4f8af6162f1424e3ec3df56c2";

    #[test]
    fn golden_hashes_match_the_diagnostics_crate() {
        let p = pairs(GOLDEN_PAIRS);
        assert_eq!(config_hash(&p), GOLDEN_CONFIG_HASH);
        assert_eq!(visual_config_hash(&p), GOLDEN_VISUAL_HASH);
    }

    #[test]
    fn run_id_format_is_stable() {
        assert_eq!(
            run_id("20261128-193000", 7412, 1),
            "r-20261128-193000-7412-1"
        );
    }

    #[test]
    fn run_folder_is_created_exclusively() {
        let dir = tempfile::tempdir().unwrap();
        let area = RunArea::new(&dir.path().join("runs"));
        area.create_run("r-a").unwrap();
        assert!(matches!(area.create_run("r-a"), Err(AreaError::Exists(_))));
    }

    #[test]
    fn writes_outside_the_run_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let area = RunArea::new(&dir.path().join("runs"));
        let run = area.create_run("r-b").unwrap();
        assert!(matches!(
            area.resolve(&run, "../escape.txt"),
            Err(AreaError::Escape(_))
        ));
        assert!(matches!(
            area.resolve(&run, "sub/../../x"),
            Err(AreaError::Escape(_))
        ));
        assert!(
            matches!(area.resolve(&run, "C:/abs.txt"), Err(AreaError::Escape(_)))
                || cfg!(not(windows))
        );
        assert!(area.resolve(&run, "ok/file.json").is_ok());
    }

    #[test]
    fn manifest_is_written_once_and_read_only() {
        let dir = tempfile::tempdir().unwrap();
        let area = RunArea::new(&dir.path().join("runs"));
        let run = area.create_run("r-c").unwrap();
        let p = area.write_new(&run, "run_manifest.json", "{}").unwrap();
        assert!(std::fs::metadata(&p).unwrap().permissions().readonly());
        assert!(matches!(
            area.write_new(&run, "run_manifest.json", "{\"x\":1}"),
            Err(AreaError::Exists(_))
        ));
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "{}");
    }
}
