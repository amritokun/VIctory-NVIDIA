//! Which console the title runs on. Titles pick settings (resolution,
//! memory budgets) by it, so the user chooses; Series X unless told.

use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Console {
    #[default]
    SeriesX,
    SeriesS,
}

impl Console {
    /// The GPU's pipes and packers, which the addresses of the XOR swizzle
    /// modes depend on.
    pub fn pipes(self) -> victory_formats::texture::PipeConfig {
        match self {
            Console::SeriesX => victory_formats::texture::PipeConfig::Pipes32Packers8,
            Console::SeriesS => victory_formats::texture::PipeConfig::Pipes8Packers4,
        }
    }

    /// Title memory in bytes: (GPU-optimal, standard), from the console's
    /// advanced configuration as documented in the GDK
    /// (`features/console/memory/system-memory-overview.md` and
    /// `features/graphics/whitepapers/series-s-optimizations.md` in
    /// `GDKDocumentationMarkdown.zip`). These figures are verified, not estimates.
    ///
    /// Series S is **not** a single standard range: it has 8,032 MiB of
    /// GPU-optimal memory at 224 GB/s plus 540 MiB of standard memory
    /// (8,572 MiB in all). Reporting none made `XMemGetWorkingSetStatistics`
    /// answer `gpu_optimal_limit = 0` and the DXGI adapter description
    /// `DedicatedVideoMemory = 0`, which told a title budgeting from either
    /// that it had no fast memory to allocate in.
    pub const fn title_memory(self) -> (usize, usize) {
        match self {
            Console::SeriesX => (10_208 << 20, 3_104 << 20),
            Console::SeriesS => (8_032 << 20, 540 << 20),
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Console::SeriesX => "Xbox Series X",
            Console::SeriesS => "Xbox Series S",
        }
    }
}

static SERIES_S: AtomicBool = AtomicBool::new(false);

/// Set before the title starts.
pub fn set(console: Console) {
    SERIES_S.store(console == Console::SeriesS, Ordering::Relaxed);
}

pub fn current() -> Console {
    if SERIES_S.load(Ordering::Relaxed) {
        Console::SeriesS
    } else {
        Console::SeriesX
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_consoles_report_a_gpu_optimal_pool() {
        // The GDK's advanced-configuration title budgets, in MiB.
        let (fast, standard) = Console::SeriesX.title_memory();
        assert_eq!((fast >> 20, standard >> 20), (10_208, 3_104));
        let (fast, standard) = Console::SeriesS.title_memory();
        assert_eq!((fast >> 20, standard >> 20), (8_032, 540));
        // Neither adapter description nor working-set statistics may say the
        // title has no fast memory.
        for console in [Console::SeriesX, Console::SeriesS] {
            let (fast, standard) = console.title_memory();
            assert!(fast > 0 && standard > 0);
            assert_eq!((fast + standard) >> 20, if console == Console::SeriesX { 13_312 } else { 8_572 });
        }
    }
}
