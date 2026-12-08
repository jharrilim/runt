#!/bin/sh
# Installs runt: https://josephharrisonlim.com/runt/
#
#   curl -fsSL https://josephharrisonlim.com/runt/install.sh | sh
#
# Downloads the build for this machine from runt's GitHub releases, checks
# it against the release's checksums, and puts `runt` in ~/.local/bin.
#
# Settings, as environment variables:
#   RUNT_VERSION      the release to install, like v0.4.2 (default: the latest)
#   RUNT_INSTALL_DIR  where to put the binary (default: ~/.local/bin)

set -eu

REPO="jharrilim/runt"

say() {
  printf '%s\n' "$*"
}

fail() {
  printf 'install.sh: %s\n' "$*" >&2
  exit 1
}

has() {
  command -v "$1" >/dev/null 2>&1
}

# fetch <url> <file>
fetch() {
  if has curl; then
    curl -fsSL -o "$2" "$1"
  elif has wget; then
    wget -q -O "$2" "$1"
  else
    fail "curl or wget is needed to download runt."
  fi
}

# The tag of the newest release, found by following the "latest" redirect.
latest_version() {
  url="https://github.com/$REPO/releases/latest"
  if has curl; then
    final="$(curl -fsSLI -o /dev/null -w '%{url_effective}' "$url")"
  elif has wget; then
    final="$(wget -q --spider --server-response "$url" 2>&1 | sed -n 's/^ *[Ll]ocation: *//p' | tail -n 1)"
  else
    fail "curl or wget is needed to download runt."
  fi
  version="${final##*/}"
  case "$version" in
    v[0-9]*) say "$version" ;;
    *) fail "couldn't work out the latest release of runt." ;;
  esac
}

target() {
  os="$(uname -s)"
  arch="$(uname -m)"

  case "$arch" in
    x86_64 | amd64) arch="x86_64" ;;
    aarch64 | arm64) arch="aarch64" ;;
    *) fail "there is no runt build for $arch processors. You can build it with: cargo install --git https://github.com/$REPO" ;;
  esac

  case "$os" in
    Linux) say "$arch-unknown-linux-musl" ;;
    Darwin) say "$arch-apple-darwin" ;;
    MINGW* | MSYS* | CYGWIN*) fail "this script doesn't install on Windows. Download the Windows zip from https://github.com/$REPO/releases/latest and put runt.exe on your PATH." ;;
    *) fail "there is no runt build for $os. You can build it with: cargo install --git https://github.com/$REPO" ;;
  esac
}

# sha256 <file>
sha256() {
  if has sha256sum; then
    sha256sum "$1" | cut -d ' ' -f 1
  elif has shasum; then
    shasum -a 256 "$1" | cut -d ' ' -f 1
  else
    fail "sha256sum or shasum is needed to check the download."
  fi
}

main() {
  has tar || fail "tar is needed to unpack runt."

  target="$(target)"
  version="${RUNT_VERSION:-}"
  if [ -z "$version" ]; then
    version="$(latest_version)"
  fi
  case "$version" in
    v*) ;;
    *) version="v$version" ;;
  esac

  install_dir="${RUNT_INSTALL_DIR:-$HOME/.local/bin}"
  # RUNT_BASE_URL is for testing against a local copy of a release.
  base="${RUNT_BASE_URL:-https://github.com/$REPO/releases/download/$version}"
  archive="runt-$version-$target.tar.gz"

  tmp="$(mktemp -d)"
  trap 'rm -rf "$tmp"' EXIT

  say "Downloading runt $version for $target"
  fetch "$base/$archive" "$tmp/$archive" ||
    fail "couldn't download $archive. Release $version may not have a build for this machine."
  fetch "$base/checksums.txt" "$tmp/checksums.txt" ||
    fail "couldn't download the checksums for $version, so the download can't be checked."

  expected="$(grep " $archive\$" "$tmp/checksums.txt" | cut -d ' ' -f 1)"
  [ -n "$expected" ] || fail "the checksums for $version don't list $archive."
  actual="$(sha256 "$tmp/$archive")"
  [ "$expected" = "$actual" ] ||
    fail "the download doesn't match its checksum. Expected $expected but got $actual."

  tar -xzf "$tmp/$archive" -C "$tmp" runt
  mkdir -p "$install_dir"
  mv "$tmp/runt" "$install_dir/runt"
  chmod +x "$install_dir/runt"

  say "Installed $("$install_dir/runt" --version) to $install_dir/runt"

  case ":$PATH:" in
    *":$install_dir:"*) ;;
    *)
      say ""
      say "$install_dir isn't on your PATH. Add it by putting this in your shell's profile:"
      say "  export PATH=\"$install_dir:\$PATH\""
      ;;
  esac
}

# Everything runs from here, so a download that is cut short does nothing.
main "$@"
