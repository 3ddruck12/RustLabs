#!/usr/bin/env bash
# Download the headless OBS runtime published by libobs-builds, and optionally
# merge obs-browser plus CEF from the official OBS zip of the same version.
set -euo pipefail

VERSION="32.1.0"
WITH_BROWSER=0
FORCE=0

usage() {
  cat <<'EOF'
Usage: scripts/fetch-obs.sh [--with-browser] [--force] [version]

Downloads obs-build-<version> from libobs-rs/libobs-builds into obs-dist/<version>.
--with-browser also merges obs-browser and CEF from the official OBS Studio zip.
The headless archive does not include them, and alerts need them.
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --with-browser) WITH_BROWSER=1 ;;
    --force) FORCE=1 ;;
    -h|--help) usage; exit 0 ;;
    *) VERSION="$1" ;;
  esac
  shift
done

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DEST="$ROOT/obs-dist/$VERSION"
CACHE="$ROOT/obs-dist/cache"
mkdir -p "$CACHE"

if [[ "$VERSION" == "32.1.0" ]]; then
  EXPECTED_BUILD_SHA="ddf0f46f5a62d42f23703859d6237789eb2b7e2131a019f408fb45d983eb4b75"
  EXPECTED_OFFICIAL_SHA="7c742f250dc1355ca4a7ccfbcd07a1b63f53ea46f4e052bce2426d8d324ee90d"
else
  EXPECTED_BUILD_SHA=""
  EXPECTED_OFFICIAL_SHA=""
fi

hash_file() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | awk '{print $1}'
  else
    python -c "import hashlib,sys; print(hashlib.sha256(open(sys.argv[1],'rb').read()).hexdigest())" "$1"
  fi
}

find_7z() {
  if command -v 7z >/dev/null 2>&1; then
    command -v 7z
    return
  fi
  local candidate
  for candidate in \
    "/c/Program Files/7-Zip/7z.exe" \
    "/mnt/c/Program Files/7-Zip/7z.exe" \
    "/c/Program Files/7-Zip/7z" 
  do
    if [[ -x "$candidate" ]]; then
      echo "$candidate"
      return
    fi
  done
  echo "7z was not found. Install 7-Zip and retry." >&2
  exit 1
}

SEVEN="$(find_7z)"

verify_sha() {
  local file="$1"
  local expected="$2"
  local actual
  actual="$(hash_file "$file")"
  actual="${actual,,}"
  expected="${expected,,}"
  if [[ "$actual" != "$expected" ]]; then
    echo "Checksum mismatch for $file" >&2
    echo "  expected $expected" >&2
    echo "  actual   $actual" >&2
    exit 1
  fi
}

download() {
  local url="$1"
  local dest="$2"
  echo "Downloading $url"
  curl -L --fail --retry 3 --retry-delay 2 -o "$dest" "$url"
}

BUILD_URL="https://github.com/libobs-rs/libobs-builds/releases/download/obs-build-${VERSION}/obs-build.7z"
SHA_URL="https://github.com/libobs-rs/libobs-builds/releases/download/obs-build-${VERSION}/obs-build.sha256"
ARCHIVE="$CACHE/obs-build-${VERSION}.7z"
SHA_FILE="$CACHE/obs-build-${VERSION}.sha256"

if [[ ! -f "$DEST/obs.dll" || "$FORCE" == 1 ]]; then
  download "$BUILD_URL" "$ARCHIVE"
  download "$SHA_URL" "$SHA_FILE"
  published="$(tr -d '[:space:]' < "$SHA_FILE" | head -c 64)"
  verify_sha "$ARCHIVE" "$published"
  if [[ -n "$EXPECTED_BUILD_SHA" ]]; then
    verify_sha "$ARCHIVE" "$EXPECTED_BUILD_SHA"
  fi
  rm -rf "$DEST"
  mkdir -p "$DEST"
  "$SEVEN" x -y "-o$DEST" "$ARCHIVE" >/dev/null
  printf '%s\n' "$VERSION" > "$DEST/.version"
  echo "Extracted headless OBS $VERSION to $DEST"
else
  echo "Headless OBS $VERSION already present at $DEST"
fi

