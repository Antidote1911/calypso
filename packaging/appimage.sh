#!/usr/bin/env bash
# Build the same file layout as a native install, plus the AppImage entry points.
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")/.."
[[ $(uname -sm) == 'Linux x86_64' ]] || { echo "Expected Linux x86_64" >&2; exit 1; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app=$work/AppDir
LZMA_API_STATIC=1 make install PREFIX=/usr DESTDIR="$app"
version=$("$app/usr/bin/calypso" --version)
name="Calypso-${version#Calypso }-x86_64.AppImage"

ln -s usr/bin/calypso "$app/AppRun"
ln -s usr/share/applications/calypso.desktop "$app/calypso.desktop"
ln -s usr/share/icons/hicolor/scalable/apps/calypso.svg "$app/calypso.svg"
ln -s calypso.svg "$app/.DirIcon"
desktop-file-validate "$app/calypso.desktop"

# Pin the runtime too, so appimagetool never downloads a moving release.
fetch() {
    curl --fail --silent --show-error --location --retry 3 \
        "https://github.com/AppImage/$2" --output "$work/$1"
    echo "$3  $work/$1" | sha256sum --check --quiet
}
fetch appimagetool appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage \
    ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
fetch runtime type2-runtime/releases/download/20251108/runtime-x86_64 \
    2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
chmod +x "$work/appimagetool"

export APPIMAGE_EXTRACT_AND_RUN=1
ARCH=x86_64 "$work/appimagetool" --no-appstream --runtime-file "$work/runtime" \
    "$app" "$work/$name"
[[ $("$work/$name" --version) == "$version" ]]
mkdir -p target/appimage
mv "$work/$name" target/appimage/
cd target/appimage
sha256sum "$name" > "$name.sha256"
sha256sum --check "$name.sha256"
