//! The stock Graphics rows' choices, kept for the next start.
//!
//! The Graphics tab's rows other than VIctory's are the title's own
//! (`settings_accept`: [`GRAPHICS_ROWS`], [`ADVANCED_ROWS`]). Confirmed, the
//! title applies them with its graphics-device reset, which hung in game. So
//! without `VICTORY_LIVE_RESETS=1` ([`settings_accept::live_resets`]) the
//! guard puts every change to them back — what SetSettings is handed holds
//! the current settings — and VIctory keeps the change for the next start:
//!
//! - in the menu: at its open ([`opened`], the hook after the copy that makes
//!   the working copy, `0x23A54CD`) the kept entries are written into the
//!   copy, so the rows show what the next start applies, and the session's
//!   knowledge starts empty. Every guard call records the copy's every
//!   member as it stood before the put-back ([`record`]), and whether the
//!   put-back went into the copy itself (the menu's apply hands SetSettings
//!   the copy: in place, so the copy no longer shows the menu's choices). At
//!   the close ([`close`], with the copy) the kept entries take the menu's
//!   values — the record's where the copy was put back in place, else the
//!   copy's as it stands — and the members the guard saw changed join: a
//!   kept choice set back to what the game runs is kept at that value, not
//!   left stale, and a close that changed nothing writes nothing;
//! - a revert (NO, [`revert`]) drops the session, and the close after it
//!   keeps nothing: the copy then holds the snapshot the revert put back,
//!   the game's values, not a choice. The session ends at the close.
//! - a choice is kept in VIctory's settings file as
//!   `stock=<hash>:<type>:<value>,...` beside `resolution=`: one entry per
//!   member, named by the hash of its name as the retail build's
//!   descriptors hold it, with the descriptor's type byte and the member's
//!   u32 (a bool's 0 or 1), the entries in the collection's order;
//! - at the start, with the rows and the native output path, the entries
//!   are checked against the descriptors of the mapped image ([`install`]):
//!   an entry whose hash is no stock member's, or whose type is not its
//!   member's, is skipped with a warning. The rest are written into every
//!   copy the title makes of its settings collection ([`store`], the host
//!   call of the settings-store stub in `apps/victory/src/pc_settings.rs`),
//!   the boot apply's first: the title loads its settings into the
//!   collection (`0x1D6FE80`), stores a copy of them through `0x1D70750`
//!   (`0x1D71374`), and only then applies the video settings (`0x1D71397`)
//!   and makes its device, which reads the collection back. A kept
//!   render-scaling value (scalingMode) whose scene at the output the
//!   session runs at would be past 2560x1440, more than the render-target
//!   heap has, is applied at what fits for that output
//!   ([`settings_accept::start_mode`]), the file keeping the value saved
//!   and the row's description saying both shares ([`fitted_scaling`]);
//!
//! With `VICTORY_LIVE_RESETS=1` nothing is kept: the rows apply live as the
//! title applies them. Without the native output path (Series S, the stock
//! output) there is no store stub, and the rows are read-only.
//!
//! The list the store writes is the one the start loaded: a choice saved
//! during a session is the next start's, and the title's own settings never
//! hold the stock rows' changes, so the file it writes when the menu is left
//! is not read for them. An entry is kept even where its value is what the
//! title would default to: the store writes into every copy, so the title's
//! default is never seen to compare with.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::display_settings;
use crate::settings_accept::{Changed, ADVANCED_ROWS, GRAPHICS_ROWS, RANGE, VIDEO, ratio, scene, start_mode};

/// One member of the two stock structs as the retail build's descriptors
/// name it: where it is in the collection ([`RANGE`]), the hash of its name
/// and its type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member {
    /// The member's offset in the collection ([`RANGE`]).
    pub offset: usize,
    /// joaat of the member's name as written, the descriptor's.
    pub hash: u32,
    /// The descriptor's type.
    pub kind: Kind,
}

/// The descriptor types the stock rows have, with how each is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A bool: one byte, 0 or 1.
    Bool,
    /// A signed 32-bit integer.
    Int,
    /// An unsigned 32-bit integer.
    Uint,
    /// A 32-bit float.
    Float,
    /// A 4-byte enum value.
    Enum,
}

impl Kind {
    /// The kind of a descriptor's type byte; None for a type no stock row
    /// has.
    pub fn of_type(byte: u8) -> Option<Kind> {
        match byte {
            0x00 => Some(Kind::Bool),
            0x05 => Some(Kind::Int),
            0x06 => Some(Kind::Uint),
            0x07 => Some(Kind::Float),
            0x0e => Some(Kind::Enum),
            _ => None,
        }
    }

    /// The descriptor's type byte.
    pub fn as_type(self) -> u8 {
        match self {
            Kind::Bool => 0x00,
            Kind::Int => 0x05,
            Kind::Uint => 0x06,
            Kind::Float => 0x07,
            Kind::Enum => 0x0e,
        }
    }

    /// The member's bytes in the collection.
    pub fn size(self) -> usize {
        if self == Kind::Bool { 1 } else { 4 }
    }

    /// `value`, the member's u32, as the log shows it.
    pub fn show(self, value: u32) -> String {
        match self {
            Kind::Bool => if value == 0 { "off".into() } else { "on".into() },
            Kind::Int => (value as i32).to_string(),
            Kind::Uint | Kind::Enum => value.to_string(),
            Kind::Float => f32::from_bits(value).to_string(),
        }
    }
}

