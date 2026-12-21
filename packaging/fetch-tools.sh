#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target/packaging-tools
cd target/packaging-tools

fetch_asset() {
    local repo=$1 file=$2 digest
    digest=$(curl -fsSL --retry 3 "https://api.github.com/repos/AppImage/$repo/releases/tags/continuous" |
        jq -er --arg file "$file" '.assets[] | select(.name == $file) | .digest')
    [[ $digest =~ ^sha256:[a-f0-9]{64}$ ]]
    curl -fsSL --retry 3 "https://github.com/AppImage/$repo/releases/download/continuous/$file" -o "$file.tmp"
    printf '%s  %s\n' "${digest#sha256:}" "$file.tmp" | sha256sum --check
    mv "$file.tmp" "$file"
}

fetch_asset appimagetool appimagetool-x86_64.AppImage
fetch_asset type2-runtime runtime-x86_64
chmod +x appimagetool-x86_64.AppImage
