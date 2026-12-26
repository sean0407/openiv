#!/bin/sh
# Pack dist/OpenREC.app into dist/OpenREC.dmg, the file people download: it
# opens to the app next to a link to the Applications folder. Its name has no
# version, so a link to the latest release's never changes.
#
# With REC_SIGN_IDENTITY (and REC_SIGN_KEYCHAIN) it is signed too.
set -eu
cd "$(dirname "$0")/.."
codesign --verify --deep --strict dist/OpenREC.app
STAGE="$(mktemp -d "$PWD/dist/.dmg.XXXXXX")"
chmod 755 "$STAGE"
ditto dist/OpenREC.app "$STAGE/OpenREC.app"
ln -s /Applications "$STAGE/Applications"
hdiutil create -quiet -ov -fs HFS+ -format UDZO -volname OpenREC -srcfolder "$STAGE" dist/OpenREC.dmg
trash "$STAGE"
[ -z "${REC_SIGN_IDENTITY:-}" ] || codesign ${REC_SIGN_KEYCHAIN:+--keychain "$REC_SIGN_KEYCHAIN"} --sign "$REC_SIGN_IDENTITY" dist/OpenREC.dmg
hdiutil verify -quiet dist/OpenREC.dmg
echo "packed dist/OpenREC.dmg"
