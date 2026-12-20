#!/usr/bin/env bash
# Build the macOS app and a .dmg. Run from the repo root with the venv activated:
#   ./build_mac.sh [version]        e.g. ./build_mac.sh 1.0.0
# Output: dist/CVBuilder.app and dist/CVBuilder-<version>-<arch>.dmg
# The app runs on the CPU type of the Mac that built it (arm64 or x86_64).
set -euo pipefail

export CVB_VERSION="${1:-0.0.0}"
ARCH="$(uname -m)"

if ! command -v pyinstaller >/dev/null 2>&1; then
    echo "pyinstaller not found. Activate your venv and run: pip install -r requirements-build.txt"
    exit 1
fi

python3 scripts/fetch_tectonic.py

rm -rf build dist
pyinstaller --noconfirm app.spec
echo "App built: dist/CVBuilder.app"

# Disk image with the usual "drag to Applications" layout.
STAGE="$(mktemp -d)"
cp -R dist/CVBuilder.app "$STAGE/"
ln -s /Applications "$STAGE/Applications"
DMG="dist/CVBuilder-${CVB_VERSION}-${ARCH}.dmg"
# hdiutil sometimes fails with "Resource busy" while macOS scans the new files: retry.
for attempt in 1 2 3 4 5; do
    if hdiutil create -volname "CV Builder" -srcfolder "$STAGE" -ov -format UDZO "$DMG" >/dev/null; then
        break
    fi
    if [ "$attempt" = 5 ]; then
        echo "Could not create the disk image."
        exit 1
    fi
    echo "hdiutil failed (attempt $attempt), retrying in 10 seconds..."
    sleep 10
done
rm -rf "$STAGE"
echo "Disk image built: $DMG"
