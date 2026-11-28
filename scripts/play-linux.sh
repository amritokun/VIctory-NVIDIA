#!/usr/bin/env bash
set -euo pipefail

REPO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VICTORY_EXE="${VICTORY_EXE:-$REPO_DIR/target/x86_64-pc-windows-msvc/release/victory.exe}"
GAME_EXE="${GAME_EXE:-/home/dmitry/Downloads/GTA.6.Recomp-InsaneRamZes/Game/game_scarlett_master.exe}"
PREFIX_DIR="${WINEPREFIX:-$HOME/Games/victory-prefix}"

if [[ ! -f "$VICTORY_EXE" ]]; then
    echo "Error: victory.exe not found at $VICTORY_EXE" >&2
    echo "Build it with: XWIN_ACCEPT_LICENSE=yes cargo xwin build --release --locked -p victory --target x86_64-pc-windows-msvc --xwin-arch x86_64" >&2
    exit 1
fi

if [[ ! -f "$GAME_EXE" ]]; then
    echo "Error: game_scarlett_master.exe not found at $GAME_EXE" >&2
    exit 1
fi

# Pick newest installed GE-Proton if present so umu-run doesn't wait on network checks.
if [[ -z "${PROTONPATH:-}" ]]; then
    for base in "$HOME/.local/share/Steam/compatibilitytools.d" "$HOME/.local/share/umu/compatibilitytools"; do
        if [[ -d "$base" ]]; then
            latest="$(find "$base" -maxdepth 1 -mindepth 1 -type d -name 'GE-Proton*' | sort -V | tail -n 1 || true)"
            if [[ -n "$latest" ]]; then
                PROTONPATH="$latest"
                break
            fi
        fi
    done
    PROTONPATH="${PROTONPATH:-GE-Proton}"
fi

mkdir -p "$PREFIX_DIR"

# Baseline for 8 GB VRAM + Proton with Series S (720p) + DLSS Quality.
# Frame generation is opt-in: it needs roughly 1.4 GB extra VRAM and the
# first-scene logs showed texture starvation and timer resets with it enabled.
# VICTORY_THIN is off (VICTORY_ASYNC_SUBMIT=1 replaces its queue): THIN hides
# character heads on RTX 50-series and costs extra CPU list translation.
# VICTORY_MNK=1 + VICTORY_MOUSE_CAPTURE=1 enable mouse/RMB (LT = Mouse2) and clip cursor.
# Override by passing flags to this script (e.g. --framegen 2 or --dlss performance).
DEFAULT_ARGS=(
    --series-s --dlss quality --fps 60
    # Wine/Proton: fault locks, guard ageing, pipeline wait budget, no powershell warm-up restart,
    # and skip redundant per-allocation copy-queue residency fence waits on vkd3d-proton.
    --set VICTORY_FAULT_UNLOCKED=1
    --set VICTORY_GUARD_HOT=50
    --set VICTORY_PIPELINE_WAIT_MS=20
    --set VICTORY_LIBRARY_STATIC_SAMPLERS=1
    --set VICTORY_WARMUP_RESTART=0
    --set VICTORY_WAIT_RESIDENT=0
    --set VICTORY_WIDE_SPIN=100
    # Mouse and keyboard + Proton cursor capture (RMB/Mouse2 -> LT for NPC focus/talk)
    --set VICTORY_MNK=1
    --set VICTORY_MOUSE_CAPTURE=1
    # Submission and copy machinery (ASYNC_SUBMIT without THIN so heads render and lists run directly)
    --set VICTORY_THIN=0
    --set VICTORY_ASYNC_SUBMIT=1
    --set VICTORY_JOIN_PARTS=8
    --set VICTORY_RELAY=2
    --set VICTORY_RELAY_COPY=1
    --set VICTORY_WIDE_BACK=1
    --set VICTORY_CARD_REHASH_RUNS=1
    --set VICTORY_JOIN_COPIES=1
    --set VICTORY_CARD_STEPS=2
    --set VICTORY_CARD_AWAKE=1
    --set VICTORY_CARD_BUFFERS_MIN_KB=1024
    --set VICTORY_INDIRECT_WINDOW=1
    --set VICTORY_INDIRECT_BATCH=2
    --set VICTORY_UPLOAD_AHEAD=1
    --set VICTORY_SHOW_AFTER=1
    --set VICTORY_MAP_THREADS=1
    --set VICTORY_LATE_WAIT=3
    --set VICTORY_ASK_ONCE=1
    --set VICTORY_TEXTURE_ONCE=1
    # Shader writes into big write-combined copies stay on the card
    --set VICTORY_WC_NO_BACK=1
    --set VICTORY_WC_NO_BACK_MIN_KB=1024
    # Keep page-mapping copies in books alone until touched (`=1` breaks/nulls pool views at startup)
    --set VICTORY_SOFT_VIEWS=copies
    # Textures: pool with no blocks made ahead, 16 ms a pass, no catch-up, levels on demand (saves ~2 GB VRAM on 8 GB cards)
    --set VICTORY_TEXTURE_POOL=1
    --set VICTORY_RIPE_BLOCKS=0
    --set VICTORY_TEXTURE_NO_WAIT=1
    --set VICTORY_TEXTURE_CATCHUP=0
    --set VICTORY_TEXTURE_STAGE_MS=8
    --set VICTORY_LEVELS_ON_DEMAND=1
    --set VICTORY_PRELUDE_UPLOADS=1
    --set VICTORY_SHOW_NEW_LATER=1
    --set VICTORY_POOL_SMALL=0
    --set VICTORY_TABLED_REREAD=1
    --set VICTORY_QUEUE_HOST_TEXTURES=0
    # Descriptor heaps' records
    --set VICTORY_HEAP_SYNC_FIRST=1
    --set VICTORY_SYNC_IN_PLACE=1
    --set VICTORY_SPANS_QUICK=1
    --set VICTORY_SYNC_FINE=1
    --set VICTORY_HEAP_SYNC_AT_SUBMIT=1
    # Light without the title's ray tracing: an estimate of indirect light and of reflections
    --set VICTORY_AMBIENT=0.8
    --set VICTORY_AMBIENT_ONCE=1
    --set VICTORY_AMBIENT_AIR=1.5
    --set VICTORY_AMBIENT_SPECULAR=1
    # Pixel programs keep the console's early depth test
    --set VICTORY_EARLY_DEPTH=1
    # Left out: the decal heap's defragmentation and the heat-haze pass
    --set VICTORY_LEAVE_OUT=02384a60fda6f2d0,731a39171b568298
    # Pipelines the title makes are written down, so `victory warm` can make them ahead
    --set VICTORY_PIPELINE_BOOK=1
    # Memory stack: unused texture slots given back, old allocators taken anew, small buffers packed
    --set VICTORY_SLOT_EVICT=1
    --set VICTORY_ALLOCATOR_TRIM=1
    --set VICTORY_BUDGET_PACK=1
)
if [[ "${1:-}" == "--raw" ]]; then
    shift
    PLAY_ARGS=("$@")
