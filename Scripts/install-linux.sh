#!/usr/bin/env bash
set -euo pipefail

# Idempotent setup, build, and desktop installer for Switchboard on Linux (Fedora first-class).
#
# Usage:
#   ./Scripts/install-linux.sh          # Check deps, build release, install to ~/.local
#   ./Scripts/install-linux.sh debug    # Build debug profile instead of release

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
BUILD_PROFILE="${1:-release}"

FEDORA_PKGS=(
    gcc
    gcc-c++
    pkg-config
    cmake
    wayland-devel
    libxkbcommon-devel
    libxkbcommon-x11-devel
    libX11-devel
    libxcb-devel
    fontconfig-devel
    freetype-devel
    vulkan-loader-devel
    dbus-devel
    openssl-devel
    xdg-utils
)

echo "==> Checking Linux build dependencies..."
if command -v dnf >/dev/null 2>&1; then
    MISSING_PKGS=()
    for pkg in "${FEDORA_PKGS[@]}"; do
        if ! rpm -q "$pkg" >/dev/null 2>&1; then
            MISSING_PKGS+=("$pkg")
        fi
    done

    if [[ ${#MISSING_PKGS[@]} -gt 0 ]]; then
        echo "Installing missing Fedora packages: ${MISSING_PKGS[*]}"
        if [[ $EUID -eq 0 ]]; then
            dnf install -y "${MISSING_PKGS[@]}"
        elif command -v sudo >/dev/null 2>&1; then
            sudo dnf install -y "${MISSING_PKGS[@]}"
        else
            echo "ERROR: Missing packages and neither root nor sudo is available." >&2
            echo "Install manually with:" >&2
            echo "  dnf install -y ${MISSING_PKGS[*]}" >&2
            exit 1
        fi
    else
        echo "All Fedora build dependencies are already installed."
    fi
elif command -v apt-get >/dev/null 2>&1; then
    echo "Debian/Ubuntu detected. Ensure GPUI dev libraries are installed:"
    echo "  sudo apt-get install -y build-essential pkg-config cmake libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev libx11-dev libxcb1-dev libfontconfig1-dev libfreetype-dev libvulkan-dev libdbus-1-dev libssl-dev xdg-utils"
elif command -v pacman >/dev/null 2>&1; then
    echo "Arch Linux detected. Ensure GPUI dev libraries are installed:"
    echo "  sudo pacman -S --needed base-devel pkgconf cmake wayland libxkbcommon libxkbcommon-x11 libx11 libxcb fontconfig freetype2 vulkan-icd-loader dbus openssl xdg-utils"
else
    echo "Unknown package manager. Ensure C/C++, pkg-config, Wayland/X11, libxkbcommon, fontconfig, freetype, Vulkan, D-Bus, and OpenSSL dev headers are installed."
fi

if ! command -v cargo >/dev/null 2>&1; then
    echo "ERROR: Rust/Cargo not found." >&2
    echo "Install Rust via rustup:" >&2
    echo "  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh" >&2
    exit 1
fi

cd "$PROJECT_DIR"

echo "==> Building Switchboard ($BUILD_PROFILE)..."
if [[ "$BUILD_PROFILE" == "release" ]]; then
    cargo build --release --locked
    BIN_PATH="$PROJECT_DIR/target/release/switchboard"
else
    cargo build --locked
    BIN_PATH="$PROJECT_DIR/target/debug/switchboard"
fi

BIN_DIR="${XDG_BIN_HOME:-$HOME/.local/bin}"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}"
ICON_DIR="$DATA_DIR/icons/hicolor/512x512/apps"
APP_DIR="$DATA_DIR/applications"

mkdir -p "$BIN_DIR" "$ICON_DIR" "$APP_DIR"

install -m 0755 "$BIN_PATH" "$BIN_DIR/switchboard"
if [[ -f "$PROJECT_DIR/assets/AppIcon.png" ]]; then
    install -m 0644 "$PROJECT_DIR/assets/AppIcon.png" "$ICON_DIR/switchboard.png"
fi

cat > "$APP_DIR/switchboard.desktop" << EOF
[Desktop Entry]
Type=Application
Name=Switchboard
Comment=Calm, GPU-accelerated native terminal workspace app
Exec=$BIN_DIR/switchboard
Icon=switchboard
Terminal=false
Categories=System;TerminalEmulator;Development;
StartupWMClass=Switchboard
EOF

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
fi

echo "==> Installed:"
echo "  Binary:  $BIN_DIR/switchboard"
echo "  Desktop: $APP_DIR/switchboard.desktop"
if [[ ":$PATH:" != *":$BIN_DIR:"* ]]; then
    echo ""
    echo "Note: $BIN_DIR is not in your PATH. Add this to your shell rc file:"
    echo "  export PATH=\"$BIN_DIR:\$PATH\""
fi
