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
# (find: the POSIX one. On the Windows runners a find.exe from C:\Windows\System32 can come first on the PATH, and it
# takes none of these arguments; every tool used is said, for the CI log)
FIND=/usr/bin/find
[ -x "$FIND" ] || FIND=find
echo "get-openscad: find=$FIND curl=$(command -v curl) sha256sum=$(command -v sha256sum) unzip=$(command -v unzip || echo none) tar=$(command -v tar || echo none) python=$(command -v python || command -v python3 || echo none)"
curl -fsSL -o "$tmp/o.zip" "https://files.openscad.org/snapshots/$NAME"
got=$(sha256sum "$tmp/o.zip" | cut -d' ' -f1)
[ "$got" = "$SHA" ] || { echo "$NAME: not the file expected (SHA-256): expected $SHA, got $got ($(wc -c < "$tmp/o.zip") bytes)"; exit 1; }
mkdir -p "$tmp/x" "$out"
# (unzip where there is one; else Python's zipfile; else tar (GNU tar cannot read a zip, bsdtar can); the one that ran is said)
if command -v unzip >/dev/null 2>&1; then echo "get-openscad: unpacking with unzip"; unzip -q "$tmp/o.zip" -d "$tmp/x"
elif PY=; for c in python3 python; do "$c" -c pass >/dev/null 2>&1 && { PY=$c; break; }; done; [ -n "$PY" ]; then echo "get-openscad: unpacking with $PY -m zipfile"; "$PY" -m zipfile -e "$tmp/o.zip" "$tmp/x"
else echo "get-openscad: unpacking with tar"; (cd "$tmp/x" && tar -xf ../o.zip); fi
for f in openscad.js openscad.wasm; do
  p=$("$FIND" "$tmp/x" -name "$f" | head -n 1)
  [ -n "$p" ] || { echo "$NAME has no $f (unpacked: $(ls -R "$tmp/x" | head -n 20 | tr '\n' ' '))"; exit 1; }
  cp "$p" "$out/$f"
done
echo "$out ($(wc -c < "$out/openscad.wasm") bytes of wasm)"
