#!/usr/bin/env bash
# Builds a wineserver that keeps mapped views in a tree, for the installed
# Proton Experimental, and puts a Proton next to it that uses it.
#
#   scripts/build-wineserver-viewtree.sh [work folder, ~2 GB; default ~/.cache/victory-wine]
#
# Why: the stock wineserver walks all of a process's mapped views on every
# map and unmap (Wine bug 60868, fixed upstream in 3217449b1f, not in Proton
# Experimental 11). The title has tens of thousands of them. Measured:
# - RTX 4060, Ryzen 7 7700X (ErRusso/ViceTux): the write watch 25-90 ms a
#   frame, 11.1 fps median in the prison; with the tree 3-6 ms and 15.8 fps.
# - RTX 4090, i9-14900KF (docs/linux-proton.md): 19.1 and 19.3 fps against
#   13.7 and 15.3 in the chase cutscene.
# The patch is kroeeee-eeee's (VIctory-Linux-Proton-Wine-7900XT-XTX,
# linux/wineserver, GPL-3.0), against Wine's server/mapping.c; it is fetched
# at a fixed commit and checked, not kept in this repository.
#
# What it makes: $VICTORY_VIEWTREE (default
# ~/.local/share/victory/proton-experimental-viewtree), a Proton of links to
# the installed one with its own copies of the server, the loader and
# ntdll.so (Wine looks for its server beside the real path of its loader, so
# links alone are not enough). About 7 MB; the installed Proton is not
# touched. Use it as the Proton (umu-run: PROTONPATH=<that folder>). It is
# for one Proton build only: run this again after Proton Experimental
# updates (built-against-version in the folder says which).
#
# Needs: git, gcc, make, flex, bison, autoconf, perl, curl; no root.
set -euo pipefail

work="${1:-$HOME/.cache/victory-wine}"
proton_dir="${PROTON_DIR:-$HOME/.steam/steam/steamapps/common/Proton - Experimental}"
out="${VICTORY_VIEWTREE:-$HOME/.local/share/victory/proton-experimental-viewtree}"
# The patch, at a fixed commit of its repository, and what it must hash to.
patch_url="https://raw.githubusercontent.com/kroeeee-eeee/VIctory-Linux-Proton-Wine-7900XT-XTX/a14cfcbfce092444488112262fb222c16fe87ea9/linux/wineserver/wineserver-view-tree.patch"
patch_sha256="7b8ea1070cc074e332b5c3b9fe24c86d11ce6095772a7faba2c51b9a841215fc"

for tool in git gcc make flex bison autoreconf perl curl sha256sum; do
    command -v "$tool" >/dev/null || { echo "Missing: $tool" >&2; exit 1; }
done
[[ -f "$proton_dir/version" ]] || { echo "No Proton at $proton_dir (set PROTON_DIR=)." >&2; exit 1; }

# The installed build, e.g. "1794497090 experimental-11.0-20261112-x86_64".
tag="$(awk '{print $2}' "$proton_dir/version")"
# Experimental builds may end in -x86_64-unstripped (or -stripped); no tag does.
tag="${tag%-unstripped}"
tag="${tag%-stripped}"
tag="${tag%-x86_64}"
echo "Proton build: $tag"

# Its Wine commit: the wine submodule of ValveSoftware/Proton at that tag.
# curl is let fail here, so the note below still prints under set -e.
contents="$(curl -fsSL "https://api.github.com/repos/ValveSoftware/Proton/contents/wine?ref=$tag")" || contents=""
wine_commit="$(printf '%s' "$contents" | sed -n 's/.*"sha": *"\([0-9a-f]\{40\}\)".*/\1/p' | head -1)"
[[ -n $wine_commit ]] || {
    echo "Could not read the Wine commit of $tag from ValveSoftware/Proton." >&2
    echo "Either no released build has that tag (it comes from $proton_dir/version)," >&2
    echo "or the request failed (network, or GitHub's hourly limit without a token)." >&2
    exit 1
}
echo "Wine commit: $wine_commit"

mkdir -p "$work"
patch_file="$work/wineserver-view-tree.patch"
if [[ ! -f "$patch_file" ]] || ! echo "$patch_sha256  $patch_file" | sha256sum -c --quiet - 2>/dev/null; then
    curl -fsSL "$patch_url" -o "$patch_file.part"
    echo "$patch_sha256  $patch_file.part" | sha256sum -c --quiet - \
        || { echo "The patch at $patch_url is not the one this script was checked with." >&2; rm -f "$patch_file.part"; exit 1; }
    mv "$patch_file.part" "$patch_file"