else
    PLAY_ARGS=("${DEFAULT_ARGS[@]}" "$@")
fi

# Keep VICTORY_WINDOWS_BUILD >= 22000 so victory.exe does not invoke powershell.exe for Windows 10 Agility SDK.
export GAMEID="${GAMEID:-umu-default}"
export WINEPREFIX="$PREFIX_DIR"
export PROTONPATH
export VICTORY_WINDOWS_BUILD="${VICTORY_WINDOWS_BUILD:-22631}"
export PROTON_ENABLE_NVAPI="${PROTON_ENABLE_NVAPI:-1}"
export DXVK_ENABLE_NVAPI="${DXVK_ENABLE_NVAPI:-1}"
export WINEDLLOVERRIDES="${WINEDLLOVERRIDES:+${WINEDLLOVERRIDES};}d3dcompiler_47=n,b"
export __GL_SHADER_DISK_CACHE="${__GL_SHADER_DISK_CACHE:-1}"
export __GL_SHADER_DISK_CACHE_SKIP_CLEANUP="${__GL_SHADER_DISK_CACHE_SKIP_CLEANUP:-1}"

# If NVIDIA Streamline DLLs exist locally, pass them to victory.exe
if [[ -z "${VICTORY_STREAMLINE_DIR:-}" && -f "$REPO_DIR/nvidia-sdk/Streamline/bin/x64/sl.interposer.dll" ]]; then
    export VICTORY_STREAMLINE_DIR="Z:$REPO_DIR/nvidia-sdk/Streamline/bin/x64"
fi

# Convert Linux absolute path to Wine Z: drive path for Windows victory.exe args
WIN_GAME_EXE="$GAME_EXE"
if [[ "$WIN_GAME_EXE" == /* ]]; then
    WIN_GAME_EXE="Z:$WIN_GAME_EXE"
fi

echo "Using Proton: $PROTONPATH"
echo "Prefix:       $WINEPREFIX"
echo "Victory:      $VICTORY_EXE"
echo "Game:         $WIN_GAME_EXE"
echo "Args:         play $WIN_GAME_EXE ${PLAY_ARGS[*]}"

exec umu-run "$VICTORY_EXE" play "$WIN_GAME_EXE" "${PLAY_ARGS[@]}"