/// The stock members' names, by the hash of the name as written (joaat_cs
/// as the title hashes a setting's name): the Graphics tab's 19 rows and
/// the Advanced Graphics struct's 80 members, in the collection's order.
/// Read off the retail build's descriptors; a test checks each name hashes
/// to its key, and the stock test named by `VICTORY_DISPLAY_PROFILE_TEST_IMAGE`
/// that every member the descriptors hold is here with its type.
const NAMES: &[(u32, Kind, &str)] = &[
    (0x1d63b691, Kind::Enum, "ambientLightingQuality"),
    (0xc46ab757, Kind::Uint, "anisotropicFiltering"),
    (0x64c0d88e, Kind::Uint, "desiredFPS"),
    (0x2aced5f9, Kind::Enum, "directionalShadowQuality"),
    (0x7cefda56, Kind::Uint, "fsrQuality"),
    (0x088b16fa, Kind::Enum, "globalIlluminationQuality"),
    (0x6fa300dc, Kind::Float, "graphicsQualityPreset"),
    (0xa00c8e0e, Kind::Enum, "hairQuality"),
    (0xa783e57d, Kind::Enum, "lightingQuality"),
    (0x82fba7f0, Kind::Enum, "localShadowQuality"),
    (0xaeb52773, Kind::Enum, "mirrorQuality"),
    (0x07e09260, Kind::Enum, "particleQuality"),
    (0xe8ed5f16, Kind::Enum, "reflectionQuality"),
    (0x76e4a5a4, Kind::Enum, "subsurfaceScatterQuality"),
    (0x186dd95b, Kind::Enum, "taa"),
    (0x36e524db, Kind::Enum, "tessellation"),
    (0x8605863e, Kind::Enum, "textureQuality"),
    (0x9fa6fd24, Kind::Enum, "volumetricsQuality"),
    (0xfbba0e4b, Kind::Enum, "waterQuality"),
    (0x2fce5d4f, Kind::Bool, "asyncComputeEnabled"),
    (0xce1eb1e5, Kind::Enum, "alphaTransmission"),
    (0x630804f1, Kind::Enum, "bvhQuality"),
    (0x05524475, Kind::Bool, "damageModelsEnabled"),
    (0xa35876d3, Kind::Enum, "decalQuality"),
    (0xac8edf97, Kind::Int, "decorationResolutionShift"),
    (0xc2da44e4, Kind::Enum, "deepsurfaceQuality"),
    (0x7aff09dc, Kind::Float, "directionalScreenSpaceShadowQuality"),
    (0x60aa515d, Kind::Float, "fsrSharpen"),
    (0x7f0dbee6, Kind::Enum, "furDisplayQuality"),
    (0xe19d3da4, Kind::Float, "grassLod"),
    (0x04068fa6, Kind::Enum, "hairGpuMemoryBudget"),
    (0x29b7a96c, Kind::Enum, "hairSimulationQuality"),
    (0x7eacf84b, Kind::Float, "lodScale"),
    (0x0ddbca1a, Kind::Float, "texLodScale_Global"),
    (0x4704ebe7, Kind::Float, "texLodScale_Mat_High"),
    (0xc16b86bb, Kind::Float, "texLodScale_Mat_Med"),
    (0xc5f86125, Kind::Float, "texLodScale_Mat_Low"),
    (0x88776d5b, Kind::Float, "texLodScale_Buildings"),
    (0x9ff52fcb, Kind::Float, "texLodScale_Objects"),
    (0xd1efeaa1, Kind::Float, "texLodScale_HD"),
    (0x2f3ae89a, Kind::Float, "texLodScale_OrphanHD"),
    (0x3cdbe783, Kind::Float, "texLodScale_LOD"),
    (0xa7299373, Kind::Float, "texLodScale_SLOD1"),
    (0x1c7c7e17, Kind::Float, "texLodScale_SLOD2"),
    (0x0a3cd998, Kind::Float, "texLodScale_SLOD3"),
    (0x792db76c, Kind::Float, "texLodScale_SLOD4"),
    (0x9fde7360, Kind::Float, "smallCullThreshold"),
    (0xf8c7fbf1, Kind::Int, "maxTexUpgradesPerFrame"),
    (0xf4e93d4c, Kind::Enum, "textureStreamingQuality"),
    (0x0af3377d, Kind::Int, "lensFlaresScreenResDivExponent"),
    (0x7d932e4b, Kind::Bool, "motionBlur"),
    (0x263d396e, Kind::Float, "motionBlurLimit"),
    (0x0a51158e, Kind::Float, "motionBlurScale"),
    (0xc42d85ef, Kind::Enum, "particleLightingQuality"),
    (0xa8d2e681, Kind::Enum, "pedMaxTextureQuality"),
    (0xb44951e0, Kind::Enum, "pedPropMaxTextureQuality"),
    (0xaa0a86f2, Kind::Enum, "POMQuality"),
    (0x8705a3e2, Kind::Enum, "rtDirectionalShadows"),
    (0xdbfcd010, Kind::Enum, "rtLocalShadows"),
    (0x513d0a6c, Kind::Bool, "rtLODLightShadows"),
    (0xf8d9e6c0, Kind::Bool, "rtDynamicShadows"),
    (0x56d25a85, Kind::Enum, "scalingMode"),
    (0x909d3a13, Kind::Enum, "scatteringVolumeQuality"),
    (0x007db903, Kind::Enum, "shadowAlphaShadowQuality"),
    (0xecf5f31e, Kind::Bool, "shadowAlphaTintedShadows"),
    (0x6dd58bc1, Kind::Enum, "shadowGrassShadows"),
    (0xe565cabb, Kind::Bool, "shadowLongShadows"),
    (0x8128bd6f, Kind::Bool, "shadowParticleShadows"),
    (0x335f99cf, Kind::Enum, "shadowSoftShadows"),
    (0x9f9065ee, Kind::Bool, "sharpenEnabled"),
    (0xbfa89537, Kind::Float, "sharpenIntensity"),
    (0x5463499d, Kind::Int, "ssroSampleCount"),
    (0xdcfd7006, Kind::Enum, "terrainQuality"),
    (0xe807892f, Kind::Enum, "terrainShadowQuality"),
    (0x53ae4af3, Kind::Bool, "transferQueuesEnabled"),
    (0x765cffc8, Kind::Enum, "treeQuality"),
    (0x0db52c49, Kind::Bool, "treeTessellationEnabled"),
    (0x6cba1e7f, Kind::Enum, "imposterQuality"),
    (0x925baed0, Kind::Float, "vehicleLodBias"),
    (0x9ba9f5bd, Kind::Enum, "vehicleMaxTextureQuality"),
    (0xeb93b34f, Kind::Int, "vehicleHDCount"),
    (0x3d10726f, Kind::Enum, "volumetricsLightingQuality"),
    (0xa7b422a1, Kind::Enum, "volumetricsRaymarchQuality"),
    (0x8ac89895, Kind::Bool, "volumetricsRaymarchResolutionUnclamped"),
    (0x8bcf9da6, Kind::Enum, "waterLightingQuality"),
    (0xe63a6729, Kind::Int, "waterReflectionResX"),
    (0xe0715b97, Kind::Int, "waterReflectionResY"),
    (0x31409a4f, Kind::Bool, "waterReflectionSSR"),
    (0x9f9f7544, Kind::Enum, "waterReflectionQuality"),
    (0x0726d16d, Kind::Enum, "waterRefractionQuality"),
    (0x1006514a, Kind::Enum, "waterSimulationQuality"),
    (0x830ee97f, Kind::Enum, "waterSurfaceWaveSimQuality"),
    (0x3f4d345e, Kind::Enum, "waterTessellationQuality"),
    (0xfda664e0, Kind::Enum, "weaponMaxTextureQuality"),
    (0xf41aa961, Kind::Float, "worldHeightShadowQuality"),
    (0xe7782a0f, Kind::Bool, "mapMSAA"),
    (0xf9700874, Kind::Bool, "vrsEnabled"),
    (0x3b0aa836, Kind::Enum, "timecycleQuality"),
    (0xc0173716, Kind::Float, "manualMipBias"),
];

/// The name of the stock member whose name hashes to `hash`; None for any other.
pub fn name(hash: u32) -> Option<&'static str> {
    NAMES.iter().find(|&&(key, _, _)| key == hash).map(|&(_, _, name)| name)
}

/// `members` as the stock rows' ([`Member`]s): each within
/// [`GRAPHICS_ROWS`] or [`ADVANCED_ROWS`], by offset, with a name
/// [`NAMES`] knows and the type it is kept with. The first that is not is
/// the error.
pub fn check(members: &[Member]) -> Result<(), String> {
    let mut seen = std::collections::HashSet::with_capacity(members.len());
    for Member { offset, hash, kind } in members {
        let named = format!("the stock member at {offset:#x} ({})", name(*hash).unwrap_or("an unknown name"));
        if !(GRAPHICS_ROWS.contains(offset) || ADVANCED_ROWS.contains(offset)) {
            return Err(format!("{named}: outside the stock rows"));
        }
        if !seen.insert(*offset) {
            return Err(format!("{named}: a member is already kept at its offset"));
        }
        match NAMES.iter().find(|&&(key, _, _)| key == *hash) {
            None => return Err(format!("{named}: its name hash is not known")),
            Some(&(_, named_kind, _)) if named_kind != *kind => {
                return Err(format!("{named}: a {kind:?} where its name is kept as a {named_kind:?}"));
            }
            Some(_) => {}
        }
    }
    Ok(())
}

