#!/bin/sh
# Build "OpenWhy" and assemble dist/OpenWhy.app.
#
# The app is signed ad hoc by default: macOS then sees every rebuild as a new
# app, and asks for the screen, microphone and camera permissions again. Set
# REC_SIGN_IDENTITY to a code-signing certificate of yours to keep them, and
# REC_SIGN_KEYCHAIN to its keychain if that isn't in the search list.
set -eu
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
[ -n "${REC_SKIP_BUILD:-}" ] || cargo build --release --locked
NAME="OpenWhy"
ID=io.github.sean0407.openwhy
mkdir -p dist
STAGE="$(mktemp -d "$PWD/dist/.stage.XXXXXX")"
NEW="$STAGE/$NAME.app"
mkdir -p "$NEW/Contents/MacOS" "$NEW/Contents/Resources/Licenses"
cp support/Info.plist "$NEW/Contents/Info.plist"
cp support/AppIcon.icns "$NEW/Contents/Resources/AppIcon.icns"
cp -R support/zh-Hant.lproj "$NEW/Contents/Resources/"
cp LICENSE-MIT LICENSE-APACHE "$NEW/Contents/Resources/Licenses/"
cp assets/fonts/OFL.txt "$NEW/Contents/Resources/Licenses/Inter-OFL.txt"
cp "$CARGO_TARGET_DIR/release/openwhy" "$CARGO_TARGET_DIR/release/openwhy-transcriber" "$NEW/Contents/MacOS/"
cp "$CARGO_TARGET_DIR/release/interview-transcriber" "$NEW/Contents/MacOS/"
sign() {
	codesign --force ${REC_SIGN_KEYCHAIN:+--keychain "$REC_SIGN_KEYCHAIN"} --sign "${REC_SIGN_IDENTITY:--}" "$@"
}
# Sparkle, the updater, without the services only sandboxed apps need.
SPARKLE="$(scripts/sparkle.sh "$CARGO_TARGET_DIR")"
mkdir -p "$NEW/Contents/Frameworks"
F="$NEW/Contents/Frameworks/Sparkle.framework"
# Not with -a or ditto: leaves out what isn't needed at run time.
(cd "$SPARKLE" && tar cf - --exclude XPCServices --exclude Headers --exclude PrivateHeaders --exclude Modules Sparkle.framework) | tar xf - -C "$NEW/Contents/Frameworks"
cp "$SPARKLE/LICENSE" "$NEW/Contents/Resources/Licenses/Sparkle.txt"
# From the inside out: each signature seals what it contains.
sign "$F/Versions/B/Autoupdate"
sign "$F/Versions/B/Updater.app"
sign "$F"
sign --identifier "$ID.transcriber" "$NEW/Contents/MacOS/openwhy-transcriber"
sign --identifier "$ID.interview-transcriber" "$NEW/Contents/MacOS/interview-transcriber"
sign --identifier "$ID" "$NEW"
codesign --verify --deep --strict "$NEW"
# The previous build and the empty staging folder go to the Trash.
[ ! -e "dist/$NAME.app" ] || trash "$PWD/dist/$NAME.app"
mv "$NEW" "dist/$NAME.app"
trash "$STAGE"
echo "built dist/$NAME.app"
