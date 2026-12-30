#!/bin/sh
set -eu

REPO="Ratul121/cho-lang"
INSTALL_DIR="${CHO_INSTALL_DIR:-$HOME/.cho/bin}"
VERSION="${CHO_VERSION:-latest}"

OS="$(uname -s)"
ARCH="$(uname -m)"

case "$OS" in
  Darwin)
    case "$ARCH" in
      x86_64) TARGET="x86_64-apple-darwin" ;;
      arm64|aarch64) TARGET="aarch64-apple-darwin" ;;
      *)
        echo "Unsupported macOS architecture: $ARCH" >&2
        exit 1
        ;;
    esac
    ;;
  Linux)
    case "$ARCH" in
      x86_64|amd64) TARGET="x86_64-unknown-linux-gnu" ;;
      *)
        echo "Unsupported Linux architecture: $ARCH (currently x86_64 only)" >&2
        exit 1
        ;;
    esac
    ;;
  *)
    echo "Unsupported OS: $OS (supports macOS and Linux)" >&2
    exit 1
    ;;
esac

ASSET="cho-${TARGET}.tar.gz"
if [ "$VERSION" = "latest" ]; then
  URL="https://github.com/${REPO}/releases/latest/download/${ASSET}"
else
  URL="https://github.com/${REPO}/releases/download/${VERSION}/${ASSET}"
fi

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

echo "Downloading cho (${TARGET}) from ${URL}..."
if ! curl -fsSL "$URL" -o "${TMP_DIR}/${ASSET}"; then
  echo "Download failed. Make sure a GitHub release exists at: https://github.com/${REPO}/releases" >&2
  exit 1
fi

tar -xzf "${TMP_DIR}/${ASSET}" -C "$TMP_DIR"
mkdir -p "$INSTALL_DIR"
mv "${TMP_DIR}/cho" "${INSTALL_DIR}/cho"
chmod +x "${INSTALL_DIR}/cho"

echo "Installed cho to ${INSTALL_DIR}/cho"

case ":${PATH}:" in
  *":${INSTALL_DIR}:"*) ;;
  *)
    SHELL_NAME="$(basename "${SHELL:-sh}")"
    case "$SHELL_NAME" in
      zsh) RC_FILE="$HOME/.zshrc" ;;
      bash) RC_FILE="$HOME/.bashrc" ;;
      *) RC_FILE="$HOME/.profile" ;;
    esac
    EXPORT_LINE="export PATH=\"${INSTALL_DIR}:\$PATH\""
    if [ ! -f "$RC_FILE" ] || ! grep -Fq "$INSTALL_DIR" "$RC_FILE"; then
      printf '\n%s\n' "$EXPORT_LINE" >> "$RC_FILE"
      echo "Added ${INSTALL_DIR} to PATH in ${RC_FILE}"
      echo "Restart your terminal or run: source ${RC_FILE}"
    fi
    ;;
esac

echo ""
echo "Verify with: cho --version"
echo "Run a file:  cho doura hello.cho"
