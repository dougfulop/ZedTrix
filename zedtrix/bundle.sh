#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_INCREMENTAL=0
export CARGO_PROFILE_DEV_OPT_LEVEL=0
export CARGO_PROFILE_DEV_DEBUG=0
export CARGO_PROFILE_DEV_DEBUG_ASSERTIONS=false
export CARGO_PROFILE_DEV_BUILD_OVERRIDE_DEBUG=0
if [ "$#" -ne 1 ]; then echo "Usage  bash zedtrix/bundle.sh /path/to/output" >&2; exit 2; fi
mkdir -p "$1"
dest="$(cd "$1" && pwd)"
bundle="$dest/ZedTrix.staging"
if [ -e "$bundle" ] || [ -e "$dest/ZedTrix.app" ]; then echo "Choose an empty destination to preserve your existing app." >&2;exit 1;fi
bash zedtrix/gpui/prepare.sh
cargo build --locked --config zedtrix/performance.toml -p zed --bin zedtrix
exe="${CARGO_TARGET_DIR:-target}/debug/zedtrix"
test -x "$exe"
contents="$bundle/Contents"
mkdir -p "$contents/MacOS" "$contents/Resources"
xcrun strip -S -x -o "$contents/MacOS/zedtrix" "$exe"
icons="$bundle/ZedTrix.iconset"
mkdir "$icons"
for size in 16 32 128 256 512; do
    for scale in 1 2; do
        suffix=""
        if [[ "$scale" == 2 ]]; then suffix="@2x"; fi
        sips -s format png -Z "$((size * scale))" zedtrix/AppIcon.svg \
            --out "$icons/icon_${size}x${size}${suffix}.png" >/dev/null
    done
done
iconutil -c icns -o "$contents/Resources/ZedTrix.icns" "$icons"
rm -r "$icons"
cp crates/zed/resources/Document.icns "$contents/Resources/"
cp LICENSE-GPL LICENSE-APACHE "$contents/Resources/"
{
cat <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleDevelopmentRegion</key><string>en</string>
<key>CFBundleName</key><string>ZedTrix</string>
<key>CFBundleDisplayName</key><string>ZedTrix</string>
<key>CFBundleIdentifier</key><string>local.zedtrix.ZedTrix</string>
<key>CFBundleExecutable</key><string>zedtrix</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleIconFile</key><string>ZedTrix</string>
<key>CFBundleShortVersionString</key><string>1.33.0</string>
<key>CFBundleVersion</key><string>1.33.0.13</string>
<key>NSPrincipalClass</key><string>NSApplication</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSSupportsAutomaticGraphicsSwitching</key><true/>
<key>LSMinimumSystemVersion</key><string>12.0</string>
<key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
<key>NSHumanReadableCopyright</key><string>ZedTrix · Local customization of Zed by Zed Industries and contributors. GPL-3.0-or-later.</string>
PLIST
sed -e 's/>Default</>Alternate</g' -e 's/Zed Text Document/ZedTrix Text Document/g' crates/zed/resources/info/DocumentTypes.plist
sed 's/ Zed / ZedTrix /g' crates/zed/resources/info/Permissions.plist
echo '</dict></plist>'
} > "$contents/Info.plist"
plutil -lint "$contents/Info.plist"
# Stage without the .app suffix so Finder cannot tag the bundle during signing.
codesign -s - -f --timestamp=none "$bundle"
codesign --verify --deep --strict --verbose=2 "$bundle"
mv "$bundle" "$dest/ZedTrix.app"
codesign --verify --deep --verbose=2 "$dest/ZedTrix.app"
