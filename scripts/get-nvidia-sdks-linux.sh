#!/usr/bin/env bash
set -euo pipefail

TAG="${1:-v2.14.16}"
REPO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SDK_DIR="$REPO_DIR/nvidia-sdk"
SL_DIR="$SDK_DIR/Streamline"
BIN_DIR="$SL_DIR/bin/x64"

DLLS=(
    sl.interposer.dll
    sl.common.dll
    sl.dlss.dll
    sl.dlss_g.dll
    sl.reflex.dll
    sl.pcl.dll
    nvngx_dlss.dll
    nvngx_dlssg.dll
)

all_present=true
for f in "${DLLS[@]}"; do
    if [[ ! -f "$BIN_DIR/$f" ]]; then
        all_present=false
        break
    fi
done

if $all_present; then
    echo "Streamline DLLs already present in $BIN_DIR"
    exit 0
fi

URL="https://github.com/NVIDIA-RTX/Streamline/releases/download/$TAG/streamline-sdk-$TAG.zip"
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

echo "Downloading NVIDIA Streamline $TAG from $URL ..."
curl --location --fail --progress-bar --output "$TMP_DIR/streamline.zip" "$URL"

echo "Extracting runtime DLLs and licenses..."
unzip -q -o "$TMP_DIR/streamline.zip" -d "$TMP_DIR/unpacked"

FOUND="$(find "$TMP_DIR/unpacked" -type f -path '*/bin/x64/sl.interposer.dll' ! -path '*/development/*' | head -n 1)"
if [[ -z "$FOUND" ]]; then
    echo "Error: bin/x64/sl.interposer.dll not found in archive" >&2
    exit 1
fi

SRC_BIN="$(dirname "$FOUND")"
SRC_TOP="$(dirname "$(dirname "$SRC_BIN")")"

mkdir -p "$BIN_DIR"
for f in "${DLLS[@]}"; do
    if [[ ! -f "$SRC_BIN/$f" ]]; then
        echo "Error: missing $f in $SRC_BIN" >&2
        exit 1
    fi
    cp -f "$SRC_BIN/$f" "$BIN_DIR/$f"
done

find "$SRC_BIN" -maxdepth 1 -type f -iname '*license*.txt' -exec cp -f {} "$BIN_DIR/" \;
if [[ -f "$SRC_TOP/license.txt" ]]; then
    cp -f "$SRC_TOP/license.txt" "$SL_DIR/license.txt"
fi

echo "Installed Streamline DLLs into $BIN_DIR:"
ls -lh "$BIN_DIR"
