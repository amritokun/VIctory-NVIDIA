#!/usr/bin/env bash
# Linux stand-in for Get-AMD-FSR.cmd (scripts/get-amd-fsr.ps1), which needs Windows PowerShell.
# Fetches the AMD files FSR 3 frame generation and the PC upscaler need (about 85 MB) from AMD's
# own GitHub (the FidelityFX SDK, GPUOpen-LibrariesAndSDKs/FidelityFX-SDK) into a Wine/Proton
# prefix's %LOCALAPPDATA%\victory\amd-fidelityfx, where victory.exe looks for them. They are
# AMD's, under AMD's licence (saved beside them: read it). SDK v2.4.0 is pinned: each file is
# checked against the same SHA-256 values as get-amd-fsr.ps1, and the game loads them only with
# AMD's valid signature.
#
#   get-amd-fsr.sh <wine prefix>
#   get-amd-fsr.sh --to <folder>     (as get-amd-fsr.ps1 -To: any folder, such as a fidelityfx
#                                     folder beside victory.exe)
#
# Needs curl. Nothing is run from the download.
set -euo pipefail

usage="usage: get-amd-fsr.sh <wine prefix> | get-amd-fsr.sh --to <folder>"
tag=v2.4.0
base="https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/$tag/Kits/FidelityFX"
names=(amd_fidelityfx_loader_dx12.dll amd_fidelityfx_framegeneration_dx12.dll amd_fidelityfx_upscaler_dx12.dll)
hashes=(
    e2191d3c0828be45eb8affd4e3ec0378f2293adc345b772a7170edcf3b021ecb
    e6843252f58b0341a0d80f6a20bc0d840643ee95bc48c22cac08745344577bb6
    aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace
)

if [[ ${1:-} == --to ]]; then
    dir=${2:?$usage}
else
    prefix=${1:?$usage}
    [[ -d $prefix/drive_c ]] || { echo "$prefix has no drive_c: start victory.exe in it once, or make it with wineboot" >&2; exit 2; }
    user=steamuser
    [[ -d $prefix/drive_c/users/$user ]] || user=$(id -un)
    dir=$prefix/drive_c/users/$user/AppData/Local/victory/amd-fidelityfx
fi
mkdir -p "$dir"

fetch() {
    curl --fail --location --proto '=https' --tlsv1.2 --silent --show-error --output "$2" "$1"
}

echo "AMD FSR upscaling and frame generation (FidelityFX SDK $tag), from github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK (about 85 MB):"
for i in "${!names[@]}"; do
    name=${names[i]}
    to=$dir/$name
    if [[ -f $to ]] && [[ $(sha256sum "$to" | cut -d' ' -f1) == "${hashes[i]}" ]]; then
        echo "  $name already there"
        continue
    fi
    fetch "$base/signedbin/$name" "$to.part"
    hash=$(sha256sum "$to.part" | cut -d' ' -f1)
    if [[ $hash != "${hashes[i]}" ]]; then
        rm -f "$to.part"
        echo "$name is not the file this build was tested with (SHA-256 $hash); not kept" >&2
        exit 1
    fi
    mv -f "$to.part" "$to"
    len=$(stat -c %s "$to")
    if (( len >= 1048576 )); then size="$(( len / 1048576 )) MB"; else size="$(( len / 1024 )) KB"; fi
    echo "  $name  $size"
done
if fetch "$base/docs/license.md" "$dir/amd-fidelityfx-license.md.part"; then
    mv -f "$dir/amd-fidelityfx-license.md.part" "$dir/amd-fidelityfx-license.md"
    echo "  licence: $dir/amd-fidelityfx-license.md"
else
    rm -f "$dir/amd-fidelityfx-license.md.part"
    echo "  (AMD's licence text could not be fetched)"
fi
echo "Done: $dir. They are used from the next start."
