#!/bin/bash
# Installs the app for the current user and activates its Quick Look extensions.
#
#   scripts/install.sh [path to "Circuit Quick Look.app"]     default: the one in dist/
set -euo pipefail
source_app=${1:-"$(dirname "$0")/../dist/Circuit Quick Look.app"}
target="$HOME/Applications/Circuit Quick Look.app"
id=io.github.furkansariboga.CircuitQuickLook
lsregister=${LSREGISTER:-/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister}

[[ "$(plutil -extract CFBundleIdentifier raw "$source_app/Contents/Info.plist" 2>/dev/null)" == "$id" ]] ||
    { echo "This is not Circuit Quick Look: $source_app" >&2; exit 1; }
codesign --verify --deep --strict "$source_app"  # macOS ignores the extensions otherwise
pkill -x CircuitQuickLook || true
mkdir -p "$HOME/Applications"
if [[ ! "$source_app" -ef "$target" ]]; then
    rm -rf "$target.new"
    ditto --noextattr "$source_app" "$target.new"  # also drops the quarantine mark of a download
    rm -rf "$target"
    mv "$target.new" "$target"
fi
"$lsregister" -f "$target"
for extension in Preview Thumbnail; do
    # macOS sometimes misses an extension the first time.
    for _ in 1 2 3 4 5; do
        pluginkit -a "$target/Contents/PlugIns/$extension.appex"
        if pluginkit -m -i "$id.$extension" | grep -qF "$id"; then break; fi
        sleep 1
    done
    pluginkit -e use -i "$id.$extension"
done
qlmanage -r >/dev/null 2>&1
qlmanage -r cache >/dev/null 2>&1
echo "Installed in $target"
echo "Select a KiCad file in Finder and press Space."
