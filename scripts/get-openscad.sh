#!/bin/sh
# Fetch OpenSCAD's own WebAssembly build (GPL-2.0, a separate program: docs/THIRD-PARTY.md) into
# web/pkg/openscad/, for .scad parts in the web app. Pinned, its SHA-256 checked.
set -e
cd "$(dirname "$0")/.."
NAME=OpenSCAD-2026.01.02.wasm30346-WebAssembly-web.zip
SHA=390b86b441b2fe8649e7acadf8267b359c6899c28af205625aaff160fcb9792b
out=web/pkg/openscad
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
curl -fsSL -o "$tmp/o.zip" "https://files.openscad.org/snapshots/$NAME"
echo "$SHA  $tmp/o.zip" | sha256sum -c - >/dev/null || { echo "$NAME: not the file expected (SHA-256)"; exit 1; }
mkdir -p "$tmp/x" "$out"
if command -v unzip >/dev/null 2>&1; then unzip -q "$tmp/o.zip" -d "$tmp/x"; else (cd "$tmp/x" && tar -xf ../o.zip); fi
for f in openscad.js openscad.wasm; do
  p=$(find "$tmp/x" -name "$f" | head -n 1)
  [ -n "$p" ] || { echo "$NAME has no $f"; exit 1; }
  cp "$p" "$out/$f"
done
echo "$out ($(wc -c < "$out/openscad.wasm") bytes of wasm)"
