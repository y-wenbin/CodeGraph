#!/usr/bin/env sh
set -eu

REPO="y-wenbin/the-cartographer"
BIN_NAME="the-cartographer"
INSTALL_DIR="${CARTOGRAPHER_INSTALL_DIR:-${CODEGRAPH_INSTALL_DIR:-$HOME/.local/bin}}"
VERSION="${CARTOGRAPHER_VERSION:-${CODEGRAPH_VERSION:-latest}}"

# Their files have the old name
case "${VERSION#v}" in
  0.[0-2]|0.[0-2].*)
    echo "Versions before 0.3.0 are installed with their own script: https://raw.githubusercontent.com/${REPO}/v${VERSION#v}/install.sh" >&2
    exit 1
    ;;
esac

OS="$(uname -s)"
ARCH="$(uname -m)"

case "$OS" in
  Darwin) OS_TAG="apple-darwin" ;;
  Linux)  OS_TAG="unknown-linux-gnu" ;;
  *)
    echo "Unsupported OS: $OS (use install.ps1 on Windows)" >&2
    exit 1
    ;;
esac

case "$ARCH" in
  arm64|aarch64) ARCH_TAG="aarch64" ;;
  x86_64|amd64)  ARCH_TAG="x86_64" ;;
  *)
    echo "Unsupported architecture: $ARCH" >&2
    exit 1
    ;;
esac

TARGET="${ARCH_TAG}-${OS_TAG}"
ASSET="${BIN_NAME}-${TARGET}.tar.gz"

if [ "$VERSION" = "latest" ]; then
  BASE_URL="https://github.com/${REPO}/releases/latest/download"
else
  BASE_URL="https://github.com/${REPO}/releases/download/${VERSION}"
fi

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

echo "Downloading ${ASSET} from ${BASE_URL}..."
curl -fsSL "${BASE_URL}/${ASSET}" -o "${TMP_DIR}/${ASSET}"

echo "Verifying SHA-256 checksum (${ASSET}.sha256)..."
curl -fsSL "${BASE_URL}/${ASSET}.sha256" -o "${TMP_DIR}/${ASSET}.sha256"
EXPECTED_HASH="$(awk 'NR==1 { print tolower($1) }' "${TMP_DIR}/${ASSET}.sha256")"
case "$EXPECTED_HASH" in
  *[!0-9a-f]*|"")
    echo "Invalid SHA-256 checksum file format in ${ASSET}.sha256" >&2
    exit 1
    ;;
esac
if [ "${#EXPECTED_HASH}" -ne 64 ]; then
  echo "Invalid SHA-256 checksum file format in ${ASSET}.sha256" >&2
  exit 1
fi

if command -v shasum >/dev/null 2>&1; then
  ACTUAL_HASH="$(shasum -a 256 "${TMP_DIR}/${ASSET}" | awk '{ print tolower($1) }')"
elif command -v sha256sum >/dev/null 2>&1; then
  ACTUAL_HASH="$(sha256sum "${TMP_DIR}/${ASSET}" | awk '{ print tolower($1) }')"
elif command -v openssl >/dev/null 2>&1; then
  ACTUAL_HASH="$(openssl dgst -sha256 "${TMP_DIR}/${ASSET}" | awk '{ print tolower($NF) }')"
else
  echo "Cannot verify SHA-256 checksum: shasum, sha256sum, or openssl is required" >&2
  exit 1
fi

if [ "$ACTUAL_HASH" != "$EXPECTED_HASH" ]; then
  echo "SHA-256 checksum mismatch for ${ASSET}: expected ${EXPECTED_HASH}, got ${ACTUAL_HASH}" >&2
  exit 1
fi

mkdir -p "$INSTALL_DIR"
tar -xzf "${TMP_DIR}/${ASSET}" -C "$TMP_DIR"
install -m 755 "${TMP_DIR}/${BIN_NAME}" "${INSTALL_DIR}/${BIN_NAME}"

echo "Installed ${BIN_NAME} to ${INSTALL_DIR}/${BIN_NAME}"

# The Cartographer was called CodeGraph. Coding tools that were set up then still start `codegraph`.
# Other products have that command too. Ours has this line of its `--help`, before and after the rename. We only
# look for it in the file, because running a program that we don't know could do anything.
OLD_BIN="${INSTALL_DIR}/codegraph"
HELP_LINE="Report design-to-code drift across Figma, Framer, Claude Artifacts, and local prototypes"
if [ -f "$OLD_BIN" ] && LC_ALL=C grep -qF "$HELP_LINE" "$OLD_BIN" 2>/dev/null; then
  ln -sfn "$BIN_NAME" "$OLD_BIN"
  echo "Replaced ${OLD_BIN} with a link to it"
elif [ -e "$OLD_BIN" ] || [ -L "$OLD_BIN" ]; then
  echo "Left ${OLD_BIN} alone, because it is not a program that this script installed"
fi
case ":$PATH:" in
  *":${INSTALL_DIR}:"*) ;;
  *)
    echo "Add ${INSTALL_DIR} to your PATH:"
    echo "  export PATH=\"${INSTALL_DIR}:\$PATH\""
    ;;
esac
echo "Next step: run 'the-cartographer setup --harness auto' to connect your AI coding harness."
