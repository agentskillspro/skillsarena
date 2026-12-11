#!/usr/bin/env bash
# Build and install skillsarena's Homebrew formula and AUR package in
# containers, from a locally built Linux binary. Run before changing
# packaging/render.py.
#
#   packaging/test-local.sh            (needs docker and cargo-zigbuild)
#
# Homebrew: brew style, brew audit --strict, brew install, brew test.
# AUR: makepkg --printsrcinfo must equal .SRCINFO; makepkg; pacman -U; skillsarena --version.
# Scoop and winget only run on Windows; packaging/validate.py checks their
# manifests against the official schemas, and CI builds the Windows zip.
#
# The binary is a static x86_64 musl build, like the released one (the web app
# is embedded only if frontend/dist exists; the packages don't need it).
# Set SKILLSARENA_TEST_BIN to a static Linux x86_64 skillsarena to skip the build.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
version="$(cargo metadata --no-deps --format-version 1 --manifest-path "$root/Cargo.toml" | python3 -c 'import json,sys;print([p for p in json.load(sys.stdin)["packages"] if p["name"]=="skillsarena"][0]["version"])')"

mkdir -p "$work/artifacts" "$work/bin"
if [ -n "${SKILLSARENA_TEST_BIN:-}" ]; then
  cp "$SKILLSARENA_TEST_BIN" "$work/bin/skillsarena"
else
  target_dir="${CARGO_TARGET_DIR:-$root/target}"
  cargo zigbuild --release --locked --target x86_64-unknown-linux-musl -p skillsarena --manifest-path "$root/Cargo.toml"
  cp "$target_dir/x86_64-unknown-linux-musl/release/skillsarena" "$work/bin/"
fi
tar -czf "$work/artifacts/skillsarena-linux-x86_64.tar.gz" -C "$work/bin" skillsarena
# The other platforms only need to exist for the checksums.
for n in darwin-arm64 darwin-x86_64 linux-arm64; do echo "$n" | gzip > "$work/artifacts/skillsarena-$n.tar.gz"; done
python3 -c "import zipfile,sys; z=zipfile.ZipFile(sys.argv[1],'w'); z.writestr('skillsarena.exe','x'); z.close()" "$work/artifacts/skillsarena-windows-x86_64.zip"
cp "$root/LICENSE" "$work/artifacts/"
python3 "$root/packaging/render.py" "$work/artifacts" "$version" "$work/out" --base-url file:///artifacts

echo "== AUR"
docker run --rm -v "$work/artifacts:/artifacts:ro" -v "$work/out/aur:/aur:ro" archlinux:latest bash -c '
  set -e
  pacman -Sy --noconfirm --needed base-devel >/dev/null
  useradd -m b && cp -r /aur /home/b/pkg && chown -R b /home/b/pkg && cd /home/b/pkg
  su b -c "makepkg --printsrcinfo" | diff - .SRCINFO
  su b -c "makepkg -f --noconfirm" >/dev/null
  pacman -U --noconfirm skillsarena-bin-*.pkg.tar.zst >/dev/null
  skillsarena --version && test -f /usr/share/licenses/skillsarena-bin/LICENSE'

echo "== Homebrew"
docker run --rm -v "$work/artifacts:/artifacts:ro" -v "$work/out/homebrew:/hb:ro" \
  -e HOMEBREW_NO_AUTO_UPDATE=1 -e HOMEBREW_NO_ANALYTICS=1 -e HOMEBREW_NO_INSTALL_FROM_API=1 \
  homebrew/brew:latest bash -c '
  set -e
  brew tap-new --no-git agentskillspro/test >/dev/null
  cp /hb/Formula/skillsarena.rb "$(brew --repository agentskillspro/test)/Formula/"
  brew style agentskillspro/test/skillsarena
  brew audit --strict --formula agentskillspro/test/skillsarena
  brew install agentskillspro/test/skillsarena
  brew test agentskillspro/test/skillsarena
  skillsarena --version'
echo "Homebrew and AUR packages for skillsarena $version work."
