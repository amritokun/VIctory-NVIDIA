//! Translated shaders kept on disk (decision 0003): under the configured
//! cache folder, keyed by the container's content and by the translator
//! (the BLAKE3 of its sources) and its settings, so a changed translator
//! never serves an old translation. Entries go through
//! `victory-pipeline`'s content-addressed cache, which writes them
//! atomically; an entry that does not read back is translated again.
//!
//! The on-disk encoding is defined in the format module.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicU64, Ordering};

use victory_pipeline::{Cache, CacheKey, Converter};
use victory_shader::emit::HostShader;

mod format;
use format::{decode, encode};

static CACHE: OnceLock<Cache> = OnceLock::new();
static HITS: AtomicU64 = AtomicU64::new(0);
static MISSES: AtomicU64 = AtomicU64::new(0);

/// Keeps translated shaders in `dir` from now on.
pub fn use_shader_cache(dir: PathBuf) {
    #[cfg(windows)]
    crate::pipeline::samplers::use_folder(dir.with_file_name("pipelines"));
    match Cache::open(dir) {
        Ok(cache) => {
            let _ = CACHE.set(cache);
        }
        Err(e) => tracing::warn!(error = %e, "no shader cache"),
    }
}

/// Shaders found in the cache and translated since the start.
pub(crate) fn counts() -> (u64, u64) {
    (HITS.load(Ordering::Relaxed), MISSES.load(Ordering::Relaxed))
}

/// What identifies a translation beside its container: the translator
/// (the BLAKE3 of its sources, `build.rs`), the settings it runs with, and
/// what it was told of the host. Not our executable: a rebuild of anything
/// else used to translate every shader again.
fn build() -> [u8; 32] {
    // The view heap's null slot differs by host GPU: a translation cached
    // without the clamp must not be served (`translation_fingerprint` below).
    crate::descriptor::host::probe_view_limit();
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        let limit = victory_shader::emit::loop_limit();
        if limit != victory_shader::emit::DEFAULT_LOOP_LIMIT {
            tracing::warn!(
                limit,
                "VICTORY_SHADER_LOOP_LIMIT: translated loops stop sooner"
            );
        }
        if victory_shader::emit::early_depth() {
            tracing::info!(
                "VICTORY_EARLY_DEPTH=1: pixel programs whose console code tests depth before them get the host's early depth-stencil test"
            );
        }
    });
    translation_key(victory_shader::emit::host_settings())
}

fn translation_key(host: [u32; 4]) -> [u8; 32] {
    // Shader switches are launch settings. Live menus leave these alone.
    static PREFIX: OnceLock<blake3::Hasher> = OnceLock::new();
    let mut hash = PREFIX.get_or_init(|| {
        let mut hash = blake3::Hasher::new();
        hash.update(env!("VICTORY_TRANSLATOR").as_bytes());
        hash.update(&victory_shader::emit::translation_environment_fingerprint());
        hash
    }).clone();
    for value in host {
        hash.update(&value.to_le_bytes());
    }
    *hash.finalize().as_bytes()
}

/// What tells one set of translations from another ([`build`]).
pub(crate) fn translation() -> [u8; 32] {
    build()
}

/// Puts the translation of `container` into the cache before any title asks
/// for it (`victory shaders`): whether it was there already, or why it does
/// not translate. The host is opened first, as a run does: what the card
/// can do decides the form of some programs.
pub fn precompile(container: &[u8]) -> Result<bool, String> {
    let _ = crate::host::host();
    let misses = MISSES.load(Ordering::Relaxed);
    host_shader(container)?;
    // (Counts other threads' misses too: the caller only adds them up.)
    Ok(MISSES.load(Ordering::Relaxed) == misses)
}

/// The translation of a console shader container, from the cache when
/// there is one.
pub(crate) fn host_shader(container: &[u8]) -> Result<HostShader, String> {
    let translate = |c: &[u8]| victory_shader::emit::translate(c).map_err(|e| e.to_string());
    let shader = match CACHE.get() {
        Some(cache) => cached(cache, &build(), container, translate),
        None => translate(container),
    }?;
    // Its static samplers into the list every process makes them from.
    #[cfg(windows)]
    crate::pipeline::samplers::know(&shader.static_samplers);
    Ok(shader)
}

/// The cache entry's converter: the build and the container in, the
/// encoded translation out. Retain a translation made by this converter so
/// a miss can use it directly after the disk entry is published.
struct Translate<F> {
    translate: F,
    produced: Mutex<Option<HostShader>>,
}

impl<F: Fn(&[u8]) -> Result<HostShader, String> + Send + Sync> Converter for Translate<F> {
    fn id(&self) -> &'static str {
        "shader.dxil"
    }
    fn version(&self) -> u32 {
        // The build fingerprint in the input does the versioning.
        1
    }
    fn convert(&self, input: &[u8]) -> anyhow::Result<Vec<u8>> {
        let shader = (self.translate)(&input[32..]).map_err(anyhow::Error::msg)?;
        let encoded = encode(&shader);
        *self.produced.lock().unwrap_or_else(|e| e.into_inner()) = Some(shader);
        Ok(encoded)
    }
}

