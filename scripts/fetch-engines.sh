#!/usr/bin/env bash
# Download the two engines the app ships with into vendor/:
#   vendor/tectonic/  Tectonic, the LaTeX engine that typesets the CV and letter
#   vendor/pdfium/    PDFium, the PDF reader Chrome uses (reads CVs, draws the previews)
#
# Usage: scripts/fetch-engines.sh [windows-x86_64|macos-arm64|macos-x86_64|linux-x86_64]
#
# With no target it picks the current machine. Each download is checked against the SHA-256
# below before anything is unpacked. Runs in bash on macOS, Linux and Windows (Git Bash).
# A development build finds vendor/ through CVB_ROOT; release builds bundle it with the app.
set -euo pipefail

TECTONIC_VERSION="0.17.0"
TECTONIC_URL="https://github.com/tectonic-typesetting/tectonic/releases/download/tectonic%40${TECTONIC_VERSION}"
PDFIUM_RELEASE="chromium/8218"
PDFIUM_URL="https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F8218"

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VENDOR="$ROOT/vendor"

die() { echo "fetch-engines: $*" >&2; exit 1; }

target="${1:-}"
if [[ -z "$target" ]]; then
  case "$(uname -s)/$(uname -m)" in
    MINGW*|MSYS*|CYGWIN*) target="windows-x86_64" ;;  # also runs on Windows on Arm through emulation
    Darwin/arm64)         target="macos-arm64" ;;
    Darwin/x86_64)        target="macos-x86_64" ;;
    Linux/x86_64)         target="linux-x86_64" ;;
    *) die "no engine builds listed for $(uname -s) $(uname -m)" ;;
  esac
fi

# target: archive name and SHA-256 from each project's GitHub release
case "$target" in
  windows-x86_64)
    tectonic_asset="tectonic-${TECTONIC_VERSION}-x86_64-pc-windows-msvc.zip"
    tectonic_sha="f61ce51f0b0ade1015b7de7ef368541c5424e9756ecbd0d7af97d6d48030845f"
    tectonic_exe="tectonic.exe"
    pdfium_asset="pdfium-win-x64.tgz"; pdfium_lib="bin/pdfium.dll"
    pdfium_sha="b2618ee0062c49b784d42457f8ec9a7fa600f2068f3a3da29abed81966eae6ec" ;;
  macos-arm64)
    tectonic_asset="tectonic-${TECTONIC_VERSION}-aarch64-apple-darwin.tar.gz"
    tectonic_sha="a3f1cac7c5678f01661a92212f58480ae3b0634115d880dbc59e2953ded45667"
    tectonic_exe="tectonic"
    pdfium_asset="pdfium-mac-arm64.tgz"; pdfium_lib="lib/libpdfium.dylib"
    pdfium_sha="2252fbdd084c6691da6b53629c2c512fcbe04cd20baae1eae3c4fb573e59f18f" ;;
  macos-x86_64)
    tectonic_asset="tectonic-${TECTONIC_VERSION}-x86_64-apple-darwin.tar.gz"
    tectonic_sha="7c90ef5b6ddb1eb1937e4337add5237b79338e4b9676459fa91187d24d6cdf80"
    tectonic_exe="tectonic"
    pdfium_asset="pdfium-mac-x64.tgz"; pdfium_lib="lib/libpdfium.dylib"
    pdfium_sha="29112f4f2ea351b8285ca62dacbcbd825f184f914cbe8486b1de4a4c85013082" ;;
  linux-x86_64)
    tectonic_asset="tectonic-${TECTONIC_VERSION}-x86_64-unknown-linux-musl.tar.gz"
    tectonic_sha="8533d07f9ccbd7a65824b9e0459041bca34af1eb33daba48f59215593753a3b7"
    tectonic_exe="tectonic"
    pdfium_asset="" ;;  # no PDFium build listed for Linux yet
  *) die "unknown target '$target' (windows-x86_64, macos-arm64, macos-x86_64 or linux-x86_64)" ;;
