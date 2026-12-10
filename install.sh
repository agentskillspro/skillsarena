#!/bin/sh
# Install skillsarena from GitHub Releases.
#
#   curl -fsSL https://github.com/agentskillspro/skillsarena/releases/latest/download/install.sh | sh
#
# Environment:
#   SKILLSARENA_VERSION        version to install, e.g. 0.1.0 (default: latest)
#   SKILLSARENA_INSTALL_DIR    where to put the binary (default: ~/.local/bin)
#   SKILLSARENA_DOWNLOAD_BASE  download the archive and its .sha256 from this URL
#                              instead of a GitHub release (mirrors, testing)
#   SKILLSARENA_RELEASES_URL   releases page to resolve "latest" against
#                              (default: https://github.com/agentskillspro/skillsarena/releases)
#
# "latest" is resolved to one release tag up front, and the archive and its
# checksum are both downloaded from that tag, so a release published mid-install
# can't mix files from two versions. Only the skillsarena executable is extracted.

set -eu

REPO="agentskillspro/skillsarena"
INSTALL_DIR="${SKILLSARENA_INSTALL_DIR:-$HOME/.local/bin}"
RELEASES="${SKILLSARENA_RELEASES_URL:-https://github.com/${REPO}/releases}"
RELEASES="${RELEASES%/}"

say() { printf 'skillsarena: %s\n' "$1"; }
die() { printf 'skillsarena: error: %s\n' "$1" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || die "needs '$1'"; }

need uname
need tar
if command -v curl >/dev/null 2>&1; then
  fetch() { curl -fsSL "$1" -o "$2"; }
  # The Location of the first redirect, without following it.
  redirect_of() { curl -fsSI -o /dev/null -w '%{redirect_url}' "$1"; }
elif command -v wget >/dev/null 2>&1; then
  fetch() { wget -qO "$2" "$1"; }
  redirect_of() {
    { wget -S --spider --max-redirect=0 "$1" 2>&1 || true; } |
      sed -n 's/^ *[Ll]ocation: *//p' | head -n 1
  }
else
  die "needs curl or wget"
fi

case "$(uname -s)" in
  Linux) os=linux ;;
  Darwin) os=darwin ;;
  *) die "unsupported OS $(uname -s). On Windows use: npx @agentskillspro/skillsarena, or the .zip from ${RELEASES}" ;;
esac
case "$(uname -m)" in
  x86_64 | amd64) arch=x86_64 ;;
  arm64 | aarch64) arch=arm64 ;;
  *) die "unsupported CPU $(uname -m). Build it from source: cargo install --locked --git https://github.com/${REPO} skillsarena" ;;
esac

valid_tag() {
  case "$1" in
    v[0-9]*) ;;
    *) return 1 ;;
  esac
  case "$1" in
    *[!A-Za-z0-9._+-]*) return 1 ;;
  esac
  return 0
}

asset="skillsarena-${os}-${arch}.tar.gz"
if [ -n "${SKILLSARENA_DOWNLOAD_BASE:-}" ]; then
  base="${SKILLSARENA_DOWNLOAD_BASE%/}" # mirrors / testing
else
  if [ -n "${SKILLSARENA_VERSION:-}" ]; then
    tag="v${SKILLSARENA_VERSION#v}"
  else
    # .../releases/latest redirects to .../releases/tag/vX.Y.Z
    location="$(redirect_of "${RELEASES}/latest" | tr -d '\r')" || location=""
    case "$location" in
      */tag/*) tag="${location##*/tag/}" ;;
      *) die "couldn't resolve the latest release from ${RELEASES}/latest; set SKILLSARENA_VERSION=X.Y.Z" ;;
    esac
  fi
  valid_tag "$tag" || die "not a release tag: ${tag}"
  base="${RELEASES}/download/${tag}"
  say "release ${tag}"
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT INT TERM

say "downloading ${asset}"
fetch "${base}/${asset}" "${tmp}/${asset}" || die "download failed: ${base}/${asset}"
fetch "${base}/${asset}.sha256" "${tmp}/${asset}.sha256" || die "checksum download failed: ${base}/${asset}.sha256"

expected="$(cut -d ' ' -f 1 < "${tmp}/${asset}.sha256" | tr 'A-F' 'a-f')"
case "$expected" in
  *[!0-9a-f]* | "") die "malformed checksum file ${asset}.sha256" ;;
esac
[ "${#expected}" -eq 64 ] || die "malformed checksum file ${asset}.sha256"
if command -v sha256sum >/dev/null 2>&1; then
  actual="$(sha256sum "${tmp}/${asset}" | cut -d ' ' -f 1)"
elif command -v shasum >/dev/null 2>&1; then
  actual="$(shasum -a 256 "${tmp}/${asset}" | cut -d ' ' -f 1)"
else
  die "needs sha256sum or shasum to verify the download"
fi
[ "$expected" = "$actual" ] || die "checksum mismatch for ${asset}"

# Inspect the archive before extracting anything: no absolute paths, no `..`,
# and exactly one member that is the executable.
tar -tzf "${tmp}/${asset}" > "${tmp}/members" || die "${asset} is not a valid .tar.gz"
member=""
while IFS= read -r m; do
  case "$m" in
    /* | .. | ../* | */.. | */../*) die "refusing ${asset}: unsafe path in archive: ${m}" ;;
  esac
  case "$m" in
    skillsarena | ./skillsarena)
      [ -z "$member" ] || die "refusing ${asset}: more than one skillsarena entry"
      member="$m"
      ;;
  esac
done < "${tmp}/members"
[ -n "$member" ] || die "${asset} does not contain a skillsarena executable"

mkdir "${tmp}/x"
tar -xzf "${tmp}/${asset}" -C "${tmp}/x" "$member" || die "couldn't extract skillsarena from ${asset}"
bin="${tmp}/x/skillsarena"
if [ ! -f "$bin" ] || [ -L "$bin" ]; then
  die "refusing ${asset}: skillsarena is not a regular file"
fi

mkdir -p "$INSTALL_DIR"
install -m 755 "$bin" "${INSTALL_DIR}/skillsarena" 2>/dev/null || {
  cp "$bin" "${INSTALL_DIR}/skillsarena"
  chmod 755 "${INSTALL_DIR}/skillsarena"
}

say "installed $("${INSTALL_DIR}/skillsarena" --version) to ${INSTALL_DIR}/skillsarena"
case ":${PATH}:" in
  *":${INSTALL_DIR}:"*) ;;
  *) say "add ${INSTALL_DIR} to your PATH, e.g.: export PATH=\"${INSTALL_DIR}:\$PATH\"" ;;
esac
say "run 'skillsarena serve' and open http://127.0.0.1:8490 (no account needed)"
