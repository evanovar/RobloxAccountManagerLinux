#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
app=io.github.evanovar.RobloxAccountManagerLinux

usage() {
    echo "Usage: ./scripts/build.sh [--install | --package]"
    echo "Build the release binary."
    echo "  --install  Install the binary, desktop launcher and icon for this user."
    echo "  --package  Create the x86-64 AppImage and archive."
}

install_desktop() {
    local data=${XDG_DATA_HOME:-"$HOME/.local/share"}
    local binary="$HOME/.local/bin/evanovar-ram"
    local desktop="$data/applications/$app.desktop"

    install -Dm755 target/release/evanovar-ram "$binary"
    install -Dm644 assets/ram-linux.svg "$data/icons/hicolor/scalable/apps/$app.svg"
    install -Dm644 "assets/$app.desktop" "$desktop"
    desktop-file-edit --set-key=Exec --set-value="\"$binary\"" "$desktop"
    desktop-file-validate "$desktop"
    echo "Installed $binary and added Evanovar RAM to the application menu."
}

if (( $# > 1 )); then
    usage >&2
    exit 2
fi
case ${1:-} in
    -h|--help) usage; exit 0 ;;
    --install)
        if ! command -v desktop-file-edit >/dev/null || ! command -v desktop-file-validate >/dev/null; then
            echo "Install desktop-file-utils to use --install." >&2
            exit 1
        fi
        ;;
    --package)
        if [[ $(uname -m) != x86_64 ]]; then
            echo "Packaging requires an x86-64 host." >&2
            exit 1
        fi
        ;;
    "") ;;
    *) usage >&2; exit 2 ;;
esac

for tool in cargo pkg-config glib-compile-resources; do
    if ! command -v "$tool" >/dev/null; then
        echo "Missing $tool. See Build from source in README.md." >&2
        exit 1
    fi
done
pkg-config --print-errors --exists 'gtk4 >= 4.6' 'libadwaita-1 >= 1.5' sqlite3
cargo build --release --locked --target-dir target
echo "Built $PWD/target/release/evanovar-ram"

if [[ ${1:-} == --install ]]; then
    install_desktop
    exit 0
elif [[ ${1:-} != --package ]]; then
    exit 0
fi

bash packaging/fetch-tools.sh
version=$(cargo metadata --locked --no-deps --format-version 1 | jq -er '.packages[0].version')
name="evanovar-ram-$version-x86_64"
tools=target/packaging-tools
output=target/dist
mkdir -p "$output"
stage=$(mktemp -d target/package.XXXXXXXX)
trap 'rm -rf "$stage"' EXIT
dir="$stage/$name"

install -Dm755 target/release/evanovar-ram "$dir/usr/bin/evanovar-ram"
ln -s usr/bin/evanovar-ram "$dir/AppRun"
install -m644 LICENSE README.md "$dir/"
install -Dm644 -t "$dir/assets" assets/ram-linux.svg assets/account-manager.png
install -m644 "assets/$app.desktop" "$dir/"
rsvg-convert assets/ram-linux.svg -o "$dir/$app.png"
ln -s "$app.png" "$dir/.DirIcon"
install -Dm644 "packaging/$app.metainfo.xml" "$dir/usr/share/metainfo/$app.appdata.xml"
appstreamcli validate --no-net "packaging/$app.metainfo.xml"
desktop-file-validate "$dir/$app.desktop"
tar -C "$stage" -czf "$output/$name.tar.gz" "$name"

bash packaging/bundle.sh "$dir"
ARCH=x86_64 "$tools/appimagetool-x86_64.AppImage" --appimage-extract-and-run \
    --no-appstream --runtime-file "$tools/runtime-x86_64" "$dir" "$output/$name.AppImage"

bash packaging/check.sh "$output/$name.AppImage" "$output/$name.tar.gz"
cd "$output"
"./$name.AppImage" --appimage-extract-and-run --help
sha256sum "$name.AppImage" "$name.tar.gz" > SHA256SUMS
