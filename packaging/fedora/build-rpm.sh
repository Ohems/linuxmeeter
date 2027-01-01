#!/usr/bin/env bash
# Build an .rpm from an already-built release binary (target/release/linuxmeeter).
# Run on the oldest Fedora release you are packaging for, from the repository root:
#
#   pnpm tauri build --no-bundle && packaging/fedora/build-rpm.sh 0.3.0
#
# The last line printed is the path of the package.
set -euo pipefail

VERSION=${1:?usage: build-rpm.sh VERSION}
ROOT=$(pwd)
OUT=${OUT:-$ROOT/target/fedora}

rm -rf "$OUT"
mkdir -p "$OUT"
rpmbuild -bb --define "_topdir $OUT/rpmbuild" --define "_rpmdir $OUT" \
  --define "_rpmfilename %%{NAME}-%%{VERSION}-%%{RELEASE}.%%{ARCH}.rpm" \
  --define "version $VERSION" --define "root $ROOT" \
  packaging/fedora/linuxmeeter.spec >&2
echo "$OUT/linuxmeeter-$VERSION-1.x86_64.rpm"
