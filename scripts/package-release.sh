#!/bin/sh
# Pack dist/OpenWhy.app for a GitHub release: the zip people download and
# installed copies update from, and appcast.xml, the list they read. The zip
# is signed with the Sparkle key read from standard input.
#
# Where that will be follows from SUFeedURL in Info.plist. While that is empty
# the app has no updates, and only the zip is made: no list, and no key is
# read. The app has none either with an address that isn't taken here (`list` in
# src/app/updater.rs). REC_DOWNLOAD_URL gives another place.
#
#   scripts/package-release.sh NOTES.txt < sparkle-private-key
set -eu
cd "$(dirname "$0")/.."
NOTES="${1:?usage: package-release.sh NOTES.txt < key}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
APP=dist/OpenWhy.app
FEED="$(plutil -extract SUFeedURL raw "$APP/Contents/Info.plist" 2>/dev/null || true)"
case "$FEED" in
"") PLACE= ;;
https://?*/releases/latest/download/appcast.xml) PLACE="${FEED%/latest/download/appcast.xml}/download" ;;
*) echo "SUFeedURL isn't the list of a GitHub project's latest release: $FEED" >&2; exit 1 ;;
esac
URL="${REC_DOWNLOAD_URL:-$PLACE}"
VERSION="$(plutil -extract CFBundleShortVersionString raw "$APP/Contents/Info.plist")"
MIN="$(plutil -extract LSMinimumSystemVersion raw "$APP/Contents/Info.plist")"
ZIP="OpenWhy-$VERSION.zip"
SPARKLE="$(scripts/sparkle.sh "$CARGO_TARGET_DIR")"
codesign --verify --deep --strict "$APP"
# With any other certificate, or none, installed copies would lose their
# permissions. OpenWhy's own; see release.yml.
CERT="${REC_CERTIFICATE:-271c9e14a2de27b380466a26ff8d6b218cd906b2}"
codesign --verify -R="identifier \"io.github.sean0407.openwhy\" and certificate leaf = H\"$CERT\"" "$APP"
# A build has the paths it was made at, and with them the name of whoever made it.
# GitHub's Macs have none.
if [ "$HOME" != /Users/runner ] && LC_ALL=C grep -rqaF "$HOME/" "$APP"; then
	echo "$APP has paths of this account in it: publish with GitHub's release instead" >&2
	exit 1
fi
ditto -c -k --sequesterRsrc --keepParent "$APP" "dist/$ZIP"
if [ -z "$URL" ]; then
	echo "packed dist/$ZIP; no appcast.xml, as updates are off (SUFeedURL is empty)"
	exit 0
fi
# sparkle:edSignature="…" length="…"
SIGNATURE="$("$SPARKLE/bin/sign_update" --ed-key-file - "dist/$ZIP")"
case "$SIGNATURE" in *edSignature=*length=*) ;; *) echo "no signature" >&2; exit 1 ;; esac
VERSION="$VERSION" MIN="$MIN" SIGNATURE="$SIGNATURE" LINK="$URL/v$VERSION/$ZIP" python3 - "$NOTES" >dist/appcast.xml <<'P'
import os, sys, html
from email.utils import formatdate
e = os.environ
lines = [l.strip() for l in open(sys.argv[1], encoding="utf-8") if l.strip()]
notes = "<ul>" + "".join(f"<li>{html.escape(l.lstrip('- '))}</li>" for l in lines) + "</ul>"
print(f"""<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
<channel>
<title>OpenWhy</title>
<item>
<title>{e['VERSION']}</title>
<pubDate>{formatdate()}</pubDate>
<sparkle:version>{e['VERSION']}</sparkle:version>
<sparkle:shortVersionString>{e['VERSION']}</sparkle:shortVersionString>
<sparkle:minimumSystemVersion>{e['MIN']}</sparkle:minimumSystemVersion>
<sparkle:hardwareRequirements>arm64</sparkle:hardwareRequirements>
<description><![CDATA[{notes.replace(']]>', '')}]]></description>
<enclosure url="{e['LINK']}" type="application/octet-stream" {e['SIGNATURE']}/>
</item>
</channel>
</rss>""")
P
plutil -lint "$APP/Contents/Info.plist" >/dev/null
xmllint --noout dist/appcast.xml
echo "packed dist/$ZIP and dist/appcast.xml"
