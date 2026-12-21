#!/usr/bin/env bash
set -euo pipefail

dir=$(realpath "$1")
lib="$dir/usr/lib"
share="$dir/usr/share"
schemas="$share/glib-2.0/schemas"
icons="$share/icons/Adwaita"
mkdir -p "$lib" "$schemas" "$icons"
unlink "$dir/AppRun"
install -m755 packaging/AppRun "$dir/AppRun"

inputs=("$dir/usr/bin/evanovar-ram")
sources=(/usr/share/icons/Adwaita/index.theme /usr/share/glib-2.0/schemas/org.gtk.gtk4.*.xml)
svg="$(pkg-config --variable=gdk_pixbuf_moduledir gdk-pixbuf-2.0)/libpixbufloader-svg.so"
if [[ -f "$svg" ]]; then
    inputs+=("$svg")
    sources+=("$svg")
    install -m644 "$svg" "$lib/"
    query=$(pkg-config --variable=gdk_pixbuf_query_loaders gdk-pixbuf-2.0)
    "$query" "$svg" | sed 's|^".*/libpixbufloader-svg.so"|"{LIB}/libpixbufloader-svg.so"|' > "$lib/loaders.in"
    grep -q '{LIB}' "$lib/loaders.in"
fi

# leave glibc, graphics drivers and hardware interfaces on the host
libraries=$(env -u LD_LIBRARY_PATH -u LD_PRELOAD LC_ALL=C ldd "${inputs[@]}")
if grep -q 'not found' <<< "$libraries"; then
    grep 'not found' <<< "$libraries" >&2
    exit 1
fi
while read -r name path; do
    case "$name" in
        */*) continue ;;
        libc.so.*|libm.so.*|libdl.so.*|libpthread.so.*|librt.so.*|libresolv.so.*|libutil.so.*) continue ;;
        libGL*.so.*|libEGL.so.*|libvulkan.so.*|libdrm.so.*|libgbm.so.*|libudev.so.*) continue ;;
        libgcc_s.so.*|libstdc++.so.*) continue ;;
    esac
    sources+=("$(realpath "$path")")
    install -m644 "$path" "$lib/$name"
done < <(awk '$2 == "=>" && $3 ~ /^\// { print $1, $3 }' <<< "$libraries" | sort -u)

install -m644 /usr/share/glib-2.0/schemas/org.gtk.gtk4.*.xml "$schemas/"
glib-compile-schemas --strict "$schemas"
for item in index.theme scalable symbolic; do
    if [[ -e /usr/share/icons/Adwaita/$item ]]; then
        cp -a "/usr/share/icons/Adwaita/$item" "$icons/"
    fi
done

if command -v dpkg-query >/dev/null; then
    dpkg-query -S "${sources[@]}" 2>/dev/null | cut -d: -f1 | sort -u > "$share/packages.txt" || true
    while read -r package; do
        file="/usr/share/doc/$package/copyright"
        if [[ -f "$file" ]]; then
            install -Dm644 "$file" "$share/doc/$package/copyright"
        fi
    done < "$share/packages.txt"
    cp -rL /usr/share/common-licenses "$share/"
elif command -v pacman >/dev/null; then
    mkdir -p "$share/licenses"
    cp /usr/share/licenses/spdx/{LGPL-2.*,GPL-2.*,Apache-2.0}.txt "$share/licenses/"
    pacman -Qqo "${sources[@]}" | sort -u > "$share/packages.txt"
    while read -r package; do
        if [[ -d /usr/share/licenses/$package ]]; then
            cp -rL "/usr/share/licenses/$package" "$share/licenses/$package"
        fi
    done < "$share/packages.txt"
fi
