#!/usr/bin/env bash
# Checks everything, or only the parts named: check.sh format lint tests deps website. CI calls the same script.
# It needs cargo-nextest and cargo-deny, and Node.js 24 or later for the part website.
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

# The website in apps/website. In a subshell, so that the other parts stay in the root of the repository.
website() (
  cd apps/website
  npm ci --no-audit --no-fund
  npm run lint
  npm run types
  npm run unit
  npm run build
  # the browsers the tests use, never the ones of the user; on CI with the system libraries they need
  npx playwright install ${CI:+--with-deps} chromium webkit
  npm run e2e
  npm run lighthouse
)

[ $# -gt 0 ] || set -- format lint tests deps website
for part in "$@"; do
  echo "== $part"
  "$part"
done
echo "All checks passed."
