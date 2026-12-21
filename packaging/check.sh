#!/usr/bin/env bash
set -euo pipefail

image=$(realpath "$1")
archive=$(realpath "$2")
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
cd "$scratch"
tar -tzf "$archive" > archive.list
if grep -q '/usr/lib/' archive.list; then
    echo "Unexpected libraries in the lightweight archive" >&2
    exit 1
fi

"$image" --appimage-extract >/dev/null
cd squashfs-root
libs="$PWD/usr/lib"
LD_DEBUG=libs ./AppRun --help 2> "$scratch/loader.log"
for library in libgtk-4.so.1 libadwaita-1.so.0 libsqlite3.so.0; do
    if ! grep -F "calling init: $libs/$library" "$scratch/loader.log"; then
        echo "AppImage did not load its bundled $library" >&2
        exit 1
    fi
done