/// One kept choice: the member by its name hash and type, and the member's
/// u32.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kept {
    /// joaat of the member's name as written.
    pub hash: u32,
    /// The descriptor's type of it.
    pub kind: Kind,
    /// The member's u32 (a bool's 0 or 1).
    pub value: u32,
}

/// `kept` as the value of `stock=`.
pub fn encode(kept: &[Kept]) -> String {
    kept.iter().map(|Kept { hash, kind, value }| format!("{hash:08x}:{:02x}:{value:x}", kind.as_type())).collect::<Vec<_>>().join(",")
}

/// `text`, the value of `stock=`, as its entries; a malformed entry is the error.
pub fn decode(text: &str) -> Result<Vec<Kept>, String> {
    let mut kept = Vec::new();
    for entry in text.split(',').map(str::trim).filter(|entry| !entry.is_empty()) {
        let bad = |what: &str| format!("stock={text:?}: {what}");
        let parts: Vec<&str> = entry.split(':').collect();
        let [hash, kind, value] = parts[..] else {
            return Err(bad("an entry that is not <hash>:<type>:<value>"));
        };
        let hex = |what: &str, digits: &str| u32::from_str_radix(digits, 16).map_err(|_| bad(&format!("{what} {digits:?} that is not hex")));
        let (hash, kind, value) = (hex("a hash", hash)?, hex("a type", kind)?, hex("a value", value)?);
        let kind = u8::try_from(kind).ok().and_then(Kind::of_type).ok_or_else(|| bad(&format!("type {kind:#x}, which no stock member has")))?;
        kept.push(Kept { hash, kind, value });
    }
    Ok(kept)
}

/// The name hash of scalingMode, the render-scaling row: the one stock
/// member the output limits, so the one a start fits to the session's
/// output.
const SCALING: u32 = 0x56d2_5a85;

/// resolutionFullscreen's `{w, h}` in the collection (its `+0x204`): what a
/// settings copy says of its output.
const RES_FS: usize = 0x204;

/// What a start keeps: the members the descriptors of the mapped image name,
/// the file's entries as validated, the session's output, and the file.
/// [`Keeper::record`] collects what the guard sees of the menu's working
/// copy into the session, [`Keeper::close`] keeps the menu's values,
/// [`Keeper::opened`] shows the kept ones in the copy, and [`Keeper::store`]
/// puts the entries the start applies into a collection the title copies.

#[derive(Debug)]
pub struct Keeper {
    /// The stock members ([`install`]'s).
    members: Vec<Member>,
    /// The entries the start applies: the file's as validated, a kept
    /// render-scaling value too large for the session's output set to what
    /// fits; the store writes them all session.
    start: Vec<Kept>,
    /// The entries kept now: the file's as the start loaded them, with what
    /// the menu's closes kept since.
    saved: Vec<Kept>,
    /// What the guard saw of the menu's working copy since it opened.
    session: Option<Session>,
    /// The menu reverted its changes since it opened: its close keeps
    /// nothing.
    reverted: bool,
    /// VIctory's settings file, where `stock=` is kept.
    file: Option<PathBuf>,
    /// The output the session runs at (`apps/victory`'s native output
    /// size, what the settings-store stub keeps in resFS): what a kept
    /// render-scaling value is fitted for.
    output: (u32, u32),
    /// Whether a copy's resolutionFullscreen was found differing from
    /// `output` and said so; said once.
    output_noted: AtomicBool,
    /// The kept render-scaling value a start applied at another share than
    /// the one saved, for the session's output: the share saved and the
    /// share the output runs, as the log writes them (`(1, 1)` is 1/1).
    /// What its row's description says ([`fitted_scaling`]).
    fitted: Option<((u32, u32), (u32, u32))>,
}

/// What the guard saw of the menu's working copy at its last call this
/// session.
#[derive(Debug, Default, PartialEq, Eq)]
struct Session {
    /// Every member's value in the copy before the put-back, in the
    /// members' order.
    values: Vec<u32>,
    /// The members the copy changed at that call, with the copy's values:
    /// what joins the kept entries at the close.
    pending: Vec<Kept>,
    /// Whether a guard call since the open put the stock rows back into the
    /// copy itself (the menu's apply hands SetSettings the copy): the copy
    /// no longer shows the menu's choices, so `values` stands for it.
    in_place: bool,
}

impl Keeper {
    /// A start over `members`, `file` (`display_settings::saved_value`'s
    /// `stock=`; None: no file to keep in) and `output`, the output the
    /// session runs at. Every entry of `stock=` is checked against the
    /// members: one whose hash is no member's, or whose type is not its
    /// member's, is skipped with a warning naming it; the others are what
    /// [`Self::write`] writes from now on, each logged by name — a kept
    /// render-scaling value too large for `output` as what fits for it
    /// instead, said once here, the file keeping the value saved.
    pub fn new(members: Vec<Member>, file: Option<&Path>, output: (u32, u32)) -> Keeper {
        let text = file.and_then(|file| display_settings::saved_value(file, "stock"));
        let (kept, skipped) = match text.as_deref().map_or(Ok(Vec::new()), decode) {
            Ok(entries) => validate(&members, &entries),
            Err(why) => (Vec::new(), vec![format!("{why}: no stock choice is kept")]),
        };
        let mut start = kept.clone();
        let mut fitted = None;
        if let Some(kept) = start.iter_mut().find(|kept| kept.hash == SCALING) {
            let mode = start_mode(output, kept.value);
            if mode != kept.value {
                let (saved, runs) = (ratio(kept.value), ratio(mode));
                let share = |share: (u32, u32)| format!("{}/{}", share.0, share.1);
                let ((w, h), (sw, sh)) = (output, scene(output, kept.value));
                tracing::warn!(
                    "settings rows: stock choice scalingMode {} set to {} at {w}x{h} output: {} would draw {sw}x{sh}, larger than 2560x1440 (render-target heap); the file keeps {}",
                    share(saved),
                    share(runs),
                    share(saved),
                    share(saved)
                );
                kept.value = mode;
                fitted = Some((saved, runs));
            }
        }
        for kept in &start {
            tracing::info!(
                "settings rows: stock choice {} = {} applies at this start",
                name(kept.hash).unwrap_or("a member"),
                kept.kind.show(kept.value)
            );
        }
        for line in skipped {
            tracing::warn!("settings rows: {line}");
        }
        Keeper {
            members,
            start,
            saved: kept,
            session: None,
            reverted: false,
            file: file.map(Path::to_path_buf),
            output,
            output_noted: AtomicBool::new(false),
            fitted,
        }
    }

    /// The entries the start loaded, which [`Self::write`] writes.
    pub fn start(&self) -> &[Kept] {
        &self.start
    }

    /// The kept render-scaling value a start fitted to the session's
    /// output, as the share saved and the share the output runs; None when
    /// nothing was fitted.
    pub fn fitted(&self) -> Option<((u32, u32), (u32, u32))> {
        self.fitted
    }

    /// Every member's value in `range`, the stock rows' block of a
    /// collection, in the members' order.
    fn values(&self, range: &[u8]) -> Vec<u32> {
        self.members.iter().map(|member| read(range, member)).collect()
    }

