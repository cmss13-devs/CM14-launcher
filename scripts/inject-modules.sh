#!/usr/bin/env bash

# Swaps the stub crates for the closed-source modules in launcher-modules. Set LAUNCHER_MODULES_PATH
# to a local checkout to use that instead of the git repository.

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"

source_of() {
  if [ -n "${LAUNCHER_MODULES_PATH:-}" ]; then
    # Cargo on Windows needs C:/... rather than Git Bash's /c/...
    local dir
    dir="$(cd "$LAUNCHER_MODULES_PATH/crates/$1" && (pwd -W 2>/dev/null || pwd))"
    echo "{ path = \"$dir\" }"
  else
    echo "{ git = \"ssh://git@github.com/spacestation13/launcher-modules.git\", branch = \"main\" }"
  fi
}

inject() {
  local stub_dir="$1" stub_name="$2" module="$3" module_lib="$4"
  cat > "$ROOT/crates/$stub_dir/Cargo.toml" << EOF2
[package]
name = "$stub_name"
version = "0.1.0"
edition = "2021"

[dependencies]
$module = $(source_of "$module")
EOF2
  echo "pub use $module_lib::*;" > "$ROOT/crates/$stub_dir/src/lib.rs"
}

inject hwid launcher-hwid ss13-hwid ss13_hwid
inject session-bridge launcher-session-bridge session-bridge session_bridge