fi
src="$work/wine-$wine_commit"
if [[ ! -f "$src/.prepared" ]]; then
    rm -rf "$src"
    git init -q "$src"
    git -C "$src" fetch -q --depth 1 https://github.com/ValveSoftware/wine "$wine_commit"
    git -C "$src" checkout -q FETCH_HEAD
    patch -d "$src" -p1 -s < "$patch_file"
    # What Proton's own build generates and the tree does not ship.
    (cd "$src" && perl tools/make_specfiles >/dev/null && perl tools/make_requests >/dev/null && autoreconf -f)
    # Placeholders for generated Vulkan files: configure scans every
    # Makefile's sources, the server does not use them.
    for f in include/wine/vulkan.h dlls/winevulkan/loader_thunks.c dlls/winevulkan/vulkan_thunks.c \
             dlls/winevulkan/vulkan_thunks.h dlls/winevulkan/loader_thunks.h; do
        [[ -e "$src/$f" ]] || echo "/* placeholder: generated in Proton's build */" > "$src/$f"
    done
    [[ -e "$src/dlls/winevulkan/winevulkan.json" ]] || echo "{}" > "$src/dlls/winevulkan/winevulkan.json"
    touch "$src/.prepared"
fi

build="$work/build-$wine_commit"
mkdir -p "$build"
if [[ ! -x "$build/server/wineserver" ]]; then
    without=""
    for w in x freetype gstreamer vulkan wayland alsa pulse cups sane gphoto krb5 netapi pcap usb v4l2 sdl \
             capi dbus ffmpeg gnutls opencl osmesa pcsclite udev unwind; do
        without+=" --without-$w"
    done
    # shellcheck disable=SC2086
    (cd "$build" && "$src/configure" --enable-win64 --without-mingw --disable-tests $without >configure.log 2>&1) \
        || { echo "configure failed: $build/configure.log" >&2; exit 1; }
    make -C "$build" -j"$(nproc)" server/wineserver >"$build/make.log" 2>&1 \
        || { echo "build failed: $build/make.log" >&2; exit 1; }
fi

# The Proton of links.
rm -rf "$out"
mkdir -p "$out/files/bin" "$out/files/lib/wine"
for f in "$proton_dir"/*; do
    b="$(basename "$f")"
    case "$b" in
        files) ;;
        proton) cp -a "$f" "$out/proton" ;;
        *) ln -s "$f" "$out/$b" ;;
    esac
done
for f in "$proton_dir"/files/*; do
    b="$(basename "$f")"
    case "$b" in bin|lib) ;; *) ln -s "$f" "$out/files/$b" ;; esac
done
for f in "$proton_dir"/files/lib/*; do
    b="$(basename "$f")"
    [[ $b == wine ]] || ln -s "$f" "$out/files/lib/$b"
done
for f in "$proton_dir"/files/lib/wine/*; do
    b="$(basename "$f")"
    case "$b" in
        i386-unix|x86_64-unix)
            mkdir -p "$out/files/lib/wine/$b"
            for g in "$f"/*; do
                n="$(basename "$g")"
                case "$n" in
                    wine|wine64|wine-preloader|wine64-preloader|ntdll.so) cp -a "$g" "$out/files/lib/wine/$b/" ;;
                    *) ln -s "$g" "$out/files/lib/wine/$b/$n" ;;
                esac
            done ;;
        *) ln -s "$f" "$out/files/lib/wine/$b" ;;
    esac
done
cp -a "$proton_dir/files/bin/wine" "$out/files/bin/"
ln -s wine "$out/files/bin/msidb"
cp "$build/server/wineserver" "$out/files/bin/wineserver"
cp "$proton_dir/version" "$out/built-against-version"

# The server must answer this Proton's Wine (same protocol version).
test_prefix="$work/test-prefix"
rm -rf "$test_prefix"
if WINEPREFIX="$test_prefix" WINESERVER="$out/files/bin/wineserver" WINEDEBUG=-all \
    timeout 300 "$out/files/bin/wine" cmd /c echo viewtree-ok 2>/dev/null | grep -q viewtree-ok; then
    echo "Built and checked: $out"
else
    echo "The new server did not answer Proton's Wine; not used (removed)." >&2
    rm -rf "$out"
    exit 1
fi
WINEPREFIX="$test_prefix" "$out/files/bin/wineserver" -k 2>/dev/null || true
rm -rf "$test_prefix"