    /// The guard's record: the stock fields the working copy changes
    /// (`changes`: [`crate::settings_accept::changed`] over the stock rows,
    /// which the guard put back) are the menu's pending choices — each
    /// member whose own bytes changed, the two bools of one field each its
    /// own — with the working copy's value; and every member's value in the
    /// copy is kept as it stood before the put-back. `in_place` says the
    /// put-back went into the copy itself, which then no longer shows the
    /// menu's choices. The record replaces the one before it: every guard
    /// call sees the whole of the working copy at that time.
    pub fn record(&mut self, changes: &[Changed], working: &[u8; RANGE], in_place: bool) {
        let values = self.values(working);
        let pending = changes
            .iter()
            .flat_map(|Changed { offset, old, new }| {
                // The members of the field: the one at its offset, and the
                // second bool of a field two share (each one byte), each
                // only when its own bytes differ.
                self.members.iter().filter(move |member| {
                    let within = member.offset == *offset || (member.kind == Kind::Bool && member.offset == offset + 1);
                    within && member_changed(member, member.offset - offset, *old, *new)
                })
            })
            .map(|member| Kept { hash: member.hash, kind: member.kind, value: read(working, member) })
            .collect();
        let session = self.session.get_or_insert_with(Session::default);
        session.values = values;
        session.pending = pending;
        session.in_place |= in_place;
    }

    /// The menu opened: the kept entries go into `working`, the copy just
    /// made from the current settings, so the rows show what the next start
    /// applies; and the session starts empty — what the guard saw of the
    /// menu before, or its revert, is not this one's.
    pub fn opened(&mut self, working: &mut [u8]) {
        self.session = Some(Session::default());
        self.reverted = false;
        put(&self.members, &self.saved, working);
    }

    /// The menu closes with its changes kept, `working` the copy as it
    /// stands at the close: every kept entry takes the menu's value for its
    /// member, and the members the guard saw changed join — the record's
    /// ([`Self::record`]) where the copy was put back in place, else the
    /// copy's own. What differs from the file is written to it, each logged
    /// by name; logged, not fatal, when there is no file or it cannot be
    /// written (the choices hold in memory either way, shown at the next
    /// open). Nothing is kept without an open since the last close, nor
    /// after a revert ([`Self::revert`]): the copy then holds the snapshot
    /// the revert put back, the game's values, not a menu's choices. The
    /// entries the store writes are the start's still.
    pub fn close(&mut self, working: &[u8]) {
        let session = self.session.take();
        if std::mem::take(&mut self.reverted) {
            tracing::info!("settings rows: the menu reverted its changes: no stock Graphics choice is kept from them");
            return;
        }
        let Some(session) = session else { return };
        let (values, pending) = match session {
            Session { values, pending, in_place: true } => (values, pending),
            Session { in_place: false, .. } => (self.values(&working[VIDEO..]), Vec::new()),
        };
        self.keep(&values, &pending);
    }

    /// The menu's values over the kept entries: each takes its member's
    /// value, the pending members join, and what differs from the file is
    /// written there.
    fn keep(&mut self, values: &[u32], pending: &[Kept]) {
        let before = self.saved.clone();
        for kept in &mut self.saved {
            if let Some(at) = self.members.iter().position(|member| member.hash == kept.hash) {
                kept.value = values[at];
            }
        }
        merge(&mut self.saved, pending);
        let changed: Vec<Kept> = self
            .saved
            .iter()
            .copied()
            .filter(|kept| before.iter().find(|there| there.hash == kept.hash).is_none_or(|there| there.value != kept.value))
            .collect();
        if changed.is_empty() {
            return;
        }
        let Some(file) = self.file.as_ref() else {
            tracing::warn!("settings rows: no settings file is known, so the stock Graphics choices hold for this run only");
            return;
        };
        match display_settings::save_value(file, "stock", &encode(&self.saved)) {
            Ok(()) => {
                for kept in &changed {
                    tracing::info!("settings rows: stock choice {} saved; applies the next time the game starts", self.shown(kept));
                }
            }
            Err(error) => tracing::warn!(%error, path = %file.display(), "settings rows: the stock Graphics choices were not saved"),
        }
    }

    /// The menu reverts its changes (NO): what the guard saw of them goes,
    /// and the close that follows keeps nothing.
    pub fn revert(&mut self) {
        if let Some(session) = self.session.take()
            && !session.pending.is_empty()
        {
            tracing::info!("settings rows: {} stock Graphics choice(s) dropped with the menu's other changes", session.pending.len());
        }
        self.reverted = true;
    }

    /// Writes the entries the start applies into `collection`, a settings
    /// object (`VIDEO + RANGE` bytes from its base): each member's bytes at
    /// its offset, nothing else.
    pub fn write(&self, collection: &mut [u8]) {
        put(&self.members, &self.start, collection);
    }

    /// The settings-store stub's write ([`Self::write`]) into `collection`,
    /// a copy the title just made. The copy's resolutionFullscreen — which
    /// the settings cave sets to the session's output before this — is
    /// looked at: where it differs from the session's output, both are
    /// logged, once, since the start's entries are fitted for the
    /// session's. Nothing written with nothing kept.
    pub fn store(&self, collection: &mut [u8]) {
        if self.start.is_empty() {
            return;
        }
        let there = (u32_at(collection, VIDEO + RES_FS), u32_at(collection, VIDEO + RES_FS + 4));
        if there != self.output && !self.output_noted.swap(true, Ordering::Relaxed) {
            tracing::warn!(
                "settings rows: a settings copy says its output is {}x{} but the session runs at {}x{}: the stock Graphics rows' kept choices are written for the session's output",
                there.0,
                there.1,
                self.output.0,
                self.output.1
            );
        }
        self.write(collection);
    }

    /// `kept` as the log names it: `textureQuality = 2`.
    fn shown(&self, kept: &Kept) -> String {
        format!("{} = {}", name(kept.hash).unwrap_or("a member"), kept.kind.show(kept.value))
    }
}

/// `kept` into `collection`, a settings object (`VIDEO + RANGE` bytes from
/// its base): each member's bytes at its offset, nothing else.
fn put(members: &[Member], kept: &[Kept], collection: &mut [u8]) {
    for kept in kept {
        let Some(member) = members.iter().find(|member| member.hash == kept.hash) else { continue };
        let at = VIDEO + member.offset;
        let size = member.kind.size();
        collection[at..at + size].copy_from_slice(&kept.value.to_le_bytes()[..size]);
    }
}

/// The member's u32 in `range`, the stock rows' block of a collection: a
/// bool's byte, else its four.
fn read(range: &[u8], member: &Member) -> u32 {
    match member.kind {
        Kind::Bool => range[member.offset] as u32,
        _ => u32_at(range, member.offset),
    }
}

/// Whether the member's own bytes differ between a field's `old` and `new`
/// u32s, the member `at` bytes into the field: a bool's byte, else the
/// whole u32.
fn member_changed(member: &Member, at: usize, old: u32, new: u32) -> bool {
    match member.kind {
        Kind::Bool => (old ^ new) & (0xff << (8 * at)) != 0,
        _ => old != new,
    }
}

