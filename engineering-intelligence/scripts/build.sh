#!/bin/sh
# Build the engine for this machine and place it in the plugin's bin/ directory.
set -eu
plugin=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
command -v cargo >/dev/null 2>&1 || {
  echo "cargo not found. Install a stable Rust toolchain (https://rustup.rs) and run this again." >&2
  exit 1
}
cd "$plugin/rust-engine"
cargo build --release --locked
target=$(cargo metadata --format-version 1 --no-deps --locked | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p' | sed 's/\\\\/\//g')
name=engineering-intelligence
[ -f "$target/release/$name.exe" ] && name=$name.exe
mkdir -p "$plugin/bin"
cp "$target/release/$name" "$plugin/bin/$name"
"$plugin/bin/$name" --version
