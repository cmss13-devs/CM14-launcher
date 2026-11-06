#!/usr/bin/env bash

set -euo pipefail

STUBS=(crates/hwid crates/session-bridge)

cp src-tauri/Cargo.lock src-tauri/Cargo.lock.bak
for stub in "${STUBS[@]}"; do
  cp -r "$stub" "$stub.bak"
done
./scripts/inject-modules.sh

# Each step on its own, so one failing doesn't leave the rest injected.
cleanup() {
  for stub in "${STUBS[@]}"; do
    rm -rf "$stub" && mv "$stub.bak" "$stub" || echo "failed to restore $stub" >&2
  done
  mv src-tauri/Cargo.lock.bak src-tauri/Cargo.lock || echo "failed to restore Cargo.lock" >&2
}
trap cleanup EXIT

"$@"
