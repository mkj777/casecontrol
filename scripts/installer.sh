#!/usr/bin/env bash
# Builds the installer: target/release/CaseControl_<version>_x64-setup.exe. CI and the release use this script too.
# It fetches NSIS once, into target/.
set -euo pipefail
cd "$(dirname "$0")/.."

nsis=target/nsis-3.13
if [ ! -f "$nsis/makensis.exe" ]; then
  mkdir -p target
  curl --fail --silent --show-error --location --retry 3 --output target/nsis.zip \
    https://github.com/tauri-apps/binary-releases/releases/download/nsis-3.13/nsis-3.13.zip
  echo "ba63dffc4410ee89193e1cb5a41989991bd77c61068da17e3156d136b7b0b3d8  target/nsis.zip" | sha256sum --check --quiet
  # the tar of Windows, which reads zip files; the one of Git does not
  "$SYSTEMROOT/System32/tar.exe" -xf target/nsis.zip -C target
  rm target/nsis.zip
fi

cargo build --release --locked -p casecontrol-desktop

version="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)"
setup="target/release/CaseControl_${version}_x64-setup.exe"
"$nsis/makensis.exe" -V2 -WX "-DVERSION=$version" \
  "-DAPP=$(cygpath --windows --absolute target/release/casecontrol-desktop.exe)" \
  "-DOUT=$(cygpath --windows --absolute "$setup")" \
  apps/desktop/installer/casecontrol.nsi
echo "$setup"