/// `entries` ([`decode`]'s) against the members: those kept, by offset, and
/// a line for each skipped — a hash no member has, or a type that is not
/// its member's.
fn validate(members: &[Member], entries: &[Kept]) -> (Vec<Kept>, Vec<String>) {
    let mut kept = Vec::new();
    let mut skipped = Vec::new();
    for entry in entries {
        let Kept { hash, kind, .. } = *entry;
        match members.iter().find(|member| member.hash == hash) {
            None => skipped.push(format!(
                "stock choice {hash:#010x} ({}) is not a member of this build's graphics settings: skipped",
                name(hash).unwrap_or("an unknown name")
            )),
            Some(member) if member.kind != kind => skipped.push(format!(
                "stock choice {} is kept as a {kind:?}, but the build has it as a {:?}: skipped",
                name(hash).unwrap_or("a member"),
                member.kind
            )),
            Some(member) => kept.push((member.offset, *entry)),
        }
    }
    kept.sort_unstable_by_key(|(offset, _)| *offset);
    (kept.into_iter().map(|(_, entry)| entry).collect(), skipped)
}

/// `pending` into `saved`: a choice for a member already there replaces it,
/// any other is added; the entries stay in the collection's order.
fn merge(saved: &mut Vec<Kept>, pending: &[Kept]) {
    for kept in pending {
        match saved.iter_mut().find(|there| there.hash == kept.hash) {
            Some(there) => *there = *kept,
            None => saved.push(*kept),
        }
    }
    let rank = |hash: u32| NAMES.iter().position(|&(key, _, _)| key == hash).unwrap_or(usize::MAX);
    saved.sort_by_key(|kept| rank(kept.hash));
}

/// The u32 at `at` in `bytes`, whatever its alignment.
fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

/// The start's keeper; set once by [`install`], absent without one (the rows
/// off, the stock output path, or `VICTORY_LIVE_RESETS=1`), when the guard
/// records nothing and the store writes nothing.
static KEEPER: Mutex<Option<Keeper>> = Mutex::new(None);

fn keeper() -> MutexGuard<'static, Option<Keeper>> {
    KEEPER.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The start: the stock members as the descriptors of the mapped image name
/// them ([`Member`], checked by `apps/victory`), VIctory's settings file,
/// whose `stock=` is read, and `output`, the output the session runs at
/// ([`Keeper::new`]).
pub fn install(members: Vec<Member>, file: Option<&Path>, output: (u32, u32)) {
    *keeper() = Some(Keeper::new(members, file, output));
}

/// Whether a start installed the keeper: the guard records then, and the
/// store writes.
pub fn installed() -> bool {
    keeper().is_some()
}

/// The kept render-scaling value the start fitted to the session's output,
/// for the installed start: the share saved and the share the output runs
/// ([`Keeper::fitted`]); None when nothing was fitted, or without a start.
pub fn fitted_scaling() -> Option<((u32, u32), (u32, u32))> {
    keeper().as_ref().and_then(Keeper::fitted)
}

/// The guard's record, for the installed start ([`Keeper::record`]).
pub fn record(changes: &[Changed], working: &[u8; RANGE], in_place: bool) {
    if let Some(keeper) = keeper().as_mut() {
        keeper.record(changes, working, in_place);
    }
}

/// The menu's open, for the installed start ([`Keeper::opened`]).
///
/// # Safety
///
/// `working` is the menu's working copy, the settings object the controller
/// keeps at `+0x10`, just copied: [`VIDEO`] + [`RANGE`] bytes from its base
/// writable, this thread's.
pub unsafe fn opened(working: *mut u8) {
    if let Some(keeper) = keeper().as_mut() {
        // SAFETY: the caller's promise.
        let working = unsafe { std::slice::from_raw_parts_mut(working, VIDEO + RANGE) };
        keeper.opened(working);
    }
}

/// The menu's close, for the installed start ([`Keeper::close`]).
///
/// # Safety
///
/// `working` is the menu's working copy as it stands at the close:
/// [`VIDEO`] + [`RANGE`] bytes from its base readable, this thread's.
pub unsafe fn close(working: *const u8) {
    if let Some(keeper) = keeper().as_mut() {
        // SAFETY: the caller's promise.
        let working = unsafe { std::slice::from_raw_parts(working, VIDEO + RANGE) };
        keeper.close(working);
    }
}

/// The menu's revert, for the installed start ([`Keeper::revert`]).
pub fn revert() {
    if let Some(keeper) = keeper().as_mut() {
        keeper.revert();
    }
}

/// The settings-store stub's host call: `collection` is the copy's
/// destination, and the entries the start applies go into it
/// ([`Keeper::store`]).
///
/// # Safety
///
/// `collection` is a settings collection the title has just copied: [`RANGE`]
/// bytes from [`VIDEO`] of it writable, this thread's.
pub unsafe fn store(collection: *mut u8) {
    let installed = keeper();
    let Some(keeper) = installed.as_ref() else { return };
    // SAFETY: the caller's promise.
    let bytes = unsafe { std::slice::from_raw_parts_mut(collection, VIDEO + RANGE) };
    keeper.store(bytes);
}

#[cfg(test)]
mod tests {
    use super::*;

    const MEMBERS: [Member; 4] = [
        Member { offset: 0x44, hash: 0x1d63b691, kind: Kind::Enum },
        Member { offset: 0x140, hash: 0x513d0a6c, kind: Kind::Bool },
        Member { offset: 0x141, hash: 0xf8d9e6c0, kind: Kind::Bool },
        Member { offset: 0x1d0, hash: 0xc0173716, kind: Kind::Float },
    ];

    /// The output the other tests' sessions run at: 2560x1440, where a 1:1
    /// scene is the limit itself.
    const OUTPUT: (u32, u32) = (2560, 1440);

    /// The render-scaling tests' members: ambientLightingQuality and
    /// scalingMode, the Advanced Graphics struct's `+0x144`.
    const SCALED: [Member; 2] = [
        Member { offset: 0x44, hash: 0x1d63b691, kind: Kind::Enum },
        Member { offset: 0x144, hash: 0x56d25a85, kind: Kind::Enum },
    ];

    /// Every name hashes to its key, as the title hashes a setting's name.
    #[test]
    fn names_hash_as_written() {
        for &(hash, _, name) in NAMES {
            assert_eq!(crate::pc_text::member(name), hash, "{name}");
        }
        assert_eq!(NAMES.len(), 99, "the Graphics tab's 19 rows and the Advanced Graphics struct's 80 members");
    }

    /// The members are checked: outside the stock rows, twice at an offset,
    /// an unknown name or another type is the error.
    #[test]
    fn members_are_checked() {
        assert!(check(&MEMBERS).is_ok());
        let mut bad = MEMBERS;
        bad[0].offset = 0x40;
        assert!(check(&bad).unwrap_err().contains("outside the stock rows"));
        let mut bad = MEMBERS;
        bad[0].offset = 0x141;
        assert!(check(&bad).unwrap_err().contains("already kept"));
        let mut bad = MEMBERS;
        bad[0].hash = 0xdead_beef;
        assert!(check(&bad).unwrap_err().contains("not known"));
        let mut bad = MEMBERS;
        bad[0].kind = Kind::Float;
        assert!(check(&bad).unwrap_err().contains("Float where its name is kept as a Enum"));
    }

