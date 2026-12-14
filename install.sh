#!/usr/bin/env bash
#
# Installs nit from its GitHub releases, as the account that will run it
# (never as root: one nit, one OS account).
#
#   curl -fsSL https://raw.githubusercontent.com/krondor-corp/nit/main/install.sh | bash
#
# NIT_VERSION=v0.1.0 installs that release instead of the latest, which
# is also how to go back to one. INSTALL_DIR says where; otherwise the
# nit already on PATH is replaced where it is, else ~/.local/bin.
#
# A daemon running in the background is restarted onto the new binary.

set -euo pipefail

REPO="krondor-corp/nit"

red=$'\033[0;31m' green=$'\033[0;32m' cyan=$'\033[0;36m' plain=$'\033[0m'
info() { echo "${cyan}→${plain} $1"; }
ok() { echo "${green}✓${plain} $1"; }
fail() { echo "${red}error:${plain} $1" >&2; exit 1; }

[ "$(id -u)" -ne 0 ] || fail "run this as the account nit is for, not as root"

case "$(uname -s)-$(uname -m)" in
    Linux-x86_64 | Linux-amd64) platform=x86_64-linux ;;
    Darwin-arm64) platform=aarch64-darwin ;;
    *) fail "no release for $(uname -s) $(uname -m) yet; build it with \`make install\`" ;;
esac

command -v curl >/dev/null || fail "curl is needed"
if command -v sha256sum >/dev/null; then
    sha256() { sha256sum "$@"; }
elif command -v shasum >/dev/null; then
    sha256() { shasum -a 256 "$@"; }
else
    fail "sha256sum or shasum is needed, to check what is downloaded"
fi

# Replacing the nit on PATH where it stands: a second copy elsewhere
# would leave PATH order to decide which one runs.
if [ -z "${INSTALL_DIR:-}" ]; then
    if existing=$(command -v nit 2>/dev/null); then
        INSTALL_DIR=$(dirname "$(readlink -f "$existing")")
    else
        INSTALL_DIR="$HOME/.local/bin"
    fi
fi
mkdir -p "$INSTALL_DIR"
[ -w "$INSTALL_DIR" ] || fail "$INSTALL_DIR is not writable; set INSTALL_DIR to a directory you own"

version="${NIT_VERSION:-}"
if [ -z "$version" ]; then
    version=$(curl -fsSL "https://api.github.com/repos/$REPO/releases/latest" \
        | sed -n 's/.*"tag_name": *"\([^"]*\)".*/\1/p' | head -1)
    [ -n "$version" ] || fail "could not find the latest release"
fi

archive="nit-$version-$platform.tar.gz"
url="https://github.com/$REPO/releases/download/$version/$archive"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

info "nit $version for $platform"
curl -fsSL -o "$tmp/$archive" "$url" || fail "could not download $url"
curl -fsSL -o "$tmp/$archive.sha256" "$url.sha256" || fail "could not download its checksum"
(cd "$tmp" && sha256 -c --quiet "$archive.sha256") || fail "$archive does not match its checksum"

tar --no-same-owner -xzf "$tmp/$archive" -C "$tmp"
# Moved into place in one step, so a running nit is never half-written.
install -m 0755 "$tmp/nit-$version-$platform/nit" "$INSTALL_DIR/.nit.new"
mv -f "$INSTALL_DIR/.nit.new" "$INSTALL_DIR/nit"
ok "installed $("$INSTALL_DIR/nit" --version) at $INSTALL_DIR/nit"

"$INSTALL_DIR/nit" daemon restart --if-running

case ":$PATH:" in
    *":$INSTALL_DIR:"*) ;;
    *) info "$INSTALL_DIR is not on your PATH: add it in your shell's profile" ;;
esac

echo
echo "Next, once:"
echo "  nit config agent setup        # nit's hooks, into Claude Code's config"
echo "  nit config edit               # a repo to work in, under [repos.<name>]"
echo "  nit                           # the terminal UI"