if [[ "$WITH_BROWSER" == 1 && ( ! -f "$DEST/obs-plugins/64bit/obs-browser.dll" || "$FORCE" == 1 ) ]]; then
  if [[ -z "$EXPECTED_OFFICIAL_SHA" ]]; then
    echo "No pinned checksum for the official OBS $VERSION zip. Add one before merging the browser plugin." >&2
    exit 1
  fi
  OFFICIAL="$CACHE/OBS-Studio-${VERSION}-Windows-x64.zip"
  OFFICIAL_URL="https://github.com/obsproject/obs-studio/releases/download/${VERSION}/OBS-Studio-${VERSION}-Windows-x64.zip"
  if [[ ! -f "$OFFICIAL" || "$FORCE" == 1 ]]; then
    download "$OFFICIAL_URL" "$OFFICIAL"
  fi
  verify_sha "$OFFICIAL" "$EXPECTED_OFFICIAL_SHA"
  STAGE="$CACHE/official-${VERSION}"
  rm -rf "$STAGE"
  mkdir -p "$STAGE"
  "$SEVEN" x -y "-o$STAGE" "$OFFICIAL" \
    "obs-plugins/64bit/obs-browser.dll" \
    "obs-plugins/64bit/obs-browser-page.exe" \
    "obs-plugins/64bit/libcef.dll" \
    "obs-plugins/64bit/chrome_elf.dll" \
    "obs-plugins/64bit/chrome_100_percent.pak" \
    "obs-plugins/64bit/chrome_200_percent.pak" \
    "obs-plugins/64bit/resources.pak" \
    "obs-plugins/64bit/v8_context_snapshot.bin" \
    "obs-plugins/64bit/locales" \
    "data/obs-plugins/obs-browser" >/dev/null
  mkdir -p "$DEST/obs-plugins/64bit" "$DEST/data/obs-plugins"
  cp -f "$STAGE/obs-plugins/64bit/obs-browser.dll" \
        "$STAGE/obs-plugins/64bit/obs-browser-page.exe" \
        "$STAGE/obs-plugins/64bit/libcef.dll" \
        "$STAGE/obs-plugins/64bit/chrome_elf.dll" \
        "$STAGE/obs-plugins/64bit/chrome_100_percent.pak" \
        "$STAGE/obs-plugins/64bit/chrome_200_percent.pak" \
        "$STAGE/obs-plugins/64bit/resources.pak" \
        "$STAGE/obs-plugins/64bit/v8_context_snapshot.bin" \
        "$DEST/obs-plugins/64bit/"
  rm -rf "$DEST/obs-plugins/64bit/locales"
  cp -a "$STAGE/obs-plugins/64bit/locales" "$DEST/obs-plugins/64bit/locales"
  rm -rf "$DEST/data/obs-plugins/obs-browser"
  cp -a "$STAGE/data/obs-plugins/obs-browser" "$DEST/data/obs-plugins/obs-browser"
  "$SEVEN" x -y "-o$STAGE" "$OFFICIAL" \
    "bin/64bit/obs-frontend-api.dll" \
    "bin/64bit/Qt6Core.dll" \
    "bin/64bit/Qt6Gui.dll" \
    "bin/64bit/Qt6Widgets.dll" \
    "bin/64bit/Qt6Network.dll" \
    "bin/64bit/Qt6Svg.dll" \
    "bin/64bit/Qt6Xml.dll" \
    "bin/64bit/platforms" \
    "bin/64bit/imageformats" \
    "bin/64bit/iconengines" >/dev/null
  cp -f "$STAGE/bin/64bit/obs-frontend-api.dll" "$STAGE"/bin/64bit/Qt6*.dll "$DEST/"
  mkdir -p "$DEST/platforms" "$DEST/imageformats" "$DEST/iconengines"
  cp -f "$STAGE/bin/64bit/platforms/"* "$DEST/platforms/"
  cp -f "$STAGE/bin/64bit/imageformats/"* "$DEST/imageformats/"
  cp -f "$STAGE/bin/64bit/iconengines/"* "$DEST/iconengines/"
  # obs-browser imports libcef by name. The Windows loader looks next to the
  # executable, which is where the headless runtime keeps obs.dll.
  for name in libcef.dll chrome_elf.dll icudtl.dat resources.pak \
    chrome_100_percent.pak chrome_200_percent.pak v8_context_snapshot.bin; do
    if [[ ! -e "$DEST/$name" ]]; then
      ln "$DEST/obs-plugins/64bit/$name" "$DEST/$name" 2>/dev/null || cp -f "$DEST/obs-plugins/64bit/$name" "$DEST/$name"
    fi
  done
  if [[ ! -e "$DEST/locales" ]]; then
    if command -v powershell.exe >/dev/null 2>&1; then
      MSYS_NO_PATHCONV=1 powershell.exe -NoProfile -Command "New-Item -ItemType Junction -Path '$DEST/locales' -Target '$DEST/obs-plugins/64bit/locales' | Out-Null"
    else
      cp -a "$DEST/obs-plugins/64bit/locales" "$DEST/locales"
    fi
  fi
  echo "Merged obs-browser, CEF, and the Qt libraries it imports into $DEST"
elif [[ "$WITH_BROWSER" == 1 ]]; then
  echo "obs-browser is already merged into $DEST"
fi