    /// The entries are written and read back as they are kept, and a bad one is named.
    #[test]
    fn entries_round_trip() {
        let kept = [Kept { hash: 0x1d63b691, kind: Kind::Enum, value: 2 }, Kept { hash: 0x9f9065ee, kind: Kind::Bool, value: 1 }];
        assert_eq!(encode(&kept), "1d63b691:0e:2,9f9065ee:00:1");
        assert_eq!(decode(&encode(&kept)).unwrap(), kept);
        assert_eq!(decode("").unwrap(), []);
        assert_eq!(decode(" 1d63b691:0e:2 , 9f9065ee:00:1").unwrap(), kept);
        assert!(decode("1d63b691:0e").unwrap_err().contains("not <hash>:<type>:<value>"));
        assert!(decode("1d63b691:0e:2:1").is_err());
        assert!(decode("zz:0e:2").unwrap_err().contains("not hex"));
        assert!(decode("1d63b691:99:2").unwrap_err().contains("no stock member has"));
        assert_eq!(Kind::of_type(0x07), Some(Kind::Float));
        assert_eq!((Kind::of_type(0x0c), Kind::of_type(0x01)), (None, None));
        assert_eq!((Kind::Bool.size(), Kind::Enum.size(), Kind::Float.as_type()), (1, 4, 0x07));
        assert_eq!(Kind::Bool.show(0), "off");
        assert_eq!(Kind::Bool.show(1), "on");
        assert_eq!(Kind::Int.show(-2i32 as u32), "-2");
        assert_eq!(Kind::Float.show(0.5f32.to_bits()), "0.5");
    }

    /// A choice for a member already kept replaces it; any other is added,
    /// and the entries stay in the collection's order.
    #[test]
    fn saved_choices_merge_by_member() {
        let mut saved = vec![Kept { hash: 0xfbba0e4b, kind: Kind::Enum, value: 1 }, Kept { hash: 0x1d63b691, kind: Kind::Enum, value: 1 }];
        merge(&mut saved, &[Kept { hash: 0x1d63b691, kind: Kind::Enum, value: 2 }, Kept { hash: 0xc46ab757, kind: Kind::Uint, value: 8 }]);
        assert_eq!(saved.iter().map(|k| (k.hash, k.value)).collect::<Vec<_>>(), [(0x1d63b691, 2), (0xc46ab757, 8), (0xfbba0e4b, 1)]);
    }

    /// A collection with the keeper's writes over a fill of 0xa5.
    fn written(keeper: &Keeper) -> Vec<u8> {
        let mut collection = vec![0xa5u8; VIDEO + RANGE];
        keeper.write(&mut collection);
        collection
    }

    /// The value of the member at `offset` in `collection`.
    fn u32_in(collection: &[u8], offset: usize) -> u32 {
        u32_at(collection, VIDEO + offset)
    }

