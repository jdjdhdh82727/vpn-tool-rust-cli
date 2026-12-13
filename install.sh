
#!/usr/bin/env bash
set -Eeuo pipefail

REPO="jdjdhdh82727/vpn-tool-rust-cli"
VERSION="1.0.0"
PREFIX="/usr/local/bin"
PREFIX_EXPLICIT=0

BIN="vpn-tool"
BASE_URL="https://github.com/${REPO}/releases/download"

info()  { printf '\033[1;34m==>\033[0m %s\n' "$1"; }
warn()  { printf '\033[1;33mWARN:\033[0m %s\n' "$1"; }
error() {
    printf '\033[1;31mERROR:\033[0m %s\n' "$1" >&2
    exit 1
}

usage() {
    cat <<EOF
VPN Tool installer

Usage:
  ./install.sh [options]

Options:
  --prefix DIR     Installation directory (default: /usr/local/bin)
  --version VER    Release version (default: ${VERSION})
  --help, -h       Show this help

Examples:
  ./install.sh
  ./install.sh --prefix "\$HOME/.local/bin"
  ./install.sh --version 1.0.0
EOF
    exit 0
}

while [ $# -gt 0 ]; do
    case "$1" in
        --prefix)
            [ $# -ge 2 ] || error "--prefix requires a directory argument."
            PREFIX="$2"
            PREFIX_EXPLICIT=1
            shift 2
            ;;
        --version)
            [ $# -ge 2 ] || error "--version requires a version argument."
            VERSION="$2"
            shift 2
            ;;
        --help|-h)
            usage
            ;;
        *)
            error "Unknown option: $1"
            ;;
    esac
done

# Remove an optional v prefix.
VERSION="${VERSION#v}"

case "$(uname -s)" in
    Linux) ;;
    *)
        error "Unsupported operating system: $(uname -s). Linux is required."
        ;;
esac

ARCH="$(uname -m)"

case "$ARCH" in
    aarch64|arm64)
        TARGET="aarch64-unknown-linux-gnu"
        ;;
    x86_64|amd64)
        TARGET="x86_64-unknown-linux-gnu"
        ;;
    *)
        error "Unsupported architecture: ${ARCH}"
        ;;
esac

ARCHIVE="${BIN}-v${VERSION}-${TARGET}.tar.gz"
RELEASE_URL="${BASE_URL}/v${VERSION}"

for tool in curl tar awk grep find; do
    command -v "$tool" >/dev/null 2>&1 ||
        error "Required command not found: ${tool}"
done

if command -v sha256sum >/dev/null 2>&1; then
    HASH_TOOL="sha256sum"
elif command -v shasum >/dev/null 2>&1; then
    HASH_TOOL="shasum"
else
    error "Install sha256sum or shasum to verify release downloads."
fi

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

ARCHIVE_PATH="${TMP_DIR}/${ARCHIVE}"
SUMS_PATH="${TMP_DIR}/SHA256SUMS"
EXTRACT_DIR="${TMP_DIR}/extract"

mkdir -p "$EXTRACT_DIR"

info "Installing VPN Tool v${VERSION}"
info "Detected architecture: ${TARGET}"
info "Downloading ${ARCHIVE}"

curl --fail --location --silent --show-error \
    "${RELEASE_URL}/${ARCHIVE}" \
    --output "$ARCHIVE_PATH" ||
    error "Failed to download ${ARCHIVE}"

info "Downloading SHA256SUMS"

curl --fail --location --silent --show-error \
    "${RELEASE_URL}/SHA256SUMS" \
    --output "$SUMS_PATH" ||
    error "Failed to download SHA256SUMS"

# Find the checksum belonging to this exact archive.
EXPECTED_HASH="$(
    awk -v file="$ARCHIVE" '
        $2 == file || $2 == "*" file {
            print $1
            exit
        }
    ' "$SUMS_PATH"
)"

if ! printf '%s' "$EXPECTED_HASH" | grep -Eq '^[[:xdigit:]]{64}$'; then
    error "No valid SHA-256 checksum found for ${ARCHIVE}"
fi

if [ "$HASH_TOOL" = "sha256sum" ]; then
    ACTUAL_HASH="$(sha256sum "$ARCHIVE_PATH" | awk '{print $1}')"
else
    ACTUAL_HASH="$(shasum -a 256 "$ARCHIVE_PATH" | awk '{print $1}')"
fi

if [ "${EXPECTED_HASH,,}" != "${ACTUAL_HASH,,}" ]; then
    error "SHA-256 verification failed. Do not install this archive."
fi

info "SHA-256 verification successful"

info "Extracting archive"

tar -xzf "$ARCHIVE_PATH" -C "$EXTRACT_DIR" ||
    error "Failed to extract ${ARCHIVE}"

# Find the binary whether it is at the archive root or in a subdirectory.
BINARY_PATH="$(
    find "$EXTRACT_DIR" -type f -name "$BIN" -print -quit
)"

[ -n "$BINARY_PATH" ] ||
    error "Binary '${BIN}' was not found in the release archive."

# Determine whether elevated permissions are required.
SUDO=""

if [ ! -w "$PREFIX" ]; then
    if [ -d "$PREFIX" ]; then
        info "Write permission required for ${PREFIX} — will use sudo."
        SUDO="sudo"
    else
        # Try to create the directory; if that fails, use sudo.
        if ! mkdir -p "$PREFIX" 2>/dev/null; then
            info "Cannot create ${PREFIX} — will use sudo."
            SUDO="sudo"
        fi
    fi
fi

# Check sudo before relying on it.
if [ -n "$SUDO" ] && ! command -v sudo >/dev/null 2>&1; then
    error "Installing to ${PREFIX} requires elevated permissions, but 'sudo' was not found. Re-run with --prefix pointing to a writable directory, e.g. --prefix \"\$HOME/.local/bin\"."
fi

if [ -n "$SUDO" ]; then
    $SUDO mkdir -p "$PREFIX" ||
        error "Cannot create installation directory: ${PREFIX}"
else
    mkdir -p "$PREFIX" ||
        error "Cannot create installation directory: ${PREFIX}"
fi

$SUDO install -m 755 "$BINARY_PATH" "${PREFIX}/${BIN}" ||
    error "Failed to install ${BIN} to ${PREFIX}"

info "Binary installed to ${PREFIX}/${BIN}"

echo ""
info "vpn-tool (${VERSION}) installed successfully!"
echo ""
echo "  Binary:   ${PREFIX}/${BIN}"
echo "  Verify:   vpn-tool --version"
echo "  Tip:      run 'vpn-tool completion --install' for shell tab-completion"
echo ""

case ":${PATH}:" in
    *":${PREFIX}:"*)
        ;;
    *)
        warn "${PREFIX} is not on your PATH — add it to use 'vpn-tool' directly."
        ;;
esac

echo "Share this one-liner with your team:"
echo ""
echo "  curl -fsSL https://raw.githubusercontent.com/${REPO}/main/install.sh | bash"
echo ""