esac

sha256() {
  if command -v sha256sum >/dev/null; then sha256sum "$1" | cut -d' ' -f1
  else shasum -a 256 "$1" | cut -d' ' -f1; fi
}

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# download <url> <file> <sha256>: fetch into the work folder and stop on a checksum mismatch.
download() {
  echo "Downloading $2 ..."
  curl -fsSL --retry 3 -o "$work/$2" "$1/$2"
  local got; got="$(sha256 "$work/$2")"
  [[ "$got" == "$3" ]] || die "checksum mismatch for $2: got $got, expected $3"
}

# Each archive is unpacked into its own empty folder; only the named files are kept.
unpack() {
  mkdir -p "$work/x-$1"
  case "$1" in
    *.zip) if command -v unzip >/dev/null; then unzip -q "$work/$1" -d "$work/x-$1"
           else powershell.exe -NoProfile -Command "Expand-Archive -LiteralPath '$(cygpath -w "$work/$1")' -DestinationPath '$(cygpath -w "$work/x-$1")'"; fi ;;
    *)     tar -xzf "$work/$1" -C "$work/x-$1" ;;
  esac
}

# Tectonic
dest="$VENDOR/tectonic"
stamp="$TECTONIC_VERSION $target"
if [[ -f "$dest/$tectonic_exe" && "$(cat "$dest/VERSION" 2>/dev/null)" == "$stamp" ]]; then
  echo "Tectonic $stamp already in $dest"
else
  download "$TECTONIC_URL" "$tectonic_asset" "$tectonic_sha"
  unpack "$tectonic_asset"
  exe="$(find "$work/x-$tectonic_asset" -type f -name "$tectonic_exe" | head -n 1)"
  [[ -n "$exe" ]] || die "$tectonic_exe was not in $tectonic_asset"
  rm -rf "$dest"; mkdir -p "$dest"
  cp "$exe" "$dest/$tectonic_exe"; chmod 755 "$dest/$tectonic_exe"
  echo "$stamp" > "$dest/VERSION"
  echo "Tectonic $stamp saved to $dest/$tectonic_exe"
fi

# macOS refuses to load unsigned code (macOS 26 even inside a signed app), and both
# downloads come unsigned for Intel: sign them ad hoc, as the app itself is.
sign_for_mac() {
  if [[ "$target" == macos-* && "$(uname -s)" == Darwin ]] && ! codesign --verify "$1" 2>/dev/null; then
    codesign --force --sign - "$1"
    echo "Signed $1 (ad hoc)"
  fi
}
sign_for_mac "$VENDOR/tectonic/$tectonic_exe"

# PDFium
if [[ -z "$pdfium_asset" ]]; then
  echo "No PDFium build listed for $target: skipped"
  exit 0
fi
dest="$VENDOR/pdfium"
stamp="$PDFIUM_RELEASE $target"
if [[ -f "$dest/$pdfium_lib" && "$(cat "$dest/VERSION" 2>/dev/null)" == "$stamp" ]]; then
  echo "PDFium $stamp already in $dest"
else
  download "$PDFIUM_URL" "$pdfium_asset" "$pdfium_sha"
  unpack "$pdfium_asset"
  src="$work/x-$pdfium_asset"
  [[ -f "$src/$pdfium_lib" ]] || die "$pdfium_lib was not in $pdfium_asset"
  rm -rf "$dest"; mkdir -p "$dest/$(dirname "$pdfium_lib")" "$dest/licenses"
  cp "$src/$pdfium_lib" "$dest/$pdfium_lib"
  # The licences travel with the library.
  [[ -f "$src/LICENSE" ]] && cp "$src/LICENSE" "$dest/licenses/LICENSE"
  [[ -d "$src/licenses" ]] && cp -R "$src/licenses/." "$dest/licenses/"
  echo "$stamp" > "$dest/VERSION"
  echo "PDFium $stamp saved to $dest/$pdfium_lib"
fi
sign_for_mac "$dest/$pdfium_lib"