    /// A start over a file: each entry lands on its member, an unknown hash
    /// or another type is skipped, and the store writes only the kept
    /// members' bytes. No file, or a malformed list: nothing kept.
    #[test]
    fn a_start_loads_the_file_into_every_store() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pc-settings.txt");
        std::fs::write(&file, "resolution=2560x1440\nstock=c0173716:07:3f800000,deadbeef:0e:1,1d63b691:0e:1,f8d9e6c0:00:1,513d0a6c:00:0,513d0a6c:07:3\n").unwrap();
        let keeper = Keeper::new(MEMBERS.to_vec(), Some(&file), OUTPUT);
        assert_eq!(keeper.start().iter().map(|k| k.hash).collect::<Vec<_>>(), [0x1d63b691, 0x513d0a6c, 0xf8d9e6c0, 0xc0173716], "by offset, the two skipped absent");
        let mut want = vec![0xa5u8; VIDEO + RANGE];
        for (at, bytes) in [(0x44, 1u32.to_le_bytes().to_vec()), (0x140, vec![0]), (0x141, vec![1]), (0x1d0, 1.0f32.to_bits().to_le_bytes().to_vec())] {
            want[VIDEO + at..VIDEO + at + bytes.len()].copy_from_slice(&bytes);
        }
        assert_eq!(written(&keeper), want, "the kept members' bytes and nothing else");
        assert_eq!(u32_in(&want, 0x140), 0xa5a5_0100, "the two bools of the field, the padding as it was");
        assert_eq!(f32::from_bits(u32_in(&want, 0x1d0)), 1.0);
        assert!(Keeper::new(MEMBERS.to_vec(), None, OUTPUT).start().is_empty());
        std::fs::write(&file, "stock=c0173716:07\n").unwrap();
        assert!(Keeper::new(MEMBERS.to_vec(), Some(&file), OUTPUT).start().is_empty());
    }

    /// A settings object, the working copy's shape, with the members at
    /// `values` in `MEMBERS`' order; the rest zero.
    fn copy(values: [u32; 4]) -> Vec<u8> {
        let mut object = vec![0u8; VIDEO + RANGE];
        for (member, value) in MEMBERS.iter().zip(values) {
            let size = member.kind.size();
            object[VIDEO + member.offset..VIDEO + member.offset + size].copy_from_slice(&value.to_le_bytes()[..size]);
        }
        object
    }

    /// The stock rows' block of `object`, as the guard stages it.
    fn staged(object: &[u8]) -> [u8; RANGE] {
        let mut range = [0u8; RANGE];
        range.copy_from_slice(&object[VIDEO..VIDEO + RANGE]);
        range
    }

    /// What the game runs this session: ambientLightingQuality 1, both
    /// ray-traced shadow bools off, manualMipBias 1.
    const RUNNING: [u32; 4] = [1, 0, 0, 1.0f32.to_bits()];

    /// The guard's record of `working` against `current`; `in_place` as
    /// the cave's path has it.
    fn guard(keeper: &mut Keeper, working: &[u8], current: &[u8], in_place: bool) {
        let changes = crate::settings_accept::changed(&staged(working), &staged(current));
        keeper.record(&changes, &staged(working), in_place);
    }

    /// `object`'s member `at` as a u32.
    fn at(object: &[u8], at: usize) -> u32 {
        u32_at(object, VIDEO + at)
    }

    /// The kept entries as `(hash, value)`.
    fn kept(keeper: &Keeper) -> Vec<(u32, u32)> {
        keeper.saved.iter().map(|kept| (kept.hash, kept.value)).collect()
    }

    /// The file's `stock=`. A close that must write nothing is checked by
    /// removing the file first: the keeper would write it again.
    fn stock(file: &Path) -> Option<String> {
        display_settings::saved_value(file, "stock")
    }

    /// The YES path: the guard's record of the working copy's changes —
    /// put back in place by the menu's apply, so the copy shows the game's
    /// values at the close — is saved into `stock=` by the close, merged
    /// with what the file held; the store keeps writing the start's entries
    /// until the next start.
    #[test]
    fn choices_are_recorded_saved_on_close() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pc-settings.txt");
        std::fs::write(&file, "resolution=2560x1440\nstock=1d63b691:0e:1\n").unwrap();
        let mut keeper = Keeper::new(MEMBERS.to_vec(), Some(&file), OUTPUT);
        let current = copy(RUNNING);
        let mut working = current.clone();
        // ambientLightingQuality 2 (the file has 1), both bools of the
        // field at 0x140 on with its padding set, the float unchanged.
        working[VIDEO + 0x44..VIDEO + 0x48].copy_from_slice(&2u32.to_le_bytes());
        working[VIDEO + 0x140..VIDEO + 0x143].copy_from_slice(&[1, 1, 0xee]);
        guard(&mut keeper, &working, &current, true);
        working.clone_from(&current);
        assert_eq!(at(&working, 0x44), 1, "the apply put the copy back in place");
        keeper.close(&working);
        assert_eq!(
            stock(&file).as_deref(),
            Some("1d63b691:0e:2,513d0a6c:00:1,f8d9e6c0:00:1"),
            "the choice for the member the file had replaces it, the bools are added, in the collection's order"
        );
        assert_eq!(display_settings::saved_value(&file, "resolution").as_deref(), Some("2560x1440"), "the other keys stay");
        // The session is over: a close or a revert with nothing new writes
        // nothing.
        std::fs::remove_file(&file).unwrap();
        keeper.close(&working);
        keeper.revert();
        keeper.close(&working);
        assert!(!file.exists(), "nothing written");
        // The store writes the start's entries still: the new choices are
        // the next start's.
        assert_eq!(u32_in(&written(&keeper), 0x44), 1);
        std::fs::write(&file, "stock=1d63b691:0e:2,513d0a6c:00:1,f8d9e6c0:00:1\n").unwrap();
        let next = Keeper::new(MEMBERS.to_vec(), Some(&file), OUTPUT);
        assert_eq!(u32_in(&written(&next), 0x44), 2);
        assert_eq!(&written(&next)[VIDEO + 0x140..VIDEO + 0x143], &[1, 1, 0xa5], "the bools, the padding as it was");
    }

    /// A kept choice is the next start's, so this session its row shows it
    /// while the game runs the old value. Set back to that, the copy equals
    /// the current settings and no guard runs: the close keeps the running
    /// value, not the stale choice.
    #[test]
    fn a_kept_choice_set_back_to_the_running_value_is_kept_at_it() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pc-settings.txt");
        std::fs::write(&file, "stock=1d63b691:0e:2\n").unwrap();
        let mut keeper = Keeper::new(MEMBERS.to_vec(), Some(&file), OUTPUT);
        let current = copy(RUNNING);
        // The menu opens: the copy, made from the current settings, shows
        // the kept choice.
        let mut working = current.clone();
        keeper.opened(&mut working);
        assert_eq!(at(&working, 0x44), 2, "the row shows what the next start applies");
        assert_eq!(keeper.session, Some(Session::default()), "the session starts empty");
        // Set back to what the game runs: no change, so the close's apply
        // does not run and no guard sees the copy.
        working[VIDEO + 0x44..VIDEO + 0x48].copy_from_slice(&1u32.to_le_bytes());
        keeper.close(&working);
        assert_eq!(stock(&file).as_deref(), Some("1d63b691:0e:1"), "kept at the running value");
        // The next open shows it.
        let mut working = current.clone();
        keeper.opened(&mut working);
        assert_eq!(at(&working, 0x44), 1);
    }

    /// A close that changed nothing writes nothing — with the copy standing
    /// as it opened (no guard ran), and with the apply's put-back and
    /// record (the copy differing from the current settings only by what
    /// was kept already).
    #[test]
    fn a_close_that_changed_nothing_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pc-settings.txt");
        std::fs::write(&file, "stock=1d63b691:0e:2,513d0a6c:00:1\n").unwrap();
        let mut keeper = Keeper::new(MEMBERS.to_vec(), Some(&file), OUTPUT);
        let current = copy(RUNNING);
        let mut working = current.clone();
        keeper.opened(&mut working);
        std::fs::remove_file(&file).unwrap();
        keeper.close(&working);
        assert!(!file.exists(), "no guard ran, the copy is as it opened: nothing to write");
        keeper.opened(&mut working);
        // The copy differs from the current settings by the kept choices,
        // so the close's apply runs: the guard records, in place, and puts
        // the copy back.
        guard(&mut keeper, &working, &current, true);
        working.clone_from(&current);
        keeper.close(&working);
        assert!(!file.exists(), "the record holds the kept choices: nothing to write");
        assert_eq!(kept(&keeper), [(0x1d63b691, 2), (0x513d0a6c, 1)], "and they stay kept");
    }

    /// The NO path: a revert drops what the guard saw, in place or not, and
    /// the close after it keeps nothing — the copy then holds the snapshot
    /// the revert put back, the game's values — while the choices kept
    /// before stay kept.
    #[test]
    fn a_reverted_menu_keeps_nothing_at_its_close() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pc-settings.txt");
        std::fs::write(&file, "stock=1d63b691:0e:2,c0173716:07:3f000000\n").unwrap();
        let mut keeper = Keeper::new(MEMBERS.to_vec(), Some(&file), OUTPUT);
        let current = copy(RUNNING);
        let mut working = current.clone();
        keeper.opened(&mut working);
        // rtLODLightShadows on; Accept's guard sees it, not in place.
        working[VIDEO + 0x140] = 1;
        guard(&mut keeper, &working, &current, false);
        // NO: the snapshot goes back into the copy, and the menu closes.
        keeper.revert();
        working.clone_from(&current);
        std::fs::remove_file(&file).unwrap();
        keeper.close(&working);
        assert!(!file.exists(), "nothing kept after a NO");
        assert_eq!(
            kept(&keeper),
            [(0x1d63b691, 2), (0xc0173716, 0.5f32.to_bits())],
            "the choices kept before stay kept: the game's values the revert put in the copy did not replace them"
        );
        // The same with the apply's record before the NO.
        keeper.opened(&mut working);
        working[VIDEO + 0x140] = 1;
        guard(&mut keeper, &working, &current, true);
        working.clone_from(&current);
        keeper.revert();
        keeper.close(&working);
        assert!(!file.exists());
        assert_eq!(kept(&keeper).len(), 2);
    }

    /// After the menu's apply put the copy back (the Apply command), the
    /// copy shows the game's values: the close keeps the record's, the
    /// menu's choices, though no guard ran again.
    #[test]
    fn the_record_stands_for_the_copy_once_put_back() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pc-settings.txt");
        std::fs::write(&file, "resolution=2560x1440\n").unwrap();
        let mut keeper = Keeper::new(MEMBERS.to_vec(), Some(&file), OUTPUT);
        let current = copy(RUNNING);
        let mut working = current.clone();
        keeper.opened(&mut working);
        working[VIDEO + 0x44..VIDEO + 0x48].copy_from_slice(&2u32.to_le_bytes());
        guard(&mut keeper, &working, &current, true);
        working.clone_from(&current);
        // Nothing more changed: the copy equals the current settings, so
        // the close's apply does not run.
        keeper.close(&working);
        assert_eq!(stock(&file).as_deref(), Some("1d63b691:0e:2"), "the Apply's choice is the close's");
    }

    /// Restore Defaults: the copy set to the defaults, the close's apply
    /// records them in place, and the kept members take them — the ones
    /// whose default is what the game runs too — with the members the
    /// defaults changed joining.
    #[test]
    fn restore_defaults_keeps_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pc-settings.txt");
        std::fs::write(&file, "stock=1d63b691:0e:2,513d0a6c:00:1\n").unwrap();
        let mut keeper = Keeper::new(MEMBERS.to_vec(), Some(&file), OUTPUT);
        // This session the game runs what was kept: ambient 2, rtLOD on.
        let current = copy([2, 1, 0, 1.0f32.to_bits()]);
        let mut working = current.clone();
        keeper.opened(&mut working);
        assert_eq!((at(&working, 0x44), working[VIDEO + 0x140]), (2, 1));
        // The defaults — ambient 1, rtLOD off, manualMipBias 0.5 — differ
        // from the current settings, so the close's apply runs and its
        // guard records them in place; the copy at the close is the
        // current settings'.
        let defaults = copy([1, 0, 0, 0.5f32.to_bits()]);
        guard(&mut keeper, &defaults, &current, true);
        let working = current;
        keeper.close(&working);
        assert_eq!(
            stock(&file).as_deref(),
            Some("1d63b691:0e:1,513d0a6c:00:0,c0173716:07:3f000000"),
            "the kept members at their defaults, manualMipBias joining, in the collection's order"
        );
        // Defaults equal to the current settings throughout: no apply runs,
        // and the copy as it stands keeps them the same way.
        std::fs::write(&file, "stock=1d63b691:0e:2\n").unwrap();
        let mut keeper = Keeper::new(MEMBERS.to_vec(), Some(&file), OUTPUT);
        let current = copy(RUNNING);
        let mut working = current.clone();
        keeper.opened(&mut working);
        // Restore Defaults writes the defaults into the copy: the current
        // settings' values here.
        working.clone_from(&current);
        keeper.close(&working);
        assert_eq!(stock(&file).as_deref(), Some("1d63b691:0e:1"));
    }

    /// A record of Accept's path (its object, not the copy) is not the
    /// menu's choices once the user set them back: the copy as it stands
    /// at the close is.
    #[test]
    fn a_record_not_in_place_does_not_stand_for_the_copy() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pc-settings.txt");
        std::fs::write(&file, "stock=1d63b691:0e:2\n").unwrap();
        let mut keeper = Keeper::new(MEMBERS.to_vec(), Some(&file), OUTPUT);
        let current = copy(RUNNING);
        let mut working = current.clone();
        keeper.opened(&mut working);
        // rtLODLightShadows on, which Accept's guard sees; then set back
        // off, and ambientLightingQuality back to what the game runs.
        working[VIDEO + 0x140] = 1;
        guard(&mut keeper, &working, &current, false);
        working.clone_from(&current);
        keeper.close(&working);
        assert_eq!(stock(&file).as_deref(), Some("1d63b691:0e:1"), "the copy's values, the record's pending not joined");
    }

    /// A kept render-scaling value whose scene would be past 2560x1440 at
    /// the output the session runs at is applied at what fits for that
    /// output — the guard's rule for the row as the settings hold it — while
    /// the file keeps the value saved; a value that fits goes through as it
    /// is, and the other entries with it.
    #[test]
    fn a_kept_render_scaling_too_large_for_the_output_is_fitted() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pc-settings.txt");
        std::fs::write(&file, "stock=1d63b691:0e:1,56d25a85:0e:0\n").unwrap();
        let scaling = |keeper: &Keeper| keeper.start().iter().find(|kept| kept.hash == SCALING).unwrap().value;
        let kept = |keeper: &Keeper| keeper.saved.iter().find(|kept| kept.hash == SCALING).unwrap().value;
        // 1:1 saved: past the limit at 2560x1600 and at 3840x2160, where the
        // stock 2/3 fits (2560x1440 either way, 1706x1066 at the smaller);
        // at 3840x2400 not even 2/3 fits (2560x1600), and 1/2 is the largest
        // that does; at 2560x1440 the 1:1 scene is the limit, kept.
        for (output, want, shares) in [
            ((2560, 1600), 2, Some(((1, 1), (2, 3)))),
            ((3840, 2160), 2, Some(((1, 1), (2, 3)))),
            ((3840, 2400), 1, Some(((1, 1), (1, 2)))),
            ((2560, 1440), 0, None),
        ] {
            let keeper = Keeper::new(SCALED.to_vec(), Some(&file), output);
            assert_eq!(scaling(&keeper), want, "the start's scalingMode at {output:?}");
            assert_eq!(kept(&keeper), 0, "the file's value kept at {output:?}");
            assert_eq!(keeper.fitted(), shares, "the shares the row's description says at {output:?}");
            let mut collection = vec![0xa5u8; VIDEO + RANGE];
            keeper.store(&mut collection);
            assert_eq!(u32_in(&collection, 0x144), want, "written into the copy at {output:?}");
            assert_eq!(u32_in(&collection, 0x44), 1, "the other entries as kept");
        }
        assert_eq!(stock(&file).as_deref(), Some("1d63b691:0e:1,56d25a85:0e:0"), "the file keeps the raw value");
        // 3/4 fits 2560x1600 (1920x1200): as kept.
        std::fs::write(&file, "stock=56d25a85:0e:3\n").unwrap();
        let keeper = Keeper::new(SCALED.to_vec(), Some(&file), (2560, 1600));
        assert_eq!(scaling(&keeper), 3);
        assert_eq!(kept(&keeper), 3);
        assert_eq!(keeper.fitted(), None, "nothing fitted, nothing to say");
    }

    /// The start's entries are fitted for the output the session runs at,
    /// never for what a copy's resolutionFullscreen says — the title's own
    /// setting, which the settings cave overwrites with the session's output
    /// before the store. A copy saying 3840x2160 in a 2560x1600 session gets
    /// the 2560x1600 fitting; a value that fits 2560x1600 but not 3840x2160
    /// goes through as kept; the difference is noted once.
    #[test]
    fn the_store_fits_for_the_session_output_not_the_copy_s() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pc-settings.txt");
        std::fs::write(&file, "stock=56d25a85:0e:0\n").unwrap();
        let keeper = Keeper::new(SCALED.to_vec(), Some(&file), (2560, 1600));
        let says = |(w, h): (u32, u32)| {
            let mut collection = vec![0xa5u8; VIDEO + RANGE];
            collection[VIDEO + 0x204..VIDEO + 0x208].copy_from_slice(&w.to_le_bytes());
            collection[VIDEO + 0x208..VIDEO + 0x20c].copy_from_slice(&h.to_le_bytes());
            collection
        };
        let mut collection = says((3840, 2160));
        keeper.store(&mut collection);
        assert_eq!(u32_in(&collection, 0x144), 2, "fitting for 2560x1600, where 1:1 would draw 2560x1600");
        assert!(keeper.output_noted.load(Ordering::Relaxed), "the copy's 3840x2160 against the session's 2560x1600 noted");
        // 3/4: 1920x1200 at the session's output, 2880x1620 at the copy's.
        std::fs::write(&file, "stock=56d25a85:0e:3\n").unwrap();
        let keeper = Keeper::new(SCALED.to_vec(), Some(&file), (2560, 1600));
        let mut collection = says((3840, 2160));
        keeper.store(&mut collection);
        assert_eq!(u32_in(&collection, 0x144), 3, "kept: the session's output is what it is fitted for");
        // A copy that says the session's output is no difference.
        let keeper = Keeper::new(SCALED.to_vec(), Some(&file), (2560, 1600));
        let mut collection = says((2560, 1600));
        keeper.store(&mut collection);
        assert!(!keeper.output_noted.load(Ordering::Relaxed));
    }

    /// Without an installed start nothing is recorded, kept, opened or
    /// written, the store's host call included (the other tests install
    /// nothing).
    #[test]
    fn nothing_happens_without_a_start() {
        assert!(!installed());
        record(&[Changed { offset: 0x44, old: 0, new: 1 }], &[0; RANGE], true);
        revert();
        // SAFETY: no start is installed, so the pointers are not read.
        unsafe {
            opened(std::ptr::null_mut());
            close(std::ptr::null());
        }
        let mut collection = vec![0xa5u8; VIDEO + RANGE];
        // SAFETY: `collection` is VIDEO + RANGE bytes, this thread's.
        unsafe { store(collection.as_mut_ptr()) };
        assert!(collection.iter().all(|&b| b == 0xa5), "the store writes nothing");
    }
}
