#!/bin/sh
# Pack dist/OpenWhy.app into dist/OpenWhy.dmg, the file people download: it
# opens to the app next to a link to the Applications folder. Its name has no
# version, so a link to the latest release's never changes.
#
# With REC_SIGN_IDENTITY (and REC_SIGN_KEYCHAIN) it is signed too.
set -eu
cd "$(dirname "$0")/.."
codesign --verify --deep --strict dist/OpenWhy.app
STAGE="$(mktemp -d "$PWD/dist/.dmg.XXXXXX")"
chmod 755 "$STAGE"
ditto dist/OpenWhy.app "$STAGE/OpenWhy.app"
ln -s /Applications "$STAGE/Applications"
hdiutil create -quiet -ov -fs HFS+ -format UDZO -volname OpenWhy -srcfolder "$STAGE" dist/OpenWhy.dmg
trash "$STAGE"
[ -z "${REC_SIGN_IDENTITY:-}" ] || codesign ${REC_SIGN_KEYCHAIN:+--keychain "$REC_SIGN_KEYCHAIN"} --sign "$REC_SIGN_IDENTITY" dist/OpenWhy.dmg
hdiutil verify -quiet dist/OpenWhy.dmg
echo "packed dist/OpenWhy.dmg"
