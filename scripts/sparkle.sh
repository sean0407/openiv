#!/bin/sh
# Download Sparkle (the updater), check it, and print the folder it is in.
set -eu
VERSION=2.11.1
SHA256=d1ab0b72bb04127d1bc3c530a65521a69399149c772d18937e4b5a18a73ade98
DIR="${1:?usage: sparkle.sh FOLDER}/sparkle-$VERSION"
if [ ! -e "$DIR/ok" ]; then
	mkdir -p "$DIR"
	curl -fsSL --retry 3 -o "$DIR/sparkle.tar.xz" "https://github.com/sparkle-project/Sparkle/releases/download/$VERSION/Sparkle-$VERSION.tar.xz"
	echo "$SHA256  $DIR/sparkle.tar.xz" | shasum -a 256 -c - >&2
	tar xf "$DIR/sparkle.tar.xz" -C "$DIR"
	touch "$DIR/ok"
fi
echo "$DIR"