fn cached(
    cache: &Cache,
    build: &[u8; 32],
    container: &[u8],
    translate: impl Fn(&[u8]) -> Result<HostShader, String> + Send + Sync,
) -> Result<HostShader, String> {
    let input = [&build[..], container].concat();
    let mut converter = Translate {
        translate,
        produced: Mutex::new(None),
    };
    let key = CacheKey::new(&converter, &input);
    let path = cache.path_for(&key);
    if let Some(shader) = std::fs::read(&path).ok().and_then(|bytes| decode(&bytes)) {
        HITS.fetch_add(1, Ordering::Relaxed);
        tracing::debug!(path = %path.display(), "shader from the cache");
        return Ok(shader);
    }

    let published = cache.convert_and_store(&key, &converter, &input);
    if let Some(shader) = converter.produced.get_mut().unwrap_or_else(|e| e.into_inner()).take() {
        MISSES.fetch_add(1, Ordering::Relaxed);
        match published {
            Ok(()) => tracing::debug!(path = %path.display(), "shader translated and cached"),
            Err(error) => tracing::debug!(path = %path.display(), %error, "shader translated, cache write failed"),
        }
        return Ok(shader);
    }
    Err(format!("{:#}", published.expect_err("successful conversion retains its shader")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use victory_shader::emit::{HostShader, StaticSampler, UserData};
    use victory_shader::resource::RootIndexedView;
    use victory_shader::{HwStage, RootType};

    fn shader() -> HostShader {
        HostShader {
            stage: HwStage::Ps,
            dxil: b"DXBC and the rest".to_vec(),
            user_data: vec![UserData {
                index: 8,
                slot: 1,
                root: RootType::Table,
                dword: 0,
            }],
            samplers: vec![[0x400, 0xc0_0000, 0x18f0_0000, 0]],
            static_samplers: vec![StaticSampler::from_words([
                0x400,
                0xc0_0000,
                0x18f0_0000,
                0,
            ])],
            root_cbvs: vec![2],
            root_srvs: vec![0, 3],
            root_uavs: vec![1],
            root_indexed_views: vec![RootIndexedView {
                table_slot: 1,
                constant_slot: 2,
                constant_dword: 3,
                byte_offset: 32,
                shift: 5,
            }],
        }
    }

    #[test]
    fn cached_prefix_preserves_full_fingerprint_and_host_settings() {
        let host = victory_shader::emit::host_settings();
        let mut full = blake3::Hasher::new();
        full.update(env!("VICTORY_TRANSLATOR").as_bytes());
        full.update(&victory_shader::emit::translation_fingerprint());
        let expected = *full.finalize().as_bytes();
        assert_eq!(super::translation_key(host), expected);
        for i in 0..host.len() {
            let mut other = host;
            other[i] ^= 1;
            assert_ne!(super::translation_key(other), expected);
        }
    }

    #[test]
    fn translations_come_back_from_the_cache() {
        let dir = tempfile::tempdir().unwrap();
        let cache = Cache::open(dir.path()).unwrap();
        let build = [7u8; 32];
        let container = b"a console container".as_slice();
        let runs = AtomicU64::new(0);
        let translate = |_: &[u8]| {
            runs.fetch_add(1, Ordering::Relaxed);
            Ok(shader())
        };
        assert_eq!(cached(&cache, &build, container, translate), Ok(shader()));
        assert_eq!(cached(&cache, &build, container, translate), Ok(shader()));
        assert_eq!(runs.load(Ordering::Relaxed), 1, "the second came from disk");

        // Another build translates again.
        assert_eq!(cached(&cache, &[8; 32], container, translate), Ok(shader()));
        assert_eq!(runs.load(Ordering::Relaxed), 2);

        // A damaged entry is a miss, translated and stored again.
        for e in walk(dir.path()) {
            std::fs::write(e, b"VSH1 broken").unwrap();
        }
        assert_eq!(cached(&cache, &build, container, translate), Ok(shader()));
        assert_eq!(runs.load(Ordering::Relaxed), 3);
        assert_eq!(cached(&cache, &build, container, translate), Ok(shader()));
        assert_eq!(runs.load(Ordering::Relaxed), 3);

        // Failures are not stored.
        let fail = |_: &[u8]| Err::<HostShader, _>("unsupported".to_owned());
        assert!(cached(&cache, &build, b"other", fail).is_err());
    }

    #[test]
    fn unreplaceable_cache_entry_still_yields_the_translation() {
        let dir = tempfile::tempdir().unwrap();
        let cache = Cache::open(dir.path()).unwrap();
        let build = [7; 32];
        let container = b"synthetic shader";
        assert_eq!(cached(&cache, &build, container, |_| Ok(shader())), Ok(shader()));
        let path = walk(dir.path()).pop().expect("published cache entry");
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        let runs = AtomicU64::new(0);
        assert_eq!(cached(&cache, &build, container, |_| {
            runs.fetch_add(1, Ordering::Relaxed);
            Ok(shader())
        }), Ok(shader()));
        assert_eq!(runs.load(Ordering::Relaxed), 1);
        assert!(path.is_dir());
        assert!(walk(dir.path()).is_empty());
    }

    fn walk(dir: &std::path::Path) -> Vec<PathBuf> {
        let mut files = Vec::new();
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            if e.path().is_dir() {
                files.extend(walk(&e.path()));
            } else {
                files.push(e.path());
            }
        }
        files
    }

    #[test]
    fn entries_round_trip_and_reject_damage() {
        let bytes = encode(&shader());
        assert_eq!(decode(&bytes), Some(shader()));
        assert_eq!(decode(&bytes[..bytes.len() - 1]), None);
        assert_eq!(decode(&[bytes.as_slice(), &[0]].concat()), None);
        assert_eq!(decode(b"VSH0"), None);
    }
}
