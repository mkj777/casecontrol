#!/usr/bin/env bash
# Makes what installed apps ask for when they look for an update, next to the setup that scripts/installer.sh built: its
# signature and latest.json.
#
#   bash scripts/sign.sh <web address of the release's files>   # with the key in TAURI_SIGNING_PRIVATE_KEY and its
#                                                               # password in ..._PASSWORD; notes from notes.md there
#   bash scripts/sign.sh --try                                  # with a key made on the spot, which no app trusts
#
# Every pull request tries it, so that something missing is noticed before a release.
set -euo pipefail
cd "$(dirname "$0")/.."

version="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)"
setup="CaseControl_${version}_x64-setup.exe"

# It only signs. The app has nothing of Tauri any more, but its updates keep the key and the form of the signatures.
# The tool sees the key, so it is one file with a fixed checksum.
tool=target/tauri-cli-2.12.4/cargo-tauri.exe
if [ ! -f "$tool" ]; then
  mkdir -p "$(dirname "$tool")"
  curl --fail --silent --show-error --location --retry 3 --output target/tauri-cli.zip \
    https://github.com/tauri-apps/tauri/releases/download/tauri-cli-v2.12.4/cargo-tauri-x86_64-pc-windows-msvc.zip
  echo "3e8687fb184bd7f10ebd8642f7715f79f4a605c0694c142a21507e8a24dc0f8b  target/tauri-cli.zip" | sha256sum --check --quiet
  # the tar of Windows, which reads zip files; the one of Git does not
  "$SYSTEMROOT/System32/tar.exe" -xf target/tauri-cli.zip -C "$(dirname "$tool")"
fi

if [ "${1:?the web address of the files, or --try}" = --try ]; then
  "$tool" signer generate --ci --force --password try --write-keys target/try.key > target/try.log
  TAURI_SIGNING_PRIVATE_KEY="$(cat target/try.key)"
  export TAURI_SIGNING_PRIVATE_KEY TAURI_SIGNING_PRIVATE_KEY_PASSWORD=try
  files=https://example.com
  printf 'CaseControl %s\n\n- Only tried.\n' "$version" > target/release/notes.md
else
  files="$1"
fi

cd target/release
"../../$tool" signer sign --app-version "$version" "$setup"
# installed apps refuse a signature that does not name the version
base64 --decode "$setup.sig" | grep --quiet "version:$version"

jq --null-input \
  --arg version "$version" \
  --rawfile notes notes.md \
  --arg date "$(date --utc +%Y-%m-%dT%H:%M:%SZ)" \
  --rawfile signature "$setup.sig" \
  --arg url "$files/$setup" \
  '{signature: ($signature | gsub("\\s"; "")), url: $url} as $setup
    | {version: $version, notes: ($notes | gsub("\r"; "") | sub("\\s+$"; "")), pub_date: $date,
       platforms: {"windows-x86_64": $setup, "windows-x86_64-nsis": $setup}}' > latest.json
echo "$setup.sig and latest.json are in target/release"
