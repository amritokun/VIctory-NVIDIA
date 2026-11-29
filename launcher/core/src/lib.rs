//! Victory Workbench core. No UI dependency: profiles, identities, run manifests,
//! cache inspection, telemetry reading, reports and A/B comparison.
//!
//! The core never starts `victory.exe`, never runs `warm`, never writes into
//! `game_dir`, original files or an existing cache.

pub mod cache;
pub mod compare;
pub mod hash;
pub mod manifest;
pub mod prepare;
pub mod profile;
pub mod reconcile;
pub mod report;
pub mod telemetry;
