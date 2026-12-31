#!/usr/bin/env sh
# Copy what skillsarena-server embeds into the crate itself, so a crates.io
# package builds on its own: the built-in challenge pack and the web app.
# Both copies are git-ignored; Cargo.toml's `include` packages them anyway.
#
#   (cd frontend && npm ci && npm run build)
#   scripts/prepare-crates.sh
#   cargo publish -p skillsarena-server --allow-dirty   # etc.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
server="$root/crates/skillsarena-server"
if [ ! -f "$root/frontend/dist/index.html" ]; then
  echo "error: build the web app first: (cd frontend && npm ci && npm run build)" >&2
  exit 1
fi
rm -rf "$server/packs" "$server/ui-dist"
mkdir -p "$server/packs"
cp -R "$root/packs/core" "$server/packs/core"
cp -R "$root/frontend/dist" "$server/ui-dist"
echo "copied packs/core ($(find "$server/packs" -type f | wc -l | tr -d ' ') files) and the web app ($(find "$server/ui-dist" -type f | wc -l | tr -d ' ') files) into crates/skillsarena-server"
