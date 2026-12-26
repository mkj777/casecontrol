#!/usr/bin/env bash
# Checks everything, or only the parts named: check.sh format lint tests deps. CI calls the same script.
# It needs cargo-nextest and cargo-deny.
set -euo pipefail
cd "$(dirname "$0")/.."

format() {
  cargo fmt --all --check
}

lint() {
  cargo clippy --locked --workspace --all-targets -- -D warnings
  # and with the sample devices that scripts/drive.ps1 uses
  cargo clippy --locked -p casecontrol-desktop --features demo -- -D warnings
}

tests() {
  cargo nextest run --locked --workspace
}

deps() {
  cargo deny check
}

[ $# -gt 0 ] || set -- format lint tests deps
for part in "$@"; do
  echo "== $part"
  "$part"
done
echo "All checks passed."
