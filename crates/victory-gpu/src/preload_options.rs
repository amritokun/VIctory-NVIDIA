//! Settings shared by the F1 menu and the precompile launcher.

pub const JOBS: &str = "VICTORY_PRELOAD_JOBS";
pub const PIPELINES: &str = "VICTORY_PRELOAD_PIPELINES";
const DEFAULT_JOBS: usize = 16;

pub fn worker_limit() -> usize {
    std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get)
}

pub fn worker_count(requested: Option<usize>) -> usize {
    requested.filter(|&jobs| jobs > 0).unwrap_or(DEFAULT_JOBS).min(worker_limit())
}

pub fn launcher_scope(saved: Option<&str>) -> &'static str {
    if saved == Some("all") { "all" } else { "used" }
}
