#!/bin/sh
# Install or update all plugins for your user. Builds the engine only when needed.
#   sh setup.sh
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
market=engineering-intelligence-local
command -v claude >/dev/null 2>&1 || {
  echo "claude not found. Install Claude Code first: https://code.claude.com/docs/en/setup" >&2
  exit 1
}
plugins="quant-research research-first"

engine=$root/engineering-intelligence
want="engineering-intelligence $(sed -n 's/^version = "\(.*\)"/\1/p' "$engine/rust-engine/Cargo.toml" | head -n 1)"
have() { "$engine/bin/engineering-intelligence" --version 2>/dev/null || true; }
if [ "$(have)" != "$want" ] && command -v cargo >/dev/null 2>&1; then
  echo "Building the engine; the first time takes a few minutes."
  sh "$engine/scripts/build.sh"
fi
if [ "$(have)" = "$want" ]; then
  plugins="engineering-intelligence $plugins"
else
  echo "Skipping engineering-intelligence: it needs a Rust toolchain (https://rustup.rs). Install it and run this again." >&2
fi

if claude plugin marketplace list | grep -q "$market"; then claude plugin marketplace update "$market"
else claude plugin marketplace add "$root"; fi
installed=$(claude plugin list)
for p in $plugins; do
  case $installed in
    *"$p@$market"*) claude plugin update "$p@$market" ;;
    *) claude plugin install "$p@$market" ;;
  esac
done
echo "Done. Start a new Claude Code session to use the plugins."
