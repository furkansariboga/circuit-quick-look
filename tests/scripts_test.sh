#!/bin/bash
# Checks the scripts that pack and install the app: scripts_test.sh <build directory>
# Uses its own home folder and stands in for the tools that would change this Mac.
set -euo pipefail
build=$1
scripts=$(cd "$(dirname "$0")/../scripts" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
fail() { echo "failed: $1" >&2; exit 1; }

mkdir "$work/bin" "$work/home"
for tool in pluginkit qlmanage pkill lsregister; do
    printf '#!/bin/bash\necho "%s $*" >>"%s/calls"\n' "$tool" "$work" >"$work/bin/$tool"
done
echo 'echo "$*"' >>"$work/bin/pluginkit"  # the answer to "is it there?"
printf '#!/bin/bash\necho "${TEST_HOST:-mac}"\n' >"$work/bin/hostname"
chmod +x "$work"/bin/*
export PATH="$work/bin:$PATH" LSREGISTER="$work/bin/lsregister"

# No path of the build machine stays in the programs, not even one with a space.
mkdir "$work/build"
for part in CircuitQuickLook.app Preview.appex Thumbnail.appex libCircuitCore.dylib; do
    cp -Rc "$build/$part" "$work/build/$part"
done
install_name_tool -add_rpath "$work/some folder/lib" "$work/build/CircuitQuickLook.app/Contents/MacOS/CircuitQuickLook" 2>/dev/null
"$scripts/package.sh" "$work/build" "$work/dist" >"$work/log" 2>&1 || { cat "$work/log"; fail "package.sh"; }
app="$work/dist/Circuit Quick Look.app"
find "$app" -type f -perm +111 | while read -r program; do
    if otool -l "$program" | grep -A2 LC_RPATH | grep "path /"; then fail "rpath in $program"; fi
    [[ "$(lipo -archs "$program")" == "$(lipo -archs "$build/libCircuitCore.dylib")" ]] || fail "architectures of $program"
done

# The app has every license and notice that it needs, and a link to them.
licenses="$app/Contents/Resources/Licenses.txt"
[[ "$(sed -n '4,$p' "$licenses" | head -n $(($(wc -l <"$scripts/../LICENSE"))))" == "$(cat "$scripts/../LICENSE")" ]] || fail "our license"
while IFS= read -r text; do
    grep -qF -- "$text" "$licenses" || fail "no notice with: $text"
done <<'END'
The Rust standard library
UNICODE LICENSE V3
END OF TERMS AND CONDITIONS
LLVM Exceptions to the Apache 2.0 License
### addr2line
### adler2
### cfg-if
### gimli
### hashbrown
### libc
### memchr
### miniz_oxide
### object
### rustc-demangle
END
if grep '^source' "$scripts/../core/Cargo.lock"; then fail "crates without notices"; fi
grep -qaF "Licenses.txt" "$app/Contents/MacOS/CircuitQuickLook" || fail "licenses in the About window"

# Installing, also over itself.
installed="$work/home/Applications/Circuit Quick Look.app"
HOME="$work/home" "$scripts/install.sh" "$app" >/dev/null || fail "install.sh"
HOME="$work/home" "$scripts/install.sh" "$installed" >/dev/null || fail "install.sh with the installed app"
codesign --verify --deep --strict "$installed" || fail "the installed app"
[[ $(ls "$work/home/Applications" | wc -l) -eq 1 ]] || fail "something else was left behind"
codesign --remove-signature "$app"
if HOME="$work/home" "$scripts/install.sh" "$app" >/dev/null 2>&1; then fail "an app without a signature was installed"; fi
[[ -d "$installed" ]] || fail "the installed app is gone"

# A computer called "Mac" is not a reason to complain about "MacOSX".
echo "MacOSX workstation7 " >"$work/text"
TEST_HOST=Mac "$scripts/check-privacy.sh" "$work/text" >/dev/null || fail "check-privacy.sh with a short name"
if TEST_HOST=workstation7 "$scripts/check-privacy.sh" "$work/text" >/dev/null 2>&1; then fail "check-privacy.sh missed the name"; fi
echo "/Users/somebody" >"$work/text"
if "$scripts/check-privacy.sh" "$work/text" >/dev/null 2>&1; then fail "check-privacy.sh missed a path"; fi
echo "all checks passed"
