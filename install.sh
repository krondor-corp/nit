#!/bin/bash
# nit installer
# Downloads and installs nit from GitHub releases.
#
#   curl -fsSL https://raw.githubusercontent.com/krondor-corp/nit/main/install.sh | bash
#
# While the repository is private there is nothing to download without a
# login: with `gh` installed and signed in, it is what fetches the release.

set -e

REPO="krondor-corp/nit"
BINARY="nit"
# Where this script lives, for telling the user how to re-run it. `$0` is
# "bash" when piped from curl, so it cannot be derived.
SCRIPT_URL="https://raw.githubusercontent.com/$REPO/main/install.sh"

# Where to install.
#
# An explicit INSTALL_DIR wins. Otherwise, if nit is already on PATH, replace
# it where it stands — installing a second copy somewhere else and letting
# PATH order decide which one runs is worse than either outcome. Only a fresh
# install falls back to ~/.local/bin.
default_install_dir() {
    local existing
    if existing=$(command -v "$BINARY" 2>/dev/null) && [ -n "$existing" ]; then
        # Resolve symlinks so we replace the real file, not a link to it.
        if command -v readlink >/dev/null 2>&1; then
            existing=$(readlink -f "$existing" 2>/dev/null || echo "$existing")
        fi
        dirname "$existing"
        return
    fi
    echo "$HOME/.local/bin"
}
INSTALL_DIR="${INSTALL_DIR:-$(default_install_dir)}"

# Colors
RED='\033[0;31m'
GREEN='\033[0;32m'
CYAN='\033[0;36m'
NC='\033[0m' # No Color

info() { echo -e "${CYAN}→${NC} $1"; }
success() { echo -e "${GREEN}✓${NC} $1"; }
error() { echo -e "${RED}error:${NC} $1" >&2; exit 1; }

# Detect platform
detect_platform() {
    local os arch

    case "$(uname -s)" in
        Darwin) os="darwin" ;;
        Linux) os="linux" ;;
        *) error "Unsupported OS: $(uname -s)" ;;
    esac

    case "$(uname -m)" in
        x86_64|amd64) arch="x86_64" ;;
        arm64|aarch64) arch="aarch64" ;;
        *) error "Unsupported architecture: $(uname -m)" ;;
    esac

    echo "${arch}-${os}"
}

# Whether `gh` is here and signed in: what reaches a private repository.
have_gh() {
    command -v gh >/dev/null 2>&1 && gh auth status >/dev/null 2>&1
}

# Get latest version from GitHub
get_latest_version() {
    if have_gh; then
        gh release view --repo "$REPO" --json tagName --jq .tagName 2>/dev/null && return
    fi
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL "https://api.github.com/repos/${REPO}/releases/latest" | grep '"tag_name"' | sed -E 's/.*"([^"]+)".*/\1/'
    elif command -v wget >/dev/null 2>&1; then
        wget -qO- "https://api.github.com/repos/${REPO}/releases/latest" | grep '"tag_name"' | sed -E 's/.*"([^"]+)".*/\1/'
    else
        error "Either curl or wget is required"
    fi
}

# Download a release's archive to a file
download() {
    local version="$1"
    local archive="$2"
    local output="$3"
    local url="https://github.com/${REPO}/releases/download/${version}/${archive}"

    if have_gh; then
        gh release download "$version" --repo "$REPO" --pattern "$archive" --output "$output" 2>/dev/null && return
    fi
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL -o "$output" "$url"
    elif command -v wget >/dev/null 2>&1; then
        wget -q -O "$output" "$url"
    else
        error "Either curl or wget is required"
    fi
}

# Fail before downloading anything, rather than after.
check_writable() {
    if ! mkdir -p "$INSTALL_DIR" 2>/dev/null; then
        error "cannot create $INSTALL_DIR
Re-run as root:
  curl -fsSL $SCRIPT_URL | sudo INSTALL_DIR='$INSTALL_DIR' bash"
    fi
    local probe="$INSTALL_DIR/.nit-install-probe.$$"
    if ! touch "$probe" 2>/dev/null; then
        error "$INSTALL_DIR is not writable by $(id -un)
Re-run as root:
  curl -fsSL $SCRIPT_URL | sudo INSTALL_DIR='$INSTALL_DIR' bash
or install somewhere you own:
  curl -fsSL $SCRIPT_URL | INSTALL_DIR=\"\$HOME/.local/bin\" bash"
    fi
    rm -f "$probe"
}

main() {
    info "Installing nit..."
    echo

    info "Installing to: $INSTALL_DIR"
    check_writable

    # Detect platform
    local platform
    platform=$(detect_platform)
    info "Detected platform: $platform"

    # Get latest version
    info "Fetching latest version..."
    local version
    version=$(get_latest_version)
    if [ -z "$version" ]; then
        error "Failed to get the latest version: there may be no release yet, or (the repository
being private) no login to see it with. Sign in with \`gh auth login\`, or build it:
  gh repo clone $REPO && cd nit && make install"
    fi
    info "Latest version: $version"

    local archive="${BINARY}-${version}-${platform}.tar.gz"

    # Create temp directory
    local tmpdir
    tmpdir=$(mktemp -d)
    trap "rm -rf $tmpdir" EXIT

    # Download
    info "Downloading ${archive}..."
    if ! download "$version" "$archive" "$tmpdir/$archive"; then
        error "Download failed. Check if the release exists for your platform."
    fi

    # Extract
    info "Extracting..."
    # As root, tar restores the owner stored in the archive — the CI build
    # user, uid 1001, which is whoever holds that uid here. The binary would
    # then be replaceable by that account. Extract as whoever is installing.
    tar --no-same-owner -xzf "$tmpdir/$archive" -C "$tmpdir"

    # Find binary (it's in a subdirectory)
    local binary_path
    binary_path=$(find "$tmpdir" -name "$BINARY" -type f | head -1)
    if [ -z "$binary_path" ]; then
        error "Binary not found in archive"
    fi

    # Install
    mv "$binary_path" "$INSTALL_DIR/$BINARY"
    chmod +x "$INSTALL_DIR/$BINARY"
    success "Installed $BINARY to $INSTALL_DIR/$BINARY"

    echo
    success "Installation complete!"
    echo

    # Check if INSTALL_DIR is in PATH
    if [[ ":$PATH:" != *":$INSTALL_DIR:"* ]]; then
        echo -e "${CYAN}Note:${NC} $INSTALL_DIR is not in your PATH."
        echo "Add it to your shell profile:"
        echo
        echo "  export PATH=\"\$PATH:$INSTALL_DIR\""
        echo
    fi

    # A daemon already running is the old binary until it is restarted.
    "$INSTALL_DIR/$BINARY" daemon restart --if-running 2>/dev/null || true

    "$INSTALL_DIR/$BINARY" --version
    echo
    echo "Next:"
    echo "  nit config agent setup        # nit's hooks, into Claude Code's config"
    echo "  nit repo add <name> <path>    # a repo to work in"
    echo "  nit                           # the terminal UI"
}

main "$@"
